use crate::DataError;
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::header::{ACCEPT_ENCODING, RANGE};
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::time::Duration;

/// Provenance source type for CivitAI downloads; also selects which catalog
/// credential may be sent with a download.
pub const CIVITAI_SOURCE_TYPE: &str = "civitai";
const CIVITAI_API: &str = "https://civitai.com/api/";
const CIVITAI_SITE: &str = "https://civitai.com/";
const MAX_SEARCH_RESULTS: usize = 20;
const MAX_API_RESPONSE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_RANGE_BYTES: u64 = 16 * 1024 * 1024 + 8;
/// CivitAI IDs are database integers; keep them within JavaScript's exact range.
const MAX_ID: u64 = (1 << 53) - 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CivitaiModel {
    pub id: u64,
    pub name: String,
    pub creator: Option<String>,
    pub description: Option<String>,
    /// CivitAI's model-level mature flag. Showcase image ratings are not used.
    pub nsfw: bool,
    pub availability: Option<String>,
    /// Commercial uses the creator permits; empty means none.
    pub commercial_use: Vec<String>,
    pub versions: Vec<CivitaiVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CivitaiVersion {
    pub id: u64,
    pub name: String,
    pub description: Option<String>,
    /// Creator-declared base model; a hint only, never used for detection.
    pub base_model: Option<String>,
    pub availability: Option<String>,
    pub files: Vec<CivitaiFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CivitaiFile {
    pub id: u64,
    pub name: String,
    pub kind: Option<String>,
    pub format: Option<String>,
    pub precision: Option<String>,
    pub size_variant: Option<String>,
    pub size_bytes: Option<u64>,
    pub sha256: Option<String>,
    pub primary: bool,
    pub pickle_scan: Option<String>,
    pub virus_scan: Option<String>,
    /// Why DM Studio will not download this file, if it will not.
    pub blocked_reason: Option<String>,
}

impl CivitaiModel {
    /// Commercial-use permissions recorded as download provenance.
    pub fn permissions_summary(&self) -> String {
        if self.commercial_use.is_empty() {
            "CivitAI permissions: no commercial use".to_owned()
        } else {
            format!(
                "CivitAI permissions: commercial use {}",
                self.commercial_use.join(", ")
            )
        }
    }

    pub fn page_url(model_id: u64, version_id: Option<u64>) -> Result<String, DataError> {
        validate_id(model_id, "model")?;
        Ok(match version_id {
            Some(version_id) => {
                validate_id(version_id, "model version")?;
                format!("{CIVITAI_SITE}models/{model_id}?modelVersionId={version_id}")
            }
            None => format!("{CIVITAI_SITE}models/{model_id}"),
        })
    }
}

impl CivitaiFile {
    /// Pinned download URL for one file of one model version.
    pub fn download_url(version_id: u64, file_id: u64) -> Result<String, DataError> {
        validate_id(version_id, "model version")?;
        validate_id(file_id, "file")?;
        Ok(format!(
            "{CIVITAI_API}download/models/{version_id}?fileId={file_id}"
        ))
    }
}

#[derive(Debug, Clone)]
pub struct CivitaiClient {
    client: Client,
    base_url: Url,
}

impl CivitaiClient {
    pub fn new() -> Result<Self, DataError> {
        Self::with_base_url(CIVITAI_API)
    }

    fn with_base_url(base_url: &str) -> Result<Self, DataError> {
        let base_url = Url::parse(base_url)
            .map_err(|error| DataError::new(format!("Invalid CivitAI API URL: {error}")))?;
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("dmstudio/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|error| {
                DataError::new(format!("Cannot initialize CivitAI client: {error}"))
            })?;
        Ok(Self { client, base_url })
    }

    /// Searches checkpoint models. Unless `include_mature` is set, the API is
    /// asked to exclude mature models and any it still returns are dropped.
    pub fn search_models(
        &self,
        query: &str,
        include_mature: bool,
    ) -> Result<Vec<CivitaiModel>, DataError> {
        let query = query.trim();
        if query.is_empty() || query.len() > 200 {
            return Err(DataError::new(
                "Enter a CivitAI search term between 1 and 200 characters.",
            ));
        }
        let mut url = self.base_url.join("v1/models").map_err(|error| {
            DataError::new(format!("Cannot construct CivitAI search URL: {error}"))
        })?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs
                .append_pair("query", query)
                .append_pair("limit", &MAX_SEARCH_RESULTS.to_string())
                .append_pair("types", "Checkpoint")
                .append_pair("sort", "Most Downloaded");
            if !include_mature {
                pairs.append_pair("nsfw", "false");
            }
        }
        let response = self
            .client
            .get(url)
            .send()
            .map_err(|error| api_request_error("search", error))?;
        let search = parse_response::<ApiSearch>(response, "search")?;
        search
            .items
            .into_iter()
            .filter(|model| model.kind.as_deref() == Some("Checkpoint"))
            .filter(|model| include_mature || !model.nsfw)
            .take(MAX_SEARCH_RESULTS)
            .map(ApiModel::into_public)
            .collect()
    }

    /// Reads one model with its versions and files. Mature models are refused
    /// unless the user enabled them, so hidden models cannot be opened directly.
    pub fn get_model(
        &self,
        model_id: u64,
        api_key: Option<&str>,
        include_mature: bool,
    ) -> Result<CivitaiModel, DataError> {
        validate_id(model_id, "model")?;
        let url = self
            .base_url
            .join(&format!("v1/models/{model_id}"))
            .map_err(|error| {
                DataError::new(format!("Cannot construct CivitAI model URL: {error}"))
            })?;
        let response = authorize(self.client.get(url), api_key)
            .send()
            .map_err(|error| api_request_error("model details", error))?;
        let model = parse_response::<ApiModel>(response, "model details")?;
        if model.nsfw && !include_mature {
            return Err(DataError::new(
                "CivitAI marks this model as mature. Turn on mature CivitAI models in Settings to view it.",
            ));
        }
        if model.kind.as_deref() != Some("Checkpoint") {
            return Err(DataError::new(
                "Only CivitAI checkpoint models are supported. LoRA and other resource types are not.",
            ));
        }
        model.into_public()
    }

    /// Reads a bounded byte range of a pinned file for header inspection. The
    /// download endpoint redirects to signed storage; the API key is sent only
    /// to CivitAI because cross-host redirects drop the Authorization header.
    pub fn read_file_range(
        &self,
        version_id: u64,
        file_id: u64,
        start: u64,
        length: u64,
        api_key: Option<&str>,
    ) -> Result<Vec<u8>, DataError> {
        validate_id(version_id, "model version")?;
        validate_id(file_id, "file")?;
        if length == 0 || length > MAX_RANGE_BYTES {
            return Err(DataError::new(
                "File inspection reads between 1 byte and 16 MiB.",
            ));
        }
        let end = start
            .checked_add(length - 1)
            .ok_or_else(|| DataError::new("File inspection range is invalid."))?;
        let mut url = self
            .base_url
            .join(&format!("download/models/{version_id}"))
            .map_err(|error| {
                DataError::new(format!("Cannot construct CivitAI file URL: {error}"))
            })?;
        url.query_pairs_mut()
            .append_pair("fileId", &file_id.to_string());
        let request = self
            .client
            .get(url)
            .header(RANGE, format!("bytes={start}-{end}"))
            .header(ACCEPT_ENCODING, "identity");
        let response = authorize(request, api_key)
            .send()
            .map_err(|error| api_request_error("file inspection", error))?;
        let status = response.status();
        let skip = match status {
            StatusCode::PARTIAL_CONTENT => 0,
            StatusCode::OK => start,
            StatusCode::RANGE_NOT_SATISFIABLE => return Ok(Vec::new()),
            _ => return Err(status_error(status, "file inspection")),
        };
        let mut body = Vec::new();
        response
            .take(skip + length)
            .read_to_end(&mut body)
            .map_err(|error| DataError::new(format!("Could not read file header: {error}.")))?;
        Ok(body.split_off(usize::try_from(skip).unwrap_or(usize::MAX).min(body.len())))
    }
}

fn authorize(request: RequestBuilder, api_key: Option<&str>) -> RequestBuilder {
    match api_key.filter(|key| !key.is_empty()) {
        Some(key) => request.bearer_auth(key),
        None => request,
    }
}

#[derive(Debug, Deserialize)]
struct ApiSearch {
    #[serde(default)]
    items: Vec<ApiModel>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiModel {
    id: u64,
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    nsfw: bool,
    #[serde(default)]
    availability: Option<String>,
    #[serde(default)]
    creator: Option<ApiCreator>,
    #[serde(default)]
    allow_commercial_use: Option<Value>,
    #[serde(default)]
    model_versions: Vec<ApiVersion>,
}

#[derive(Debug, Deserialize)]
struct ApiCreator {
    #[serde(default)]
    username: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiVersion {
    id: u64,
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    base_model: Option<String>,
    #[serde(default)]
    availability: Option<String>,
    #[serde(default)]
    files: Vec<ApiFile>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiFile {
    id: u64,
    name: String,
    #[serde(default, rename = "sizeKB")]
    size_kb: Option<f64>,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    metadata: Option<HashMap<String, Value>>,
    #[serde(default)]
    hashes: Option<HashMap<String, Value>>,
    #[serde(default)]
    primary: Option<bool>,
    #[serde(default)]
    pickle_scan_result: Option<String>,
    #[serde(default)]
    virus_scan_result: Option<String>,
}

impl ApiModel {
    fn into_public(self) -> Result<CivitaiModel, DataError> {
        validate_id(self.id, "model")?;
        let commercial_use = match self.allow_commercial_use {
            Some(Value::Array(values)) => values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            Some(Value::String(value)) => vec![value],
            _ => Vec::new(),
        }
        .into_iter()
        .filter(|value| value != "None" && !value.is_empty())
        .collect();
        Ok(CivitaiModel {
            id: self.id,
            name: bounded_text(self.name, "model name")?,
            creator: self.creator.and_then(|creator| creator.username),
            description: self.description,
            nsfw: self.nsfw,
            availability: self.availability,
            commercial_use,
            versions: self
                .model_versions
                .into_iter()
                .map(ApiVersion::into_public)
                .collect::<Result<_, _>>()?,
        })
    }
}

impl ApiVersion {
    fn into_public(self) -> Result<CivitaiVersion, DataError> {
        validate_id(self.id, "model version")?;
        Ok(CivitaiVersion {
            id: self.id,
            name: bounded_text(self.name, "version name")?,
            description: self.description,
            base_model: self.base_model,
            availability: self.availability,
            files: self
                .files
                .into_iter()
                .map(ApiFile::into_public)
                .collect::<Result<_, _>>()?,
        })
    }
}

impl ApiFile {
    fn into_public(self) -> Result<CivitaiFile, DataError> {
        validate_id(self.id, "file")?;
        let metadata = |key: &str| {
            self.metadata
                .as_ref()
                .and_then(|metadata| metadata.get(key))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let format = metadata("format");
        let precision = metadata("fp");
        let size_variant = metadata("size");
        let sha256 = self
            .hashes
            .as_ref()
            .and_then(|hashes| hashes.get("SHA256"))
            .and_then(Value::as_str)
            .filter(|sha| sha.len() == 64 && sha.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .map(str::to_ascii_lowercase);
        let size_bytes = self
            .size_kb
            .filter(|size| size.is_finite() && *size >= 0.0)
            .map(|size| (size * 1024.0).round() as u64);
        let mut file = CivitaiFile {
            id: self.id,
            name: bounded_text(self.name, "file name")?,
            kind: self.kind,
            format,
            precision,
            size_variant,
            size_bytes,
            sha256,
            primary: self.primary.unwrap_or(false),
            pickle_scan: self.pickle_scan_result,
            virus_scan: self.virus_scan_result,
            blocked_reason: None,
        };
        file.blocked_reason = download_block_reason(&file).map(str::to_owned);
        Ok(file)
    }
}

/// Files are downloadable only when they are scanned, checksummed checkpoint
/// weights in a format the resolver reads.
fn download_block_reason(file: &CivitaiFile) -> Option<&'static str> {
    if !matches!(file.kind.as_deref(), Some("Model" | "Pruned Model")) {
        return Some("Only checkpoint model files can be downloaded from CivitAI.");
    }
    let extension = file
        .name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    let supported = matches!(
        (extension.as_deref(), file.format.as_deref()),
        (Some("safetensors"), Some("SafeTensor")) | (Some("gguf"), Some("GGUF"))
    );
    if !supported
        || file.name.contains(['/', '\\'])
        || file.name.bytes().any(|byte| byte.is_ascii_control())
    {
        return Some("Only SafeTensors and GGUF files can be downloaded.");
    }
    if file.sha256.is_none() {
        return Some("CivitAI did not publish a SHA-256 checksum for this file.");
    }
    if file.virus_scan.as_deref() != Some("Success")
        || file.pickle_scan.as_deref() != Some("Success")
    {
        return Some("CivitAI has not reported a clean safety scan for this file.");
    }
    None
}

fn bounded_text(value: String, field: &str) -> Result<String, DataError> {
    if value.trim().is_empty() || value.len() > 1024 {
        return Err(DataError::new(format!(
            "CivitAI returned an invalid {field}."
        )));
    }
    Ok(value)
}

fn validate_id(id: u64, kind: &str) -> Result<(), DataError> {
    if id == 0 || id > MAX_ID {
        return Err(DataError::new(format!("CivitAI {kind} ID is invalid.")));
    }
    Ok(())
}

fn status_error(status: StatusCode, operation: &str) -> DataError {
    DataError::new(match status {
        StatusCode::UNAUTHORIZED => format!(
            "CivitAI {operation} requires sign-in. Save a CivitAI API key in Settings, then retry."
        ),
        StatusCode::FORBIDDEN => format!(
            "CivitAI denied access during {operation}. The creator may limit it to early access or another permission your account lacks."
        ),
        StatusCode::NOT_FOUND => format!("CivitAI could not find this item during {operation}."),
        StatusCode::TOO_MANY_REQUESTS => {
            "CivitAI is limiting requests. Wait a minute, then retry.".to_owned()
        }
        _ => format!("CivitAI {operation} failed with HTTP {status}."),
    })
}

fn parse_response<T: for<'de> Deserialize<'de>>(
    response: Response,
    operation: &str,
) -> Result<T, DataError> {
    let status = response.status();
    if !status.is_success() {
        return Err(status_error(status, operation));
    }
    let mut body = Vec::new();
    response
        .take(MAX_API_RESPONSE_BYTES + 1)
        .read_to_end(&mut body)
        .map_err(|error| {
            DataError::new(format!(
                "Could not read CivitAI data for {operation}: {error}."
            ))
        })?;
    if body.len() as u64 > MAX_API_RESPONSE_BYTES {
        return Err(DataError::new(format!(
            "CivitAI response for {operation} exceeded the 32 MiB safety limit."
        )));
    }
    serde_json::from_slice(&body).map_err(|error| {
        DataError::new(format!(
            "CivitAI returned invalid data for {operation}: {error}"
        ))
    })
}

fn api_request_error(operation: &str, error: reqwest::Error) -> DataError {
    DataError::new(format!(
        "CivitAI {operation} request failed: {}.",
        error.without_url()
    ))
}

#[cfg(test)]
mod tests {
    use super::{CivitaiClient, CivitaiFile, CivitaiModel};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    const SHA: &str = "879DB523C30D3B9017143D56705015E15A2CB5628762C11D086FED9538ABD7FD";

    fn serve_once(status: &'static str, body: String) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let thread = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let count = stream.read(&mut request).unwrap();
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            String::from_utf8_lossy(&request[..count]).into_owned()
        });
        (format!("http://{address}/api/"), thread)
    }

    fn file_json(id: u64, name: &str, kind: &str, format: &str, scan: &str) -> String {
        format!(
            r#"{{"id":{id},"name":"{name}","sizeKB":2082642.474609375,"type":"{kind}","metadata":{{"format":"{format}","size":"pruned","fp":"fp16"}},"hashes":{{"AutoV2":"879DB523C3","SHA256":"{SHA}"}},"primary":true,"pickleScanResult":"Success","virusScanResult":"{scan}"}}"#
        )
    }

    fn model_json(id: u64, nsfw: bool, kind: &str, files: &[String]) -> String {
        format!(
            r#"{{"id":{id},"name":"Model {id}","type":"{kind}","nsfw":{nsfw},"nsfwLevel":15,"availability":"Public","allowCommercialUse":["Image","Rent"],"creator":{{"username":"maker"}},"modelVersions":[{{"id":{},"name":"v1","baseModel":"SD 1.5","availability":"Public","files":[{}],"images":[{{"url":"https://image.invalid/x.jpeg","nsfwLevel":8}}]}}]}}"#,
            id * 10,
            files.join(",")
        )
    }

    #[test]
    fn searches_checkpoints_and_hides_mature_models_by_default() {
        let file = file_json(5, "model.safetensors", "Model", "SafeTensor", "Success");
        let body = format!(
            r#"{{"items":[{},{},{}],"metadata":{{}}}}"#,
            model_json(1, false, "Checkpoint", std::slice::from_ref(&file)),
            model_json(2, true, "Checkpoint", std::slice::from_ref(&file)),
            model_json(3, false, "LORA", std::slice::from_ref(&file)),
        );
        let (base, server) = serve_once("200 OK", body);
        let client = CivitaiClient::with_base_url(&base).unwrap();
        let models = client.search_models(" dream shaper ", false).unwrap();
        let request = server.join().unwrap();

        assert!(request.starts_with(
            "GET /api/v1/models?query=dream+shaper&limit=20&types=Checkpoint&sort=Most+Downloaded&nsfw=false "
        ));
        assert!(!request.to_ascii_lowercase().contains("authorization"));
        assert_eq!(
            models.len(),
            1,
            "mature and non-checkpoint models are dropped"
        );
        let model = &models[0];
        assert_eq!(model.id, 1);
        assert_eq!(model.creator.as_deref(), Some("maker"));
        assert_eq!(model.commercial_use, ["Image", "Rent"]);
        let file = &model.versions[0].files[0];
        assert_eq!(
            file.sha256.as_deref(),
            Some(SHA.to_ascii_lowercase().as_str())
        );
        assert_eq!(file.size_bytes, Some(2_132_625_894));
        assert_eq!(file.precision.as_deref(), Some("fp16"));
        assert_eq!(file.blocked_reason, None);
    }

    #[test]
    fn includes_mature_models_only_when_enabled() {
        let file = file_json(5, "model.safetensors", "Model", "SafeTensor", "Success");
        let body = format!(
            r#"{{"items":[{}]}}"#,
            model_json(2, true, "Checkpoint", &[file])
        );
        let (base, server) = serve_once("200 OK", body);
        let client = CivitaiClient::with_base_url(&base).unwrap();
        let models = client.search_models("model", true).unwrap();
        let request = server.join().unwrap();
        assert!(!request.contains("nsfw="));
        assert!(models[0].nsfw);
    }

    #[test]
    fn model_details_send_the_api_key_and_refuse_hidden_mature_models() {
        let file = file_json(5, "model.safetensors", "Model", "SafeTensor", "Success");
        let (base, server) = serve_once(
            "200 OK",
            model_json(2, true, "Checkpoint", std::slice::from_ref(&file)),
        );
        let client = CivitaiClient::with_base_url(&base).unwrap();
        let error = client.get_model(2, Some("secret-key"), false).unwrap_err();
        let request = server.join().unwrap();
        assert!(request.starts_with("GET /api/v1/models/2 "));
        assert!(request
            .lines()
            .any(|line| line.eq_ignore_ascii_case("authorization: Bearer secret-key")));
        assert!(error.to_string().contains("mature"));
        assert!(!error.to_string().contains("secret-key"));

        let (base, server) = serve_once("200 OK", model_json(2, true, "Checkpoint", &[file]));
        let client = CivitaiClient::with_base_url(&base).unwrap();
        assert!(client.get_model(2, None, true).unwrap().nsfw);
        server.join().unwrap();
    }

    #[test]
    fn explains_sign_in_access_and_rate_limit_failures_without_echoing_the_key() {
        for (status, expected) in [
            ("401 Unauthorized", "requires sign-in"),
            ("403 Forbidden", "early access"),
            ("404 Not Found", "could not find"),
            ("429 Too Many Requests", "limiting requests"),
        ] {
            let (base, server) = serve_once(status, "{}".to_owned());
            let client = CivitaiClient::with_base_url(&base).unwrap();
            let error = client.get_model(7, Some("secret-key"), false).unwrap_err();
            server.join().unwrap();
            assert!(error.to_string().contains(expected), "{status}: {error}");
            assert!(!error.to_string().contains("secret-key"));
        }
    }

    #[test]
    fn reads_pinned_file_ranges_through_the_download_endpoint() {
        let (base, server) = serve_once("206 Partial Content", "abcd".to_owned());
        let client = CivitaiClient::with_base_url(&base).unwrap();
        let bytes = client.read_file_range(128713, 93211, 8, 4, None).unwrap();
        let request = server.join().unwrap();
        assert!(request.starts_with("GET /api/download/models/128713?fileId=93211 "));
        assert!(request
            .lines()
            .any(|line| line.eq_ignore_ascii_case("range: bytes=8-11")));
        assert_eq!(bytes, b"abcd");

        let (base, server) = serve_once("200 OK", "0123456789abcdef".to_owned());
        let client = CivitaiClient::with_base_url(&base).unwrap();
        let bytes = client.read_file_range(1, 2, 8, 4, None).unwrap();
        server.join().unwrap();
        assert_eq!(bytes, b"89ab", "servers ignoring Range are trimmed locally");

        let (base, server) = serve_once("401 Unauthorized", String::new());
        let client = CivitaiClient::with_base_url(&base).unwrap();
        assert!(client
            .read_file_range(1, 2, 0, 8, None)
            .unwrap_err()
            .to_string()
            .contains("Save a CivitAI API key"));
        server.join().unwrap();
    }

    #[test]
    fn blocks_unscanned_unverifiable_and_unsupported_files() {
        let (base, server) = serve_once(
            "200 OK",
            model_json(
                1,
                false,
                "Checkpoint",
                &[
                    file_json(1, "ok.gguf", "Model", "GGUF", "Success"),
                    file_json(2, "model.ckpt", "Model", "PickleTensor", "Success"),
                    file_json(3, "model.sft", "Model", "SafeTensor", "Success"),
                    file_json(4, "model.safetensors", "Model", "SafeTensor", "Pending"),
                    file_json(5, "data.zip", "Training Data", "Other", "Success"),
                    r#"{"id":6,"name":"nohash.safetensors","type":"Model","metadata":{"format":"SafeTensor"},"hashes":{},"pickleScanResult":"Success","virusScanResult":"Success"}"#.to_owned(),
                ],
            ),
        );
        let client = CivitaiClient::with_base_url(&base).unwrap();
        let model = client.get_model(1, None, false).unwrap();
        server.join().unwrap();
        let reasons: Vec<_> = model.versions[0]
            .files
            .iter()
            .map(|file| file.blocked_reason.as_deref().unwrap_or("ok"))
            .collect();
        assert_eq!(reasons[0], "ok");
        assert!(reasons[1].contains("SafeTensors and GGUF"));
        assert!(reasons[2].contains("SafeTensors and GGUF"));
        assert!(reasons[3].contains("safety scan"));
        assert!(reasons[4].contains("checkpoint model files"));
        assert!(reasons[5].contains("SHA-256"));
    }

    #[test]
    fn rejects_invalid_requests_before_network_access() {
        let client = CivitaiClient::new().unwrap();
        assert!(client.search_models(" ", false).is_err());
        assert!(client.search_models(&"x".repeat(201), false).is_err());
        assert!(client.get_model(0, None, false).is_err());
        assert!(client.get_model(1 << 60, None, false).is_err());
        assert!(client.read_file_range(1, 2, 0, 0, None).is_err());
        assert!(client
            .read_file_range(1, 2, 0, 64 * 1024 * 1024, None)
            .is_err());
        assert!(client.read_file_range(0, 2, 0, 8, None).is_err());
    }

    #[test]
    fn builds_pinned_download_and_page_urls() {
        assert_eq!(
            CivitaiFile::download_url(128713, 93211).unwrap(),
            "https://civitai.com/api/download/models/128713?fileId=93211"
        );
        assert_eq!(
            CivitaiModel::page_url(4384, Some(128713)).unwrap(),
            "https://civitai.com/models/4384?modelVersionId=128713"
        );
        assert!(CivitaiModel::page_url(0, None).is_err());
        assert!(CivitaiFile::download_url(1, 0).is_err());
    }

    #[test]
    fn preserves_model_and_version_descriptions_separately() {
        let mut json: serde_json::Value =
            serde_json::from_str(&model_json(1, false, "Checkpoint", &[])).unwrap();
        json["description"] = serde_json::json!("<p>Creator notes</p>");
        json["modelVersions"][0]["description"] = serde_json::json!("<p>Version notes</p>");
        let (base, server) = serve_once("200 OK", json.to_string());
        let model = CivitaiClient::with_base_url(&base)
            .unwrap()
            .get_model(1, None, false)
            .unwrap();
        server.join().unwrap();
        assert_eq!(model.description.as_deref(), Some("<p>Creator notes</p>"));
        assert_eq!(
            model.versions[0].description.as_deref(),
            Some("<p>Version notes</p>")
        );
    }

    #[test]
    fn summarizes_commercial_use_permissions_for_provenance() {
        let mut model = CivitaiModel {
            id: 1,
            name: "Model".to_owned(),
            creator: None,
            description: None,
            nsfw: false,
            availability: None,
            commercial_use: Vec::new(),
            versions: Vec::new(),
        };
        assert_eq!(
            model.permissions_summary(),
            "CivitAI permissions: no commercial use"
        );
        model.commercial_use = vec!["Image".to_owned(), "Sell".to_owned()];
        assert_eq!(
            model.permissions_summary(),
            "CivitAI permissions: commercial use Image, Sell"
        );
    }
}
