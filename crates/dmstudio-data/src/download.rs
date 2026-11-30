use super::{AppDataPaths, DataError, LocalImportRecord, Registry};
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
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

#[derive(Debug, Default)]
/// Shared across a job's sequential files: cancellable (0), cancelled (1),
/// committing (2), or a finished commit awaiting the next file (3).
pub struct DownloadCancellation(AtomicU8);

struct DownloadTransfer<'a>(&'a DownloadCancellation);

impl Drop for DownloadTransfer<'_> {
    fn drop(&mut self) {
        self.0.finish_transfer();
    }
}

impl DownloadCancellation {
    pub fn cancel(&self) -> Result<(), DataError> {
        match self
            .0
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) | Err(1) => Ok(()),
            Err(_) => Err(DataError::new(
                "The download is finishing. Wait for completion, then delete the downloaded file.",
            )),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire) == 1
    }

    fn check(&self) -> Result<(), DataError> {
        if self.is_cancelled() {
            Err(DataError::new("Download cancelled."))
        } else {
            Ok(())
        }
    }

    fn begin_transfer(&self) -> Result<DownloadTransfer<'_>, DataError> {
        match self
            .0
            .compare_exchange(3, 0, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) | Err(0) | Err(1) => Ok(DownloadTransfer(self)),
            Err(_) => Err(DataError::new(
                "Another file in this download is still being saved.",
            )),
        }
    }

    fn finish_transfer(&self) {
        let _ = self
            .0
            .compare_exchange(2, 3, Ordering::AcqRel, Ordering::Acquire);
    }

    fn begin_commit(&self) -> Result<(), DataError> {
        self.0
            .compare_exchange(0, 2, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| ())
            .map_err(|_| DataError::new("Download cancelled before saving."))
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialDownload {
    pub id: String,
    pub display_name: String,
    pub file_path: PathBuf,
    pub received_bytes: u64,
    pub total_bytes: Option<u64>,
    pub state: String,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRemovalReview {
    pub source_path: String,
    pub file_path: PathBuf,
    pub sha256: Option<String>,
    pub size_bytes: u64,
    pub managed: bool,
    pub affected_models: Vec<String>,
    pub affected_recipes: Vec<String>,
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
        let store = Self {
            root,
            staging,
            registry,
            client,
        };
        store.recover_removed_files()?;
        Ok(store)
    }

    /// Downloads, verifies, stores, and registers a component.
    ///
    /// Progress callbacks run on the calling thread. Run this method on a
    /// blocking worker rather than a UI or async event loop.
    pub fn download<F>(
        &self,
        spec: &DownloadSpec,
        progress: F,
    ) -> Result<StoredComponent, DataError>
    where
        F: FnMut(DownloadProgress),
    {
        self.download_with_auth(spec, None, progress)
    }

    /// Downloads a component using a stored catalog credential.
    ///
    /// The credential is sent only in the Authorization header and is never
    /// written to transfer metadata or component provenance.
    pub fn download_authenticated<F>(
        &self,
        spec: &DownloadSpec,
        token: &str,
        progress: F,
    ) -> Result<StoredComponent, DataError>
    where
        F: FnMut(DownloadProgress),
    {
        if token.is_empty() {
            return Err(DataError::new(
                "A non-empty catalog credential is required for this download.",
            ));
        }
        validate_credential_destination(spec)?;
        self.download_with_auth(spec, Some(token), progress)
    }

    /// Copies a user-selected local file into the managed store without
    /// modifying the source file.
    pub fn import_local_copy(&self, source_path: &Path) -> Result<StoredComponent, DataError> {
        let _library_lock = self.library_lock(false)?;
        let source_path = source_path.canonicalize().map_err(|error| {
            DataError::new(format!(
                "Cannot resolve selected model file {}: {error}",
                source_path.display()
            ))
        })?;
        if !fs::metadata(&source_path)?.is_file() {
            return Err(DataError::new(
                "Only regular local model files can be copied into the managed store.",
            ));
        }
        let source_uri = Url::from_file_path(&source_path)
            .map_err(|_| DataError::new("Selected model file path is not a valid file URL."))?
            .to_string();
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| DataError::new(format!("System clock error: {error}")))?
            .as_nanos();
        let partial_path = self
            .staging
            .join(format!("import-{}-{timestamp}.part", std::process::id()));
        let metadata_path = partial_path.with_extension("json");
        let mut source = File::open(&source_path).map_err(|error| {
            DataError::new(format!(
                "Cannot open selected model file {}: {error}",
                source_path.display()
            ))
        })?;
        let mut destination = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&partial_path)
            .map_err(|error| DataError::new(format!("Cannot prepare local import: {error}")))?;
        if let Err(error) = io::copy(&mut source, &mut destination) {
            let _ = fs::remove_file(&partial_path);
            return Err(DataError::new(format!(
                "Could not copy selected model file into managed storage: {error}"
            )));
        }
        if let Err(error) = destination.flush() {
            drop(destination);
            let _ = fs::remove_file(&partial_path);
            return Err(DataError::new(format!(
                "Cannot flush imported model file: {error}"
            )));
        }
        drop(destination);

        let checksum = match hash_file(&partial_path, &mut |_| {}, None) {
            Ok(checksum) => checksum,
            Err(error) => {
                let _ = fs::remove_file(&partial_path);
                return Err(error);
            }
        };
        let spec = DownloadSpec {
            source_uri,
            source_type: "local".to_owned(),
            revision: None,
            license: None,
            expected_sha256: Some(checksum),
            format: source_path
                .extension()
                .and_then(|extension| extension.to_str())
                .map(str::to_ascii_lowercase),
        };
        self.publish_component(
            &partial_path,
            &metadata_path,
            &spec,
            spec.expected_sha256.as_deref(),
            None,
            &mut |_| {},
        )
    }

    pub fn relative_path(&self, component: &StoredComponent) -> Result<String, DataError> {
        component
            .path
            .strip_prefix(&self.root)
            .map(|path| path.to_string_lossy().into_owned())
            .map_err(|error| DataError::new(format!("Invalid managed component path: {error}")))
    }

    fn download_with_auth<F>(
        &self,
        spec: &DownloadSpec,
        token: Option<&str>,
        mut progress: F,
    ) -> Result<StoredComponent, DataError>
    where
        F: FnMut(DownloadProgress),
    {
        self.download_with_control(spec, token, None, &mut progress)
    }

    pub fn download_cancellable<F>(
        &self,
        spec: &DownloadSpec,
        token: Option<&str>,
        cancellation: &DownloadCancellation,
        mut progress: F,
    ) -> Result<StoredComponent, DataError>
    where
        F: FnMut(DownloadProgress),
    {
        if let Some(token) = token {
            if token.is_empty() {
                return Err(DataError::new(
                    "A non-empty catalog credential is required for this download.",
                ));
            }
            validate_credential_destination(spec)?;
        }
        let _transfer = cancellation.begin_transfer()?;
        let result = self.download_with_control(spec, token, Some(cancellation), &mut progress);
        if cancellation.is_cancelled() {
            self.discard_partial(&self.partial_download(spec)?.id, false)?;
            return Err(DataError::new("Download cancelled; partial data deleted."));
        }
        result
    }

    fn download_with_control(
        &self,
        spec: &DownloadSpec,
        token: Option<&str>,
        cancellation: Option<&DownloadCancellation>,
        mut progress: impl FnMut(DownloadProgress),
    ) -> Result<StoredComponent, DataError> {
        let _library_lock = self.library_lock(false)?;
        check_cancellation(cancellation)?;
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

        if let Some(checksum) = expected_sha256.as_deref() {
            let path = self.object_path(checksum);
            if path.try_exists()? {
                if hash_file(&path, &mut progress, cancellation)? != checksum {
                    return Err(DataError::new(format!(
                        "Existing content-addressed file is corrupt: {}. Remove it before retrying.",
                        path.display()
                    )));
                }
                let component = StoredComponent {
                    sha256: checksum.to_owned(),
                    size_bytes: fs::metadata(&path)?.len(),
                    path,
                };
                if let Some(cancellation) = cancellation {
                    cancellation.begin_commit()?;
                }
                self.registry.register_component(
                    checksum,
                    spec.format.as_deref(),
                    component.size_bytes,
                    &self.relative_path(&component)?,
                    spec,
                    Some(checksum),
                )?;
                remove_partial(&partial_path, &metadata_path)?;
                return Ok(component);
            }
        }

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
                cancellation,
                &mut progress,
            );
        }

        let mut request = self
            .client
            .get(url.clone())
            .header(ACCEPT_ENCODING, "identity");
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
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
        check_cancellation(cancellation)?;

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
        write_partial_metadata(&metadata_path, &metadata)?;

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
            check_cancellation(cancellation)?;
            match response.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    check_cancellation(cancellation)?;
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
            cancellation,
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
                    "Download source requires authorization or is gated. Sign in with an authorized account in DM Studio, then review and retry the download.",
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
        cancellation: Option<&DownloadCancellation>,
        progress: &mut impl FnMut(DownloadProgress),
    ) -> Result<StoredComponent, DataError> {
        let actual_sha256 = hash_file(partial_path, progress, cancellation)?;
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
        if let Some(cancellation) = cancellation {
            cancellation.begin_commit()?;
        }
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
                if hash_file(&component_path, progress, None)? != actual_sha256 {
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

    /// Resolves an import's actual file, including managed copies whose original moved.
    pub fn local_import_path(&self, import: &LocalImportRecord) -> Result<PathBuf, DataError> {
        let Some(relative_path) = import.relative_path.as_deref() else {
            return Ok(PathBuf::from(&import.source_path));
        };
        let checksum = normalize_sha256(
            import
                .sha256
                .as_deref()
                .ok_or_else(|| DataError::new("Managed import has no checksum."))?,
        )?;
        let path = self.object_path(&checksum);
        if path.strip_prefix(&self.root).ok() != Some(Path::new(relative_path)) {
            return Err(DataError::new(
                "Managed import has an invalid storage path.",
            ));
        }
        Ok(path)
    }

    pub fn stored_component_path(&self, sha256: &str) -> Result<PathBuf, DataError> {
        Ok(self.object_path(&normalize_sha256(sha256)?))
    }

    /// Keeps managed files stable while inventory readers inspect and register them.
    pub fn inventory_lock(&self) -> Result<File, DataError> {
        self.library_lock(false)
    }

    fn library_lock(&self, exclusive: bool) -> Result<File, DataError> {
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.staging.join("library.lock"))?;
        if exclusive {
            fs2::FileExt::try_lock_exclusive(&lock).map_err(|error| {
                DataError::new(format!(
                    "Model files are in use; retry after the current operation finishes: {error}"
                ))
            })?;
        } else {
            fs2::FileExt::lock_shared(&lock)?;
        }
        Ok(lock)
    }

    pub fn partial_download(&self, spec: &DownloadSpec) -> Result<PartialDownload, DataError> {
        let url = validate_source(spec)?;
        let checksum = spec
            .expected_sha256
            .as_deref()
            .map(normalize_sha256)
            .transpose()?;
        let id = sha256_hex(
            format!("{}\n{}", spec.source_uri, checksum.as_deref().unwrap_or("")).as_bytes(),
        );
        Ok(PartialDownload {
            file_path: self.staging.join(format!("{id}.part")),
            id,
            display_name: url
                .path_segments()
                .and_then(|mut segments| segments.next_back())
                .filter(|name| !name.is_empty())
                .unwrap_or("Model download")
                .to_owned(),
            received_bytes: 0,
            total_bytes: None,
            state: "downloading".to_owned(),
            warning: None,
        })
    }

    pub fn list_partial_downloads(&self) -> Result<Vec<PartialDownload>, DataError> {
        let mut downloads = Vec::new();
        for entry in fs::read_dir(&self.staging)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("part") {
                continue;
            }
            let id = path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if id.len() != 64 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                continue;
            }
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.is_file() => metadata,
                Ok(_) => return Err(DataError::new("Partial download is not a regular file.")),
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            let sidecar = fs::read(self.staging.join(format!("{id}.json")))
                .map_err(DataError::from)
                .and_then(|bytes| {
                    serde_json::from_slice::<PartialMetadata>(&bytes)
                        .map_err(|error| DataError::new(error.to_string()))
                });
            let lock = OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(self.staging.join(format!("{id}.lock")))?;
            let state = match fs2::FileExt::try_lock_exclusive(&lock) {
                Ok(()) => "partial",
                Err(error) if is_lock_contended(&error) => "downloading",
                Err(error) => return Err(error.into()),
            };
            let (display_name, total_bytes, warning) = match sidecar {
                Ok(sidecar) => (
                    Url::parse(&sidecar.source_uri).ok().and_then(|url| url.path_segments()
                        .and_then(|mut segments| segments.next_back()).map(str::to_owned))
                        .filter(|name| !name.is_empty()).unwrap_or_else(|| format!("Partial download {id}")),
                    sidecar.total_bytes, None,
                ),
                Err(error) => (
                    format!("Partial download {id}"), None,
                    Some(format!("Download metadata is unavailable: {error}. You can delete this partial file.")),
                ),
            };
            downloads.push(PartialDownload {
                id: id.to_owned(),
                display_name,
                file_path: path,
                received_bytes: metadata.len(),
                total_bytes,
                state: state.to_owned(),
                warning,
            });
        }
        downloads.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(downloads)
    }

    pub fn remove_partial_download(&self, id: &str) -> Result<(), DataError> {
        self.discard_partial(id, true)
    }

    fn discard_partial(&self, id: &str, require_exists: bool) -> Result<(), DataError> {
        let _library_lock = self.library_lock(true)?;
        let id = normalize_sha256(id)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.staging.join(format!("{id}.lock")))?;
        fs2::FileExt::try_lock_exclusive(&lock)
            .map_err(|error| DataError::new(format!("The partial download is in use: {error}")))?;
        if require_exists
            && !self.staging.join(format!("{id}.part")).try_exists()?
            && !self.staging.join(format!("{id}.json")).try_exists()?
        {
            return Err(DataError::new("This partial download no longer exists; it may have completed. Refresh files before deleting."));
        }
        remove_partial(
            &self.staging.join(format!("{id}.part")),
            &self.staging.join(format!("{id}.json")),
        )
    }

    pub fn review_import_removal(&self, source_path: &str) -> Result<FileRemovalReview, DataError> {
        let imported = self
            .registry
            .list_local_imports()?
            .into_iter()
            .find(|imported| imported.source_path == source_path)
            .ok_or_else(|| DataError::new("This file is not registered in your local library."))?;
        let file_path = self.local_import_path(&imported)?;
        let size_bytes = match fs::metadata(&file_path) {
            Ok(metadata) if metadata.is_file() => metadata.len(),
            Ok(_) => {
                return Err(DataError::new(
                    "The selected model path is not a regular file.",
                ))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
            Err(error) => return Err(error.into()),
        };
        let managed = imported.relative_path.is_some();
        let connection = self.registry.connection()?;
        let affected_models = if managed {
            let mut query = connection.prepare(
                "SELECT display_name FROM models m WHERE EXISTS \
                 (SELECT 1 FROM local_imports i WHERE i.model_id = m.id AND i.sha256 = ?1) \
                 OR EXISTS (SELECT 1 FROM model_components mc WHERE mc.model_id = m.id AND mc.component_id = ?1) \
                 ORDER BY display_name, id")?;
            let rows =
                query.query_map([imported.sha256.as_deref()], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        } else {
            vec![imported.display_name]
        };
        let affected_recipes = if managed {
            let mut query = connection.prepare(
                "SELECT DISTINCT r.recipe_id || '@' || r.revision FROM recipe_revisions r \
                 JOIN recipe_components rc ON rc.recipe_revision_id = r.id \
                 WHERE rc.component_id = ?1 ORDER BY 1",
            )?;
            let rows =
                query.query_map([imported.sha256.as_deref()], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };
        Ok(FileRemovalReview {
            source_path: source_path.to_owned(),
            file_path,
            sha256: imported.sha256,
            size_bytes,
            managed,
            affected_models,
            affected_recipes,
        })
    }

    pub fn remove_import(&self, approved: &FileRemovalReview) -> Result<(), DataError> {
        let _library_lock = self.library_lock(true)?;
        let mut connection = self.registry.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = self.review_import_removal(&approved.source_path)?;
        if &current != approved {
            return Err(DataError::new(
                "The file or affected setups changed. Review deletion again.",
            ));
        }
        if !current.managed {
            transaction.execute(
                "DELETE FROM models WHERE id IN (SELECT model_id FROM local_imports WHERE source_path = ?1)",
                [&current.source_path],
            )?;
            transaction.commit()?;
            return Ok(());
        }
        let checksum = normalize_sha256(
            current
                .sha256
                .as_deref()
                .ok_or_else(|| DataError::new("Managed file has no checksum."))?,
        )?;
        let removed_path = self.staging.join(format!("{checksum}.removed"));
        if removed_path.try_exists()? {
            return Err(DataError::new("An interrupted deletion needs recovery. Restart the app before deleting this file."));
        }
        let moved = match fs::rename(&current.file_path, &removed_path) {
            Ok(()) => true,
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => {
                return Err(DataError::new(format!(
                    "Cannot delete managed file: {error}"
                )))
            }
        };
        let update = (|| -> Result<(), DataError> {
            transaction.execute("DELETE FROM models WHERE id IN (SELECT model_id FROM local_imports WHERE sha256 = ?1)", [&checksum])?;
            transaction.execute(
                "DELETE FROM model_components WHERE component_id = ?1",
                [&checksum],
            )?;
            transaction.execute(
                "DELETE FROM recipe_components WHERE component_id = ?1",
                [&checksum],
            )?;
            transaction.execute("DELETE FROM sources WHERE component_id = ?1", [&checksum])?;
            transaction.execute("DELETE FROM components WHERE sha256 = ?1", [&checksum])?;
            transaction.commit()?;
            Ok(())
        })();
        if let Err(error) = update {
            if moved {
                fs::rename(&removed_path, &current.file_path).map_err(|restore| {
                    DataError::new(format!(
                        "{error}. Cannot restore file; recover it from {}: {restore}",
                        removed_path.display()
                    ))
                })?;
            }
            return Err(error);
        }
        if moved {
            fs::remove_file(removed_path).map_err(|error| {
                DataError::new(format!(
                    "Registration removed, but disk cleanup failed: {error}"
                ))
            })?;
        }
        Ok(())
    }

    fn recover_removed_files(&self) -> Result<(), DataError> {
        let candidates = fs::read_dir(&self.staging)?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|entry| {
                entry.path().extension().and_then(|value| value.to_str()) == Some("removed")
            })
            .collect::<Vec<_>>();
        if candidates.is_empty() {
            return Ok(());
        }
        let _library_lock = self.library_lock(true)?;
        let connection = self.registry.connection()?;
        for candidate in candidates {
            let path = candidate.path();
            let checksum = normalize_sha256(
                path.file_stem()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default(),
            )?;
            let registered: bool = connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM components WHERE sha256 = ?1)",
                [&checksum],
                |row| row.get(0),
            )?;
            if registered {
                let destination = self.object_path(&checksum);
                if destination.try_exists()? {
                    return Err(DataError::new(format!(
                        "Cannot recover interrupted deletion: both {} and {} exist.",
                        path.display(),
                        destination.display()
                    )));
                }
                fs::rename(path, destination)?;
            } else {
                fs::remove_file(path)?;
            }
        }
        Ok(())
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

/// Credentials are bound to the catalog that issued them: a source type may
/// only receive its own catalog's credential, over HTTPS, at that catalog's
/// host. Cross-host redirects drop the Authorization header (reqwest default).
fn validate_credential_destination(spec: &DownloadSpec) -> Result<(), DataError> {
    let url = validate_source(spec)?;
    let host = match spec.source_type.as_str() {
        "huggingface" => Some("huggingface.co"),
        super::CIVITAI_SOURCE_TYPE => Some("civitai.com"),
        _ => None,
    };
    if host.is_none() || url.scheme() != "https" || url.host_str() != host {
        return Err(DataError::new(
            "Catalog credentials are only sent over HTTPS to the catalog that issued them (Hugging Face or CivitAI).",
        ));
    }
    Ok(())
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

/// Lock contention is `WouldBlock` on Unix but `ERROR_LOCK_VIOLATION` on Windows.
fn is_lock_contended(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::WouldBlock
        || (error.raw_os_error().is_some()
            && error.raw_os_error() == fs2::lock_contended_error().raw_os_error())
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
    cancellation: Option<&DownloadCancellation>,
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
        check_cancellation(cancellation)?;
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

fn check_cancellation(cancellation: Option<&DownloadCancellation>) -> Result<(), DataError> {
    cancellation.map_or(Ok(()), DownloadCancellation::check)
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

    #[test]
    fn treats_platform_lock_contention_as_in_use_but_not_other_errors() {
        use std::io;
        assert!(super::is_lock_contended(&fs2::lock_contended_error()));
        assert!(super::is_lock_contended(&io::Error::from(
            io::ErrorKind::WouldBlock
        )));
        if cfg!(windows) {
            // ERROR_LOCK_VIOLATION, which Rust does not map to WouldBlock.
            assert!(super::is_lock_contended(&io::Error::from_raw_os_error(33)));
        }
        assert!(!super::is_lock_contended(&io::Error::from(
            io::ErrorKind::PermissionDenied
        )));
        assert!(!super::is_lock_contended(&io::Error::from_raw_os_error(2)));
    }

    #[test]
    fn retained_partials_are_listed_after_reopen_and_deleted_under_the_writer_lock() {
        let directory = temp_dir();
        let component_store = store(&directory);
        let id = "a".repeat(64);
        let part = component_store.staging.join(format!("{id}.part"));
        let meta = component_store.staging.join(format!("{id}.json"));
        fs::write(&part, b"partial bytes").unwrap();
        super::write_partial_metadata(
            &meta,
            &super::PartialMetadata {
                source_uri: "https://huggingface.co/owner/model/resolve/main/model.safetensors"
                    .to_owned(),
                expected_sha256: None,
                etag: Some("test".to_owned()),
                last_modified: None,
                total_bytes: Some(100),
            },
        )
        .unwrap();
        let reopened = store(&directory);
        let partials = reopened.list_partial_downloads().unwrap();
        assert_eq!(partials.len(), 1);
        assert_eq!(partials[0].display_name, "model.safetensors");
        assert_eq!(partials[0].received_bytes, 13);
        assert_eq!(partials[0].total_bytes, Some(100));
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(component_store.staging.join(format!("{id}.lock")))
            .unwrap();
        fs2::FileExt::lock_exclusive(&lock).unwrap();
        assert_eq!(
            reopened.list_partial_downloads().unwrap()[0].state,
            "downloading"
        );
        assert!(reopened
            .remove_partial_download(&id)
            .unwrap_err()
            .to_string()
            .contains("in use"));
        drop(lock);
        assert!(reopened.remove_partial_download("../outside").is_err());
        reopened.remove_partial_download(&id).unwrap();
        assert!(!part.exists());
        assert!(!meta.exists());
        assert!(reopened.list_partial_downloads().unwrap().is_empty());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn orphan_partials_remain_visible_with_a_warning_and_can_be_deleted() {
        let directory = temp_dir();
        let component_store = store(&directory);
        let id = "b".repeat(64);
        fs::write(
            component_store.staging.join(format!("{id}.part")),
            b"orphan",
        )
        .unwrap();
        let partials = component_store.list_partial_downloads().unwrap();
        assert_eq!(partials.len(), 1);
        assert!(partials[0].warning.is_some());
        component_store.remove_partial_download(&id).unwrap();
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn shared_job_cancellation_allows_new_cached_and_retained_files() {
        for cached_first in [false, true] {
            let directory = temp_dir();
            let component_store = store(&directory);
            let first_body = b"first model weights";
            let second_body = b"second model weights";
            let (first_url, first_requests) = request_counting_server(first_body);
            let first_spec = spec(first_url, Some(format!("{:x}", Sha256::digest(first_body))));
            if cached_first {
                component_store.download(&first_spec, |_| {}).unwrap();
            }
            let cancellation = super::DownloadCancellation::default();
            let first = component_store
                .download_cancellable(&first_spec, None, &cancellation, |_| {})
                .unwrap();
            let (second_url, second_requests) = request_counting_server(second_body);
            let second = component_store
                .download_cancellable(
                    &spec(
                        second_url,
                        Some(format!("{:x}", Sha256::digest(second_body))),
                    ),
                    None,
                    &cancellation,
                    |progress| {
                        if progress.phase == DownloadPhase::Saving {
                            assert!(cancellation.cancel().is_err());
                        }
                    },
                )
                .unwrap();
            assert_eq!(fs::read(first.path).unwrap(), first_body);
            assert_eq!(fs::read(second.path).unwrap(), second_body);
            assert_eq!(first_requests.load(Ordering::SeqCst), 1);
            assert_eq!(second_requests.load(Ordering::SeqCst), 1);
            let retained_body = b"fully downloaded but not yet saved";
            let retained_sha256 = format!("{:x}", Sha256::digest(retained_body));
            let retained_spec = spec(
                "http://127.0.0.1:9/retained-model".to_owned(),
                Some(retained_sha256.clone()),
            );
            let partial = component_store.partial_download(&retained_spec).unwrap();
            fs::write(&partial.file_path, retained_body).unwrap();
            super::write_partial_metadata(
                &partial.file_path.with_extension("json"),
                &super::PartialMetadata {
                    source_uri: retained_spec.source_uri.clone(),
                    expected_sha256: Some(retained_sha256),
                    etag: Some("\"retained\"".to_owned()),
                    last_modified: None,
                    total_bytes: Some(retained_body.len() as u64),
                },
            )
            .unwrap();
            let retained = component_store
                .download_cancellable(&retained_spec, None, &cancellation, |_| {})
                .unwrap();
            assert_eq!(fs::read(retained.path).unwrap(), retained_body);
            assert_eq!(component_store.registry.list_components().unwrap().len(), 3);
            assert!(component_store.list_partial_downloads().unwrap().is_empty());
            fs::remove_dir_all(directory).unwrap();
        }
    }

    #[test]
    fn shared_job_cancellation_stops_a_later_file_without_removing_completed_files() {
        let directory = temp_dir();
        let component_store = store(&directory);
        let first_body = b"completed model weights";
        let (first_url, _) = request_counting_server(first_body);
        let cancellation = super::DownloadCancellation::default();
        let first = component_store
            .download_cancellable(
                &spec(first_url, Some(format!("{:x}", Sha256::digest(first_body)))),
                None,
                &cancellation,
                |_| {},
            )
            .unwrap();
        let second_body = b"cancelled model weights";
        let (second_url, _) = request_counting_server(second_body);
        let second_spec = spec(
            second_url,
            Some(format!("{:x}", Sha256::digest(second_body))),
        );
        let error = component_store
            .download_cancellable(&second_spec, None, &cancellation, |progress| {
                if progress.phase == DownloadPhase::Verifying {
                    cancellation.cancel().unwrap();
                }
            })
            .unwrap_err();
        assert!(error.to_string().contains("cancelled"));
        assert!(component_store
            .download_cancellable(&second_spec, None, &cancellation, |_| {})
            .unwrap_err()
            .to_string()
            .contains("cancelled"));
        assert_eq!(fs::read(first.path).unwrap(), first_body);
        assert_eq!(component_store.registry.list_components().unwrap().len(), 1);
        assert!(component_store.list_partial_downloads().unwrap().is_empty());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn cancellation_stops_writes_and_discards_partial_data_before_publication() {
        let directory = temp_dir();
        let component_store = store(&directory);
        let body = b"model weights";
        let url = serve_once(move |mut stream| {
            let _ = read_request(&mut stream);
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nETag: test\r\nConnection: close\r\n\r\n", body.len()).unwrap();
            stream.write_all(body).unwrap();
        });
        let cancellation = super::DownloadCancellation::default();
        let error = component_store
            .download_cancellable(
                &spec(url, Some(format!("{:x}", Sha256::digest(body)))),
                None,
                &cancellation,
                |progress| {
                    if progress.phase == DownloadPhase::Downloading && progress.received_bytes > 0 {
                        cancellation.cancel().unwrap();
                    }
                },
            )
            .unwrap_err();
        assert!(error.to_string().contains("cancelled"));
        assert!(component_store.list_partial_downloads().unwrap().is_empty());
        assert!(component_store
            .registry
            .list_components()
            .unwrap()
            .is_empty());
        let finalizing = super::DownloadCancellation::default();
        finalizing.begin_commit().unwrap();
        assert!(finalizing.begin_transfer().is_err());
        assert!(finalizing
            .cancel()
            .unwrap_err()
            .to_string()
            .contains("finishing"));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn cancellation_during_verification_does_not_publish_or_register_a_file() {
        let directory = temp_dir();
        let component_store = store(&directory);
        let body = b"model weights";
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
        let cancellation = super::DownloadCancellation::default();
        let error = component_store
            .download_cancellable(
                &spec(url, Some(format!("{:x}", Sha256::digest(body)))),
                None,
                &cancellation,
                |progress| {
                    if progress.phase == DownloadPhase::Verifying {
                        cancellation.cancel().unwrap();
                    }
                },
            )
            .unwrap_err();
        assert!(error.to_string().contains("cancelled"));
        assert!(component_store.list_partial_downloads().unwrap().is_empty());
        assert!(component_store
            .registry
            .list_components()
            .unwrap()
            .is_empty());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn interrupted_file_removal_is_recovered_before_the_store_is_used() {
        let directory = temp_dir();
        let component_store = store(&directory);
        let original = directory.join("original.safetensors");
        fs::write(&original, b"model bytes").unwrap();
        let component = component_store.import_local_copy(&original).unwrap();
        let removed = component_store
            .staging
            .join(format!("{}.removed", component.sha256));
        fs::rename(&component.path, &removed).unwrap();
        let reopened = store(&directory);
        assert_eq!(fs::read(&component.path).unwrap(), b"model bytes");
        assert!(!removed.exists());
        let orphan = reopened.staging.join(format!("{}.removed", "0".repeat(64)));
        fs::write(&orphan, b"committed deletion").unwrap();
        let _reopened_again = store(&directory);
        assert!(!orphan.exists());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn managed_deletion_reports_shared_setups_and_preserves_original_files() {
        let directory = temp_dir();
        let component_store = store(&directory);
        let original = directory.join("original.safetensors");
        fs::write(&original, b"model bytes").unwrap();
        let component = component_store.import_local_copy(&original).unwrap();
        let imported = crate::LocalImportRecord {
            display_name: "original.safetensors".to_owned(),
            architecture: None,
            status: "unsupported".to_owned(),
            source_path: original.to_str().unwrap().to_owned(),
            sha256: Some(component.sha256.clone()),
            format: Some("safetensors".to_owned()),
            size_bytes: component.size_bytes,
            detection_json: "{}".to_owned(),
            relative_path: Some(component_store.relative_path(&component).unwrap()),
            role: None,
            confident: false,
        };
        component_store
            .registry
            .register_local_import(&imported)
            .unwrap();
        let revision = component_store
            .registry
            .register_recipe_revision("test-model", 1, "test", "bundled")
            .unwrap();
        component_store
            .associate_recipe_component(&revision, &component, "checkpoint", "verified")
            .unwrap();
        let review = component_store
            .review_import_removal(&imported.source_path)
            .unwrap();
        assert!(review.managed);
        assert_eq!(review.affected_models.len(), 1);
        assert_eq!(review.affected_recipes, vec!["test-model@1"]);
        let lock = component_store.library_lock(false).unwrap();
        assert!(component_store
            .remove_import(&review)
            .unwrap_err()
            .to_string()
            .contains("in use"));
        drop(lock);
        let mut stale = review.clone();
        stale.size_bytes += 1;
        assert!(component_store.remove_import(&stale).is_err());
        component_store.remove_import(&review).unwrap();
        assert!(!component.path.exists());
        assert_eq!(fs::read(&original).unwrap(), b"model bytes");
        assert!(component_store
            .registry
            .list_local_imports()
            .unwrap()
            .is_empty());
        assert!(component_store
            .registry
            .list_components()
            .unwrap()
            .is_empty());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn removing_an_original_registration_never_deletes_the_original_file() {
        let directory = temp_dir();
        let component_store = store(&directory);
        let original = directory.join("original.bin");
        fs::write(&original, b"original").unwrap();
        let imported = crate::LocalImportRecord {
            display_name: "original.bin".to_owned(),
            architecture: None,
            status: "unsupported".to_owned(),
            source_path: original.to_str().unwrap().to_owned(),
            sha256: None,
            format: None,
            size_bytes: 8,
            detection_json: "{}".to_owned(),
            relative_path: None,
            role: None,
            confident: false,
        };
        component_store
            .registry
            .register_local_import(&imported)
            .unwrap();
        let review = component_store
            .review_import_removal(&imported.source_path)
            .unwrap();
        assert!(!review.managed);
        component_store.remove_import(&review).unwrap();
        assert_eq!(fs::read(&original).unwrap(), b"original");
        assert!(component_store
            .registry
            .list_local_imports()
            .unwrap()
            .is_empty());
        fs::remove_dir_all(directory).unwrap();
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
            for _ in 0..1 {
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

    #[test]
    fn repeated_pinned_downloads_reverify_and_reuse_stored_bytes_without_network() {
        let directory = temp_dir();
        let original = directory.join("local.safetensors");
        fs::write(&original, b"verified model bytes").unwrap();
        let component_store = store(&directory);
        let stored = component_store.import_local_copy(&original).unwrap();
        let request = spec(
            "http://127.0.0.1:1/unreachable".to_owned(),
            Some(stored.sha256.clone()),
        );
        let mut phases = Vec::new();
        let again = component_store
            .download(&request, |progress| phases.push(progress.phase))
            .unwrap();
        assert_eq!(again, stored);
        assert!(phases.contains(&DownloadPhase::Verifying));
        assert!(!phases.contains(&DownloadPhase::Downloading));
        fs::write(&stored.path, b"corrupt model bytes").unwrap();
        assert!(component_store
            .download(&request, |_| {})
            .unwrap_err()
            .to_string()
            .contains("corrupt"));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn missing_stored_files_can_be_downloaded_again() {
        let directory = temp_dir();
        let original = directory.join("local.safetensors");
        let body = b"verified model bytes";
        fs::write(&original, body).unwrap();
        let component_store = store(&directory);
        let stored = component_store.import_local_copy(&original).unwrap();
        fs::remove_file(&stored.path).unwrap();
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
        let again = component_store
            .download(&spec(url, Some(stored.sha256.clone())), |_| {})
            .unwrap();
        assert_eq!(again, stored);
        assert_eq!(fs::read(&again.path).unwrap(), body);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn authenticated_download_sends_the_token_only_in_the_authorization_header() {
        let directory = temp_dir();
        let body = b"gated model content";
        let checksum = format!("{:x}", Sha256::digest(body));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            assert!(request
                .lines()
                .any(|line| line.eq_ignore_ascii_case("authorization: Bearer test-token")));
            assert!(!request.lines().next().unwrap().contains("test-token"));
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(body).unwrap();
        });
        let store = store(&directory);
        let downloaded = store
            .download_with_auth(
                &spec(format!("http://{address}/model"), Some(checksum.clone())),
                Some("test-token"),
                |_| {},
            )
            .unwrap();
        server.join().unwrap();
        assert_eq!(downloaded.sha256, checksum);
        assert_eq!(fs::read(&downloaded.path).unwrap(), body);
        assert!(store
            .download_authenticated(&spec(format!("http://{address}/model"), None), "", |_| {},)
            .unwrap_err()
            .to_string()
            .contains("non-empty catalog credential"));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn authenticated_download_refuses_to_send_catalog_credentials_to_other_hosts() {
        let directory = temp_dir();
        let store = store(&directory);
        let refused = |url: &str, source_type: &str| {
            let mut spec = spec(url.to_owned(), None);
            spec.source_type = source_type.to_owned();
            let error = store
                .download_authenticated(&spec, "test-token", |_| {})
                .unwrap_err()
                .to_string();
            assert!(
                error.contains("only sent over HTTPS to the catalog that issued them"),
                "{url} ({source_type}): {error}"
            );
            assert!(!error.contains("test-token"));
        };
        refused("https://example.com/model", "direct");
        refused("https://example.com/model", "huggingface");
        refused("https://civitai.com/api/download/models/1", "huggingface");
        refused("https://huggingface.co/owner/model", "civitai");
        refused("http://civitai.com/api/download/models/1", "civitai");
        refused(
            "https://civitai.com.example.com/api/download/models/1",
            "civitai",
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn copying_a_local_import_preserves_the_original_and_publishes_verified_content() {
        let directory = temp_dir();
        let original = directory.join("local-model.safetensors");
        fs::write(&original, b"local model bytes").unwrap();
        let store = store(&directory);

        let stored = store.import_local_copy(&original).unwrap();

        assert_eq!(fs::read(&original).unwrap(), b"local model bytes");
        assert_eq!(fs::read(&stored.path).unwrap(), b"local model bytes");
        assert_ne!(stored.path, original);
        assert!(store.relative_path(&stored).unwrap().starts_with("sha256"));
        fs::remove_dir_all(directory).unwrap();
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
        assert_eq!(requests.load(Ordering::SeqCst), 1);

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
