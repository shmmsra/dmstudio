use crate::{DataError, Registry};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

const MAX_CONFIGURATION_BYTES: usize = 128 * 1024;

fn revision_integer(revision: u64) -> Result<i64, DataError> {
    i64::try_from(revision).map_err(|_| DataError::new("This setup revision is invalid."))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSetup<T> {
    pub id: String,
    pub revision: u64,
    pub configuration: T,
}

impl Registry {
    pub fn list_setups<T: DeserializeOwned>(&self) -> Result<Vec<SavedSetup<T>>, DataError> {
        let connection = self.connection()?;
        let mut statement = connection
            .prepare("SELECT id, revision, configuration FROM custom_setups ORDER BY id")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (id, revision, json) = row?;
            let revision = u64::try_from(revision)
                .map_err(|_| DataError::new("A saved setup has an invalid revision."))?;
            let configuration = serde_json::from_str(&json).map_err(|error| {
                DataError::new(format!("Cannot read saved setup {id}: {error}"))
            })?;
            Ok(SavedSetup {
                id,
                revision,
                configuration,
            })
        })
        .collect()
    }

    /// An absent ID creates a new independent configuration. Updates and deletion
    /// use optimistic revisions so two editors cannot overwrite one another.
    pub fn save_setup<T: Serialize>(
        &self,
        existing: Option<(&str, u64)>,
        configuration: T,
    ) -> Result<SavedSetup<T>, DataError> {
        let json = serde_json::to_string(&configuration)
            .map_err(|error| DataError::new(format!("Cannot encode setup: {error}")))?;
        if json.len() > MAX_CONFIGURATION_BYTES {
            return Err(DataError::new("This setup exceeds the 128 KiB size limit."));
        }
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (id, revision) = match existing {
            Some((id, revision)) => {
                let next = revision
                    .checked_add(1)
                    .filter(|value| *value <= i64::MAX as u64)
                    .ok_or_else(|| DataError::new("This setup revision is invalid."))?;
                if transaction.execute(
                    "UPDATE custom_setups SET configuration = ?1, revision = ?2
                     WHERE id = ?3 AND revision = ?4",
                    params![
                        json,
                        revision_integer(next)?,
                        id,
                        revision_integer(revision)?
                    ],
                )? != 1
                {
                    return Err(DataError::new(
                        "This setup changed or was deleted. Reload it before saving.",
                    ));
                }
                (id.to_owned(), next)
            }
            None => {
                let id: String =
                    transaction
                        .query_row("SELECT lower(hex(randomblob(16)))", [], |row| row.get(0))?;
                transaction.execute(
                    "INSERT INTO custom_setups (id, revision, configuration) VALUES (?1, 1, ?2)",
                    params![id, json],
                )?;
                (id, 1)
            }
        };
        transaction.commit()?;
        Ok(SavedSetup {
            id,
            revision,
            configuration,
        })
    }

    pub fn delete_setup(&self, id: &str, revision: u64) -> Result<(), DataError> {
        let connection = self.connection()?;
        let actual: Option<i64> = connection
            .query_row(
                "SELECT revision FROM custom_setups WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        if actual != Some(revision_integer(revision)?)
            || connection.execute(
                "DELETE FROM custom_setups WHERE id = ?1 AND revision = ?2",
                params![id, revision_integer(revision)?],
            )? != 1
        {
            return Err(DataError::new(
                "This setup changed or was deleted. Reload it before deleting.",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_clones_persist_independently_and_reject_stale_writes() {
        let directory = crate::tests::temp_dir();
        let path = directory.join("registry.sqlite3");
        let registry = Registry::open(&path).unwrap();
        let original = registry.save_setup(None, vec!["original"]).unwrap();
        let clone = registry
            .save_setup(None, original.configuration.clone())
            .unwrap();
        assert_ne!(original.id, clone.id);
        registry
            .save_setup(Some((&original.id, 1)), vec!["edited"])
            .unwrap();
        assert!(registry
            .save_setup(Some((&original.id, 1)), vec!["stale"])
            .is_err());
        assert!(registry.delete_setup(&original.id, 1).is_err());
        let reopened = Registry::open(&path).unwrap();
        let saved = reopened.list_setups::<Vec<String>>().unwrap();
        assert_eq!(saved.len(), 2);
        assert_eq!(
            saved
                .iter()
                .find(|item| item.id == clone.id)
                .unwrap()
                .configuration,
            vec!["original"]
        );
        reopened.delete_setup(&original.id, 2).unwrap();
        assert_eq!(reopened.list_setups::<Vec<String>>().unwrap().len(), 1);
        std::fs::remove_dir_all(directory).unwrap();
    }
}
