//! DMS-029 recipe lock: pins the recipes and family cards compiled into an app
//! release to immutable, hashed revisions (ADR-023). Remote recipe updates and
//! local recipe imports are gated until a signed index exists (DMS-019).

use crate::recipe::{is_slug, RESOLVER_INCOMPATIBLE};
use crate::{parse_model_family, parse_recipe, RuntimeCompatibility};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

const LOCK_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BundledKind {
    Recipe,
    Family,
}

impl fmt::Display for BundledKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Recipe => "recipe",
            Self::Family => "family card",
        })
    }
}

/// Append-only history of every released bundled revision and its SHA-256.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeLock {
    pub schema_version: u32,
    pub entries: Vec<RecipeLockEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeLockEntry {
    pub kind: BundledKind,
    pub id: String,
    pub revision: u64,
    /// Lowercase hex SHA-256 of the exact YAML bytes.
    pub sha256: String,
}

/// One embedded YAML document and the schema it must parse as.
#[derive(Debug, Clone, Copy)]
pub struct BundledData<'a> {
    pub kind: BundledKind,
    pub yaml: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipeLockError {
    /// The lock or the bundled set is malformed.
    Invalid(String),
    /// Content changed without a revision bump.
    Tampered {
        kind: BundledKind,
        id: String,
        revision: u64,
    },
    /// The bundled revision has no lock entry.
    Unpinned {
        kind: BundledKind,
        id: String,
        revision: u64,
    },
    /// The bundled revision is older than a locked release.
    RolledBack {
        kind: BundledKind,
        id: String,
        bundled: u64,
        locked: u64,
    },
    /// The data cannot run with this resolver or pinned runtime.
    Incompatible {
        kind: BundledKind,
        id: String,
        reason: String,
    },
    /// The lock pins data the app does not bundle.
    NotBundled { kind: BundledKind, id: String },
}

impl fmt::Display for RecipeLockError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => formatter.write_str(message),
            Self::Tampered { kind, id, revision } => write!(
                formatter,
                "{kind} {id} revision {revision} does not match its locked SHA-256; \
                 published revisions are immutable, so bump the revision and add a lock entry"
            ),
            Self::Unpinned { kind, id, revision } => write!(
                formatter,
                "{kind} {id} revision {revision} is not in the recipe lock; add its entry"
            ),
            Self::RolledBack {
                kind,
                id,
                bundled,
                locked,
            } => write!(
                formatter,
                "{kind} {id} revision {bundled} is older than locked revision {locked}"
            ),
            Self::Incompatible { kind, id, reason } => {
                write!(formatter, "{kind} {id} is incompatible: {reason}")
            }
            Self::NotBundled { kind, id } => write!(
                formatter,
                "the recipe lock pins {kind} {id}, which the app does not bundle"
            ),
        }
    }
}

impl std::error::Error for RecipeLockError {}

fn invalid<T>(message: impl Into<String>) -> Result<T, RecipeLockError> {
    Err(RecipeLockError::Invalid(message.into()))
}

fn is_lowercase_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn parse_recipe_lock(json: &str) -> Result<RecipeLock, RecipeLockError> {
    let lock: RecipeLock = serde_json::from_str(json)
        .map_err(|error| RecipeLockError::Invalid(format!("invalid recipe lock: {error}")))?;
    if lock.schema_version != LOCK_SCHEMA_VERSION {
        return invalid("unsupported recipe lock schema version");
    }
    let mut seen = BTreeSet::new();
    for entry in &lock.entries {
        if !is_slug(&entry.id) || entry.revision == 0 || !is_lowercase_sha256(&entry.sha256) {
            return invalid(format!(
                "recipe lock entry {} {} needs a slug id, a positive revision, \
                 and a lowercase hex SHA-256",
                entry.kind, entry.id
            ));
        }
        if !seen.insert((entry.kind, entry.id.as_str(), entry.revision)) {
            return invalid(format!(
                "recipe lock lists {} {} revision {} more than once",
                entry.kind, entry.id, entry.revision
            ));
        }
    }
    Ok(lock)
}

fn identify(
    data: &BundledData<'_>,
) -> Result<(String, u64, RuntimeCompatibility), RecipeLockError> {
    let parsed = match data.kind {
        BundledKind::Recipe => parse_recipe(data.yaml)
            .map(|recipe| (recipe.id, recipe.revision, recipe.runtime_compatibility)),
        BundledKind::Family => parse_model_family(data.yaml)
            .map(|family| (family.id, family.revision, family.runtime_compatibility)),
    };
    parsed.map_err(|error| {
        if error.0 == RESOLVER_INCOMPATIBLE {
            RecipeLockError::Incompatible {
                kind: data.kind,
                id: declared_id(data.yaml),
                reason: error.0,
            }
        } else {
            RecipeLockError::Invalid(format!("bundled {} is invalid: {error}", data.kind))
        }
    })
}

/// The declared id of a document that failed validation, for error messages.
fn declared_id(yaml: &str) -> String {
    #[derive(Deserialize)]
    struct Declared {
        id: String,
    }
    yaml_serde::from_str::<Declared>(yaml)
        .map(|declared| declared.id)
        .unwrap_or_else(|_| "<unknown>".to_owned())
}

/// Checks that every bundled document is the latest locked revision with the
/// locked bytes, works with this resolver and `pinned_runtime`, and that the
/// lock pins nothing the app does not bundle.
pub fn check_bundled_data(
    lock: &RecipeLock,
    bundled: &[BundledData<'_>],
    pinned_runtime: &str,
) -> Result<(), RecipeLockError> {
    let mut history: BTreeMap<(BundledKind, &str), BTreeMap<u64, &str>> = BTreeMap::new();
    for entry in &lock.entries {
        history
            .entry((entry.kind, entry.id.as_str()))
            .or_default()
            .insert(entry.revision, entry.sha256.as_str());
    }

    let mut seen = BTreeSet::new();
    for data in bundled {
        let (id, revision, runtime) = identify(data)?;
        if !seen.insert((data.kind, id.clone())) {
            return invalid(format!("{} {id} is bundled more than once", data.kind));
        }
        let revisions = history.get(&(data.kind, id.as_str()));
        if let Some(&latest) = revisions.and_then(|revisions| revisions.keys().next_back()) {
            if revision < latest {
                return Err(RecipeLockError::RolledBack {
                    kind: data.kind,
                    id,
                    bundled: revision,
                    locked: latest,
                });
            }
        }
        match revisions.and_then(|revisions| revisions.get(&revision)) {
            None => {
                return Err(RecipeLockError::Unpinned {
                    kind: data.kind,
                    id,
                    revision,
                })
            }
            Some(&digest) if digest != sha256_hex(data.yaml) => {
                return Err(RecipeLockError::Tampered {
                    kind: data.kind,
                    id,
                    revision,
                })
            }
            Some(_) => {}
        }
        // An empty list means compatibility is unknown (detection-only data);
        // stable recipes and verified family cards must list a version.
        if !runtime.versions.is_empty() && !runtime.versions.iter().any(|v| v == pinned_runtime) {
            return Err(RecipeLockError::Incompatible {
                kind: data.kind,
                id,
                reason: format!("it does not list the app's pinned runtime {pinned_runtime}"),
            });
        }
    }

    for (kind, id) in history.keys() {
        if !seen.contains(&(*kind, (*id).to_owned())) {
            return Err(RecipeLockError::NotBundled {
                kind: *kind,
                id: (*id).to_owned(),
            });
        }
    }
    Ok(())
}
