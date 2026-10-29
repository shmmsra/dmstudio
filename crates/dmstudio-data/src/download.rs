use super::{AppDataPaths, DataError, Registry};
use fs2::available_space;
use reqwest::blocking::{Client, Response};
use reqwest::header::{
    ACCEPT_ENCODING, ACCEPT_RANGES, CONTENT_LENGTH, CONTENT_RANGE, ETAG, IF_RANGE, LAST_MODIFIED,
    RANGE,
};
use reqwest::{StatusCode, Url};
use rusqlite::TransactionBehavior;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const CHUNK_SIZE: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
/// Metadata and integrity expectations for one declared downloadable component.
pub struct DownloadSpec {
    /// HTTP(S) source URL. Credentials in the URL are not accepted.
    pub source_uri: String,
    /// Catalog or source category recorded as provenance.
    pub source_type: String,
    /// Source revision recorded as provenance.
    pub revision: Option<String>,
    /// Source-declared license; it is not independently verified.
    pub license: Option<String>,
    /// Optional source-declared SHA-256 checksum.
    pub expected_sha256: Option<String>,
    /// Optional file format hint for the registry.
    pub format: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Progress for the current phase, including bytes already present on resume.
pub struct DownloadProgress {
    pub phase: DownloadPhase,
    /// Bytes transferred or checked in the current phase.
    pub received_bytes: u64,
    /// Expected complete size when the server provides it.
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DownloadPhase {
    Downloading,
    Verifying,
    Saving,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
/// A verified component in the content-addressed store.
pub struct StoredComponent {
    /// SHA-256 of the stored bytes.
    pub sha256: String,
    /// Size of the stored file in bytes.
    pub size_bytes: u64,
    /// Absolute path to the component file.
    pub path: PathBuf,
}

#[derive(Debug, Clone)]
/// Local HTTP(S) downloader and content-addressed component store.
pub struct ComponentStore {
    root: PathBuf,
    staging: PathBuf,
    registry: Registry,
    client: Client,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PartialMetadata {
    source_uri: String,
    expected_sha256: Option<String>,
    etag: Option<String>,
    last_modified: Option<String>,
    total_bytes: Option<u64>,
}

struct ResumeContext<'a> {
    metadata: Option<&'a PartialMetadata>,
    offset: u64,
    url: &'a Url,
    partial_path: &'a Path,
    metadata_path: &'a Path,
}

impl ComponentStore {
    /// Opens or creates the component store under the app-data directory.
    pub fn open(paths: &AppDataPaths, registry: Registry) -> Result<Self, DataError> {
        let root = paths.data_dir().join("components");
        let staging = paths.data_dir().join(".downloads");
        fs::create_dir_all(&root)?;
        fs::create_dir_all(&staging)?;
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60 * 60))
            .build()
            .map_err(|error| {
                DataError::new(format!("Cannot initialize download client: {error}"))
            })?;
        Ok(Self {
            root,
            staging,
            registry,
            client,
        })
    }

    /// Downloads, verifies, stores, and registers a component.
    ///
    /// Progress callbacks run on the calling thread. Run this method on a
    /// blocking worker rather than a UI or async event loop.
    pub fn download<F>(
        &self,
        spec: &DownloadSpec,
        mut progress: F,
    ) -> Result<StoredComponent, DataError>
    where
        F: FnMut(DownloadProgress),
    {
        let url = validate_source(spec)?;
        let expected_sha256 = spec
            .expected_sha256
            .as_deref()
            .map(normalize_sha256)
            .transpose()?;
        if spec.source_type.trim().is_empty() {
            return Err(DataError::new("Download source type must not be empty."));
        }

        let transfer_key = sha256_hex(
            format!(
                "{}\n{}",
                spec.source_uri,
                expected_sha256.as_deref().unwrap_or("")
            )
            .as_bytes(),
        );
        let partial_path = self.staging.join(format!("{transfer_key}.part"));
        let metadata_path = self.staging.join(format!("{transfer_key}.json"));
        let lock_path = self.staging.join(format!("{transfer_key}.lock"));
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .map_err(|error| DataError::new(format!("Cannot prepare download lock: {error}")))?;
        fs2::FileExt::lock_exclusive(&lock)
            .map_err(|error| DataError::new(format!("Cannot lock this download: {error}")))?;

        let previous = read_partial_metadata(
            &metadata_path,
            &partial_path,
            &spec.source_uri,
            expected_sha256.as_deref(),
        );
        let offset = previous
            .as_ref()
            .and_then(|_| fs::metadata(&partial_path).ok())
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        let resume_metadata = previous.clone().filter(|metadata| {
            offset > 0
                && (metadata.etag.is_some() || metadata.last_modified.is_some())
                && metadata.total_bytes.is_none_or(|total| offset <= total)
        });
        if resume_metadata.is_none() {
            remove_partial(&partial_path, &metadata_path)?;
        }
        let resume_offset = resume_metadata.as_ref().map(|_| offset).unwrap_or(0);
        if resume_metadata
            .as_ref()
            .is_some_and(|metadata| metadata.total_bytes == Some(resume_offset))
        {
            progress(DownloadProgress {
                phase: DownloadPhase::Downloading,
                received_bytes: resume_offset,
                total_bytes: Some(resume_offset),
            });
            return self.publish_component(
                &partial_path,
                &metadata_path,
                spec,
                expected_sha256.as_deref(),
                &mut progress,
            );
        }

        let mut request = self
            .client
            .get(url.clone())
            .header(ACCEPT_ENCODING, "identity");
        if let Some(metadata) = resume_metadata.as_ref() {
            request = request.header(RANGE, format!("bytes={resume_offset}-"));
            if let Some(etag) = metadata.etag.as_ref() {
                request = request.header(IF_RANGE, etag);
            } else if let Some(last_modified) = metadata.last_modified.as_ref() {
                request = request.header(IF_RANGE, last_modified);
            }
        }
        let response = request.send().map_err(|error| {
            DataError::new(format!("Download request failed: {}.", error.without_url()))
        })?;

        let (response, append, initial_bytes) = Self::prepare_response(
            response,
            ResumeContext {
                metadata: resume_metadata.as_ref(),
                offset: resume_offset,
                url: &url,
                partial_path: &partial_path,
                metadata_path: &metadata_path,
            },
        )?;

        let total_bytes = response_total_bytes(&response, initial_bytes);
        if let Some(total) = total_bytes {
            self.ensure_space(total.saturating_sub(initial_bytes))?;
        }
        progress(DownloadProgress {
            phase: DownloadPhase::Downloading,
            received_bytes: initial_bytes,
            total_bytes,
        });

        let metadata = PartialMetadata {
            source_uri: spec.source_uri.clone(),
            expected_sha256: expected_sha256.clone(),
            etag: response
                .headers()
                .get(ETAG)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
                .or_else(|| resume_metadata.as_ref().and_then(|meta| meta.etag.clone())),
            last_modified: response
                .headers()
                .get(LAST_MODIFIED)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned)
                .or_else(|| {
                    resume_metadata
                        .as_ref()
                        .and_then(|meta| meta.last_modified.clone())
                }),
            total_bytes,
        };
        let accepts_ranges = response
            .headers()
            .get(ACCEPT_RANGES)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.eq_ignore_ascii_case("bytes"))
            || response.status() == StatusCode::PARTIAL_CONTENT;
        let resumable = accepts_ranges
            && (metadata.etag.is_some() || metadata.last_modified.is_some())
            && total_bytes.is_some();
        if resumable {
            write_partial_metadata(&metadata_path, &metadata)?;
        }

        let mut file = if append {
            OpenOptions::new().append(true).open(&partial_path)
        } else {
            OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .open(&partial_path)
        }
        .map_err(|error| DataError::new(format!("Cannot prepare download file: {error}")))?;

        let mut response = response;
        let mut buffer = vec![0; CHUNK_SIZE];
        let mut received_bytes = initial_bytes;
        let mut body_error = None;
        loop {
            match response.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if total_bytes.is_none() {
                        self.ensure_space(read as u64)?;
                    }
                    if let Err(error) = file.write_all(&buffer[..read]) {
                        body_error = Some(format!(
                            "Cannot write downloaded data (check available disk space): {error}"
                        ));
                        break;
                    }
                    received_bytes = received_bytes.saturating_add(read as u64);
                    progress(DownloadProgress {
                        phase: DownloadPhase::Downloading,
                        received_bytes,
                        total_bytes,
                    });
                }
                Err(error) => {
                    body_error = Some(format!("Download was interrupted: {error}"));
                    break;
                }
            }
        }
        file.flush()
            .map_err(|error| DataError::new(format!("Cannot flush downloaded data: {error}")))?;
        drop(file);

        if body_error.is_none() && total_bytes.is_some_and(|total| received_bytes != total) {
            body_error = Some(format!(
                "Download ended after {received_bytes} of {} bytes.",
                total_bytes.unwrap_or_default()
            ));
        }
        if let Some(error) = body_error {
            if resumable {
                write_partial_metadata(&metadata_path, &metadata)?;
                return Err(DataError::new(format!(
                    "{error} The partial file was retained; retry to resume it."
                )));
            }
            remove_partial(&partial_path, &metadata_path)?;
            return Err(DataError::new(error));
        }

        self.publish_component(
            &partial_path,
            &metadata_path,
            spec,
            expected_sha256.as_deref(),
            &mut progress,
        )
    }

    fn prepare_response(
        response: Response,
        context: ResumeContext<'_>,
    ) -> Result<(Response, bool, u64), DataError> {
        if let Some(resume_metadata) = context.metadata {
            match response.status() {
                StatusCode::PARTIAL_CONTENT => {
                    let range = response
                        .headers()
                        .get(CONTENT_RANGE)
                        .and_then(|value| value.to_str().ok())
                        .ok_or_else(|| DataError::new("Resumed response omitted Content-Range."))?;
                    let parsed_range = parse_content_range(range);
                    if parsed_range.is_none_or(|(start, end, total)| {
                        start != context.offset
                            || end < start
                            || end >= total
                            || content_length(&response)
                                .is_some_and(|length| length != end - start + 1)
                            || resume_metadata
                                .total_bytes
                                .is_some_and(|expected_total| total != expected_total)
                    }) {
                        remove_partial(context.partial_path, context.metadata_path)?;
                        return Err(DataError::new(
                            "Resumed response did not start at the expected byte offset.",
                        ));
                    }
                    if validator_changed(&response, resume_metadata) {
                        remove_partial(context.partial_path, context.metadata_path)?;
                        return Err(DataError::new(
                            "Source changed while resuming; the partial file was discarded. Retry the download.",
                        ));
                    }
                    return Ok((response, true, context.offset));
                }
                StatusCode::OK => {
                    remove_partial(context.partial_path, context.metadata_path)?;
                    return Ok((response, false, 0));
                }
                StatusCode::RANGE_NOT_SATISFIABLE => {
                    remove_partial(context.partial_path, context.metadata_path)?;
                    return Err(DataError::new(
                        "The source rejected the saved byte range; the partial file was discarded. Retry the download.",
                    ));
                }
                _ => {}
            }
        } else if response.status() == StatusCode::PARTIAL_CONTENT {
            let range = response
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
                .and_then(parse_content_range);
            if range.is_none_or(|(start, end, total)| {
                start != 0
                    || end < start
                    || end >= total
                    || content_length(&response).is_some_and(|length| length != end - start + 1)
            }) {
                return Err(DataError::new(
                    "Download source returned an invalid partial response.",
                ));
            }
        }
        if !response.status().is_success() {
            if matches!(
                response.status(),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
            ) {
                return Err(DataError::new(
                    "Download source requires authorization or is gated; configure source credentials and retry.",
                ));
            }
            if response.status() == StatusCode::NOT_FOUND {
                return Err(DataError::new("Download source is unavailable (HTTP 404)."));
            }
            return Err(DataError::new(format!(
                "Download source returned HTTP {}.",
                response.status()
            )));
        }
        if response.url().scheme() != context.url.scheme() {
            return Err(DataError::new("Download redirect changed the URL scheme."));
        }
        Ok((response, false, 0))
    }

    fn ensure_space(&self, required_bytes: u64) -> Result<(), DataError> {
        let available = available_space(&self.staging).map_err(|error| {
            DataError::new(format!(
                "Cannot check free disk space before download: {error}"
            ))
        })?;
        if available < required_bytes {
            return Err(DataError::new(format!(
                "Insufficient disk space: need {required_bytes} bytes, have {available} bytes."
            )));
        }
        Ok(())
    }

    fn publish_component(
        &self,
        partial_path: &Path,
        metadata_path: &Path,
        spec: &DownloadSpec,
        expected_sha256: Option<&str>,
        progress: &mut impl FnMut(DownloadProgress),
    ) -> Result<StoredComponent, DataError> {
        let actual_sha256 = hash_file(partial_path, progress)?;
        if expected_sha256.is_some_and(|expected| expected != actual_sha256) {
            remove_partial(partial_path, metadata_path)?;
            return Err(DataError::new(format!(
                "SHA-256 verification failed: expected {}, received {}.",
                expected_sha256.unwrap_or_default(),
                actual_sha256
            )));
        }

        let size_bytes = fs::metadata(partial_path)
            .map_err(|error| DataError::new(format!("Cannot inspect downloaded file: {error}")))?
            .len();
        progress(DownloadProgress {
            phase: DownloadPhase::Saving,
            received_bytes: size_bytes,
            total_bytes: Some(size_bytes),
        });
        let component_path = self.object_path(&actual_sha256);
        let parent = component_path
            .parent()
            .ok_or_else(|| DataError::new("Component store path has no parent directory."))?;
        fs::create_dir_all(parent)?;
        match fs::hard_link(partial_path, &component_path) {
            Ok(()) => {}
            Err(error) if component_path.exists() => {
                if hash_file(&component_path, progress)? != actual_sha256 {
                    return Err(DataError::new(format!(
                        "Existing content-addressed file is corrupt: {}.",
                        component_path.display()
                    )));
                }
                let _ = error;
                progress(DownloadProgress {
                    phase: DownloadPhase::Saving,
                    received_bytes: size_bytes,
                    total_bytes: Some(size_bytes),
                });
            }
            Err(error) => {
                return Err(DataError::new(format!(
                    "Cannot atomically publish verified component: {error}"
                )));
            }
        }
        remove_partial(partial_path, metadata_path)?;
        let relative_path = component_path
            .strip_prefix(&self.root)
            .map_err(|error| DataError::new(format!("Invalid component store path: {error}")))?
            .to_string_lossy()
            .into_owned();
        self.registry.register_component(
            &actual_sha256,
            spec.format.as_deref(),
            size_bytes,
            &relative_path,
            spec,
            expected_sha256,
        )?;

        Ok(StoredComponent {
            sha256: actual_sha256,
            size_bytes,
            path: component_path,
        })
    }

    pub fn associate_recipe_component(
        &self,
        recipe_revision_id: &str,
        component: &StoredComponent,
        role: &str,
        compatibility_status: &str,
    ) -> Result<(), DataError> {
        self.registry.associate_recipe_component(
            recipe_revision_id,
            &component.sha256,
            role,
            compatibility_status,
        )
    }

    fn object_path(&self, sha256: &str) -> PathBuf {
        self.root.join("sha256").join(&sha256[..2]).join(sha256)
    }
}

impl Registry {
    fn register_component(
        &self,
        sha256: &str,
        format: Option<&str>,
        size_bytes: u64,
        relative_path: &str,
        spec: &DownloadSpec,
        expected_sha256: Option<&str>,
    ) -> Result<(), DataError> {
        let size_bytes = i64::try_from(size_bytes)
            .map_err(|_| DataError::new("Component is too large for the local registry."))?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        transaction.execute(
            "INSERT INTO components (id, sha256, format, size_bytes, relative_path, status) \
             VALUES (?1, ?1, ?2, ?3, ?4, 'available') \
             ON CONFLICT(sha256) DO UPDATE SET \
             format = COALESCE(excluded.format, components.format), \
             size_bytes = excluded.size_bytes, relative_path = excluded.relative_path, status = 'available'",
            (sha256, format, size_bytes, relative_path),
        )?;
        let component_id: String = transaction.query_row(
            "SELECT id FROM components WHERE sha256 = ?1",
            [sha256],
            |row| row.get(0),
        )?;
        let source_id = sha256_hex(
            format!(
                "{component_id}\n{}\n{}\n{}\n{}",
                spec.source_type,
                spec.source_uri,
                spec.revision.as_deref().unwrap_or(""),
                spec.license.as_deref().unwrap_or("")
            )
            .as_bytes(),
        );
        transaction.execute(
            "INSERT OR IGNORE INTO sources \
             (id, component_id, source_type, source_uri, revision, license, checksum_sha256) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            (
                source_id,
                component_id,
                spec.source_type.as_str(),
                spec.source_uri.as_str(),
                spec.revision.as_deref(),
                spec.license.as_deref(),
                expected_sha256,
            ),
        )?;
        transaction.commit()?;
        Ok(())
    }
}

fn validate_source(spec: &DownloadSpec) -> Result<Url, DataError> {
    let url = Url::parse(&spec.source_uri)
        .map_err(|error| DataError::new(format!("Invalid download URL: {error}")))?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(DataError::new(
            "Download sources must be HTTP(S) URLs without embedded credentials or fragments.",
        ));
    }
    if url.query_pairs().any(|(key, _)| {
        matches!(
            key.to_ascii_lowercase().as_str(),
            "token"
                | "access_token"
                | "auth"
                | "authorization"
                | "api_key"
                | "apikey"
                | "key"
                | "signature"
                | "sig"
                | "password"
                | "secret"
                | "credential"
                | "x-amz-credential"
                | "x-amz-security-token"
                | "x-amz-signature"
                | "x-goog-credential"
                | "x-goog-signature"
        )
    }) {
        return Err(DataError::new(
            "Download URLs must not contain credentials in query parameters.",
        ));
    }
    Ok(url)
}

fn normalize_sha256(value: &str) -> Result<String, DataError> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(DataError::new(
            "Expected SHA-256 must contain exactly 64 hexadecimal characters.",
        ));
    }
    Ok(value.to_ascii_lowercase())
}

fn read_partial_metadata(
    metadata_path: &Path,
    partial_path: &Path,
    source_uri: &str,
    expected_sha256: Option<&str>,
) -> Option<PartialMetadata> {
    let metadata = fs::read(metadata_path)
        .ok()
        .and_then(|contents| serde_json::from_slice::<PartialMetadata>(&contents).ok())?;
    let valid_partial = fs::metadata(partial_path)
        .ok()
        .is_some_and(|file| file.is_file() && file.len() > 0);
    if valid_partial
        && metadata.source_uri == source_uri
        && metadata.expected_sha256.as_deref() == expected_sha256
    {
        Some(metadata)
    } else {
        None
    }
}

fn write_partial_metadata(path: &Path, metadata: &PartialMetadata) -> Result<(), DataError> {
    let encoded = serde_json::to_vec(metadata)
        .map_err(|error| DataError::new(format!("Cannot record resumable download: {error}")))?;
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(path)?;
    file.write_all(&encoded)?;
    file.sync_all()?;
    Ok(())
}

fn remove_partial(partial_path: &Path, metadata_path: &Path) -> Result<(), DataError> {
    for path in [partial_path, metadata_path] {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(DataError::new(format!(
                    "Cannot clean incomplete download {}: {error}",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

fn response_total_bytes(response: &Response, initial_bytes: u64) -> Option<u64> {
    if response.status() == StatusCode::PARTIAL_CONTENT {
        return response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .and_then(content_range_total);
    }
    content_length(response).map(|length| length.saturating_add(initial_bytes))
}

fn content_length(response: &Response) -> Option<u64> {
    response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
}

fn parse_content_range(value: &str) -> Option<(u64, u64, u64)> {
    let (range, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?, total.parse().ok()?))
}

fn content_range_total(value: &str) -> Option<u64> {
    value.split_once('/')?.1.parse().ok()
}

fn validator_changed(response: &Response, metadata: &PartialMetadata) -> bool {
    let etag = response
        .headers()
        .get(ETAG)
        .and_then(|value| value.to_str().ok());
    let last_modified = response
        .headers()
        .get(LAST_MODIFIED)
        .and_then(|value| value.to_str().ok());
    metadata
        .etag
        .as_deref()
        .is_some_and(|old| etag.is_some_and(|new| old != new))
        || metadata
            .last_modified
            .as_deref()
            .is_some_and(|old| last_modified.is_some_and(|new| old != new))
}

fn hash_file(
    path: &Path,
    progress: &mut impl FnMut(DownloadProgress),
) -> Result<String, DataError> {
    let mut file = File::open(path)?;
    let total_bytes = file.metadata()?.len();
    let mut received_bytes = 0;
    progress(DownloadProgress {
        phase: DownloadPhase::Verifying,
        received_bytes,
        total_bytes: Some(total_bytes),
    });
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; CHUNK_SIZE];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        received_bytes += read as u64;
        progress(DownloadProgress {
            phase: DownloadPhase::Verifying,
            received_bytes,
            total_bytes: Some(total_bytes),
        });
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn sha256_hex(value: &[u8]) -> String {
    format!("{:x}", Sha256::digest(value))
}

#[cfg(test)]
mod tests {
    use super::{ComponentStore, DownloadPhase, DownloadProgress, DownloadSpec};
    use crate::{AppDataPaths, Registry};
    use sha2::{Digest, Sha256};
    use std::fs;
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir() -> PathBuf {
        static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);
        let repository_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .expect("dmstudio-data is nested under the repository root");
        let path = repository_root.join("tmp").join(format!(
            "dmstudio-download-test-{}-{}-{}",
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

    fn store(directory: &Path) -> ComponentStore {
        let paths = AppDataPaths::create(directory.join("data"), directory.join("cache")).unwrap();
        let registry = Registry::open(paths.registry_path()).unwrap();
        ComponentStore::open(&paths, registry).unwrap()
    }

    fn spec(url: String, checksum: Option<String>) -> DownloadSpec {
        DownloadSpec {
            source_uri: url,
            source_type: "direct".to_owned(),
            revision: Some("main".to_owned()),
            license: Some("test-license".to_owned()),
            expected_sha256: checksum,
            format: Some("safetensors".to_owned()),
        }
    }

    fn read_request(stream: &mut TcpStream) -> String {
        let mut request = Vec::new();
        let mut byte = [0];
        while !request.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        String::from_utf8(request).unwrap()
    }

    fn serve_once(handler: impl FnOnce(TcpStream) + Send + 'static) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handler(stream);
        });
        format!("http://{address}/model")
    }

    fn request_counting_server(body: &'static [u8]) -> (String, std::sync::Arc<AtomicU64>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let count = std::sync::Arc::new(AtomicU64::new(0));
        let server_count = count.clone();
        thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = read_request(&mut stream);
                server_count.fetch_add(1, Ordering::SeqCst);
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                stream.write_all(body).unwrap();
            }
        });
        (format!("http://{address}/model"), count)
    }

    fn verify_completed_transfer(source: &Path, checksum: &str) -> std::time::Duration {
        let directory = temp_dir();
        let component_store = store(&directory);
        // A complete retained transfer must finish without contacting this URL.
        let download_spec = spec(
            "http://127.0.0.1:9/retained-model".to_owned(),
            Some(checksum.to_owned()),
        );
        let transfer_key =
            super::sha256_hex(format!("{}\n{checksum}", download_spec.source_uri).as_bytes());
        let partial = component_store.staging.join(format!("{transfer_key}.part"));
        match fs::hard_link(source, &partial) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {
                fs::copy(source, &partial).unwrap();
            }
            Err(error) => panic!("Cannot prepare retained transfer: {error}"),
        }
        let size = fs::metadata(source).unwrap().len();
        super::write_partial_metadata(
            &component_store.staging.join(format!("{transfer_key}.json")),
            &super::PartialMetadata {
                source_uri: download_spec.source_uri.clone(),
                expected_sha256: Some(checksum.to_owned()),
                etag: Some("\"retained\"".to_owned()),
                last_modified: None,
                total_bytes: Some(size),
            },
        )
        .unwrap();
        let started = std::time::Instant::now();
        let mut updates = Vec::new();
        let stored = component_store
            .download(&download_spec, |update| updates.push(update))
            .unwrap();
        let elapsed = started.elapsed();
        assert_eq!(stored.sha256, checksum);
        assert_eq!(stored.size_bytes, size);
        let verification: Vec<_> = updates
            .iter()
            .filter(|update| update.phase == DownloadPhase::Verifying)
            .collect();
        assert_eq!(verification.first().unwrap().received_bytes, 0);
        assert_eq!(verification.last().unwrap().received_bytes, size);
        assert!(verification
            .windows(2)
            .all(|pair| pair[0].received_bytes <= pair[1].received_bytes));
        assert_eq!(updates.last().unwrap().phase, DownloadPhase::Saving);
        let registry = Registry::open(directory.join("data/registry.sqlite3")).unwrap();
        let revision = registry
            .register_recipe_revision("retained-test", 1, "test", "test")
            .unwrap();
        component_store
            .associate_recipe_component(&revision, &stored, "checkpoint", "verified")
            .unwrap();
        drop(component_store);
        drop(registry);
        let reopened = Registry::open(directory.join("data/registry.sqlite3")).unwrap();
        let records = reopened.list_components().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].sha256, checksum);
        assert_eq!(records[0].compatibility_status.as_deref(), Some("verified"));
        assert!(stored.path.is_file());
        assert!(source.is_file());
        fs::remove_dir_all(directory).unwrap();
        elapsed
    }

    #[test]
    fn verifies_and_registers_a_complete_retained_transfer_without_network_access() {
        let directory = temp_dir();
        let source = directory.join("model");
        let body = vec![42; super::CHUNK_SIZE * 2 + 17];
        fs::write(&source, &body).unwrap();
        verify_completed_transfer(&source, &format!("{:x}", Sha256::digest(&body)));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    #[ignore = "requires DMS_TEST_CHECKPOINT pointing to the pinned 4.27 GB SD 1.5 file"]
    fn verifies_full_size_sd15_retained_transfer_within_one_minute() {
        let source =
            PathBuf::from(std::env::var_os("DMS_TEST_CHECKPOINT").expect("DMS_TEST_CHECKPOINT"));
        assert_eq!(fs::metadata(&source).unwrap().len(), 4_265_146_304);
        let elapsed = verify_completed_transfer(
            &source,
            "6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa",
        );
        println!("Verified and registered 4,265,146,304 bytes in {elapsed:?}; source preserved.");
        assert!(elapsed < std::time::Duration::from_secs(60), "{elapsed:?}");
    }

    #[test]
    fn downloads_verifies_registers_and_deduplicates_content() {
        let directory = temp_dir();
        let body = b"model weights";
        let checksum = format!("{:x}", Sha256::digest(body));
        let (url, requests) = request_counting_server(body);
        let component_store = store(&directory);
        let download_spec = spec(url, Some(checksum.clone()));
        let mut progress = Vec::<DownloadProgress>::new();

        let first = component_store
            .download(&download_spec, |update| progress.push(update))
            .unwrap();
        let second = component_store.download(&download_spec, |_| {}).unwrap();

        assert_eq!(first, second);
        assert_eq!(first.sha256, checksum);
        assert_eq!(fs::read(&first.path).unwrap(), body);
        let phases: Vec<_> =
            progress
                .iter()
                .map(|update| update.phase)
                .fold(Vec::new(), |mut phases, phase| {
                    if phases.last() != Some(&phase) {
                        phases.push(phase);
                    }
                    phases
                });
        assert_eq!(
            phases,
            [
                DownloadPhase::Downloading,
                DownloadPhase::Verifying,
                DownloadPhase::Saving,
            ]
        );
        let verified = progress
            .iter()
            .rfind(|update| update.phase == DownloadPhase::Verifying)
            .unwrap();
        assert_eq!(verified.received_bytes, body.len() as u64);
        assert!(progress.iter().any(|update| {
            update.received_bytes == body.len() as u64
                && update.total_bytes == Some(body.len() as u64)
        }));
        assert_eq!(requests.load(Ordering::SeqCst), 2);

        let connection =
            rusqlite::Connection::open(directory.join("data/registry.sqlite3")).unwrap();
        let component_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM components", [], |row| row.get(0))
            .unwrap();
        let source_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sources WHERE component_id IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let provenance: (String, String, String, String) = connection
            .query_row(
                "SELECT source_uri, revision, license, checksum_sha256 \
                 FROM sources WHERE component_id IS NOT NULL",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(component_count, 1);
        assert_eq!(source_count, 1);
        assert_eq!(
            provenance,
            (
                download_spec.source_uri,
                "main".to_owned(),
                "test-license".to_owned(),
                checksum
            )
        );
        let registry = Registry::open(directory.join("data/registry.sqlite3")).unwrap();
        let recipe_revision = registry
            .register_recipe_revision("sd15", 1, "recipe content", "builtin")
            .unwrap();
        component_store
            .associate_recipe_component(&recipe_revision, &first, "diffusion-model", "verified")
            .unwrap();
        let registered = registry.list_components().unwrap();
        assert_eq!(registered.len(), 1);
        assert_eq!(registered[0].role.as_deref(), Some("diffusion-model"));
        assert_eq!(
            registered[0].compatibility_status.as_deref(),
            Some("verified")
        );
        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn rejects_a_checksum_mismatch_without_publishing_a_component() {
        let directory = temp_dir();
        let body = b"not the expected model";
        let url = serve_once(move |mut stream| {
            let _ = read_request(&mut stream);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(body).unwrap();
        });
        let component_store = store(&directory);

        let error = component_store
            .download(&spec(url, Some("0".repeat(64))), |_| {})
            .unwrap_err()
            .to_string();

        assert!(error.contains("SHA-256 verification failed"));
        assert_eq!(
            fs::read_dir(directory.join("data/components/sha256"))
                .map(|entries| entries.count())
                .unwrap_or_default(),
            0
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn concurrent_downloads_of_shared_content_publish_one_component() {
        let directory = temp_dir();
        let body = b"shared component bytes";
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = read_request(&mut stream);
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .unwrap();
                stream.write_all(body).unwrap();
            }
        });
        let component_store = store(&directory);
        let second_store = component_store.clone();
        let first = spec(format!("http://{address}/first"), None);
        let second = spec(format!("http://{address}/second"), None);
        let first_download =
            thread::spawn(move || component_store.download(&first, |_| {}).unwrap());
        let second_download =
            thread::spawn(move || second_store.download(&second, |_| {}).unwrap());
        let first = first_download.join().unwrap();
        let second = second_download.join().unwrap();

        server.join().unwrap();
        assert_eq!(first.sha256, second.sha256);
        assert_eq!(first.path, second.path);
        let connection =
            rusqlite::Connection::open(directory.join("data/registry.sqlite3")).unwrap();
        let component_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM components", [], |row| row.get(0))
            .unwrap();
        let source_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sources WHERE component_id IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(component_count, 1);
        assert_eq!(source_count, 2);
        assert_eq!(fs::read(first.path).unwrap(), body);
        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn resumes_a_truncated_range_capable_response_using_its_etag() {
        let directory = temp_dir();
        let body = b"0123456789";
        let expected = format!("{:x}", Sha256::digest(body));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut first, _) = listener.accept().unwrap();
            let _ = read_request(&mut first);
            write!(
                first,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            first.write_all(&body[..4]).unwrap();
            first.shutdown(Shutdown::Both).unwrap();
            drop(first);

            let (mut second, _) = listener.accept().unwrap();
            let request = read_request(&mut second);
            assert!(
                request.to_ascii_lowercase().contains("range: bytes=4-"),
                "{request:?}"
            );
            assert!(request.to_ascii_lowercase().contains("if-range: \"v1\""));
            write!(
                second,
                "HTTP/1.1 206 Partial Content\r\nContent-Length: 6\r\nContent-Range: bytes 4-9/10\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            second.write_all(&body[4..]).unwrap();
        });
        let component_store = store(&directory);
        let download_spec = spec(format!("http://{address}/model"), Some(expected));
        let interrupted = component_store
            .download(&download_spec, |_| {})
            .unwrap_err();
        assert!(interrupted.to_string().contains("retry to resume"));
        let result = component_store.download(&download_spec, |_| {}).unwrap();

        server.join().unwrap();
        assert_eq!(fs::read(result.path).unwrap(), body);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn reports_insufficient_space_and_http_source_errors() {
        let directory = temp_dir();
        let component_store = store(&directory);
        assert!(component_store
            .ensure_space(u64::MAX)
            .unwrap_err()
            .to_string()
            .contains("Insufficient disk space"));

        let url = serve_once(|mut stream| {
            let _ = read_request(&mut stream);
            stream
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .unwrap();
        });
        assert!(component_store
            .download(&spec(url, None), |_| {})
            .unwrap_err()
            .to_string()
            .contains("unavailable (HTTP 404)"));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn reports_gated_sources_without_leaking_or_suppressing_the_http_failure() {
        let directory = temp_dir();
        let component_store = store(&directory);
        for (status, expected) in [
            ("401 Unauthorized", "requires authorization or is gated"),
            ("403 Forbidden", "requires authorization or is gated"),
        ] {
            let url = serve_once(move |mut stream| {
                let _ = read_request(&mut stream);
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
            });
            let error = component_store
                .download(&spec(url, None), |_| {})
                .unwrap_err()
                .to_string();
            assert!(error.contains(expected), "{error}");
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn rejects_non_http_sources_and_malformed_checksums_before_network_access() {
        let directory = temp_dir();
        let component_store = store(&directory);

        assert!(component_store
            .download(&spec("file:///etc/passwd".to_owned(), None), |_| {})
            .unwrap_err()
            .to_string()
            .contains("HTTP(S)"));
        assert!(component_store
            .download(
                &spec("http://127.0.0.1/model".to_owned(), Some("xyz".to_owned())),
                |_| {}
            )
            .unwrap_err()
            .to_string()
            .contains("64 hexadecimal"));
        assert!(component_store
            .download(
                &spec(
                    "https://example.invalid/model?access_token=secret".to_owned(),
                    None
                ),
                |_| {}
            )
            .unwrap_err()
            .to_string()
            .contains("credentials in query parameters"));
        fs::remove_dir_all(directory).unwrap();
    }
}
