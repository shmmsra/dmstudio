use rusqlite::{params, Connection, ErrorCode, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod bookmarks;
mod civitai;
mod download;
pub mod gallery;
mod gallery_index;
mod hugging_face;
mod setups;

pub use setups::SavedSetup;

pub use bookmarks::{
    BookmarkKind, BookmarkLink, BookmarkLocalState, DownloadedModel, ModelBookmark, ModelBookmarks,
};
pub use civitai::{
    CivitaiClient, CivitaiExampleImage, CivitaiExampleMetadata, CivitaiExampleResource,
    CivitaiExampleSeed, CivitaiFile, CivitaiModel, CivitaiModelKind, CivitaiVersion,
    CivitaiVersionExamples, CIVITAI_SOURCE_TYPE,
};
pub use download::{
    ComponentStore, DownloadCancellation, DownloadPhase, DownloadProgress, DownloadSpec,
    FileRemovalReview, PartialDownload, StoredComponent,
};
pub use hugging_face::{HuggingFaceClient, HuggingFaceFile, HuggingFaceModel};

pub const SCHEMA_VERSION: i64 = 19;
const SETTINGS_KEY: &str = "user_preferences";

#[derive(Debug)]
pub struct DataError {
    message: String,
    corrupt_database: bool,
}

impl DataError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            corrupt_database: false,
        }
    }

    fn corrupt(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            corrupt_database: true,
        }
    }
}

impl fmt::Display for DataError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for DataError {}

impl From<io::Error> for DataError {
    fn from(error: io::Error) -> Self {
        Self::new(error.to_string())
    }
}

impl From<rusqlite::Error> for DataError {
    fn from(error: rusqlite::Error) -> Self {
        let corrupt_database = matches!(
            error,
            rusqlite::Error::SqliteFailure(ref code, _)
                if matches!(code.code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
        );
        Self {
            message: error.to_string(),
            corrupt_database,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppDataPaths {
    data_dir: PathBuf,
    cache_dir: PathBuf,
}

impl AppDataPaths {
    pub fn create(
        data_dir: impl Into<PathBuf>,
        cache_dir: impl Into<PathBuf>,
    ) -> Result<Self, DataError> {
        let data_dir = data_dir.into();
        let cache_dir = cache_dir.into();
        fs::create_dir_all(&data_dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&data_dir, fs::Permissions::from_mode(0o700))?;
        }
        fs::create_dir_all(&cache_dir)?;
        Ok(Self {
            data_dir,
            cache_dir,
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    pub fn registry_path(&self) -> PathBuf {
        self.data_dir.join("registry.sqlite3")
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorScheme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSettings {
    #[serde(default)]
    pub color_scheme: ColorScheme,
    #[serde(default)]
    pub default_model_id: Option<String>,
    #[serde(default)]
    pub output_directory: Option<PathBuf>,
    /// Shows catalog models the source flags as mature (CivitAI `nsfw`).
    /// Off by default (FR-7).
    #[serde(default)]
    pub show_mature_catalog_results: bool,
    #[serde(default = "default_true")]
    pub blur_mature_gallery_images: bool,
    #[serde(default)]
    pub mcp_server_enabled: bool,
    /// Upper bound on models the worker keeps loaded; `None` uses the
    /// backend default.
    #[serde(default)]
    pub max_loaded_models: Option<u32>,
}

fn default_true() -> bool {
    true
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            color_scheme: ColorScheme::default(),
            default_model_id: None,
            output_directory: None,
            show_mature_catalog_results: false,
            blur_mature_gallery_images: true,
            mcp_server_enabled: false,
            max_loaded_models: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Registry {
    path: Arc<PathBuf>,
    recovery_backup: Option<PathBuf>,
    gallery_lock: Arc<Mutex<()>>,
}

impl Registry {
    /// Retains positive source evidence; absence of evidence never means safe.
    pub fn record_mature_civitai_model(&self, sha256: &str) -> Result<(), DataError> {
        if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(DataError::new(
                "Content labels require a valid SHA-256 checksum.",
            ));
        }
        self.connection()?.execute(
            "INSERT OR IGNORE INTO model_content_ratings (sha256, source) VALUES (?1, 'civitai')",
            [sha256.to_ascii_lowercase()],
        )?;
        Ok(())
    }

    pub fn model_content_rating(&self, sha256: &str) -> Result<gallery::ContentRating, DataError> {
        let flagged: bool = self.connection()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM model_content_ratings WHERE sha256 = ?1)",
            [sha256.to_ascii_lowercase()],
            |row| row.get(0),
        )?;
        Ok(if flagged {
            gallery::ContentRating::PotentialNsfw {
                source: gallery::RatingSource::Civitai,
            }
        } else {
            gallery::ContentRating::Unknown
        })
    }

    /// Returns the checksum previously verified for `path` when its file stamp is unchanged.
    /// The stamp is an opaque change marker chosen by the caller.
    pub fn verified_file(&self, path: &Path, stamp: &str) -> Result<Option<String>, DataError> {
        Ok(self
            .connection()?
            .query_row(
                "SELECT sha256 FROM verified_files WHERE path = ?1 AND stamp = ?2",
                rusqlite::params![path.to_string_lossy(), stamp],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn record_verified_file(
        &self,
        path: &Path,
        sha256: &str,
        stamp: &str,
    ) -> Result<(), DataError> {
        self.connection()?.execute(
            "INSERT INTO verified_files (path, sha256, stamp) VALUES (?1, ?2, ?3)
             ON CONFLICT(path) DO UPDATE SET sha256 = excluded.sha256, stamp = excluded.stamp",
            rusqlite::params![path.to_string_lossy(), sha256.to_ascii_lowercase(), stamp],
        )?;
        Ok(())
    }

    pub fn forget_verified_file(&self, path: &Path) -> Result<(), DataError> {
        self.connection()?.execute(
            "DELETE FROM verified_files WHERE path = ?1",
            [path.to_string_lossy()],
        )?;
        Ok(())
    }

    /// Refreshes positive evidence for exact files without re-downloading weights.
    pub fn record_civitai_model_ratings(&self, model: &CivitaiModel) -> Result<(), DataError> {
        if !model.nsfw {
            return Ok(());
        }
        let checksums: Vec<_> = model
            .versions
            .iter()
            .flat_map(|version| &version.files)
            .filter_map(|file| file.sha256.as_deref())
            .collect();
        if checksums
            .iter()
            .any(|sha| sha.len() != 64 || !sha.bytes().all(|byte| byte.is_ascii_hexdigit()))
        {
            return Err(DataError::new(
                "Content labels require valid SHA-256 checksums.",
            ));
        }
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        for sha256 in checksums {
            transaction.execute(
                "INSERT OR IGNORE INTO model_content_ratings (sha256, source) VALUES (?1, 'civitai')",
                [sha256.to_ascii_lowercase()],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// Annotations are local sidecars, never edits to saved PNG metadata.
    pub fn annotate_gallery_images(
        &self,
        images: &mut [gallery::GalleryImage],
    ) -> Result<(), DataError> {
        let connection = self.connection()?;
        let mut source = connection
            .prepare("SELECT EXISTS(SELECT 1 FROM model_content_ratings WHERE sha256 = ?1)")?;
        let mut manual = connection.prepare(
            "SELECT flagged FROM gallery_content_overrides WHERE name = ?1 AND size_bytes = ?2 AND modified_unix_ms = ?3",
        )?;
        for image in images {
            let size = i64::try_from(image.size_bytes)
                .map_err(|_| DataError::new("Image size exceeds registry limits."))?;
            let modified = i64::try_from(image.modified_unix_ms)
                .map_err(|_| DataError::new("Image timestamp exceeds registry limits."))?;
            image.source_content_rating = gallery::ContentRating::Unknown;
            if let gallery::MetadataState::Recorded { metadata } = &image.metadata {
                let hashes = metadata
                    .model
                    .components
                    .iter()
                    .map(|component| component.sha256.as_str())
                    .chain(
                        metadata
                            .loras
                            .iter()
                            .flatten()
                            .map(|adapter| adapter.sha256.as_str()),
                    );
                for sha256 in hashes {
                    if source
                        .query_row([sha256.to_ascii_lowercase()], |row| row.get::<_, bool>(0))?
                    {
                        image.source_content_rating = gallery::ContentRating::PotentialNsfw {
                            source: gallery::RatingSource::Civitai,
                        };
                        break;
                    }
                }
            }
            image.content_rating_override = manual
                .query_row(params![image.name, size, modified], |row| row.get(0))
                .optional()?;
        }
        Ok(())
    }

    pub fn set_image_content_rating(
        &self,
        image: &gallery::GalleryImage,
        flagged: bool,
    ) -> Result<(), DataError> {
        let size = i64::try_from(image.size_bytes)
            .map_err(|_| DataError::new("Image size exceeds registry limits."))?;
        let modified = i64::try_from(image.modified_unix_ms)
            .map_err(|_| DataError::new("Image timestamp exceeds registry limits."))?;
        self.connection()?.execute(
            "INSERT INTO gallery_content_overrides (name, size_bytes, modified_unix_ms, flagged) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(name) DO UPDATE SET size_bytes = excluded.size_bytes, modified_unix_ms = excluded.modified_unix_ms, flagged = excluded.flagged",
            params![image.name, size, modified, flagged],
        )?;
        Ok(())
    }

    pub fn remove_image_content_rating(&self, name: &str) -> Result<(), DataError> {
        self.connection()?.execute(
            "DELETE FROM gallery_content_overrides WHERE name = ?1",
            [name],
        )?;
        Ok(())
    }

    pub fn open(path: impl Into<PathBuf>) -> Result<Self, DataError> {
        let path = path.into();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }

        match open_and_migrate(&path) {
            Ok(()) => Ok(Self {
                path: Arc::new(path),
                recovery_backup: None,
                gallery_lock: Arc::new(Mutex::new(())),
            }),
            Err(error) if error.corrupt_database => {
                let backup = preserve_corrupt_database(&path)?;
                open_and_migrate(&path)?;
                Ok(Self {
                    path: Arc::new(path),
                    recovery_backup: Some(backup),
                    gallery_lock: Arc::new(Mutex::new(())),
                })
            }
            Err(error) => Err(error),
        }
    }

    pub fn recovery_backup(&self) -> Option<&Path> {
        self.recovery_backup.as_deref()
    }

    pub fn schema_version(&self) -> Result<i64, DataError> {
        let connection = self.connection()?;
        Ok(connection.query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }

    pub fn get_settings(&self) -> Result<UserSettings, DataError> {
        settings_from_connection(&self.connection()?)
    }

    pub fn set_settings(&self, settings: &UserSettings) -> Result<(), DataError> {
        let json = serde_json::to_string(settings)
            .map_err(|error| DataError::new(format!("Cannot serialize settings: {error}")))?;
        let connection = self.connection()?;
        connection.execute(
            "INSERT INTO settings (key, value_json, updated_at) \
             VALUES (?1, ?2, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) \
             ON CONFLICT(key) DO UPDATE SET \
             value_json = excluded.value_json, updated_at = excluded.updated_at",
            (SETTINGS_KEY, &json),
        )?;
        Ok(())
    }

    fn set_catalog_credential(
        &self,
        provider: CatalogProvider,
        secret: &str,
    ) -> Result<(), DataError> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute(
            "INSERT INTO catalog_credentials (provider, secret) VALUES (?1, ?2)
             ON CONFLICT(provider) DO UPDATE SET secret = excluded.secret",
            params![provider.account(), secret],
        )?;
        transaction.commit()?;
        Ok(())
    }

    fn get_catalog_credential(
        &self,
        provider: CatalogProvider,
    ) -> Result<Option<String>, DataError> {
        Ok(self
            .connection()?
            .query_row(
                "SELECT secret FROM catalog_credentials WHERE provider = ?1",
                [provider.account()],
                |row| row.get(0),
            )
            .optional()?)
    }

    fn remove_catalog_credential(&self, provider: CatalogProvider) -> Result<(), DataError> {
        self.connection()?.execute(
            "DELETE FROM catalog_credentials WHERE provider = ?1",
            [provider.account()],
        )?;
        Ok(())
    }

    fn set_mcp_access_token(&self, token: &str) -> Result<(), DataError> {
        if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(DataError::new(
                "MCP access tokens must be 64 hexadecimal characters.",
            ));
        }
        self.connection()?.execute(
            "INSERT INTO mcp_credentials (id, token) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET token = excluded.token",
            [token],
        )?;
        Ok(())
    }

    fn get_mcp_access_token(&self) -> Result<Option<String>, DataError> {
        Ok(self
            .connection()?
            .query_row(
                "SELECT token FROM mcp_credentials WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?)
    }

    fn remove_mcp_access_token(&self) -> Result<(), DataError> {
        self.connection()?
            .execute("DELETE FROM mcp_credentials WHERE id = 1", [])?;
        Ok(())
    }

    pub fn enqueue_download_job(
        &self,
        display_name: &str,
        kind: DownloadJobKind,
        payload_json: &str,
    ) -> Result<DownloadJob, DataError> {
        static NEXT_JOB_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        if display_name.trim().is_empty() || display_name.len() > 1024 {
            return Err(DataError::new(
                "Download jobs require a display name of at most 1024 bytes.",
            ));
        }
        let payload: serde_json::Value = serde_json::from_str(payload_json)
            .map_err(|error| DataError::new(format!("Invalid download job payload: {error}")))?;
        if !payload.is_object() {
            return Err(DataError::new(
                "Download job payload must be a JSON object.",
            ));
        }
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| DataError::new(format!("System clock is before Unix epoch: {error}")))?
            .as_nanos();
        let id = format!(
            "{:x}",
            Sha256::digest(format!(
                "{timestamp}-{}-{display_name}",
                NEXT_JOB_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ))
        );
        let connection = self.connection()?;
        connection.execute(
            "INSERT INTO download_jobs \
             (id, display_name, kind, payload_json, status, received_bytes, total_bytes, error) \
             VALUES (?1, ?2, ?3, ?4, 'queued', 0, NULL, NULL)",
            (&id, display_name, kind.as_str(), payload_json),
        )?;
        self.download_job(&id)
    }

    pub fn list_download_jobs(&self) -> Result<Vec<DownloadJob>, DataError> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT id, display_name, kind, payload_json, status, received_bytes, \
                    total_bytes, error \
             FROM download_jobs ORDER BY rowid",
        )?;
        let rows = statement.query_map([], download_job_from_row)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(DataError::from)
    }

    pub fn next_queued_download_job(&self) -> Result<Option<DownloadJob>, DataError> {
        let connection = self.connection()?;
        connection
            .query_row(
                "SELECT id, display_name, kind, payload_json, status, received_bytes, \
                        total_bytes, error \
                 FROM download_jobs WHERE status = 'queued' ORDER BY rowid LIMIT 1",
                [],
                download_job_from_row,
            )
            .optional()
            .map_err(DataError::from)
    }

    pub fn claim_next_queued_download_job(&self) -> Result<Option<DownloadJob>, DataError> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let job = transaction
            .query_row(
                "SELECT id, display_name, kind, payload_json, status, received_bytes, \
                        total_bytes, error \
                 FROM download_jobs WHERE status = 'queued' ORDER BY rowid LIMIT 1",
                [],
                download_job_from_row,
            )
            .optional()?;
        if let Some(job) = job {
            transaction.execute(
                "UPDATE download_jobs SET status = 'downloading', \
                 updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
                 WHERE id = ?1 AND status = 'queued'",
                [&job.id],
            )?;
            transaction.commit()?;
            Ok(Some(DownloadJob {
                status: DownloadJobStatus::Downloading,
                ..job
            }))
        } else {
            transaction.commit()?;
            Ok(None)
        }
    }

    pub fn set_download_job_progress(
        &self,
        id: &str,
        status: DownloadJobStatus,
        received_bytes: u64,
        total_bytes: Option<u64>,
        error: Option<&str>,
    ) -> Result<(), DataError> {
        let received_bytes = i64::try_from(received_bytes)
            .map_err(|_| DataError::new("Download progress exceeds registry limits."))?;
        let total_bytes = total_bytes
            .map(i64::try_from)
            .transpose()
            .map_err(|_| DataError::new("Download size exceeds registry limits."))?;
        let connection = self.connection()?;
        let changed = connection.execute(
            "UPDATE download_jobs SET status = ?2, received_bytes = ?3, total_bytes = ?4, \
             error = ?5, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
             WHERE id = ?1",
            (id, status.as_str(), received_bytes, total_bytes, error),
        )?;
        if changed != 1 {
            return Err(DataError::new("Download job no longer exists."));
        }
        Ok(())
    }

    pub fn retry_download_job(&self, id: &str) -> Result<(), DataError> {
        let connection = self.connection()?;
        let changed = connection.execute(
            "UPDATE download_jobs SET status = 'queued', received_bytes = 0, total_bytes = NULL, \
             error = NULL, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
             WHERE id = ?1 AND status IN ('interrupted', 'failed', 'cancelled')",
            [id],
        )?;
        if changed != 1 {
            return Err(DataError::new(
                "Only interrupted, failed, or cancelled download jobs can be retried.",
            ));
        }
        Ok(())
    }

    pub fn cancel_inactive_download_job(&self, id: &str) -> Result<(), DataError> {
        let connection = self.connection()?;
        let changed = connection.execute(
            "UPDATE download_jobs SET status = 'cancelled', error = NULL, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
             WHERE id = ?1 AND status IN ('queued', 'failed', 'interrupted')",
            [id],
        )?;
        if changed != 1 {
            return Err(DataError::new(
                "The download job is no longer queued, failed, or interrupted.",
            ));
        }
        Ok(())
    }

    pub fn mark_running_download_jobs_interrupted(&self) -> Result<(), DataError> {
        let connection = self.connection()?;
        connection.execute(
            "UPDATE download_jobs SET status = 'interrupted', \
             error = 'The app closed before this download completed.', \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
             WHERE status IN ('downloading', 'verifying', 'saving', 'cancelling')",
            [],
        )?;
        Ok(())
    }

    fn download_job(&self, id: &str) -> Result<DownloadJob, DataError> {
        let connection = self.connection()?;
        connection
            .query_row(
                "SELECT id, display_name, kind, payload_json, status, received_bytes, \
                        total_bytes, error FROM download_jobs WHERE id = ?1",
                [id],
                download_job_from_row,
            )
            .map_err(DataError::from)
    }

    pub fn list_components(&self) -> Result<Vec<RegisteredComponent>, DataError> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT c.sha256, c.format, c.size_bytes, c.relative_path, c.status, roles.role, \
                    CASE WHEN roles.role IS NULL THEN NULL \
                         WHEN MAX(CASE WHEN roles.compatibility_status = 'verified' THEN 1 ELSE 0 END) > 0 \
                         THEN 'verified' ELSE 'uncertain' END, \
                    (SELECT s.source_uri FROM sources s WHERE s.component_id = c.id \
                     ORDER BY CASE WHEN s.source_type = 'huggingface' THEN 0 ELSE 1 END, s.id LIMIT 1), \
                    (SELECT s.revision FROM sources s WHERE s.component_id = c.id \
                     ORDER BY CASE WHEN s.source_type = 'huggingface' THEN 0 ELSE 1 END, s.id LIMIT 1), \
                    (SELECT s.license FROM sources s WHERE s.component_id = c.id \
                     ORDER BY CASE WHEN s.source_type = 'huggingface' THEN 0 ELSE 1 END, s.id LIMIT 1) \
             FROM components c \
             LEFT JOIN ( \
                 SELECT component_id, role, compatibility_status FROM recipe_components \
                 UNION \
                 SELECT component_id, role, compatibility_status FROM model_components \
             ) roles ON roles.component_id = c.id \
             GROUP BY c.id, roles.role \
             ORDER BY c.sha256, roles.role",
        )?;
        let rows = statement.query_map([], |row| {
            let size_bytes = row
                .get::<_, Option<i64>>(2)?
                .map(u64::try_from)
                .transpose()
                .map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        2,
                        rusqlite::types::Type::Integer,
                        Box::new(error),
                    )
                })?;
            Ok(RegisteredComponent {
                sha256: row.get(0)?,
                format: row.get(1)?,
                size_bytes,
                relative_path: row.get(3)?,
                status: row.get(4)?,
                role: row.get(5)?,
                compatibility_status: row.get(6)?,
                source_uri: row.get(7)?,
                source_revision: row.get(8)?,
                source_license: row.get(9)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(DataError::from)
    }

    pub fn register_local_import(&self, import: &LocalImportRecord) -> Result<String, DataError> {
        if import.source_path.trim().is_empty()
            || import.display_name.trim().is_empty()
            || !matches!(
                import.status.as_str(),
                "detected" | "ambiguous" | "unsupported"
            )
        {
            return Err(DataError::new(
                "Local import requires a path, display name, and supported detection status.",
            ));
        }
        let detection: serde_json::Value = serde_json::from_str(&import.detection_json)
            .map_err(|error| DataError::new(format!("Invalid local detection result: {error}")))?;
        let size_bytes = i64::try_from(import.size_bytes)
            .map_err(|_| DataError::new("Imported model file is too large for the registry."))?;
        if import.role.as_deref().is_some_and(|role| {
            !matches!(
                role,
                "checkpoint" | "diffusion-model" | "text-encoder" | "vae" | "lora"
            )
        }) {
            return Err(DataError::new(
                "Local import has an unsupported component role.",
            ));
        }
        if import.role.as_deref() == Some("lora") && import.format.as_deref() != Some("safetensors")
        {
            return Err(DataError::new("LoRA adapters must use SafeTensors format."));
        }
        if import.status == "detected" && import.sha256.is_none() {
            return Err(DataError::new(
                "A detected local component must have a content hash.",
            ));
        }

        let model_id = format!("{:x}", Sha256::digest(import.source_path.as_bytes()));
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute(
            "INSERT INTO models (id, display_name, architecture, status) \
             VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT(id) DO UPDATE SET display_name = excluded.display_name, \
             architecture = excluded.architecture, status = excluded.status, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            (
                &model_id,
                &import.display_name,
                import.architecture.as_deref(),
                &import.status,
            ),
        )?;
        transaction.execute(
            "DELETE FROM sources WHERE model_id = ?1 AND source_type = 'local'",
            [&model_id],
        )?;
        let stored_path = import.relative_path.as_deref().map(str::to_owned);
        if let Some(sha256) = import.sha256.as_deref() {
            transaction.execute(
                "INSERT INTO components (id, sha256, format, size_bytes, relative_path, status) \
                 VALUES (?1, ?1, ?2, ?3, ?4, 'available') \
                 ON CONFLICT(sha256) DO UPDATE SET \
                 format = COALESCE(excluded.format, components.format), \
                 size_bytes = excluded.size_bytes, \
                 relative_path = COALESCE(excluded.relative_path, components.relative_path), \
                 status = 'available'",
                (sha256, import.format.as_deref(), size_bytes, stored_path),
            )?;
            let source_id = format!(
                "{:x}",
                Sha256::digest(format!("{model_id}\n{sha256}").as_bytes())
            );
            transaction.execute(
                "INSERT INTO sources \
                 (id, model_id, component_id, source_type, source_uri, checksum_sha256) \
                 VALUES (?1, ?2, ?3, 'local', ?4, ?5) \
                 ON CONFLICT(id) DO UPDATE SET source_uri = excluded.source_uri",
                (source_id, &model_id, sha256, &import.source_path, sha256),
            )?;
            transaction.execute(
                "DELETE FROM model_components WHERE model_id = ?1",
                [&model_id],
            )?;
            if let Some(role) = import.role.as_deref() {
                transaction.execute(
                    "INSERT INTO model_components \
                     (model_id, component_id, role, compatibility_status) \
                     VALUES (?1, ?2, ?3, ?4)",
                    (
                        &model_id,
                        sha256,
                        role,
                        if import.confident && role != "lora" {
                            "verified"
                        } else {
                            "uncertain"
                        },
                    ),
                )?;
            }
        } else {
            transaction.execute(
                "DELETE FROM model_components WHERE model_id = ?1",
                [&model_id],
            )?;
        }
        transaction.execute(
            "INSERT INTO local_imports \
             (model_id, source_path, sha256, file_format, size_bytes, detection_json) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
             ON CONFLICT(model_id) DO UPDATE SET source_path = excluded.source_path, \
             sha256 = excluded.sha256, file_format = excluded.file_format, \
             size_bytes = excluded.size_bytes, detection_json = excluded.detection_json, \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            (
                &model_id,
                &import.source_path,
                import.sha256.as_deref(),
                import.format.as_deref(),
                size_bytes,
                detection.to_string(),
            ),
        )?;
        transaction.commit()?;
        Ok(model_id)
    }

    pub fn list_local_imports(&self) -> Result<Vec<LocalImportRecord>, DataError> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT m.display_name, m.architecture, m.status, i.source_path, i.sha256, \
                    i.file_format, i.size_bytes, i.detection_json, c.relative_path \
             FROM local_imports i JOIN models m ON m.id = i.model_id \
             LEFT JOIN components c ON c.sha256 = i.sha256 \
             ORDER BY m.display_name COLLATE NOCASE",
        )?;
        let rows = statement.query_map([], |row| {
            let size_bytes = row.get::<_, i64>(6).and_then(|value| {
                u64::try_from(value).map_err(|error| {
                    rusqlite::Error::FromSqlConversionFailure(
                        6,
                        rusqlite::types::Type::Integer,
                        Box::new(error),
                    )
                })
            })?;
            Ok(LocalImportRecord {
                display_name: row.get(0)?,
                architecture: row.get(1)?,
                status: row.get(2)?,
                source_path: row.get(3)?,
                sha256: row.get(4)?,
                format: row.get(5)?,
                size_bytes,
                detection_json: row.get(7)?,
                relative_path: row.get(8)?,
                role: None,
                confident: false,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(DataError::from)
    }

    /// When each local import was first added, keyed by source path. Re-imports
    /// and detection refreshes keep the original time.
    pub fn local_import_added_at(
        &self,
    ) -> Result<std::collections::HashMap<String, String>, DataError> {
        let connection = self.connection()?;
        let mut statement =
            connection.prepare("SELECT source_path, created_at FROM local_imports")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<Result<_, _>>().map_err(DataError::from)
    }

    pub fn register_recipe_revision(
        &self,
        recipe_id: &str,
        revision: u64,
        contents: &str,
        source: &str,
    ) -> Result<String, DataError> {
        if recipe_id.trim().is_empty() || source.trim().is_empty() || revision == 0 {
            return Err(DataError::new(
                "Recipe provenance requires a non-empty id/source and positive revision.",
            ));
        }
        let content_sha256 = format!("{:x}", Sha256::digest(contents.as_bytes()));
        let id = format!(
            "{:x}",
            Sha256::digest(format!("{recipe_id}\n{revision}\n{content_sha256}").as_bytes())
        );
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing = transaction
            .query_row(
                "SELECT content_sha256 FROM recipe_revisions \
                 WHERE recipe_id = ?1 AND revision = ?2",
                (recipe_id, revision.to_string()),
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        if existing
            .as_deref()
            .is_some_and(|existing| existing != content_sha256)
        {
            return Err(DataError::new(
                "Recipe revisions are immutable; the stored content differs.",
            ));
        }
        transaction.execute(
            "INSERT OR IGNORE INTO recipe_revisions \
             (id, recipe_id, revision, content_sha256, source) VALUES (?1, ?2, ?3, ?4, ?5)",
            (&id, recipe_id, revision.to_string(), content_sha256, source),
        )?;
        let stored_id: String = transaction.query_row(
            "SELECT id FROM recipe_revisions WHERE recipe_id = ?1 AND revision = ?2",
            (recipe_id, revision.to_string()),
            |row| row.get(0),
        )?;
        if stored_id != id {
            return Err(DataError::new(
                "Recipe revisions are immutable; the stored revision identity differs.",
            ));
        }
        transaction.commit()?;
        Ok(stored_id)
    }

    pub fn associate_recipe_component(
        &self,
        recipe_revision_id: &str,
        component_sha256: &str,
        role: &str,
        compatibility_status: &str,
    ) -> Result<(), DataError> {
        if !matches!(
            role,
            "checkpoint"
                | "diffusion-model"
                | "text-encoder"
                | "text-encoder-llm"
                | "vision-encoder-llm"
                | "tokenizer"
                | "vae"
        ) || !matches!(compatibility_status, "verified" | "uncertain")
        {
            return Err(DataError::new(
                "Recipe component role or compatibility status is unsupported.",
            ));
        }
        let connection = self.connection()?;
        connection.execute(
            "INSERT INTO recipe_components \
             (recipe_revision_id, component_id, role, compatibility_status) \
             SELECT ?1, id, ?3, ?4 FROM components WHERE sha256 = ?2 \
             ON CONFLICT(recipe_revision_id, component_id, role) DO UPDATE SET \
             compatibility_status = excluded.compatibility_status",
            (
                recipe_revision_id,
                component_sha256,
                role,
                compatibility_status,
            ),
        )?;
        if connection.changes() == 0 {
            return Err(DataError::new(
                "Cannot associate a recipe with an unknown component or recipe revision.",
            ));
        }
        Ok(())
    }

    fn connection(&self) -> Result<Connection, DataError> {
        let connection = Connection::open(self.path.as_path())?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.execute_batch("PRAGMA foreign_keys = ON;")?;
        Ok(connection)
    }
}

fn settings_from_connection(connection: &Connection) -> Result<UserSettings, DataError> {
    let stored = connection
        .query_row(
            "SELECT value_json FROM settings WHERE key = ?1",
            [SETTINGS_KEY],
            |row| row.get::<_, String>(0),
        )
        .optional()?;
    let settings = stored
        .map(|json| {
            serde_json::from_str(&json)
                .map_err(|error| DataError::new(format!("Invalid persisted settings: {error}")))
        })
        .transpose()?;
    Ok(settings.unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredComponent {
    pub sha256: String,
    pub format: Option<String>,
    pub size_bytes: Option<u64>,
    pub relative_path: Option<String>,
    pub status: String,
    pub role: Option<String>,
    pub compatibility_status: Option<String>,
    pub source_uri: Option<String>,
    pub source_revision: Option<String>,
    pub source_license: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadJobKind {
    HuggingFaceFile,
    CivitaiFile,
    Recipe,
}

impl DownloadJobKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::HuggingFaceFile => "hugging_face_file",
            Self::CivitaiFile => "civitai_file",
            Self::Recipe => "recipe",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadJobStatus {
    Queued,
    Downloading,
    Verifying,
    Saving,
    Cancelling,
    Interrupted,
    Failed,
    Cancelled,
    Completed,
}

impl DownloadJobStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Verifying => "verifying",
            Self::Saving => "saving",
            Self::Cancelling => "cancelling",
            Self::Interrupted => "interrupted",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Completed => "completed",
        }
    }

    fn parse(value: &str) -> Result<Self, rusqlite::Error> {
        match value {
            "queued" => Ok(Self::Queued),
            "downloading" => Ok(Self::Downloading),
            "verifying" => Ok(Self::Verifying),
            "saving" => Ok(Self::Saving),
            "cancelling" => Ok(Self::Cancelling),
            "interrupted" => Ok(Self::Interrupted),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            "completed" => Ok(Self::Completed),
            _ => Err(rusqlite::Error::InvalidColumnType(
                4,
                "status".to_owned(),
                rusqlite::types::Type::Text,
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadJob {
    pub id: String,
    pub display_name: String,
    pub kind: DownloadJobKind,
    #[serde(skip_serializing)]
    pub payload_json: String,
    pub status: DownloadJobStatus,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    pub error: Option<String>,
}

fn download_job_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadJob> {
    let received_bytes = row.get::<_, i64>(5)?;
    let received_bytes = u64::try_from(received_bytes).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            5,
            rusqlite::types::Type::Integer,
            Box::new(error),
        )
    })?;
    let total_bytes = row
        .get::<_, Option<i64>>(6)?
        .map(u64::try_from)
        .transpose()
        .map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                6,
                rusqlite::types::Type::Integer,
                Box::new(error),
            )
        })?;
    let kind = match row.get::<_, String>(2)?.as_str() {
        "hugging_face_file" => DownloadJobKind::HuggingFaceFile,
        "civitai_file" => DownloadJobKind::CivitaiFile,
        "recipe" => DownloadJobKind::Recipe,
        _ => {
            return Err(rusqlite::Error::InvalidColumnType(
                2,
                "kind".to_owned(),
                rusqlite::types::Type::Text,
            ));
        }
    };
    Ok(DownloadJob {
        id: row.get(0)?,
        display_name: row.get(1)?,
        kind,
        payload_json: row.get(3)?,
        status: DownloadJobStatus::parse(&row.get::<_, String>(4)?)?,
        received_bytes,
        total_bytes,
        error: row.get(7)?,
    })
}

fn open_and_migrate(path: &Path) -> Result<(), DataError> {
    let mut connection = Connection::open(path)?;
    connection.busy_timeout(Duration::from_secs(5))?;

    let integrity: String = connection
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(DataError::from)?;
    if integrity != "ok" {
        return Err(DataError::corrupt(format!(
            "Database integrity check failed: {integrity}"
        )));
    }

    let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(DataError::new(format!(
            "Database schema version {version} is newer than supported version {SCHEMA_VERSION}"
        )));
    }

    if version < 1 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE models (
                id TEXT PRIMARY KEY NOT NULL,
                display_name TEXT NOT NULL,
                architecture TEXT,
                status TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
            );
            CREATE TABLE components (
                id TEXT PRIMARY KEY NOT NULL,
                sha256 TEXT NOT NULL UNIQUE,
                format TEXT,
                size_bytes INTEGER,
                relative_path TEXT,
                status TEXT NOT NULL
            );
            CREATE TABLE model_components (
                model_id TEXT NOT NULL REFERENCES models(id) ON DELETE CASCADE,
                component_id TEXT NOT NULL REFERENCES components(id),
                role TEXT NOT NULL,
                compatibility_status TEXT NOT NULL,
                PRIMARY KEY (model_id, component_id, role)
            );
            CREATE TABLE sources (
                id TEXT PRIMARY KEY NOT NULL,
                model_id TEXT REFERENCES models(id) ON DELETE CASCADE,
                source_type TEXT NOT NULL,
                source_uri TEXT NOT NULL,
                revision TEXT,
                license TEXT,
                checksum_sha256 TEXT
            );
            CREATE TABLE recipe_revisions (
                id TEXT PRIMARY KEY NOT NULL,
                recipe_id TEXT NOT NULL,
                revision TEXT NOT NULL,
                content_sha256 TEXT NOT NULL,
                source TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                UNIQUE (recipe_id, revision)
            );
            CREATE TABLE detection_evidence (
                id TEXT PRIMARY KEY NOT NULL,
                model_id TEXT NOT NULL REFERENCES models(id) ON DELETE CASCADE,
                recipe_revision_id TEXT REFERENCES recipe_revisions(id),
                confidence REAL NOT NULL,
                evidence_json TEXT NOT NULL CHECK (json_valid(evidence_json)),
                detected_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
            );
            CREATE TABLE settings (
                key TEXT PRIMARY KEY NOT NULL,
                value_json TEXT NOT NULL CHECK (json_valid(value_json)),
                updated_at TEXT NOT NULL
            );
            PRAGMA user_version = 1;",
        )?;
        transaction.commit()?;
    }

    if version < 2 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "ALTER TABLE sources ADD COLUMN component_id TEXT REFERENCES components(id);
            CREATE INDEX sources_component_id ON sources(component_id);
            PRAGMA user_version = 2;",
        )?;
        transaction.commit()?;
    }

    if version < 3 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE recipe_components (
                recipe_revision_id TEXT NOT NULL REFERENCES recipe_revisions(id) ON DELETE CASCADE,
                component_id TEXT NOT NULL REFERENCES components(id) ON DELETE CASCADE,
                role TEXT NOT NULL CHECK (role IN ('checkpoint', 'diffusion-model', 'text-encoder', 'vae')),
                compatibility_status TEXT NOT NULL CHECK (compatibility_status IN ('verified', 'uncertain')),
                PRIMARY KEY (recipe_revision_id, component_id, role)
            );
            CREATE INDEX recipe_components_component_id ON recipe_components(component_id);
            PRAGMA user_version = 4;",
        )?;
        transaction.commit()?;
    }

    // Schema v3 databases created before checkpoint roles need their role
    // constraint rebuilt; newer migrations create the v4 table directly.
    if version == 3 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TEMP TABLE recipe_components_v3 AS SELECT * FROM recipe_components;
            DROP TABLE recipe_components;
            CREATE TABLE recipe_components (
                recipe_revision_id TEXT NOT NULL REFERENCES recipe_revisions(id) ON DELETE CASCADE,
                component_id TEXT NOT NULL REFERENCES components(id) ON DELETE CASCADE,
                role TEXT NOT NULL CHECK (role IN ('checkpoint', 'diffusion-model', 'text-encoder', 'vae')),
                compatibility_status TEXT NOT NULL CHECK (compatibility_status IN ('verified', 'uncertain')),
                PRIMARY KEY (recipe_revision_id, component_id, role)
            );
            INSERT INTO recipe_components
                SELECT recipe_revision_id, component_id, role, compatibility_status
                FROM temp.recipe_components_v3;
            DROP TABLE temp.recipe_components_v3;
            CREATE INDEX recipe_components_component_id ON recipe_components(component_id);
            PRAGMA user_version = 4;",
        )?;
        transaction.commit()?;
    }

    if version < 5 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS local_imports (
                model_id TEXT PRIMARY KEY NOT NULL REFERENCES models(id) ON DELETE CASCADE,
                source_path TEXT NOT NULL,
                sha256 TEXT,
                file_format TEXT,
                size_bytes INTEGER NOT NULL,
                detection_json TEXT NOT NULL CHECK (json_valid(detection_json)),
                created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
            );
            CREATE INDEX IF NOT EXISTS local_imports_source_path ON local_imports(source_path);
            PRAGMA user_version = 5;",
        )?;
        transaction.commit()?;
    }

    if version < 6 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS download_jobs (
                id TEXT PRIMARY KEY NOT NULL,
                display_name TEXT NOT NULL,
                kind TEXT NOT NULL CHECK (kind IN ('hugging_face_file', 'recipe')),
                payload_json TEXT NOT NULL CHECK (json_valid(payload_json)),
                status TEXT NOT NULL CHECK (
                    status IN ('queued', 'downloading', 'verifying', 'saving', 'cancelling',
                               'interrupted', 'failed', 'cancelled', 'completed')
                ),
                received_bytes INTEGER NOT NULL DEFAULT 0 CHECK (received_bytes >= 0),
                total_bytes INTEGER CHECK (total_bytes IS NULL OR total_bytes >= 0),
                error TEXT,
                created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
            );
            PRAGMA user_version = 6;",
        )?;
        transaction.commit()?;
    }

    if version < 7 {
        // SQLite cannot alter a CHECK constraint; rebuild the table to allow
        // CivitAI file jobs while preserving existing rows and their order.
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE download_jobs_v7 (
                id TEXT PRIMARY KEY NOT NULL,
                display_name TEXT NOT NULL,
                kind TEXT NOT NULL CHECK (kind IN ('hugging_face_file', 'civitai_file', 'recipe')),
                payload_json TEXT NOT NULL CHECK (json_valid(payload_json)),
                status TEXT NOT NULL CHECK (
                    status IN ('queued', 'downloading', 'verifying', 'saving', 'cancelling',
                               'interrupted', 'failed', 'cancelled', 'completed')
                ),
                received_bytes INTEGER NOT NULL DEFAULT 0 CHECK (received_bytes >= 0),
                total_bytes INTEGER CHECK (total_bytes IS NULL OR total_bytes >= 0),
                error TEXT,
                created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
            );
            INSERT INTO download_jobs_v7
                (id, display_name, kind, payload_json, status, received_bytes, total_bytes,
                 error, created_at, updated_at)
                SELECT id, display_name, kind, payload_json, status, received_bytes, total_bytes,
                       error, created_at, updated_at
                FROM download_jobs ORDER BY rowid;
            DROP TABLE download_jobs;
            ALTER TABLE download_jobs_v7 RENAME TO download_jobs;
            PRAGMA user_version = 7;",
        )?;
        transaction.commit()?;
    }

    if version < 8 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE model_content_ratings (
                sha256 TEXT PRIMARY KEY NOT NULL CHECK (length(sha256) = 64),
                source TEXT NOT NULL CHECK (source = 'civitai')
            );
            PRAGMA user_version = 8;",
        )?;
        transaction.commit()?;
    }
    if version < 9 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE gallery_content_overrides (
                name TEXT PRIMARY KEY NOT NULL,
                size_bytes INTEGER NOT NULL,
                modified_unix_ms INTEGER NOT NULL,
                flagged INTEGER NOT NULL CHECK (flagged IN (0, 1))
            );
            PRAGMA user_version = 9;",
        )?;
        transaction.commit()?;
    }
    if version < 10 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE catalog_credentials (
                 provider TEXT PRIMARY KEY NOT NULL
                     CHECK (provider IN ('huggingface', 'civitai')),
                 secret TEXT NOT NULL CHECK (length(secret) > 0)
             );
             PRAGMA user_version = 10;",
        )?;
        transaction.commit()?;
    }
    if version < 11 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE model_bookmarks (
                 kind TEXT NOT NULL CHECK (kind IN ('huggingface', 'civitai', 'recipe', 'local')),
                 model_id TEXT NOT NULL,
                 display_name TEXT NOT NULL,
                 creator TEXT,
                 architecture TEXT,
                 source_path TEXT,
                 mature INTEGER CHECK (mature IS NULL OR mature IN (0, 1)),
                 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                 updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                 PRIMARY KEY (kind, model_id),
                 CHECK ((kind = 'civitai' AND mature IS NOT NULL)
                     OR (kind != 'civitai' AND mature IS NULL)),
                 CHECK ((kind = 'local' AND source_path IS NOT NULL)
                     OR (kind != 'local' AND source_path IS NULL))
             );
             CREATE TABLE bookmark_catalog_files (
                 kind TEXT NOT NULL CHECK (kind IN ('huggingface', 'civitai')),
                 model_id TEXT NOT NULL,
                 sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
                 mature INTEGER CHECK (mature IS NULL OR mature IN (0, 1)),
                 PRIMARY KEY (kind, model_id, sha256)
             );
             CREATE INDEX bookmark_catalog_files_sha256 ON bookmark_catalog_files(sha256);
             PRAGMA user_version = 11;",
        )?;
        transaction.commit()?;
    }
    if version < 12 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE bookmark_observation_clock (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 sequence INTEGER NOT NULL CHECK (sequence >= 0)
             );
             INSERT INTO bookmark_observation_clock (id, sequence) VALUES (1, 0);
             CREATE TABLE bookmark_observations (
                 kind TEXT NOT NULL CHECK (kind IN ('huggingface', 'civitai')),
                 model_id TEXT NOT NULL,
                 sequence INTEGER NOT NULL CHECK (sequence > 0),
                 PRIMARY KEY (kind, model_id)
             );
             PRAGMA user_version = 12;",
        )?;
        transaction.commit()?;
    }
    if version < 13 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        bookmarks::migrate_model_page_bookmarks(&transaction)?;
        transaction.execute_batch("PRAGMA user_version = 13;")?;
        transaction.commit()?;
    }
    if version < 14 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        gallery_index::migrate(&transaction)?;
        transaction.execute_batch("PRAGMA user_version = 14;")?;
        transaction.commit()?;
    }
    if version < 15 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        gallery_index::migrate_lora_metadata(&transaction)?;
        transaction.execute_batch("PRAGMA user_version = 15;")?;
        transaction.commit()?;
    }
    if version < 16 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS mcp_credentials (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 token TEXT NOT NULL CHECK (length(token) = 64)
             );
             PRAGMA user_version = 16;",
        )?;
        transaction.commit()?;
    }
    if version < 17 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS verified_files (
                 path TEXT PRIMARY KEY,
                 sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
                 stamp TEXT NOT NULL
             );
             PRAGMA user_version = 17;",
        )?;
        transaction.commit()?;
    }
    if version < 18 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS custom_setups (
                 id TEXT PRIMARY KEY,
                 revision INTEGER NOT NULL CHECK (revision > 0),
                 configuration TEXT NOT NULL
             );
             PRAGMA user_version = 18;",
        )?;
        transaction.commit()?;
    }
    if version < 19 {
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute_batch(
            "CREATE TABLE recipe_components_v19 (
                 recipe_revision_id TEXT NOT NULL REFERENCES recipe_revisions(id) ON DELETE CASCADE,
                 component_id TEXT NOT NULL REFERENCES components(id) ON DELETE CASCADE,
                 role TEXT NOT NULL CHECK (role IN ('checkpoint', 'diffusion-model', 'text-encoder', 'text-encoder-llm', 'vision-encoder-llm', 'tokenizer', 'vae')),
                 compatibility_status TEXT NOT NULL CHECK (compatibility_status IN ('verified', 'uncertain')),
                 PRIMARY KEY (recipe_revision_id, component_id, role)
             );
             INSERT INTO recipe_components_v19 SELECT * FROM recipe_components;
             DROP TABLE recipe_components;
             ALTER TABLE recipe_components_v19 RENAME TO recipe_components;
             CREATE INDEX recipe_components_component_id ON recipe_components(component_id);
             PRAGMA user_version = 19;",
        )?;
        transaction.commit()?;
    }
    connection.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalImportRecord {
    pub display_name: String,
    pub architecture: Option<String>,
    pub status: String,
    pub source_path: String,
    pub sha256: Option<String>,
    pub format: Option<String>,
    pub size_bytes: u64,
    pub detection_json: String,
    pub relative_path: Option<String>,
    pub role: Option<String>,
    pub confident: bool,
}

fn preserve_corrupt_database(path: &Path) -> Result<PathBuf, DataError> {
    let filename = path
        .file_name()
        .ok_or_else(|| DataError::new("Database path has no file name"))?
        .to_string_lossy();
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| DataError::new(format!("System clock is before Unix epoch: {error}")))?
        .as_nanos();

    for suffix in 0..u32::MAX {
        let marker = if suffix == 0 {
            timestamp.to_string()
        } else {
            format!("{timestamp}-{suffix}")
        };
        let backup = path.with_file_name(format!("{filename}.corrupt-{marker}"));
        if !backup.exists() {
            let mut moves = vec![(path.to_path_buf(), backup.clone())];
            for suffix in ["-wal", "-shm"] {
                let mut sidecar_name = path
                    .file_name()
                    .ok_or_else(|| DataError::new("Database path has no file name"))?
                    .to_os_string();
                sidecar_name.push(suffix);
                let sidecar = path.with_file_name(sidecar_name);
                if sidecar.exists() {
                    let mut backup_sidecar_name: OsString = backup
                        .file_name()
                        .ok_or_else(|| DataError::new("Backup path has no file name"))?
                        .to_os_string();
                    backup_sidecar_name.push(suffix);
                    moves.push((sidecar, backup.with_file_name(backup_sidecar_name)));
                }
            }

            let mut completed = Vec::new();
            for (original, preserved) in moves {
                if let Err(error) = fs::rename(&original, &preserved) {
                    let mut rollback_errors = Vec::new();
                    for (restore_path, restore_from) in completed.into_iter().rev() {
                        if let Err(rollback_error) = fs::rename(&restore_path, &restore_from) {
                            rollback_errors.push(rollback_error.to_string());
                        }
                    }
                    let rollback_message = if rollback_errors.is_empty() {
                        String::new()
                    } else {
                        format!(" Rollback also failed: {}", rollback_errors.join("; "))
                    };
                    return Err(DataError::new(format!(
                        "Could not preserve corrupt database file {}: {error}.{rollback_message}",
                        original.display()
                    )));
                }
                completed.push((preserved, original));
            }
            return Ok(backup);
        }
    }

    Err(DataError::new(
        "Could not choose a unique backup name for the corrupt database",
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogProvider {
    HuggingFace,
    Civitai,
}

impl CatalogProvider {
    fn account(self) -> &'static str {
        match self {
            Self::HuggingFace => "huggingface",
            Self::Civitai => "civitai",
        }
    }

    pub fn parse(provider: &str) -> Result<Self, DataError> {
        match provider {
            "huggingface" => Ok(Self::HuggingFace),
            "civitai" => Ok(Self::Civitai),
            _ => Err(DataError::new(format!(
                "Unsupported catalog credential provider: {provider}"
            ))),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CatalogCredentialStore {
    registry: Registry,
}

impl CatalogCredentialStore {
    pub fn new(registry: Registry) -> Self {
        Self { registry }
    }

    pub fn set(&self, provider: CatalogProvider, secret: &str) -> Result<(), DataError> {
        if secret.is_empty() {
            return Err(DataError::new("Catalog credential must not be empty."));
        }
        self.registry.set_catalog_credential(provider, secret)
    }

    pub fn get_optional(&self, provider: CatalogProvider) -> Result<Option<String>, DataError> {
        self.registry.get_catalog_credential(provider)
    }

    pub fn remove(&self, provider: CatalogProvider) -> Result<(), DataError> {
        self.registry.remove_catalog_credential(provider)
    }
}

#[derive(Debug, Clone)]
pub struct McpCredentialStore {
    registry: Registry,
}

impl McpCredentialStore {
    pub fn new(registry: Registry) -> Self {
        Self { registry }
    }

    pub fn set(&self, token: &str) -> Result<(), DataError> {
        self.registry.set_mcp_access_token(token)
    }

    pub fn get_optional(&self) -> Result<Option<String>, DataError> {
        self.registry.get_mcp_access_token()
    }

    pub fn remove(&self) -> Result<(), DataError> {
        self.registry.remove_mcp_access_token()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AppDataPaths, CatalogCredentialStore, CatalogProvider, ColorScheme, DownloadJobKind,
        DownloadJobStatus, LocalImportRecord, McpCredentialStore, Registry, UserSettings,
        SCHEMA_VERSION,
    };
    use rusqlite::Connection;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn mcp_server_is_disabled_by_default_and_token_is_separately_managed() {
        let directory = temp_dir();
        let database = directory.join("registry.sqlite3");
        let registry = Registry::open(&database).unwrap();
        let settings = registry.get_settings().unwrap();
        assert!(!settings.mcp_server_enabled);

        let credentials = McpCredentialStore::new(registry.clone());
        assert_eq!(credentials.get_optional().unwrap(), None);
        let token = "a".repeat(64);
        credentials.set(&token).unwrap();
        assert_eq!(
            McpCredentialStore::new(Registry::open(&database).unwrap())
                .get_optional()
                .unwrap()
                .as_deref(),
            Some(token.as_str())
        );
        credentials.remove().unwrap();
        assert_eq!(credentials.get_optional().unwrap(), None);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn verified_files_persist_only_for_the_recorded_stamp() {
        let directory = temp_dir();
        let database = directory.join("registry.sqlite3");
        let model = directory.join("model.safetensors");
        let sha256 = "A".repeat(64);
        Registry::open(&database)
            .unwrap()
            .record_verified_file(&model, &sha256, "stamp-1")
            .unwrap();

        let reopened = Registry::open(&database).unwrap();
        assert_eq!(
            reopened.verified_file(&model, "stamp-1").unwrap(),
            Some("a".repeat(64))
        );
        assert_eq!(reopened.verified_file(&model, "stamp-2").unwrap(), None);
        reopened.forget_verified_file(&model).unwrap();
        assert_eq!(reopened.verified_file(&model, "stamp-1").unwrap(), None);
    }

    #[test]
    fn image_marks_and_unmarks_persist_independently_and_do_not_follow_replaced_files() {
        use super::gallery::{ContentRating, GalleryImage, MetadataState};
        let directory = temp_dir();
        let database = directory.join("registry.sqlite3");
        let registry = Registry::open(&database).unwrap();
        let original = GalleryImage {
            name: "gen-1.png".into(),
            width: Some(512),
            height: Some(512),
            size_bytes: 123,
            modified_unix_ms: 10,
            metadata: MetadataState::Missing,
            source_content_rating: ContentRating::Unknown,
            content_rating_override: None,
        };
        let mut images = vec![
            original.clone(),
            GalleryImage {
                name: "gen-2.png".into(),
                ..original.clone()
            },
        ];
        registry.set_image_content_rating(&images[0], true).unwrap();
        Registry::open(&database)
            .unwrap()
            .annotate_gallery_images(&mut images)
            .unwrap();
        assert_eq!(images[0].content_rating_override, Some(true));
        assert_eq!(images[1].content_rating_override, None);
        assert_eq!(images[0].metadata, MetadataState::Missing);
        registry
            .set_image_content_rating(&images[0], false)
            .unwrap();
        registry.annotate_gallery_images(&mut images).unwrap();
        assert_eq!(images[0].content_rating_override, Some(false));
        images[0].modified_unix_ms += 1;
        registry.annotate_gallery_images(&mut images).unwrap();
        assert_eq!(
            images[0].content_rating_override, None,
            "replaced file must not inherit an old label"
        );
        registry
            .remove_image_content_rating(&original.name)
            .unwrap();
        let mut images = vec![original];
        registry.annotate_gallery_images(&mut images).unwrap();
        assert_eq!(images[0].content_rating_override, None);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migrates_v8_without_losing_source_ratings() {
        let directory = temp_dir();
        let database = directory.join("registry.sqlite3");
        let registry = Registry::open(&database).unwrap();
        registry
            .record_mature_civitai_model(&"a".repeat(64))
            .unwrap();
        registry
            .connection()
            .unwrap()
            .execute_batch("DROP TABLE gallery_lora_metadata; DROP TABLE gallery_images; DROP TABLE gallery_index_state; DROP TABLE gallery_pending_outputs; DROP TABLE bookmark_observations; DROP TABLE bookmark_observation_clock; DROP TABLE bookmark_catalog_files; DROP TABLE model_bookmarks; DROP TABLE catalog_credentials; DROP TABLE gallery_content_overrides; PRAGMA user_version = 8;")
            .unwrap();
        let reopened = Registry::open(&database).unwrap();
        assert_eq!(reopened.schema_version().unwrap(), SCHEMA_VERSION);
        assert!(matches!(
            reopened.model_content_rating(&"a".repeat(64)).unwrap(),
            super::gallery::ContentRating::PotentialNsfw { .. }
        ));
        fs::remove_dir_all(directory).unwrap();
    }

    pub(super) fn temp_dir() -> std::path::PathBuf {
        static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);
        let repository_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("dmstudio-data is nested under the repository root");
        let path = repository_root.join("tmp").join(format!(
            "dmstudio-data-test-{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn initializes_a_missing_database_and_persists_settings() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let registry = Registry::open(&database_path).unwrap();

        assert_eq!(registry.schema_version().unwrap(), SCHEMA_VERSION);
        let settings = UserSettings {
            color_scheme: ColorScheme::Dark,
            default_model_id: Some("local-model".to_owned()),
            output_directory: None,
            show_mature_catalog_results: true,
            blur_mature_gallery_images: false,
            mcp_server_enabled: false,
            max_loaded_models: Some(1),
        };
        registry.set_settings(&settings).unwrap();
        drop(registry);

        let reopened = Registry::open(&database_path).unwrap();
        assert_eq!(reopened.get_settings().unwrap(), settings);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migrates_v10_for_model_bookmarks_without_losing_existing_data() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let registry = Registry::open(&database_path).unwrap();
        let settings = UserSettings {
            color_scheme: ColorScheme::Dark,
            ..UserSettings::default()
        };
        registry.set_settings(&settings).unwrap();
        CatalogCredentialStore::new(registry.clone())
            .set(CatalogProvider::HuggingFace, "test-credential")
            .unwrap();
        registry
            .connection()
            .unwrap()
            .execute_batch(
                "DROP TABLE gallery_lora_metadata; DROP TABLE gallery_images; DROP TABLE gallery_index_state; DROP TABLE gallery_pending_outputs;
                 DROP TABLE IF EXISTS bookmark_observations; DROP TABLE IF EXISTS bookmark_observation_clock; DROP TABLE IF EXISTS bookmark_catalog_files;
                 DROP TABLE IF EXISTS model_bookmarks;
                 PRAGMA user_version = 10;",
            )
            .unwrap();
        drop(registry);

        let reopened = Registry::open(&database_path).unwrap();
        assert_eq!(reopened.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(reopened.get_settings().unwrap(), settings);
        assert_eq!(
            CatalogCredentialStore::new(reopened.clone())
                .get_optional(CatalogProvider::HuggingFace)
                .unwrap()
                .as_deref(),
            Some("test-credential")
        );
        let table_count: i64 = reopened
            .connection()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table'
                   AND name IN ('model_bookmarks', 'bookmark_catalog_files')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(table_count, 2);
        drop(reopened);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migrates_v11_without_losing_existing_bookmarks() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let registry = Registry::open(&database_path).unwrap();
        let bookmark = crate::ModelBookmark {
            kind: crate::BookmarkKind::HuggingFace,
            model_id: "owner/model".to_owned(),
            display_name: "owner/model".to_owned(),
            creator: Some("owner".to_owned()),
            architecture: None,
            source_path: None,
            mature: None,
            file_hashes: Vec::new(),
        };
        registry.set_model_bookmark(&bookmark, true).unwrap();
        registry
            .connection()
            .unwrap()
            .execute_batch(
                "DROP TABLE gallery_lora_metadata; DROP TABLE gallery_images; DROP TABLE gallery_index_state; DROP TABLE gallery_pending_outputs;
                 DROP TABLE bookmark_observations;
                 DROP TABLE bookmark_observation_clock;
                 PRAGMA user_version = 11;",
            )
            .unwrap();
        drop(registry);

        let reopened = Registry::open(&database_path).unwrap();
        assert_eq!(reopened.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(
            reopened.list_model_bookmarks().unwrap().bookmarks,
            [bookmark]
        );
        assert_eq!(reopened.begin_catalog_observation().unwrap(), 1);
        drop(reopened);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn persists_source_content_evidence_by_checksum_and_defaults_to_unknown() {
        use crate::gallery::{ContentRating, RatingSource};
        let directory = temp_dir();
        let path = directory.join("registry.sqlite3");
        let registry = Registry::open(&path).unwrap();
        let checksum = "a".repeat(64);
        assert_eq!(
            registry.model_content_rating(&checksum).unwrap(),
            ContentRating::Unknown
        );
        assert!(registry.record_mature_civitai_model("invalid").is_err());
        registry
            .record_mature_civitai_model(&checksum.to_uppercase())
            .unwrap();
        registry.record_mature_civitai_model(&checksum).unwrap();
        drop(registry);
        let reopened = Registry::open(&path).unwrap();
        assert_eq!(
            reopened.model_content_rating(&checksum).unwrap(),
            ContentRating::PotentialNsfw {
                source: RatingSource::Civitai
            }
        );
        assert_eq!(
            reopened.model_content_rating(&"b".repeat(64)).unwrap(),
            ContentRating::Unknown
        );
        assert!(UserSettings::default().blur_mature_gallery_images);
        let legacy: UserSettings = serde_json::from_str("{}").unwrap();
        assert!(legacy.blur_mature_gallery_images);
        drop(reopened);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migrates_schema_v7_without_losing_saved_settings_or_jobs() {
        let directory = temp_dir();
        let path = directory.join("registry.sqlite3");
        let registry = Registry::open(&path).unwrap();
        registry
            .set_settings(&UserSettings {
                color_scheme: ColorScheme::Dark,
                ..UserSettings::default()
            })
            .unwrap();
        let job = registry
            .enqueue_download_job("model", DownloadJobKind::CivitaiFile, "{}")
            .unwrap();
        drop(registry);
        Connection::open(&path)
            .unwrap()
            .execute_batch("DROP TABLE gallery_lora_metadata; DROP TABLE gallery_images; DROP TABLE gallery_index_state; DROP TABLE gallery_pending_outputs; DROP TABLE bookmark_observations; DROP TABLE bookmark_observation_clock; DROP TABLE bookmark_catalog_files; DROP TABLE model_bookmarks; DROP TABLE catalog_credentials; DROP TABLE gallery_content_overrides; DROP TABLE model_content_ratings; PRAGMA user_version = 7;")
            .unwrap();
        let reopened = Registry::open(&path).unwrap();
        assert_eq!(reopened.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(
            reopened.get_settings().unwrap().color_scheme,
            ColorScheme::Dark
        );
        assert!(reopened.get_settings().unwrap().blur_mature_gallery_images);
        assert_eq!(reopened.list_download_jobs().unwrap()[0].id, job.id);
        drop(reopened);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn persists_local_import_status_and_exposes_detected_components_to_planning() {
        let directory = temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let detected = LocalImportRecord {
            display_name: "model.safetensors".to_owned(),
            architecture: Some("stable-diffusion-1.5".to_owned()),
            status: "detected".to_owned(),
            source_path: directory
                .join("model.safetensors")
                .to_string_lossy()
                .into_owned(),
            sha256: Some("a".repeat(64)),
            format: Some("safetensors".to_owned()),
            size_bytes: 128,
            detection_json: r#"{"status":"detected"}"#.to_owned(),
            relative_path: None,
            role: Some("checkpoint".to_owned()),
            confident: true,
        };
        let model_id = registry.register_local_import(&detected).unwrap();
        let unsupported = LocalImportRecord {
            display_name: "unsupported.bin".to_owned(),
            architecture: None,
            status: "unsupported".to_owned(),
            source_path: directory
                .join("unsupported.bin")
                .to_string_lossy()
                .into_owned(),
            sha256: None,
            format: None,
            size_bytes: 7,
            detection_json: r#"{"status":"unsupported"}"#.to_owned(),
            relative_path: None,
            role: None,
            confident: false,
        };
        registry.register_local_import(&unsupported).unwrap();
        let added_at = registry.local_import_added_at().unwrap();
        assert_eq!(added_at.len(), 2);
        let first_added = added_at[&detected.source_path].clone();
        std::thread::sleep(std::time::Duration::from_millis(5));
        registry.register_local_import(&detected).unwrap();
        assert_eq!(
            registry.local_import_added_at().unwrap()[&detected.source_path],
            first_added
        );

        let imports = registry.list_local_imports().unwrap();
        assert_eq!(imports.len(), 2);
        assert!(imports.iter().any(|item| item.status == "unsupported"));
        assert!(imports
            .iter()
            .any(|item| item.status == "detected" && item.sha256 == detected.sha256));
        let components = registry.list_components().unwrap();
        assert_eq!(components.len(), 1);
        assert_eq!(components[0].role.as_deref(), Some("checkpoint"));
        assert_eq!(
            components[0].compatibility_status.as_deref(),
            Some("verified")
        );
        assert_eq!(registry.register_local_import(&detected).unwrap(), model_id);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn registers_lora_without_claiming_verified_base_model_compatibility() {
        let directory = temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let adapter = LocalImportRecord {
            display_name: "adapter.safetensors".to_owned(),
            architecture: None,
            status: "detected".to_owned(),
            source_path: directory
                .join("adapter.safetensors")
                .to_string_lossy()
                .into_owned(),
            sha256: Some("a".repeat(64)),
            format: Some("safetensors".to_owned()),
            size_bytes: 128,
            detection_json: r#"{"status":"lora"}"#.to_owned(),
            relative_path: None,
            role: Some("lora".to_owned()),
            confident: true,
        };

        registry
            .register_local_import(&adapter)
            .expect("LoRA files should be registrable");
        let components = registry.list_components().unwrap();
        assert_eq!(components.len(), 1);
        assert_eq!(components[0].role.as_deref(), Some("lora"));
        assert_eq!(
            components[0].compatibility_status.as_deref(),
            Some("uncertain")
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn persists_download_jobs_in_fifo_order_and_retries_without_losing_payload() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let registry = Registry::open(&database_path).unwrap();
        let first = registry
            .enqueue_download_job(
                "first.safetensors",
                DownloadJobKind::HuggingFaceFile,
                r#"{"repoId":"owner/model","filePath":"first.safetensors"}"#,
            )
            .unwrap();
        let second = registry
            .enqueue_download_job(
                "second.safetensors",
                DownloadJobKind::HuggingFaceFile,
                r#"{"repoId":"owner/model","filePath":"second.safetensors"}"#,
            )
            .unwrap();

        assert_eq!(
            registry.next_queued_download_job().unwrap().unwrap().id,
            first.id
        );
        registry
            .set_download_job_progress(
                &first.id,
                DownloadJobStatus::Downloading,
                17,
                Some(100),
                None,
            )
            .unwrap();
        registry
            .set_download_job_progress(
                &first.id,
                DownloadJobStatus::Failed,
                17,
                Some(100),
                Some("Network unavailable"),
            )
            .unwrap();
        registry.retry_download_job(&first.id).unwrap();
        drop(registry);

        let reopened = Registry::open(&database_path).unwrap();
        let jobs = reopened.list_download_jobs().unwrap();
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].id, first.id);
        assert_eq!(jobs[0].status, DownloadJobStatus::Queued);
        assert_eq!(jobs[0].received_bytes, 0);
        assert_eq!(jobs[0].total_bytes, None);
        assert_eq!(jobs[0].error, None);
        assert_eq!(jobs[0].payload_json, first.payload_json);
        assert_eq!(jobs[1].id, second.id);
        assert_eq!(
            reopened.next_queued_download_job().unwrap().unwrap().id,
            first.id
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn cancels_inactive_download_jobs_without_discarding_transfer_state() {
        let directory = temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        for status in [
            DownloadJobStatus::Queued,
            DownloadJobStatus::Failed,
            DownloadJobStatus::Interrupted,
        ] {
            let job = registry
                .enqueue_download_job(
                    "model.gguf",
                    DownloadJobKind::Recipe,
                    r#"{"recipeId":"krea-2-turbo"}"#,
                )
                .unwrap();
            registry
                .set_download_job_progress(&job.id, status, 12, Some(50), Some("Stale plan"))
                .unwrap();
            registry.cancel_inactive_download_job(&job.id).unwrap();
            let cancelled = registry.download_job(&job.id).unwrap();
            assert_eq!(cancelled.status, DownloadJobStatus::Cancelled);
            assert_eq!(cancelled.error, None);
            assert_eq!(cancelled.received_bytes, 12);
            assert_eq!(cancelled.total_bytes, Some(50));
            assert_eq!(cancelled.payload_json, job.payload_json);
        }
        assert!(registry.next_queued_download_job().unwrap().is_none());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn inactive_cancellation_rejects_running_and_completed_downloads() {
        let directory = temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        for status in [
            DownloadJobStatus::Downloading,
            DownloadJobStatus::Verifying,
            DownloadJobStatus::Saving,
            DownloadJobStatus::Cancelling,
            DownloadJobStatus::Completed,
            DownloadJobStatus::Cancelled,
        ] {
            let job = registry
                .enqueue_download_job("model.gguf", DownloadJobKind::Recipe, "{}")
                .unwrap();
            registry
                .set_download_job_progress(&job.id, status, 12, Some(50), None)
                .unwrap();
            assert!(registry.cancel_inactive_download_job(&job.id).is_err());
            assert_eq!(registry.download_job(&job.id).unwrap().status, status);
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn marks_interrupted_download_jobs_for_explicit_retry() {
        let directory = temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let job = registry
            .enqueue_download_job(
                "model.gguf",
                DownloadJobKind::HuggingFaceFile,
                r#"{"repoId":"owner/model","filePath":"model.gguf"}"#,
            )
            .unwrap();
        registry
            .set_download_job_progress(&job.id, DownloadJobStatus::Downloading, 12, Some(50), None)
            .unwrap();

        registry.mark_running_download_jobs_interrupted().unwrap();

        let interrupted = registry.list_download_jobs().unwrap().remove(0);
        assert_eq!(interrupted.status, DownloadJobStatus::Interrupted);
        assert_eq!(interrupted.received_bytes, 12);
        assert_eq!(
            registry.next_queued_download_job().unwrap(),
            None,
            "interrupted work must not resume until the user retries it"
        );
        registry.retry_download_job(&job.id).unwrap();
        assert_eq!(
            registry.next_queued_download_job().unwrap().unwrap().id,
            job.id
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migration_creates_the_registry_entities() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let connection = Connection::open(&database_path).unwrap();
        connection
            .execute_batch("PRAGMA user_version = 0;")
            .unwrap();
        drop(connection);

        let registry = Registry::open(&database_path).unwrap();
        let connection = Connection::open(&database_path).unwrap();
        let tables = connection
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();

        for expected in [
            "models",
            "components",
            "model_components",
            "sources",
            "recipe_revisions",
            "recipe_components",
            "detection_evidence",
            "local_imports",
            "download_jobs",
            "model_bookmarks",
            "bookmark_catalog_files",
            "settings",
        ] {
            assert!(tables.iter().any(|table| table == expected));
        }
        assert_eq!(registry.schema_version().unwrap(), SCHEMA_VERSION);
        drop(connection);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn recipe_revisions_are_immutable_and_idempotent() {
        let directory = temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let revision = registry
            .register_recipe_revision("sd15", 1, "recipe content", "builtin")
            .unwrap();
        let same_revision = registry
            .register_recipe_revision("sd15", 1, "recipe content", "builtin")
            .unwrap();
        assert_eq!(revision, same_revision);
        assert!(registry
            .register_recipe_revision("sd15", 1, "changed content", "builtin")
            .is_err());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migrates_v18_recipe_components_and_accepts_extended_model_roles() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let registry = Registry::open(&database_path).unwrap();
        drop(registry);
        let connection = Connection::open(&database_path).unwrap();
        connection
            .execute_batch(
                "DROP TABLE recipe_components;
                 CREATE TABLE recipe_components (
                    recipe_revision_id TEXT NOT NULL REFERENCES recipe_revisions(id) ON DELETE CASCADE,
                    component_id TEXT NOT NULL REFERENCES components(id) ON DELETE CASCADE,
                    role TEXT NOT NULL CHECK (role IN ('checkpoint', 'diffusion-model', 'text-encoder', 'vae')),
                    compatibility_status TEXT NOT NULL CHECK (compatibility_status IN ('verified', 'uncertain')),
                    PRIMARY KEY (recipe_revision_id, component_id, role)
                 );
                 CREATE INDEX recipe_components_component_id ON recipe_components(component_id);
                 INSERT INTO recipe_revisions (id, recipe_id, revision, content_sha256, source)
                     VALUES ('rev', 'model', '1', 'digest', 'builtin');
                 INSERT INTO components (id, sha256, status) VALUES ('component', 'sha', 'available');
                 INSERT INTO recipe_components VALUES ('rev', 'component', 'vae', 'verified');
                 PRAGMA user_version = 18;",
            )
            .unwrap();
        drop(connection);

        let registry = Registry::open(&database_path).unwrap();
        assert_eq!(registry.schema_version().unwrap(), SCHEMA_VERSION);
        for role in ["text-encoder-llm", "vision-encoder-llm", "tokenizer"] {
            registry
                .associate_recipe_component("rev", "sha", role, "verified")
                .unwrap();
        }
        assert!(registry
            .associate_recipe_component("rev", "sha", "unknown", "verified")
            .is_err());
        let mut roles = registry
            .list_components()
            .unwrap()
            .into_iter()
            .map(|component| component.role.unwrap())
            .collect::<Vec<_>>();
        roles.sort();
        assert_eq!(
            roles,
            ["text-encoder-llm", "tokenizer", "vae", "vision-encoder-llm"]
        );
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migrates_schema_v2_registries_with_recipe_component_links() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let registry = Registry::open(&database_path).unwrap();
        drop(registry);
        let connection = Connection::open(&database_path).unwrap();
        connection
            .execute_batch("DROP TABLE gallery_lora_metadata; DROP TABLE gallery_images; DROP TABLE gallery_index_state; DROP TABLE gallery_pending_outputs; DROP TABLE bookmark_observations; DROP TABLE bookmark_observation_clock; DROP TABLE bookmark_catalog_files; DROP TABLE model_bookmarks; DROP TABLE catalog_credentials; DROP TABLE recipe_components; DROP TABLE gallery_content_overrides; DROP TABLE model_content_ratings; PRAGMA user_version = 2;")
            .unwrap();
        drop(connection);

        let registry = Registry::open(&database_path).unwrap();
        assert_eq!(registry.schema_version().unwrap(), SCHEMA_VERSION);
        let connection = Connection::open(&database_path).unwrap();
        let table_exists: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master \
                 WHERE type = 'table' AND name = 'recipe_components')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(table_exists);
        drop(connection);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migrates_schema_v3_recipe_component_links_to_allow_checkpoints() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let registry = Registry::open(&database_path).unwrap();
        drop(registry);
        let connection = Connection::open(&database_path).unwrap();
        connection
            .execute_batch(
                "DROP TABLE gallery_lora_metadata; DROP TABLE gallery_images; DROP TABLE gallery_index_state; DROP TABLE gallery_pending_outputs;
                 DROP TABLE bookmark_observations; DROP TABLE bookmark_observation_clock; DROP TABLE bookmark_catalog_files;
                 DROP TABLE model_bookmarks;
                 DROP TABLE catalog_credentials;
                 DROP TABLE gallery_content_overrides;
                DROP TABLE model_content_ratings;
                DROP TABLE recipe_components;
                CREATE TABLE recipe_components (
                    recipe_revision_id TEXT NOT NULL REFERENCES recipe_revisions(id) ON DELETE CASCADE,
                    component_id TEXT NOT NULL REFERENCES components(id) ON DELETE CASCADE,
                    role TEXT NOT NULL CHECK (role IN ('diffusion-model', 'text-encoder', 'vae')),
                    compatibility_status TEXT NOT NULL CHECK (compatibility_status IN ('verified', 'uncertain')),
                    PRIMARY KEY (recipe_revision_id, component_id, role)
                );
                INSERT INTO recipe_revisions (id, recipe_id, revision, content_sha256, source)
                    VALUES ('rev', 'sd15', '1', 'digest', 'builtin');
                INSERT INTO components (id, sha256, status) VALUES ('component', 'sha', 'available');
                INSERT INTO recipe_components VALUES ('rev', 'component', 'vae', 'verified');
                PRAGMA user_version = 3;",
            )
            .unwrap();
        drop(connection);

        let registry = Registry::open(&database_path).unwrap();
        assert_eq!(registry.schema_version().unwrap(), SCHEMA_VERSION);
        drop(registry);
        let connection = Connection::open(&database_path).unwrap();
        let preserved: String = connection
            .query_row(
                "SELECT role FROM recipe_components WHERE component_id = 'component'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(preserved, "vae");
        connection
            .execute(
                "INSERT INTO recipe_components VALUES ('rev', 'component', 'checkpoint', 'verified')",
                [],
            )
            .unwrap();
        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migration_adds_component_provenance_to_existing_v1_sources() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let connection = Connection::open(&database_path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE components (id TEXT PRIMARY KEY NOT NULL, sha256 TEXT NOT NULL UNIQUE);
                CREATE TABLE recipe_revisions (id TEXT PRIMARY KEY NOT NULL);
                CREATE TABLE sources (
                    id TEXT PRIMARY KEY NOT NULL,
                    model_id TEXT,
                    source_type TEXT NOT NULL,
                    source_uri TEXT NOT NULL,
                    revision TEXT,
                    license TEXT,
                    checksum_sha256 TEXT
                );
                INSERT INTO sources
                    (id, source_type, source_uri)
                    VALUES ('existing-source', 'huggingface', 'https://example.invalid/model');
                PRAGMA user_version = 1;",
            )
            .unwrap();
        drop(connection);

        let registry = Registry::open(&database_path).unwrap();
        let connection = Connection::open(&database_path).unwrap();
        let columns = connection
            .prepare("PRAGMA table_info(sources)")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let preserved_source: String = connection
            .query_row(
                "SELECT source_uri FROM sources WHERE id = 'existing-source'",
                [],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(registry.schema_version().unwrap(), SCHEMA_VERSION);
        assert!(columns.iter().any(|column| column == "component_id"));
        assert_eq!(preserved_source, "https://example.invalid/model");
        drop(connection);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn recovers_corrupt_database_without_discarding_the_original() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        fs::write(&database_path, b"not a sqlite database").unwrap();

        let opened = Registry::open(&database_path).unwrap();

        let backup_path = opened.recovery_backup().unwrap();
        assert_eq!(fs::read(backup_path).unwrap(), b"not a sqlite database");
        assert_eq!(opened.schema_version().unwrap(), SCHEMA_VERSION);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn supports_concurrent_settings_writes() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let registry = Registry::open(&database_path).unwrap();
        let workers = (0..8)
            .map(|index| {
                let registry = registry.clone();
                std::thread::spawn(move || {
                    registry
                        .set_settings(&UserSettings {
                            default_model_id: Some(format!("worker-{index}")),
                            ..UserSettings::default()
                        })
                        .unwrap();
                })
            })
            .collect::<Vec<_>>();

        for worker in workers {
            worker.join().unwrap();
        }

        let winning_setting = registry.get_settings().unwrap().default_model_id.unwrap();
        assert!(winning_setting.starts_with("worker-"));
        assert!(winning_setting["worker-".len()..]
            .parse::<usize>()
            .is_ok_and(|index| index < 8));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn creates_platform_directories_without_mixing_cache_and_persistent_data() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();

        assert!(paths.data_dir().is_dir());
        assert!(paths.cache_dir().is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(paths.data_dir()).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        assert_eq!(
            paths.registry_path(),
            directory.join("data").join("registry.sqlite3")
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migrates_schema_v9_for_disk_backed_catalog_credentials() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let registry = Registry::open(&database_path).unwrap();
        registry
            .connection()
            .unwrap()
            .execute_batch("DROP TABLE gallery_lora_metadata; DROP TABLE gallery_images; DROP TABLE gallery_index_state; DROP TABLE gallery_pending_outputs; DROP TABLE bookmark_observations; DROP TABLE bookmark_observation_clock; DROP TABLE bookmark_catalog_files; DROP TABLE model_bookmarks; DROP TABLE catalog_credentials; PRAGMA user_version = 9;")
            .unwrap();
        drop(registry);

        let registry = Registry::open(&database_path).unwrap();
        let exists: bool = registry
            .connection()
            .unwrap()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'catalog_credentials')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(exists);
        assert_eq!(registry.schema_version().unwrap(), SCHEMA_VERSION);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn catalog_credentials_are_separate_and_persist_across_registry_reopen() {
        let directory = temp_dir();
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = CatalogCredentialStore::new(registry.clone());

        store
            .set(CatalogProvider::HuggingFace, "hf-test-secret")
            .unwrap();
        store
            .set(CatalogProvider::Civitai, "civitai-test-secret")
            .unwrap();
        assert_eq!(
            store
                .get_optional(CatalogProvider::HuggingFace)
                .unwrap()
                .as_deref(),
            Some("hf-test-secret")
        );
        assert_eq!(
            store
                .get_optional(CatalogProvider::Civitai)
                .unwrap()
                .as_deref(),
            Some("civitai-test-secret")
        );
        drop(store);
        drop(registry);

        let registry = Registry::open(paths.registry_path()).unwrap();
        let store = CatalogCredentialStore::new(registry.clone());
        assert_eq!(
            store
                .get_optional(CatalogProvider::HuggingFace)
                .unwrap()
                .as_deref(),
            Some("hf-test-secret")
        );
        store
            .set(CatalogProvider::HuggingFace, "replacement")
            .unwrap();
        store.remove(CatalogProvider::Civitai).unwrap();
        assert_eq!(
            store
                .get_optional(CatalogProvider::HuggingFace)
                .unwrap()
                .as_deref(),
            Some("replacement")
        );
        assert_eq!(store.get_optional(CatalogProvider::Civitai).unwrap(), None);
        drop(store);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn failed_catalog_credential_replacement_preserves_the_saved_value() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        let registry = Registry::open(&database_path).unwrap();
        let store = CatalogCredentialStore::new(registry.clone());
        store
            .set(CatalogProvider::HuggingFace, "saved-secret")
            .unwrap();
        registry
            .connection()
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER reject_credential_replacement
                 BEFORE UPDATE ON catalog_credentials
                 BEGIN SELECT RAISE(FAIL, 'test write failure'); END;",
            )
            .unwrap();

        assert!(store
            .set(CatalogProvider::HuggingFace, "replacement")
            .is_err());
        assert_eq!(
            store
                .get_optional(CatalogProvider::HuggingFace)
                .unwrap()
                .as_deref(),
            Some("saved-secret")
        );
        drop(store);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn only_known_catalog_credential_names_are_accepted() {
        assert_eq!(
            CatalogProvider::parse("huggingface").unwrap(),
            CatalogProvider::HuggingFace
        );
        assert_eq!(
            CatalogProvider::parse("civitai").unwrap(),
            CatalogProvider::Civitai
        );
        assert_ne!(
            CatalogProvider::HuggingFace.account(),
            CatalogProvider::Civitai.account(),
            "each catalog keeps its own credential entry"
        );
        assert!(CatalogProvider::parse("CivitAI").is_err());
        assert!(CatalogProvider::parse("unknown").is_err());
    }

    #[test]
    fn mature_catalog_results_are_hidden_unless_explicitly_enabled() {
        assert!(!UserSettings::default().show_mature_catalog_results);
        let legacy: UserSettings = serde_json::from_str(r#"{"colorScheme":"dark"}"#).unwrap();
        assert!(!legacy.show_mature_catalog_results);
    }

    #[test]
    fn migrates_schema_v6_download_jobs_to_allow_civitai_files_without_losing_rows() {
        let directory = temp_dir();
        let database_path = directory.join("registry.sqlite3");
        drop(Registry::open(&database_path).unwrap());
        let connection = Connection::open(&database_path).unwrap();
        connection
            .execute_batch(
                "DROP TABLE gallery_lora_metadata; DROP TABLE gallery_images; DROP TABLE gallery_index_state; DROP TABLE gallery_pending_outputs;
                 DROP TABLE bookmark_observations; DROP TABLE bookmark_observation_clock; DROP TABLE bookmark_catalog_files;
                DROP TABLE model_bookmarks;
                DROP TABLE catalog_credentials;
                DROP TABLE gallery_content_overrides;
                DROP TABLE model_content_ratings;
                DROP TABLE download_jobs;
                CREATE TABLE download_jobs (
                    id TEXT PRIMARY KEY NOT NULL,
                    display_name TEXT NOT NULL,
                    kind TEXT NOT NULL CHECK (kind IN ('hugging_face_file', 'recipe')),
                    payload_json TEXT NOT NULL CHECK (json_valid(payload_json)),
                    status TEXT NOT NULL,
                    received_bytes INTEGER NOT NULL DEFAULT 0,
                    total_bytes INTEGER,
                    error TEXT,
                    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
                );
                INSERT INTO download_jobs (id, display_name, kind, payload_json, status, received_bytes)
                    VALUES ('first', 'a.safetensors', 'hugging_face_file', '{}', 'failed', 5),
                           ('second', 'Setup', 'recipe', '{}', 'queued', 0);
                PRAGMA user_version = 6;",
            )
            .unwrap();
        drop(connection);

        let registry = Registry::open(&database_path).unwrap();
        assert_eq!(registry.schema_version().unwrap(), SCHEMA_VERSION);
        let jobs = registry.list_download_jobs().unwrap();
        assert_eq!(
            jobs.iter().map(|job| job.id.as_str()).collect::<Vec<_>>(),
            ["first", "second"]
        );
        assert_eq!(jobs[0].received_bytes, 5);
        assert_eq!(jobs[1].kind, DownloadJobKind::Recipe);

        let civitai = registry
            .enqueue_download_job(
                "civitai.safetensors",
                DownloadJobKind::CivitaiFile,
                r#"{"kind":"civitai_file"}"#,
            )
            .unwrap();
        assert_eq!(
            registry.list_download_jobs().unwrap().last().unwrap().id,
            civitai.id
        );
        assert_eq!(civitai.kind, DownloadJobKind::CivitaiFile);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }
}
