use crate::{gallery, DataError, Registry};
use gallery::{GalleryImage, MetadataState};
use rusqlite::{params, Connection, TransactionBehavior};
use std::{collections::BTreeMap, path::Path};

pub(crate) fn migrate(connection: &Connection) -> Result<(), DataError> {
    connection.execute_batch(
        "CREATE TABLE gallery_images (
            name TEXT PRIMARY KEY,
            width INTEGER,
            height INTEGER,
            size_bytes INTEGER NOT NULL CHECK (size_bytes >= 0),
            modified_unix_ms INTEGER NOT NULL CHECK (modified_unix_ms >= 0),
            created_unix_ms INTEGER NOT NULL CHECK (created_unix_ms >= 0),
            metadata_json TEXT NOT NULL
        );
        CREATE INDEX gallery_images_created ON gallery_images(created_unix_ms DESC, name DESC);
        CREATE TABLE gallery_index_state (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            initialized INTEGER NOT NULL CHECK (initialized IN (0, 1))
        );
        INSERT INTO gallery_index_state VALUES (1, 0);
        CREATE TABLE gallery_pending_outputs (
            name TEXT PRIMARY KEY,
            operation TEXT NOT NULL CHECK (operation IN ('save', 'delete'))
        );",
    )?;
    Ok(())
}

fn integer(value: u64) -> Result<i64, DataError> {
    i64::try_from(value).map_err(|_| DataError::new("Image value exceeds registry limits."))
}

fn upsert(connection: &Connection, image: &GalleryImage) -> Result<(), DataError> {
    let metadata = serde_json::to_string(&image.metadata)
        .map_err(|error| DataError::new(format!("Cannot record image metadata: {error}")))?;
    connection.execute(
        "INSERT INTO gallery_images VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(name) DO UPDATE SET width = excluded.width, height = excluded.height,
         size_bytes = excluded.size_bytes, modified_unix_ms = excluded.modified_unix_ms,
         created_unix_ms = excluded.created_unix_ms, metadata_json = excluded.metadata_json",
        params![
            image.name,
            image.width,
            image.height,
            integer(image.size_bytes)?,
            integer(image.modified_unix_ms)?,
            integer(image.created_unix_ms())?,
            metadata
        ],
    )?;
    Ok(())
}

fn read_index(connection: &Connection) -> Result<Vec<GalleryImage>, DataError> {
    let mut statement = connection.prepare(
        "SELECT name, width, height, size_bytes, modified_unix_ms, metadata_json
         FROM gallery_images ORDER BY created_unix_ms DESC, name DESC",
    )?;
    let mut rows = statement.query([])?;
    let mut images = Vec::new();
    while let Some(row) = rows.next()? {
        let name: String = row.get(0)?;
        if !gallery::is_output_name(&name) {
            return Err(DataError::new(
                "The gallery index contains an invalid image name.",
            ));
        }
        let metadata: MetadataState =
            serde_json::from_str(&row.get::<_, String>(5)?).map_err(|error| {
                DataError::new(format!("Cannot read indexed image metadata: {error}"))
            })?;
        images.push(GalleryImage {
            name,
            width: row.get(1)?,
            height: row.get(2)?,
            size_bytes: u64::try_from(row.get::<_, i64>(3)?)
                .map_err(|_| DataError::new("The gallery index contains an invalid image size."))?,
            modified_unix_ms: u64::try_from(row.get::<_, i64>(4)?)
                .map_err(|_| DataError::new("The gallery index contains an invalid timestamp."))?,
            metadata,
            source_content_rating: gallery::ContentRating::Unknown,
            content_rating_override: None,
        });
    }
    Ok(images)
}

fn remove(connection: &Connection, name: &str) -> Result<(), DataError> {
    connection.execute("DELETE FROM gallery_images WHERE name = ?1", [name])?;
    connection.execute(
        "DELETE FROM gallery_content_overrides WHERE name = ?1",
        [name],
    )?;
    Ok(())
}

fn finish_pending(registry: &Registry, outputs: &Path, name: &str) -> Result<(), DataError> {
    let image = match gallery::output_info(outputs, name) {
        Ok(image) => Some(image),
        Err(gallery::GalleryError::NotFound) => None,
        Err(error) => return Err(DataError::new(error.to_string())),
    };
    let mut connection = registry.connection()?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(image) = image {
        upsert(&transaction, &image)?;
    } else {
        remove(&transaction, name)?;
    }
    transaction.execute(
        "DELETE FROM gallery_pending_outputs WHERE name = ?1",
        [name],
    )?;
    transaction.commit()?;
    Ok(())
}

fn recover(registry: &Registry, outputs: &Path) -> Result<(), DataError> {
    let connection = registry.connection()?;
    let mut statement = connection.prepare("SELECT name FROM gallery_pending_outputs")?;
    let pending = statement
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    for name in pending {
        finish_pending(registry, outputs, &name)?;
    }
    Ok(())
}

fn reconcile(registry: &Registry, outputs: &Path) -> Result<(), DataError> {
    if !std::fs::symlink_metadata(outputs)?.is_dir() {
        return Err(DataError::new("The outputs path is not a directory."));
    }
    let mut connection = registry.connection()?;
    let cached: BTreeMap<_, _> = read_index(&connection)?
        .into_iter()
        .map(|image| (image.name.clone(), image))
        .collect();
    let images = gallery::list_outputs_cached(outputs, &cached)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    transaction.execute("DELETE FROM gallery_images", [])?;
    for image in &images {
        upsert(&transaction, image)?;
    }
    transaction.execute(
        "DELETE FROM gallery_content_overrides WHERE name NOT IN (SELECT name FROM gallery_images)",
        [],
    )?;
    transaction.execute(
        "UPDATE gallery_index_state SET initialized = 1 WHERE id = 1",
        [],
    )?;
    transaction.commit()?;
    Ok(())
}

impl Registry {
    /// Only first use and explicit synchronization enumerate the outputs folder.
    pub fn list_gallery_index(&self, outputs: &Path) -> Result<Vec<GalleryImage>, DataError> {
        let _guard = self
            .gallery_lock
            .lock()
            .map_err(|_| DataError::new("The gallery index lock is unavailable."))?;
        recover(self, outputs)?;
        let initialized: bool = self.connection()?.query_row(
            "SELECT initialized FROM gallery_index_state WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        if !initialized {
            reconcile(self, outputs)?;
        }
        let mut images = read_index(&self.connection()?)?;
        self.annotate_gallery_images(&mut images)?;
        Ok(images)
    }

    pub fn sync_gallery_index(&self, outputs: &Path) -> Result<Vec<GalleryImage>, DataError> {
        let _guard = self
            .gallery_lock
            .lock()
            .map_err(|_| DataError::new("The gallery index lock is unavailable."))?;
        recover(self, outputs)?;
        reconcile(self, outputs)?;
        let mut images = read_index(&self.connection()?)?;
        self.annotate_gallery_images(&mut images)?;
        Ok(images)
    }

    /// The journal commits before file publication; recovery checks only this name.
    pub fn publish_gallery_output(
        &self,
        outputs: &Path,
        name: &str,
        save: impl FnOnce() -> Result<(), String>,
    ) -> Result<(), DataError> {
        if !gallery::is_output_name(name) {
            return Err(DataError::new("This isn't a saved image name."));
        }
        let _guard = self
            .gallery_lock
            .lock()
            .map_err(|_| DataError::new("The gallery index lock is unavailable."))?;
        self.connection()?.execute(
            "INSERT INTO gallery_pending_outputs VALUES (?1, 'save')
             ON CONFLICT(name) DO UPDATE SET operation = 'save'",
            [name],
        )?;
        save().map_err(DataError::new)?;
        finish_pending(self, outputs, name)
    }

    pub fn delete_indexed_output(&self, outputs: &Path, name: &str) -> Result<(), DataError> {
        let _guard = self
            .gallery_lock
            .lock()
            .map_err(|_| DataError::new("The gallery index lock is unavailable."))?;
        gallery::output_path(outputs, name).map_err(|error| DataError::new(error.to_string()))?;
        self.connection()?.execute(
            "INSERT INTO gallery_pending_outputs VALUES (?1, 'delete')
             ON CONFLICT(name) DO UPDATE SET operation = 'delete'",
            [name],
        )?;
        gallery::delete_output(outputs, name).map_err(|error| DataError::new(error.to_string()))?;
        finish_pending(self, outputs, name)
    }
}

#[cfg(test)]
mod tests {
    use crate::{gallery, Registry};
    use std::{fs, path::PathBuf};

    fn fixture(name: &str) -> (PathBuf, Registry) {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/dms067-index-tests")
            .join(format!(
                "{name}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir_all(&root).unwrap();
        let registry = Registry::open(root.join("registry.sqlite3")).unwrap();
        let outputs = root.join("outputs");
        fs::create_dir_all(&outputs).unwrap();
        (outputs, registry)
    }

    #[test]
    fn listings_and_restarts_use_the_index_without_reading_the_directory() {
        let (outputs, registry) = fixture("persist");
        gallery::save_png(&outputs.join("legacy.png"), 1, 1, &[1, 2, 3], None).unwrap();
        let images = registry.list_gallery_index(&outputs).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].metadata, gallery::MetadataState::Missing);
        let moved = outputs.with_extension("away");
        fs::rename(&outputs, &moved).unwrap();
        assert_eq!(registry.list_gallery_index(&outputs).unwrap(), images);
        let reopened = Registry::open(outputs.parent().unwrap().join("registry.sqlite3")).unwrap();
        assert_eq!(reopened.list_gallery_index(&outputs).unwrap(), images);
        fs::rename(moved, &outputs).unwrap();
        registry
            .delete_indexed_output(&outputs, "legacy.png")
            .unwrap();
        assert!(registry.list_gallery_index(&outputs).unwrap().is_empty());
    }

    #[test]
    fn publishing_registers_filenames_and_metadata_but_never_image_bytes() {
        let (outputs, registry) = fixture("publish");
        registry.list_gallery_index(&outputs).unwrap();
        registry
            .publish_gallery_output(&outputs, "new.png", || {
                gallery::save_png(&outputs.join("new.png"), 1, 1, &[12, 34, 56], None)
            })
            .unwrap();
        let bytes = fs::read(outputs.join("new.png")).unwrap();
        let images = registry.list_gallery_index(&outputs).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].name, "new.png");
        assert_eq!(images[0].width, Some(1));
        assert_eq!(fs::read(outputs.join("new.png")).unwrap(), bytes);
        let connection = registry.connection().unwrap();
        let blob_columns: i64 = connection.query_row(
            "SELECT count(*) FROM pragma_table_info('gallery_images') WHERE upper(type) = 'BLOB'",
            [],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(blob_columns, 0);
    }

    #[test]
    fn explicit_sync_discovers_external_changes_and_preserves_index_on_failure() {
        let (outputs, registry) = fixture("sync");
        assert!(registry.list_gallery_index(&outputs).unwrap().is_empty());
        gallery::save_png(&outputs.join("external.png"), 1, 1, &[1, 2, 3], None).unwrap();
        assert!(registry.list_gallery_index(&outputs).unwrap().is_empty());
        let images = registry.sync_gallery_index(&outputs).unwrap();
        assert_eq!(images.len(), 1);
        let moved = outputs.with_extension("away");
        fs::rename(&outputs, &moved).unwrap();
        fs::write(&outputs, b"not a directory").unwrap();
        assert!(registry.sync_gallery_index(&outputs).is_err());
        assert_eq!(registry.list_gallery_index(&outputs).unwrap(), images);
        fs::remove_file(&outputs).unwrap();
        fs::rename(moved, &outputs).unwrap();
        fs::remove_file(outputs.join("external.png")).unwrap();
        assert!(registry.sync_gallery_index(&outputs).unwrap().is_empty());
    }

    #[test]
    fn interrupted_publication_and_deletion_recover_only_the_journaled_files() {
        let (outputs, registry) = fixture("recovery");
        registry.list_gallery_index(&outputs).unwrap();
        let connection = registry.connection().unwrap();
        connection
            .execute(
                "INSERT INTO gallery_pending_outputs VALUES ('saved.png', 'save')",
                [],
            )
            .unwrap();
        gallery::save_png(&outputs.join("saved.png"), 1, 1, &[1, 2, 3], None).unwrap();
        gallery::save_png(&outputs.join("not-indexed.png"), 1, 1, &[1, 2, 3], None).unwrap();
        let images = registry.list_gallery_index(&outputs).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].name, "saved.png");
        registry.set_image_content_rating(&images[0], true).unwrap();
        connection
            .execute(
                "INSERT INTO gallery_pending_outputs VALUES ('saved.png', 'delete')",
                [],
            )
            .unwrap();
        fs::remove_file(outputs.join("saved.png")).unwrap();
        assert!(registry.list_gallery_index(&outputs).unwrap().is_empty());
        let remaining: i64 = connection
            .query_row(
                "SELECT (SELECT count(*) FROM gallery_pending_outputs) +
                    (SELECT count(*) FROM gallery_content_overrides)",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(remaining, 0);
    }

    #[test]
    fn failed_saves_are_explicit_and_recover_without_inventing_an_output() {
        let (outputs, registry) = fixture("save-failed");
        registry.list_gallery_index(&outputs).unwrap();
        let error = registry
            .publish_gallery_output(&outputs, "failed.png", || Err("Cannot save PNG".to_owned()))
            .unwrap_err();
        assert_eq!(error.to_string(), "Cannot save PNG");
        assert!(registry.list_gallery_index(&outputs).unwrap().is_empty());
        assert!(registry
            .publish_gallery_output(&outputs, "../escape.png", || Ok(()))
            .is_err());
    }

    #[test]
    fn a_saved_png_survives_failed_indexing_and_recovers_on_the_next_listing() {
        let (outputs, registry) = fixture("index-failed");
        registry.list_gallery_index(&outputs).unwrap();
        let connection = registry.connection().unwrap();
        connection
            .execute_batch(
                "CREATE TRIGGER reject_image_insert BEFORE INSERT ON gallery_images
             BEGIN SELECT RAISE(FAIL, 'test indexing failure'); END;",
            )
            .unwrap();
        assert!(registry
            .publish_gallery_output(&outputs, "saved.png", || {
                gallery::save_png(&outputs.join("saved.png"), 1, 1, &[1, 2, 3], None)
            })
            .is_err());
        assert!(outputs.join("saved.png").is_file());
        connection
            .execute_batch("DROP TRIGGER reject_image_insert;")
            .unwrap();
        assert_eq!(
            registry.list_gallery_index(&outputs).unwrap()[0].name,
            "saved.png"
        );
    }

    #[test]
    fn synchronization_waits_for_publication_and_does_not_lose_new_outputs() {
        let (outputs, registry) = fixture("concurrent-sync");
        registry.list_gallery_index(&outputs).unwrap();
        let publisher = registry.clone();
        let destination = outputs.clone();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let publish = std::thread::spawn(move || {
            publisher
                .publish_gallery_output(&destination, "new.png", || {
                    started_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    gallery::save_png(&destination.join("new.png"), 1, 1, &[1, 2, 3], None)
                })
                .unwrap();
        });
        started_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let synchronizer = registry.clone();
        let directory = outputs.clone();
        let sync = std::thread::spawn(move || synchronizer.sync_gallery_index(&directory).unwrap());
        release_tx.send(()).unwrap();
        publish.join().unwrap();
        assert_eq!(sync.join().unwrap()[0].name, "new.png");
        assert_eq!(registry.list_gallery_index(&outputs).unwrap().len(), 1);
    }

    #[test]
    fn migration_keeps_annotations_and_round_trips_embedded_metadata_without_rewriting_pngs() {
        let (outputs, registry) = fixture("metadata");
        let metadata = gallery::GenerationMetadata {
            content_rating: gallery::ContentRating::Unknown,
            schema: gallery::METADATA_SCHEMA.to_owned(),
            version: gallery::METADATA_VERSION,
            app: gallery::AppInfo {
                name: "DM Studio".to_owned(),
                version: "0.1.0".to_owned(),
            },
            created_at_unix_ms: 123,
            job_id: "job-1".to_owned(),
            model: gallery::ModelInfo {
                display_name: "Model A".to_owned(),
                architecture: "sd15".to_owned(),
                components: vec![gallery::ComponentInfo {
                    role: "checkpoint".to_owned(),
                    sha256: "a".repeat(64),
                }],
            },
            settings: gallery::SettingsInfo {
                kind: "family".to_owned(),
                id: "sd15".to_owned(),
                revision: 1,
            },
            prompt: "a paper kite".to_owned(),
            negative_prompt: "blurry".to_owned(),
            width: 1,
            height: 1,
            steps: 20,
            cfg_scale: 7.0,
            sampler: "euler".to_owned(),
            scheduler: "discrete".to_owned(),
            seed: i64::MAX,
            runtime: gallery::RuntimeInfo {
                name: "stable-diffusion.cpp".to_owned(),
                version: "pinned".to_owned(),
                backend: "metal".to_owned(),
                bridge_sha256: None,
            },
        };
        gallery::save_png(
            &outputs.join("recorded.png"),
            1,
            1,
            &[1, 2, 3],
            Some(&metadata),
        )
        .unwrap();
        let original = fs::read(outputs.join("recorded.png")).unwrap();
        let image = gallery::output_info(&outputs, "recorded.png").unwrap();
        registry.set_image_content_rating(&image, false).unwrap();
        let connection = registry.connection().unwrap();
        connection
            .execute_batch(
                "DROP TABLE gallery_images; DROP TABLE gallery_index_state;
             DROP TABLE gallery_pending_outputs; PRAGMA user_version = 13;",
            )
            .unwrap();
        let migrated = Registry::open(outputs.parent().unwrap().join("registry.sqlite3")).unwrap();
        assert_eq!(migrated.schema_version().unwrap(), 14);
        let images = migrated.list_gallery_index(&outputs).unwrap();
        assert_eq!(images[0].content_rating_override, Some(false));
        assert_eq!(
            images[0].metadata,
            gallery::MetadataState::Recorded {
                metadata: Box::new(metadata.clone()),
            }
        );
        migrated
            .record_mature_civitai_model(&"a".repeat(64))
            .unwrap();
        let images = migrated.list_gallery_index(&outputs).unwrap();
        assert!(matches!(
            images[0].source_content_rating,
            gallery::ContentRating::PotentialNsfw { .. }
        ));
        assert_eq!(images[0].content_rating_override, Some(false));
        migrated.sync_gallery_index(&outputs).unwrap();
        assert_eq!(fs::read(outputs.join("recorded.png")).unwrap(), original);
        assert_eq!(
            gallery::read_png_metadata(&outputs.join("recorded.png"))
                .unwrap()
                .1,
            gallery::MetadataState::Recorded {
                metadata: Box::new(metadata)
            }
        );
    }
}
