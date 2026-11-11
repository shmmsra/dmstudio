use crate::{settings_from_connection, DataError, Registry};
use reqwest::Url;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::{fs, io, path::Path};

const MAX_CATALOG_ID: u64 = (1 << 53) - 1;
const MAX_MODEL_HASHES: usize = 4096;
const MAX_TEXT_BYTES: usize = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BookmarkKind {
    #[serde(rename = "huggingface")]
    HuggingFace,
    Civitai,
    Recipe,
    Local,
}

impl BookmarkKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::HuggingFace => "huggingface",
            Self::Civitai => "civitai",
            Self::Recipe => "recipe",
            Self::Local => "local",
        }
    }

    fn parse(value: &str) -> Result<Self, DataError> {
        match value {
            "huggingface" => Ok(Self::HuggingFace),
            "civitai" => Ok(Self::Civitai),
            "recipe" => Ok(Self::Recipe),
            "local" => Ok(Self::Local),
            _ => Err(DataError::new(
                "The registry contains an invalid bookmark type.",
            )),
        }
    }

    fn is_catalog(self) -> bool {
        matches!(self, Self::HuggingFace | Self::Civitai)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelBookmark {
    pub kind: BookmarkKind,
    pub model_id: String,
    pub display_name: String,
    pub creator: Option<String>,
    pub architecture: Option<String>,
    pub source_path: Option<String>,
    pub mature: Option<bool>,
    pub file_hashes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookmarkLink {
    pub sha256: String,
    pub kind: BookmarkKind,
    pub model_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookmarkLocalState {
    pub source_path: String,
    pub bookmarked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelBookmarks {
    pub bookmarks: Vec<ModelBookmark>,
    pub links: Vec<BookmarkLink>,
    pub local_states: Vec<BookmarkLocalState>,
    pub hidden_count: usize,
    pub downloaded_models: Vec<DownloadedModel>,
    pub downloaded_pages: Vec<ModelBookmark>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedModel {
    pub kind: BookmarkKind,
    pub model_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct BookmarkKey {
    kind: BookmarkKind,
    model_id: String,
}

impl BookmarkKey {
    fn new(kind: BookmarkKind, model_id: impl Into<String>) -> Self {
        Self {
            kind,
            model_id: model_id.into(),
        }
    }
}

impl ModelBookmark {
    fn key(&self) -> BookmarkKey {
        BookmarkKey::new(self.kind, &self.model_id)
    }

    fn normalized(&self) -> Result<Self, DataError> {
        let valid_text = |text: &str| {
            !text.trim().is_empty()
                && text.len() <= MAX_TEXT_BYTES
                && !text.chars().any(|character| character == '\0')
        };
        if !valid_text(&self.display_name)
            || self
                .creator
                .as_deref()
                .is_some_and(|text| text.len() > MAX_TEXT_BYTES || text.contains('\0'))
            || self
                .architecture
                .as_deref()
                .is_some_and(|text| text.len() > MAX_TEXT_BYTES || text.contains('\0'))
        {
            return Err(DataError::new(
                "Bookmark display metadata is invalid or too long.",
            ));
        }
        if self.file_hashes.len() > MAX_MODEL_HASHES {
            return Err(DataError::new(
                "This model has too many file checksums to bookmark.",
            ));
        }
        let mut normalized = self.clone();
        normalized.file_hashes = self
            .file_hashes
            .iter()
            .map(|hash| normalize_hash(hash))
            .collect::<Result<BTreeSet<_>, _>>()?
            .into_iter()
            .collect();
        match self.kind {
            BookmarkKind::HuggingFace => {
                if !valid_hugging_face_id(&self.model_id)
                    || self.source_path.is_some()
                    || self.mature.is_some()
                {
                    return Err(DataError::new(
                        "The Hugging Face bookmark identity is invalid.",
                    ));
                }
            }
            BookmarkKind::Civitai => {
                if !valid_civitai_id(&self.model_id) || self.source_path.is_some() {
                    return Err(DataError::new("The CivitAI bookmark identity is invalid."));
                }
            }
            BookmarkKind::Recipe => {
                if self.model_id.is_empty()
                    || self.model_id.len() > 200
                    || !self
                        .model_id
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
                    || self.source_path.is_some()
                    || self.mature.is_some()
                    || !self.file_hashes.is_empty()
                {
                    return Err(DataError::new("The setup bookmark identity is invalid."));
                }
            }
            BookmarkKind::Local => {
                let path = self
                    .source_path
                    .as_deref()
                    .filter(|path| valid_text(path))
                    .ok_or_else(|| {
                        DataError::new("A local bookmark requires its registered path.")
                    })?;
                let valid_identity = if let Some(hash) = self.model_id.strip_prefix("sha256:") {
                    normalized.model_id = format!("sha256:{}", normalize_hash(hash)?);
                    true
                } else {
                    self.model_id == format!("path:{path}")
                };
                if !valid_identity || self.mature.is_some() || !self.file_hashes.is_empty() {
                    return Err(DataError::new("The local bookmark identity is invalid."));
                }
            }
        }
        Ok(normalized)
    }
}

fn normalize_hash(hash: &str) -> Result<String, DataError> {
    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(DataError::new(
            "Bookmark matching requires a valid SHA-256 checksum.",
        ));
    }
    Ok(hash.to_ascii_lowercase())
}

fn valid_hugging_face_id(id: &str) -> bool {
    let segments: Vec<_> = id.split('/').collect();
    segments.len() == 2
        && segments.iter().all(|segment| {
            !segment.is_empty()
                && segment.len() <= 96
                && !segment.starts_with('.')
                && !segment.ends_with('.')
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        })
}

fn valid_civitai_id(id: &str) -> bool {
    id.parse::<u64>()
        .ok()
        .is_some_and(|value| value > 0 && value <= MAX_CATALOG_ID && value.to_string() == id)
}

fn local_key(path: &str, hash: Option<&str>) -> Result<BookmarkKey, DataError> {
    let id = match hash {
        Some(hash) => format!("sha256:{}", normalize_hash(hash)?),
        None => format!("path:{path}"),
    };
    Ok(BookmarkKey::new(BookmarkKind::Local, id))
}

fn known_mature(connection: &Connection, key: &BookmarkKey) -> Result<bool, DataError> {
    Ok(connection.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM model_bookmarks
                WHERE kind = ?1 AND model_id = ?2 AND mature = 1
            UNION ALL
            SELECT 1 FROM bookmark_catalog_files
                WHERE kind = ?1 AND model_id = ?2 AND mature = 1
        )",
        params![key.kind.as_str(), key.model_id],
        |row| row.get(0),
    )?)
}

fn next_observation(connection: &Connection) -> Result<i64, DataError> {
    connection.execute(
        "UPDATE bookmark_observation_clock SET sequence = sequence + 1 WHERE id = 1",
        [],
    )?;
    Ok(connection.query_row(
        "SELECT sequence FROM bookmark_observation_clock WHERE id = 1",
        [],
        |row| row.get(0),
    )?)
}

fn record_observation(
    connection: &Connection,
    key: &BookmarkKey,
    sequence: i64,
) -> Result<bool, DataError> {
    Ok(connection.execute(
        "INSERT INTO bookmark_observations (kind, model_id, sequence)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(kind, model_id) DO UPDATE SET sequence = excluded.sequence
         WHERE excluded.sequence > bookmark_observations.sequence",
        params![key.kind.as_str(), key.model_id, sequence],
    )? > 0)
}

fn record_catalog_files(
    connection: &Connection,
    bookmark: &ModelBookmark,
    trusted_refresh: bool,
) -> Result<(), DataError> {
    if !bookmark.kind.is_catalog() {
        return Ok(());
    }
    let kind = bookmark.kind.as_str();
    let mature = bookmark.mature.map(i64::from);
    if trusted_refresh || bookmark.mature == Some(true) {
        connection.execute(
            "UPDATE bookmark_catalog_files SET mature = ?3 WHERE kind = ?1 AND model_id = ?2",
            params![kind, bookmark.model_id, mature],
        )?;
    }
    let mut statement = connection.prepare(
        "INSERT INTO bookmark_catalog_files (kind, model_id, sha256, mature)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(kind, model_id, sha256) DO UPDATE SET mature =
             CASE WHEN ?5 = 1 THEN excluded.mature
                  WHEN mature = 1 OR excluded.mature = 1 THEN 1
                  ELSE COALESCE(excluded.mature, mature) END",
    )?;
    for hash in &bookmark.file_hashes {
        statement.execute(params![
            kind,
            bookmark.model_id,
            hash,
            mature,
            trusted_refresh
        ])?;
    }
    Ok(())
}

fn read_bookmarks(connection: &Connection) -> Result<Vec<ModelBookmark>, DataError> {
    let mut statement = connection.prepare(
        "SELECT kind, model_id, display_name, creator, architecture, source_path, mature
         FROM model_bookmarks
         ORDER BY created_at DESC, rowid DESC",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, Option<String>>(4)?,
            row.get::<_, Option<String>>(5)?,
            row.get::<_, Option<bool>>(6)?,
        ))
    })?;
    rows.map(|row| {
        let (kind, model_id, display_name, creator, architecture, source_path, mature) = row?;
        ModelBookmark {
            kind: BookmarkKind::parse(&kind)?,
            model_id,
            display_name,
            creator,
            architecture,
            source_path,
            mature,
            file_hashes: Vec::new(),
        }
        .normalized()
    })
    .collect()
}

type Associations = BTreeMap<String, BTreeSet<BookmarkKey>>;
type MatureStates = BTreeMap<BookmarkKey, Option<bool>>;

fn add_association(
    associations: &mut Associations,
    maturity: &mut MatureStates,
    hash: &str,
    key: BookmarkKey,
    mature: Option<bool>,
) -> Result<(), DataError> {
    let hash = normalize_hash(hash)?;
    associations.entry(hash).or_default().insert(key.clone());
    if key.kind == BookmarkKind::Civitai {
        let current = maturity.entry(key).or_insert(None);
        *current = match (*current, mature) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), _) | (_, Some(false)) => Some(false),
            _ => None,
        };
    }
    Ok(())
}

fn hugging_face_source_id(uri: &str) -> Option<String> {
    let url = Url::parse(uri).ok()?;
    if url.scheme() != "https"
        || url.host_str() != Some("huggingface.co")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let segments = url.path_segments()?.collect::<Vec<_>>();
    if segments.len() < 5
        || segments[2] != "resolve"
        || segments[3].is_empty()
        || matches!(segments[3], "." | "..")
    {
        return None;
    }
    let id = format!("{}/{}", segments[0], segments[1]);
    valid_hugging_face_id(&id).then_some(id)
}

fn add_download_provenance(
    connection: &Connection,
    associations: &mut Associations,
    maturity: &mut MatureStates,
) -> Result<Vec<DownloadOrigin>, DataError> {
    let mut statement = connection.prepare(
        "SELECT id, kind, payload_json FROM download_jobs
         WHERE status = 'completed' AND kind IN ('hugging_face_file', 'civitai_file')",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut origins = Vec::new();
    for row in rows {
        let (job_id, kind, payload) = row?;
        let payload: serde_json::Value = serde_json::from_str(&payload).map_err(|error| {
            DataError::new(format!("Invalid completed download provenance: {error}"))
        })?;
        let (bookmark_kind, id) = match kind.as_str() {
            "hugging_face_file"
                if payload.get("kind").and_then(|value| value.as_str())
                    == Some("hugging_face_file") =>
            {
                let id = payload
                    .get("repoId")
                    .and_then(|value| value.as_str())
                    .filter(|id| valid_hugging_face_id(id))
                    .ok_or_else(|| {
                        DataError::new("A completed Hugging Face download has an invalid model ID.")
                    })?;
                (BookmarkKind::HuggingFace, id.to_owned())
            }
            "civitai_file"
                if payload.get("kind").and_then(|value| value.as_str()) == Some("civitai_file") =>
            {
                let id = payload
                    .get("modelId")
                    .and_then(|value| value.as_u64())
                    .filter(|id| *id > 0 && *id <= MAX_CATALOG_ID)
                    .ok_or_else(|| {
                        DataError::new("A completed CivitAI download has an invalid model ID.")
                    })?;
                (BookmarkKind::Civitai, id.to_string())
            }
            _ => {
                return Err(DataError::new(
                    "A completed download has inconsistent model provenance.",
                ))
            }
        };
        let hash = payload
            .get("sha256")
            .and_then(|value| value.as_str())
            .ok_or_else(|| DataError::new("A completed download has no model checksum."))?;
        let key = BookmarkKey::new(bookmark_kind, id);
        let hash = normalize_hash(hash)?;
        add_association(associations, maturity, &hash, key.clone(), None)?;
        origins.push(DownloadOrigin {
            event: format!("job:{job_id}"),
            key,
            hash,
        });
    }
    Ok(origins)
}

struct DownloadOrigin {
    event: String,
    key: BookmarkKey,
    hash: String,
}

struct BookmarkState {
    records: Vec<ModelBookmark>,
    imports: Vec<(String, Option<String>)>,
    associations: Associations,
    unique_links: BTreeMap<String, BookmarkKey>,
    maturity: MatureStates,
    download_origins: Vec<DownloadOrigin>,
}

fn downloaded_file_available(path: &Path, size: i64) -> Result<bool, DataError> {
    let size = u64::try_from(size)
        .map_err(|_| DataError::new("A registered file has an invalid size."))?;
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_file() && metadata.len() == size),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(DataError::new(format!(
            "Cannot inspect downloaded file {}: {error}",
            path.display()
        ))),
    }
}

fn read_state(connection: &Connection) -> Result<BookmarkState, DataError> {
    let records = read_bookmarks(connection)?;
    let mut associations = Associations::new();
    let mut maturity = MatureStates::new();
    for bookmark in &records {
        if bookmark.kind == BookmarkKind::Civitai {
            maturity.insert(bookmark.key(), bookmark.mature);
        }
    }
    let mut statement =
        connection.prepare("SELECT kind, model_id, sha256, mature FROM bookmark_catalog_files")?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<bool>>(3)?,
        ))
    })?;
    for row in rows {
        let (kind, model_id, hash, mature) = row?;
        let kind = BookmarkKind::parse(&kind)?;
        if !kind.is_catalog()
            || (kind == BookmarkKind::HuggingFace && !valid_hugging_face_id(&model_id))
            || (kind == BookmarkKind::Civitai && !valid_civitai_id(&model_id))
        {
            return Err(DataError::new(
                "The registry contains invalid bookmark provenance.",
            ));
        }
        add_association(
            &mut associations,
            &mut maturity,
            &hash,
            BookmarkKey::new(kind, model_id),
            mature,
        )?;
    }
    drop(statement);

    let mut sources = connection.prepare(
        "SELECT c.sha256, s.source_uri, s.id FROM sources s
         JOIN components c ON c.id = s.component_id
         WHERE s.source_type = 'huggingface' AND s.checksum_sha256 = c.sha256",
    )?;
    let rows = sources.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut download_origins = Vec::new();
    for row in rows {
        let (hash, uri, source_id) = row?;
        if let Some(id) = hugging_face_source_id(&uri) {
            let key = BookmarkKey::new(BookmarkKind::HuggingFace, id);
            add_association(&mut associations, &mut maturity, &hash, key.clone(), None)?;
            download_origins.push(DownloadOrigin {
                event: format!("source:{source_id}"),
                key,
                hash,
            });
        }
    }
    drop(sources);
    download_origins.extend(add_download_provenance(
        connection,
        &mut associations,
        &mut maturity,
    )?);

    let unique_links = associations
        .iter()
        .filter_map(|(hash, keys)| {
            if keys.len() == 1 {
                keys.iter().next().map(|key| (hash.clone(), key.clone()))
            } else {
                None
            }
        })
        .collect();
    let mut statement =
        connection.prepare("SELECT source_path, sha256 FROM local_imports ORDER BY source_path")?;
    let imports = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(BookmarkState {
        records,
        imports,
        associations,
        unique_links,
        maturity,
        download_origins,
    })
}

fn available_download_hashes(
    connection: &Connection,
    known_hashes: &BTreeSet<&str>,
) -> Result<BTreeSet<String>, DataError> {
    let mut available_hashes = BTreeSet::new();
    if known_hashes.is_empty() {
        return Ok(available_hashes);
    }
    let mut statement = connection.prepare(
        "SELECT source_path, sha256, size_bytes FROM local_imports WHERE sha256 IS NOT NULL",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (path, hash, size) = row?;
        if known_hashes.contains(hash.as_str())
            && downloaded_file_available(Path::new(&path), size)?
        {
            available_hashes.insert(hash);
        }
    }
    if let Some(root) = connection.path().and_then(|path| Path::new(path).parent()) {
        let mut components = connection.prepare(
            "SELECT sha256, relative_path, size_bytes FROM components
             WHERE status = 'available' AND relative_path IS NOT NULL AND size_bytes IS NOT NULL",
        )?;
        let records = components.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        for record in records {
            let (hash, relative, size) = record?;
            if !known_hashes.contains(hash.as_str()) {
                continue;
            }
            let relative = Path::new(&relative);
            if !relative
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
            {
                return Err(DataError::new(
                    "A downloaded component has an invalid managed path.",
                ));
            }
            if downloaded_file_available(&root.join("components").join(relative), size)? {
                available_hashes.insert(hash);
            }
        }
    }
    Ok(available_hashes)
}

impl BookmarkState {
    fn associated_local_hashes(&self, key: &BookmarkKey) -> Vec<String> {
        self.associations
            .iter()
            .filter(|(hash, keys)| {
                keys.contains(key)
                    && (self
                        .imports
                        .iter()
                        .any(|(_, local_hash)| local_hash.as_ref() == Some(*hash))
                        || self.records.iter().any(|bookmark| {
                            bookmark.kind == BookmarkKind::Local
                                && bookmark.model_id == format!("sha256:{hash}")
                        }))
            })
            .map(|(hash, _)| hash.clone())
            .collect()
    }

    fn group(&self, key: &BookmarkKey) -> BookmarkKey {
        if key.kind == BookmarkKind::Local {
            if let Some(hash) = key.model_id.strip_prefix("sha256:") {
                if let Some(link) = self.unique_links.get(hash) {
                    return link.clone();
                }
            }
        }
        key.clone()
    }

    fn snapshot(
        &self,
        connection: &Connection,
        include_mature: bool,
    ) -> Result<ModelBookmarks, DataError> {
        let visible_catalog = |bookmark: &ModelBookmark| {
            bookmark.kind != BookmarkKind::Civitai
                || include_mature
                || self.maturity.get(&bookmark.key()) == Some(&Some(false))
        };
        let groups: BTreeSet<_> = self
            .records
            .iter()
            .map(|bookmark| self.group(&bookmark.key()))
            .collect();
        let local_states = self
            .imports
            .iter()
            .map(|(path, hash)| {
                let key = local_key(path, hash.as_deref())?;
                Ok(BookmarkLocalState {
                    source_path: path.clone(),
                    bookmarked: groups.contains(&self.group(&key)),
                })
            })
            .collect::<Result<Vec<_>, DataError>>()?;
        let links = self
            .unique_links
            .iter()
            .filter(|(_, key)| {
                key.kind != BookmarkKind::Civitai
                    || include_mature
                    || self.maturity.get(*key) == Some(&Some(false))
            })
            .map(|(hash, key)| BookmarkLink {
                sha256: hash.clone(),
                kind: key.kind,
                model_id: key.model_id.clone(),
            })
            .collect();
        let hidden_count = self
            .records
            .iter()
            .filter(|bookmark| !visible_catalog(bookmark))
            .count();
        let mut visible: Vec<_> = self
            .records
            .iter()
            .filter(|bookmark| visible_catalog(bookmark))
            .map(|bookmark| {
                let mut bookmark = bookmark.clone();
                if bookmark.kind == BookmarkKind::Civitai {
                    bookmark.mature = self.maturity.get(&bookmark.key()).copied().flatten();
                }
                bookmark
            })
            .collect();
        // Stable sort keeps the newest-bookmarked-first order from `read_bookmarks`.
        visible.sort_by_key(|bookmark| bookmark.kind == BookmarkKind::Local);
        let mut seen = BTreeSet::new();
        visible.retain(|bookmark| seen.insert(self.group(&bookmark.key())));
        let hashes = self
            .download_origins
            .iter()
            .map(|origin| origin.hash.as_str())
            .collect();
        let available = available_download_hashes(connection, &hashes)?;
        let downloaded_models: BTreeSet<_> = self
            .download_origins
            .iter()
            .filter(|origin| available.contains(&origin.hash))
            .map(|origin| origin.key.clone())
            .collect();
        let downloaded_pages = self
            .download_origins
            .iter()
            .map(|origin| &origin.key)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|key| {
                let mut page = page_bookmark(self, key);
                page.file_hashes = self.associated_local_hashes(key);
                page
            })
            .filter(visible_catalog)
            .collect();
        Ok(ModelBookmarks {
            bookmarks: visible,
            links,
            local_states,
            hidden_count,
            downloaded_pages,
            downloaded_models: downloaded_models
                .iter()
                .filter(|key| {
                    key.kind != BookmarkKind::Civitai
                        || include_mature
                        || self.maturity.get(*key) == Some(&Some(false))
                })
                .map(|key| DownloadedModel {
                    kind: key.kind,
                    model_id: key.model_id.clone(),
                })
                .collect(),
        })
    }
}

fn insert_bookmark(connection: &Connection, bookmark: &ModelBookmark) -> Result<(), DataError> {
    connection.execute(
        "INSERT OR IGNORE INTO model_bookmarks
         (kind, model_id, display_name, creator, architecture, source_path, mature)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            bookmark.kind.as_str(),
            bookmark.model_id,
            bookmark.display_name,
            bookmark.creator,
            bookmark.architecture,
            bookmark.source_path,
            bookmark.mature
        ],
    )?;
    Ok(())
}

fn page_bookmark(state: &BookmarkState, key: &BookmarkKey) -> ModelBookmark {
    state
        .records
        .iter()
        .find(|record| record.key() == *key)
        .cloned()
        .unwrap_or_else(|| ModelBookmark {
            kind: key.kind,
            model_id: key.model_id.clone(),
            display_name: if key.kind == BookmarkKind::Civitai {
                format!("CivitAI model {}", key.model_id)
            } else {
                key.model_id.clone()
            },
            creator: (key.kind == BookmarkKind::HuggingFace)
                .then(|| key.model_id.split('/').next().unwrap_or("").to_owned()),
            architecture: None,
            source_path: None,
            mature: state.maturity.get(key).copied().flatten(),
            file_hashes: Vec::new(),
        })
}

fn sync_download_bookmarks(connection: &Connection) -> Result<(), DataError> {
    let state = read_state(connection)?;
    for origin in &state.download_origins {
        let fresh = connection.execute(
            "INSERT OR IGNORE INTO bookmark_download_events (event_id) VALUES (?1)",
            [&origin.event],
        )? > 0;
        if fresh {
            insert_bookmark(connection, &page_bookmark(&state, &origin.key))?;
        }
    }
    Ok(())
}

pub(crate) fn migrate_model_page_bookmarks(connection: &Connection) -> Result<(), DataError> {
    let state = read_state(connection)?;
    connection.execute_batch(
        "CREATE TABLE model_bookmarks_v13 (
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
            CHECK (kind = 'civitai' OR mature IS NULL),
            CHECK ((kind = 'local' AND source_path IS NOT NULL)
                OR (kind != 'local' AND source_path IS NULL))
        );
        INSERT INTO model_bookmarks_v13 SELECT * FROM model_bookmarks WHERE kind != 'local';
        DROP TABLE model_bookmarks;
        ALTER TABLE model_bookmarks_v13 RENAME TO model_bookmarks;
        CREATE TABLE IF NOT EXISTS bookmark_download_events (event_id TEXT PRIMARY KEY NOT NULL);",
    )?;
    for record in state
        .records
        .iter()
        .filter(|record| record.kind == BookmarkKind::Local)
    {
        let key = state.group(&record.key());
        if key.kind.is_catalog() {
            insert_bookmark(connection, &page_bookmark(&state, &key))?;
        }
    }
    Ok(())
}

impl Registry {
    pub fn bookmark_downloaded_model(
        &self,
        bookmark: &ModelBookmark,
        event: &str,
    ) -> Result<(), DataError> {
        let mut bookmark = bookmark.normalized()?;
        if !bookmark.kind.is_catalog() || event.is_empty() {
            return Err(DataError::new(
                "A downloaded bookmark requires a model page and download event.",
            ));
        }
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if known_mature(&transaction, &bookmark.key())? {
            bookmark.mature = Some(true);
        }
        record_catalog_files(&transaction, &bookmark, false)?;
        let fresh = transaction.execute(
            "INSERT OR IGNORE INTO bookmark_download_events (event_id) VALUES (?1)",
            [event],
        )? > 0;
        if fresh {
            insert_bookmark(&transaction, &bookmark)?;
        }
        sync_download_bookmarks(&transaction)?;
        transaction.commit()?;
        Ok(())
    }

    /// Reserves an ordering token before a catalog request starts.
    pub fn begin_catalog_observation(&self) -> Result<i64, DataError> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sequence = next_observation(&transaction)?;
        transaction.commit()?;
        Ok(sequence)
    }

    pub fn is_known_mature_civitai_model(&self, model_id: u64) -> Result<bool, DataError> {
        let id = model_id.to_string();
        if !valid_civitai_id(&id) {
            return Err(DataError::new("The CivitAI model ID is invalid."));
        }
        known_mature(
            &self.connection()?,
            &BookmarkKey::new(BookmarkKind::Civitai, id),
        )
    }

    pub fn list_model_bookmarks(&self) -> Result<ModelBookmarks, DataError> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        sync_download_bookmarks(&transaction)?;
        let include_mature = settings_from_connection(&transaction)?.show_mature_catalog_results;
        let snapshot = read_state(&transaction)?.snapshot(&transaction, include_mature)?;
        transaction.commit()?;
        Ok(snapshot)
    }

    pub fn set_model_bookmark(
        &self,
        bookmark: &ModelBookmark,
        bookmarked: bool,
    ) -> Result<ModelBookmarks, DataError> {
        let bookmark = bookmark.normalized()?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        sync_download_bookmarks(&transaction)?;
        let include_mature = settings_from_connection(&transaction)?.show_mature_catalog_results;
        let key = bookmark.key();
        if bookmarked
            && bookmark.kind == BookmarkKind::Civitai
            && !include_mature
            && (bookmark.mature != Some(false) || known_mature(&transaction, &key)?)
        {
            return Err(DataError::new(
                "This model is hidden by the mature catalog setting.",
            ));
        }
        if bookmarked && bookmark.kind == BookmarkKind::Local {
            let path = bookmark
                .source_path
                .as_deref()
                .expect("validated local path");
            let registered: Option<Option<String>> = transaction
                .query_row(
                    "SELECT sha256 FROM local_imports WHERE source_path = ?1",
                    [path],
                    |row| row.get(0),
                )
                .optional()?;
            let registered = registered
                .ok_or_else(|| DataError::new("This file is no longer registered in My models."))?;
            if local_key(path, registered.as_deref())? != key {
                return Err(DataError::new(
                    "This local file changed. Refresh My models and retry.",
                ));
            }
        }
        if bookmark.kind.is_catalog() {
            let sequence = next_observation(&transaction)?;
            record_observation(&transaction, &key, sequence)?;
        }
        if bookmark.kind == BookmarkKind::Civitai && bookmark.mature == Some(true) {
            transaction.execute(
                "UPDATE model_bookmarks SET mature = 1 WHERE kind = ?1 AND model_id = ?2",
                params![bookmark.kind.as_str(), bookmark.model_id],
            )?;
        }
        record_catalog_files(&transaction, &bookmark, false)?;
        let state = read_state(&transaction)?;
        let group = state.group(&key);
        if bookmarked {
            if !state
                .records
                .iter()
                .any(|existing| state.group(&existing.key()) == group)
            {
                transaction.execute(
                    "INSERT INTO model_bookmarks
                     (kind, model_id, display_name, creator, architecture, source_path, mature)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        bookmark.kind.as_str(),
                        bookmark.model_id,
                        bookmark.display_name,
                        bookmark.creator,
                        bookmark.architecture,
                        bookmark.source_path,
                        bookmark.mature.map(i64::from)
                    ],
                )?;
            }
        } else {
            for existing in &state.records {
                if state.group(&existing.key()) == group {
                    transaction.execute(
                        "DELETE FROM model_bookmarks WHERE kind = ?1 AND model_id = ?2",
                        params![existing.kind.as_str(), existing.model_id],
                    )?;
                }
            }
        }
        let snapshot = read_state(&transaction)?.snapshot(&transaction, include_mature)?;
        transaction.commit()?;
        Ok(snapshot)
    }

    pub fn observe_catalog_models(
        &self,
        sequence: i64,
        models: &[ModelBookmark],
    ) -> Result<(), DataError> {
        if models.len() > 64 {
            return Err(DataError::new(
                "Too many catalog models to check for bookmarks.",
            ));
        }
        let models = models
            .iter()
            .map(ModelBookmark::normalized)
            .collect::<Result<Vec<_>, _>>()?;
        if models.iter().any(|model| !model.kind.is_catalog()) {
            return Err(DataError::new(
                "Bookmark observations require catalog models.",
            ));
        }
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let last_sequence: i64 = transaction.query_row(
            "SELECT sequence FROM bookmark_observation_clock WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        if sequence <= 0 || sequence > last_sequence {
            return Err(DataError::new("The catalog observation token is invalid."));
        }
        let mut previous_state = None;
        for model in &models {
            let saved: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM model_bookmarks WHERE kind = ?1 AND model_id = ?2)",
                params![model.kind.as_str(), model.model_id],
                |row| row.get(0),
            )?;
            let mut matching_local = false;
            for hash in &model.file_hashes {
                matching_local = transaction.query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM local_imports WHERE sha256 = ?1
                        UNION ALL
                        SELECT 1 FROM model_bookmarks WHERE kind = 'local' AND model_id = ?2
                    )",
                    params![hash, format!("sha256:{hash}")],
                    |row| row.get(0),
                )?;
                if matching_local {
                    break;
                }
            }
            let previous_hashes = if !saved && !matching_local {
                if previous_state.is_none() {
                    previous_state = Some(read_state(&transaction)?);
                }
                previous_state
                    .as_ref()
                    .expect("previous bookmark state was loaded")
                    .associated_local_hashes(&model.key())
            } else {
                Vec::new()
            };
            if !saved && !matching_local && previous_hashes.is_empty() {
                continue;
            }
            if !record_observation(&transaction, &model.key(), sequence)? {
                continue;
            }
            if previous_hashes.is_empty() {
                record_catalog_files(&transaction, model, true)?;
            } else {
                let mut evidence = model.clone();
                evidence.file_hashes.extend(previous_hashes);
                record_catalog_files(&transaction, &evidence, true)?;
            }
            transaction.execute(
                "UPDATE model_bookmarks
                 SET display_name = ?3, creator = COALESCE(?4, creator),
                     architecture = COALESCE(?5, architecture), mature = ?6,
                     updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                 WHERE kind = ?1 AND model_id = ?2",
                params![
                    model.kind.as_str(),
                    model.model_id,
                    model.display_name,
                    model.creator,
                    model.architecture,
                    model.mature.map(i64::from)
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DownloadJobKind, DownloadJobStatus, LocalImportRecord, UserSettings};
    use std::fs;
    use std::sync::{Arc, Barrier};
    use std::thread;

    fn catalog(kind: BookmarkKind, id: &str, hash: &str, mature: Option<bool>) -> ModelBookmark {
        ModelBookmark {
            kind,
            model_id: id.to_owned(),
            display_name: format!("Model {id}"),
            creator: Some("creator".to_owned()),
            architecture: Some("SD 1.5".to_owned()),
            source_path: None,
            mature,
            file_hashes: vec![hash.to_owned()],
        }
    }

    fn local(path: &str, hash: Option<&str>) -> ModelBookmark {
        ModelBookmark {
            kind: BookmarkKind::Local,
            model_id: local_key(path, hash).unwrap().model_id,
            display_name: path.rsplit('/').next().unwrap().to_owned(),
            creator: None,
            architecture: None,
            source_path: Some(path.to_owned()),
            mature: None,
            file_hashes: Vec::new(),
        }
    }

    fn register(registry: &Registry, path: &str, hash: Option<&str>) {
        registry
            .register_local_import(&LocalImportRecord {
                display_name: path.rsplit('/').next().unwrap().to_owned(),
                architecture: None,
                status: if hash.is_some() {
                    "detected"
                } else {
                    "ambiguous"
                }
                .to_owned(),
                source_path: path.to_owned(),
                sha256: hash.map(str::to_owned),
                format: None,
                size_bytes: 10,
                detection_json: "{}".to_owned(),
                relative_path: None,
                role: None,
                confident: false,
            })
            .unwrap();
    }

    fn observe(registry: &Registry, models: &[ModelBookmark]) {
        let sequence = registry.begin_catalog_observation().unwrap();
        registry.observe_catalog_models(sequence, models).unwrap();
    }

    #[test]
    fn bookmarks_survive_reopen_and_unbookmarking_never_removes_registered_files() {
        let directory = crate::tests::temp_dir();
        let path = directory.join("registry.sqlite3");
        let registry = Registry::open(&path).unwrap();
        let hash = "a".repeat(64);
        register(&registry, "/models/example.safetensors", Some(&hash));
        let bookmark = local("/models/example.safetensors", Some(&hash));
        registry.set_model_bookmark(&bookmark, true).unwrap();
        registry.set_model_bookmark(&bookmark, true).unwrap();
        drop(registry);

        let reopened = Registry::open(&path).unwrap();
        let snapshot = reopened.list_model_bookmarks().unwrap();
        assert_eq!(snapshot.bookmarks, vec![bookmark.clone()]);
        assert!(snapshot.local_states[0].bookmarked);
        reopened.set_model_bookmark(&bookmark, false).unwrap();
        assert!(reopened
            .list_model_bookmarks()
            .unwrap()
            .bookmarks
            .is_empty());
        assert_eq!(reopened.list_local_imports().unwrap().len(), 1);
        drop(reopened);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn bookmarks_order_by_bookmark_time_not_name_or_catalog_updates() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let first = catalog(
            BookmarkKind::HuggingFace,
            "owner/zulu",
            &"a".repeat(64),
            None,
        );
        let second = catalog(
            BookmarkKind::HuggingFace,
            "owner/alpha",
            &"b".repeat(64),
            None,
        );
        registry.set_model_bookmark(&first, true).unwrap();
        registry.set_model_bookmark(&second, true).unwrap();

        registry
            .connection()
            .unwrap()
            .execute(
                "UPDATE model_bookmarks SET created_at = '2001-01-01T00:00:00.000Z'",
                [],
            )
            .unwrap();
        let bookmark_ids = || {
            registry
                .list_model_bookmarks()
                .unwrap()
                .bookmarks
                .into_iter()
                .map(|bookmark| bookmark.model_id)
                .collect::<Vec<_>>()
        };
        assert_eq!(bookmark_ids(), vec!["owner/alpha", "owner/zulu"]);

        registry
            .connection()
            .unwrap()
            .execute(
                "UPDATE model_bookmarks SET created_at = '2000-01-01T00:00:00.000Z'
                 WHERE model_id = ?1",
                ["owner/alpha"],
            )
            .unwrap();
        assert_eq!(bookmark_ids(), vec!["owner/zulu", "owner/alpha"]);

        let mut refreshed = second.clone();
        refreshed.display_name = "Updated catalog title".to_owned();
        observe(&registry, &[refreshed]);
        assert_eq!(bookmark_ids(), vec!["owner/zulu", "owner/alpha"]);

        registry.set_model_bookmark(&second, false).unwrap();
        registry.set_model_bookmark(&second, true).unwrap();
        assert_eq!(bookmark_ids(), vec!["owner/alpha", "owner/zulu"]);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn unique_model_evidence_synchronizes_local_and_catalog_toggles() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let hash = "b".repeat(64);
        register(&registry, "/models/copy.safetensors", Some(&hash));
        let local = local("/models/copy.safetensors", Some(&hash));
        let remote = catalog(BookmarkKind::HuggingFace, "owner/model", &hash, None);
        registry.set_model_bookmark(&local, true).unwrap();
        observe(&registry, std::slice::from_ref(&remote));
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert_eq!(snapshot.links[0].model_id, "owner/model");
        assert!(snapshot.local_states[0].bookmarked);
        registry.set_model_bookmark(&remote, false).unwrap();
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert!(snapshot.bookmarks.is_empty());
        assert!(!snapshot.local_states[0].bookmarked);
        registry.set_model_bookmark(&remote, true).unwrap();
        assert!(registry.list_model_bookmarks().unwrap().local_states[0].bookmarked);
        registry.set_model_bookmark(&local, false).unwrap();
        assert!(registry
            .list_model_bookmarks()
            .unwrap()
            .bookmarks
            .is_empty());
        assert_eq!(registry.list_local_imports().unwrap().len(), 1);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn ambiguous_cross_provider_matches_remain_independent() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let hash = "c".repeat(64);
        register(&registry, "/models/shared.safetensors", Some(&hash));
        let local = local("/models/shared.safetensors", Some(&hash));
        let hf = catalog(BookmarkKind::HuggingFace, "owner/model", &hash, None);
        let civitai = catalog(BookmarkKind::Civitai, "42", &hash, Some(false));
        observe(&registry, &[hf.clone(), civitai]);
        registry.set_model_bookmark(&hf, true).unwrap();
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert!(snapshot.links.is_empty());
        assert!(!snapshot.local_states[0].bookmarked);
        registry.set_model_bookmark(&local, true).unwrap();
        registry.set_model_bookmark(&local, false).unwrap();
        assert_eq!(
            registry.list_model_bookmarks().unwrap().bookmarks,
            vec![ModelBookmark {
                file_hashes: Vec::new(),
                ..hf
            }]
        );
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn mature_bookmarks_stay_saved_but_hidden_and_cannot_expose_catalog_links() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let hash = "d".repeat(64);
        register(&registry, "/models/local.safetensors", Some(&hash));
        let local = local("/models/local.safetensors", Some(&hash));
        let safe = catalog(BookmarkKind::Civitai, "99", &hash, Some(false));
        registry.set_model_bookmark(&safe, true).unwrap();
        let mature = ModelBookmark {
            mature: Some(true),
            ..safe.clone()
        };
        observe(&registry, std::slice::from_ref(&mature));
        let hidden = registry.list_model_bookmarks().unwrap();
        assert!(hidden.bookmarks.is_empty());
        assert!(hidden.links.is_empty());
        assert_eq!(hidden.hidden_count, 1);
        assert!(hidden.local_states[0].bookmarked);
        assert!(registry.set_model_bookmark(&safe, true).is_err());
        registry
            .set_settings(&UserSettings {
                show_mature_catalog_results: true,
                ..UserSettings::default()
            })
            .unwrap();
        assert_eq!(
            registry.list_model_bookmarks().unwrap().bookmarks[0].mature,
            Some(true)
        );
        registry.set_settings(&UserSettings::default()).unwrap();
        registry.set_model_bookmark(&local, false).unwrap();
        assert_eq!(registry.list_model_bookmarks().unwrap().hidden_count, 0);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn failed_writes_roll_back_bookmarks_and_matching_evidence() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        registry
            .connection()
            .unwrap()
            .execute_batch(
                "CREATE TRIGGER reject_bookmark BEFORE INSERT ON model_bookmarks
                 BEGIN SELECT RAISE(FAIL, 'test write failure'); END;",
            )
            .unwrap();
        let remote = catalog(
            BookmarkKind::HuggingFace,
            "owner/model",
            &"e".repeat(64),
            None,
        );
        assert!(registry.set_model_bookmark(&remote, true).is_err());
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert!(snapshot.bookmarks.is_empty());
        assert!(snapshot.links.is_empty());
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn rejects_invalid_ids_and_keeps_unhashed_local_paths_distinct() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        register(&registry, "/models/one.safetensors", None);
        register(&registry, "/models/two.safetensors", None);
        let first = local("/models/one.safetensors", None);
        registry.set_model_bookmark(&first, true).unwrap();
        let states = registry.list_model_bookmarks().unwrap().local_states;
        assert!(states[0].bookmarked);
        assert!(!states[1].bookmarked);
        let invalid = catalog(BookmarkKind::Civitai, "0", &"f".repeat(64), Some(false));
        assert!(registry.set_model_bookmark(&invalid, true).is_err());
        let invalid = catalog(
            BookmarkKind::HuggingFace,
            "owner/../model",
            &"f".repeat(64),
            None,
        );
        assert!(registry.set_model_bookmark(&invalid, true).is_err());
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn completed_download_provenance_links_a_local_file_after_reopen() {
        let directory = crate::tests::temp_dir();
        let path = directory.join("registry.sqlite3");
        let registry = Registry::open(&path).unwrap();
        let hash = "1".repeat(64);
        register(&registry, "/models/downloaded.safetensors", Some(&hash));
        let payload = serde_json::json!({
            "kind": "hugging_face_file",
            "repoId": "owner/downloaded",
            "filePath": "model.safetensors",
            "revision": "b".repeat(40),
            "sha256": hash,
        });
        let job = registry
            .enqueue_download_job(
                "model.safetensors",
                DownloadJobKind::HuggingFaceFile,
                &payload.to_string(),
            )
            .unwrap();
        assert!(registry.list_model_bookmarks().unwrap().links.is_empty());
        registry
            .set_download_job_progress(&job.id, DownloadJobStatus::Completed, 10, Some(10), None)
            .unwrap();
        let remote = catalog(BookmarkKind::HuggingFace, "owner/downloaded", &hash, None);
        registry.set_model_bookmark(&remote, true).unwrap();
        drop(registry);

        let reopened = Registry::open(&path).unwrap();
        let snapshot = reopened.list_model_bookmarks().unwrap();
        assert_eq!(snapshot.links[0].model_id, "owner/downloaded");
        assert!(snapshot.local_states[0].bookmarked);
        reopened
            .set_model_bookmark(&local("/models/downloaded.safetensors", Some(&hash)), false)
            .unwrap();
        assert!(reopened
            .list_model_bookmarks()
            .unwrap()
            .bookmarks
            .is_empty());
        drop(reopened);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn downloaded_pages_keep_shared_local_hashes_without_claiming_an_exclusive_origin() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let checkpoint = "a".repeat(64);
        let encoder = "b".repeat(64);
        register(
            &registry,
            "/models/checkpoint.safetensors",
            Some(&checkpoint),
        );
        register(&registry, "/models/clip-l.safetensors", Some(&encoder));
        for (repo, hash) in [("owner/sdxl", &checkpoint), ("owner/flux", &encoder)] {
            let payload = serde_json::json!({
                "kind": "hugging_face_file", "repoId": repo, "filePath": "model.safetensors",
                "revision": "c".repeat(40), "sha256": hash,
            });
            let job = registry
                .enqueue_download_job(
                    "model.safetensors",
                    DownloadJobKind::HuggingFaceFile,
                    &payload.to_string(),
                )
                .unwrap();
            registry
                .set_download_job_progress(
                    &job.id,
                    DownloadJobStatus::Completed,
                    10,
                    Some(10),
                    None,
                )
                .unwrap();
        }
        let mut sdxl = catalog(BookmarkKind::HuggingFace, "owner/sdxl", &checkpoint, None);
        sdxl.file_hashes.push(encoder.clone());
        observe(&registry, &[sdxl]);
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert!(!snapshot.links.iter().any(|link| link.sha256 == encoder));
        let page = snapshot
            .downloaded_pages
            .iter()
            .find(|page| page.model_id == "owner/sdxl")
            .unwrap();
        assert_eq!(page.file_hashes, vec![checkpoint, encoder]);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn completed_downloads_bookmark_pages_once_and_allow_unstar_until_a_new_download() {
        let directory = crate::tests::temp_dir();
        let path = directory.join("registry.sqlite3");
        let registry = Registry::open(&path).unwrap();
        let file = directory.join("downloaded.safetensors");
        fs::write(&file, b"downloaded").unwrap();
        let hash = "1".repeat(64);
        register(&registry, file.to_str().unwrap(), Some(&hash));
        let payload = serde_json::json!({
            "kind": "hugging_face_file",
            "repoId": "owner/downloaded",
            "filePath": "model.safetensors",
            "revision": "b".repeat(40),
            "sha256": hash,
        });
        let job = registry
            .enqueue_download_job(
                "model.safetensors",
                DownloadJobKind::HuggingFaceFile,
                &payload.to_string(),
            )
            .unwrap();
        assert!(registry
            .list_model_bookmarks()
            .unwrap()
            .bookmarks
            .is_empty());
        registry
            .set_download_job_progress(&job.id, DownloadJobStatus::Completed, 10, Some(10), None)
            .unwrap();
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert_eq!(snapshot.bookmarks.len(), 1);
        assert_eq!(snapshot.bookmarks[0].model_id, "owner/downloaded");
        let json = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(json["downloadedModels"][0]["modelId"], "owner/downloaded");
        registry
            .set_model_bookmark(&snapshot.bookmarks[0], false)
            .unwrap();
        drop(registry);
        let registry = Registry::open(&path).unwrap();
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert!(snapshot.bookmarks.is_empty());
        let json = serde_json::to_value(snapshot).unwrap();
        assert_eq!(json["downloadedPages"][0]["modelId"], "owner/downloaded");
        let job = registry
            .enqueue_download_job(
                "model.safetensors",
                DownloadJobKind::HuggingFaceFile,
                &payload.to_string(),
            )
            .unwrap();
        registry
            .set_download_job_progress(&job.id, DownloadJobStatus::Completed, 10, Some(10), None)
            .unwrap();
        assert_eq!(registry.list_model_bookmarks().unwrap().bookmarks.len(), 1);
        fs::remove_file(file).unwrap();
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert_eq!(snapshot.bookmarks.len(), 1);
        assert_eq!(
            serde_json::to_value(&snapshot).unwrap()["downloadedPages"][0]["modelId"],
            "owner/downloaded"
        );
        assert_eq!(
            serde_json::to_value(snapshot).unwrap()["downloadedModels"],
            serde_json::json!([])
        );
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn civitai_download_provenance_stays_private_until_its_rating_is_known() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let hash = "5".repeat(64);
        register(&registry, "/models/civitai.safetensors", Some(&hash));
        let payload = serde_json::json!({
            "kind": "civitai_file",
            "modelId": 222,
            "versionId": 333,
            "fileId": 444,
            "fileName": "model.safetensors",
            "sha256": hash,
        });
        let job = registry
            .enqueue_download_job(
                "model.safetensors",
                DownloadJobKind::CivitaiFile,
                &payload.to_string(),
            )
            .unwrap();
        registry
            .set_download_job_progress(&job.id, DownloadJobStatus::Completed, 10, Some(10), None)
            .unwrap();
        let local = local("/models/civitai.safetensors", Some(&hash));
        registry.set_model_bookmark(&local, true).unwrap();
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert!(snapshot.local_states[0].bookmarked);
        assert!(snapshot.links.is_empty());
        assert!(snapshot.bookmarks.is_empty());
        assert!(snapshot.downloaded_pages.is_empty());
        assert_eq!(snapshot.hidden_count, 1);

        let remote = catalog(BookmarkKind::Civitai, "222", &hash, Some(false));
        observe(&registry, std::slice::from_ref(&remote));
        assert_eq!(
            registry.list_model_bookmarks().unwrap().links[0].model_id,
            "222"
        );
        registry.set_model_bookmark(&remote, false).unwrap();
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert!(snapshot.bookmarks.is_empty());
        assert_eq!(snapshot.downloaded_pages[0].model_id, "222");
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn v12_file_bookmarks_migrate_only_to_unambiguous_model_pages() {
        let directory = crate::tests::temp_dir();
        let path = directory.join("registry.sqlite3");
        let registry = Registry::open(&path).unwrap();
        let hash = "7".repeat(64);
        register(&registry, "/models/linked.safetensors", Some(&hash));
        register(&registry, "/models/unlinked.safetensors", None);
        registry
            .set_model_bookmark(&local("/models/linked.safetensors", Some(&hash)), true)
            .unwrap();
        registry
            .set_model_bookmark(&local("/models/unlinked.safetensors", None), true)
            .unwrap();
        observe(
            &registry,
            &[catalog(
                BookmarkKind::HuggingFace,
                "owner/model",
                &hash,
                None,
            )],
        );
        registry
            .connection()
            .unwrap()
            .execute_batch("DROP TABLE gallery_lora_metadata; DROP TABLE gallery_images; DROP TABLE gallery_index_state; DROP TABLE gallery_pending_outputs; DROP TABLE bookmark_download_events; PRAGMA user_version = 12;")
            .unwrap();
        drop(registry);
        let registry = Registry::open(&path).unwrap();
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert_eq!(snapshot.bookmarks.len(), 1);
        assert_eq!(snapshot.bookmarks[0].kind, BookmarkKind::HuggingFace);
        assert_eq!(snapshot.bookmarks[0].model_id, "owner/model");
        assert_eq!(registry.list_local_imports().unwrap().len(), 2);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_new_mature_flag_hides_an_existing_bookmark_even_without_file_hashes() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        registry
            .set_settings(&UserSettings {
                show_mature_catalog_results: true,
                ..UserSettings::default()
            })
            .unwrap();
        let mut safe = catalog(BookmarkKind::Civitai, "123", &"2".repeat(64), Some(false));
        safe.file_hashes.clear();
        registry.set_model_bookmark(&safe, true).unwrap();
        let mature = ModelBookmark {
            mature: Some(true),
            ..safe
        };
        registry.set_model_bookmark(&mature, true).unwrap();
        registry.set_settings(&UserSettings::default()).unwrap();
        let snapshot = registry.list_model_bookmarks().unwrap();
        assert!(snapshot.bookmarks.is_empty());
        assert_eq!(snapshot.hidden_count, 1);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn maturity_refresh_uses_previous_local_match_when_the_latest_model_has_no_hashes() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let hash = "8".repeat(64);
        register(&registry, "/models/previous.safetensors", Some(&hash));
        registry
            .set_model_bookmark(&local("/models/previous.safetensors", Some(&hash)), true)
            .unwrap();
        let safe = catalog(BookmarkKind::Civitai, "777", &hash, Some(false));
        observe(&registry, std::slice::from_ref(&safe));
        assert_eq!(registry.list_model_bookmarks().unwrap().links.len(), 1);
        let mature = ModelBookmark {
            mature: Some(true),
            file_hashes: Vec::new(),
            ..safe
        };
        observe(&registry, &[mature]);
        assert!(registry.is_known_mature_civitai_model(777).unwrap());
        assert!(registry.list_model_bookmarks().unwrap().links.is_empty());
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn maturity_refresh_uses_completed_download_provenance_without_current_hashes() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let hash = "9".repeat(64);
        register(&registry, "/models/download.safetensors", Some(&hash));
        registry
            .set_model_bookmark(&local("/models/download.safetensors", Some(&hash)), true)
            .unwrap();
        let payload = serde_json::json!({
            "kind": "civitai_file",
            "modelId": 888,
            "versionId": 333,
            "fileId": 444,
            "fileName": "model.safetensors",
            "sha256": hash,
        });
        let job = registry
            .enqueue_download_job(
                "model.safetensors",
                DownloadJobKind::CivitaiFile,
                &payload.to_string(),
            )
            .unwrap();
        registry
            .set_download_job_progress(&job.id, DownloadJobStatus::Completed, 10, Some(10), None)
            .unwrap();
        let mature = ModelBookmark {
            file_hashes: Vec::new(),
            ..catalog(BookmarkKind::Civitai, "888", &hash, Some(true))
        };
        observe(&registry, &[mature]);
        assert!(registry.is_known_mature_civitai_model(888).unwrap());
        assert!(registry.list_model_bookmarks().unwrap().links.is_empty());
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn concurrent_repeated_bookmark_writes_are_idempotent() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let bookmark = catalog(
            BookmarkKind::HuggingFace,
            "owner/concurrent",
            &"3".repeat(64),
            None,
        );
        let barrier = Arc::new(Barrier::new(8));
        thread::scope(|scope| {
            for _ in 0..8 {
                let registry = registry.clone();
                let bookmark = bookmark.clone();
                let barrier = Arc::clone(&barrier);
                scope.spawn(move || {
                    barrier.wait();
                    registry.set_model_bookmark(&bookmark, true).unwrap();
                });
            }
        });
        assert_eq!(registry.list_model_bookmarks().unwrap().bookmarks.len(), 1);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn older_catalog_responses_cannot_replace_newer_mature_observations() {
        let directory = crate::tests::temp_dir();
        let registry = Registry::open(directory.join("registry.sqlite3")).unwrap();
        let safe = catalog(BookmarkKind::Civitai, "1234", &"4".repeat(64), Some(false));
        registry.set_model_bookmark(&safe, true).unwrap();
        let older = registry.begin_catalog_observation().unwrap();
        let newer = registry.begin_catalog_observation().unwrap();
        let mature = ModelBookmark {
            mature: Some(true),
            ..safe.clone()
        };
        registry
            .observe_catalog_models(newer, std::slice::from_ref(&mature))
            .unwrap();
        registry
            .observe_catalog_models(older, std::slice::from_ref(&safe))
            .unwrap();
        assert!(registry.is_known_mature_civitai_model(1234).unwrap());
        assert_eq!(registry.list_model_bookmarks().unwrap().hidden_count, 1);

        let current = registry.begin_catalog_observation().unwrap();
        registry
            .observe_catalog_models(current, std::slice::from_ref(&safe))
            .unwrap();
        assert!(!registry.is_known_mature_civitai_model(1234).unwrap());
        assert_eq!(registry.list_model_bookmarks().unwrap().bookmarks.len(), 1);
        drop(registry);
        fs::remove_dir_all(directory).unwrap();
    }
}
