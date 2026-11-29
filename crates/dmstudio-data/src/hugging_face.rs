use crate::DataError;
use reqwest::blocking::{Client, Response};
use reqwest::header::{ACCEPT_ENCODING, RANGE};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
use std::time::Duration;

const HUB_API: &str = "https://huggingface.co/api/";
const MAX_SEARCH_RESULTS: usize = 20;
const MAX_API_RESPONSE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_DISCOVERY_READS: usize = 12;
const MAX_DISCOVERY_BYTES: u64 = 256 * 1024;
pub const MAX_RANGE_BYTES: u64 = 16 * 1024 * 1024 + 8;

pub(crate) fn validate_model_types(model_types: &[String]) -> Result<(), DataError> {
    if model_types.len() > 5
        || model_types.iter().any(|kind| {
            !matches!(
                kind.as_str(),
                "checkpoint" | "diffusion-model" | "text-encoder" | "vae" | "lora"
            )
        })
    {
        return Err(DataError::new(
            "Select checkpoint, diffusion-model, text-encoder, vae or lora.",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HuggingFaceModel {
    pub id: String,
    pub revision: Option<String>,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    pub pipeline_tag: Option<String>,
    pub gated: bool,
    pub license: Option<String>,
    pub base_model: Option<String>,
    pub files: Vec<HuggingFaceFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HuggingFaceFile {
    pub path: String,
    pub size_bytes: Option<u64>,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HuggingFaceClient {
    client: Client,
    base_url: Url,
}

impl HuggingFaceClient {
    pub fn read_model_card(
        &self,
        repo_id: &str,
        revision: &str,
        token: Option<&str>,
    ) -> Result<String, DataError> {
        const LIMIT: u64 = 256 * 1024;
        let bytes = self.read_file_range(repo_id, revision, "README.md", 0, LIMIT + 1, token)?;
        if bytes.len() as u64 > LIMIT {
            return Err(DataError::new(
                "This model card exceeds the 256 KiB display limit. View it on Hugging Face.",
            ));
        }
        String::from_utf8(bytes).map_err(|_| {
            DataError::new("This model card is not readable UTF-8 text. View it on Hugging Face.")
        })
    }

    pub fn new() -> Result<Self, DataError> {
        Self::with_base_url(HUB_API)
    }

    fn with_base_url(base_url: &str) -> Result<Self, DataError> {
        let base_url = Url::parse(base_url)
            .map_err(|error| DataError::new(format!("Invalid Hugging Face API URL: {error}")))?;
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|error| {
                DataError::new(format!("Cannot initialize Hugging Face client: {error}"))
            })?;
        Ok(Self { client, base_url })
    }

    pub fn search_models(&self, query: &str) -> Result<Vec<HuggingFaceModel>, DataError> {
        self.search(query, None, None)
    }

    /// Repository discovery hints only, never compatibility evidence. Unknown
    /// repositories are omitted from typed searches; no weights are downloaded.
    pub fn search_model_types(
        &self,
        query: &str,
        model_types: &[String],
        token: Option<&str>,
    ) -> Result<Vec<HuggingFaceModel>, DataError> {
        validate_model_types(model_types)?;
        self.search(query, Some(model_types), token)
    }

    fn search(
        &self,
        query: &str,
        model_types: Option<&[String]>,
        token: Option<&str>,
    ) -> Result<Vec<HuggingFaceModel>, DataError> {
        let query = query.trim();
        if query.is_empty() || query.len() > 200 {
            return Err(DataError::new(
                "Enter a Hugging Face search term between 1 and 200 characters.",
            ));
        }
        let mut url = self.base_url.join("models").map_err(|error| {
            DataError::new(format!("Cannot construct Hugging Face search URL: {error}"))
        })?;
        url.query_pairs_mut()
            .append_pair("search", query)
            .append_pair("limit", &MAX_SEARCH_RESULTS.to_string())
            .append_pair("sort", "downloads")
            .append_pair("direction", "-1")
            .append_pair("full", "true");
        let response = self
            .client
            .get(url)
            .send()
            .map_err(|error| api_request_error("search", error))?;
        let models = parse_response::<Vec<ApiModel>>(response, "search")?;
        let mut reads_left = MAX_DISCOVERY_READS;
        let mut results = Vec::new();
        for model in models.into_iter().take(MAX_SEARCH_RESULTS) {
            if let Some(selected) = model_types {
                validate_repo_id(&model.id)?;
                let mut categories = discovery_metadata(&model);
                let matches = |categories: &[&str]| {
                    categories.iter().any(|kind| {
                        selected.is_empty() || selected.iter().any(|value| value == kind)
                    })
                };
                if !matches(&categories) {
                    if let Some(revision) = model.sha.as_deref().filter(|sha| {
                        sha.len() == 40 && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
                    }) {
                        // Paths choose bounded inspection candidates, not their category.
                        for file in model
                            .siblings
                            .iter()
                            .filter(|file| {
                                matches!(
                                    file.rfilename.as_str(),
                                    "model_index.json" | "config.json" | "adapter_config.json"
                                ) || file.rfilename.ends_with("/config.json")
                            })
                            .take(3)
                        {
                            if reads_left == 0 {
                                break;
                            }
                            reads_left -= 1;
                            if let Ok(bytes) = self.read_file_range(
                                &model.id,
                                revision,
                                &file.rfilename,
                                0,
                                MAX_DISCOVERY_BYTES + 1,
                                token,
                            ) {
                                if bytes.len() as u64 <= MAX_DISCOVERY_BYTES {
                                    if let Ok(config) = serde_json::from_slice::<Value>(&bytes) {
                                        categories.extend(discovery_config(&config));
                                    }
                                }
                            }
                            if matches(&categories) {
                                break;
                            }
                        }
                        if !matches(&categories) {
                            for file in model
                                .siblings
                                .iter()
                                .filter(|file| file.rfilename.ends_with(".safetensors"))
                                .take(2)
                            {
                                if reads_left < 2 {
                                    break;
                                }
                                reads_left -= 2;
                                let header = self
                                    .read_file_range(
                                        &model.id,
                                        revision,
                                        &file.rfilename,
                                        0,
                                        8,
                                        token,
                                    )
                                    .ok()
                                    .and_then(|bytes| <[u8; 8]>::try_from(bytes).ok())
                                    .map(u64::from_le_bytes)
                                    .filter(|length| *length > 0 && *length <= MAX_DISCOVERY_BYTES)
                                    .and_then(|length| {
                                        self.read_file_range(
                                            &model.id,
                                            revision,
                                            &file.rfilename,
                                            8,
                                            length,
                                            token,
                                        )
                                        .ok()
                                    })
                                    .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
                                if let Some(header) = header {
                                    categories.extend(discovery_tensors(&header));
                                }
                                if matches(&categories) {
                                    break;
                                }
                            }
                        }
                    }
                }
                if !matches(&categories) {
                    continue;
                }
            }
            results.push(model.into_public(Vec::new())?);
        }
        Ok(results)
    }

    pub fn get_model(
        &self,
        repo_id: &str,
        token: Option<&str>,
    ) -> Result<HuggingFaceModel, DataError> {
        validate_repo_id(repo_id)?;
        let url = self
            .base_url
            .join(&format!("models/{repo_id}?blobs=true"))
            .map_err(|error| {
                DataError::new(format!("Cannot construct Hugging Face model URL: {error}"))
            })?;
        let mut request = self.client.get(url);
        if let Some(token) = token.filter(|token| !token.is_empty()) {
            request = request.bearer_auth(token);
        }
        let response = request
            .send()
            .map_err(|error| api_request_error("model details", error))?;
        parse_response::<ApiModel>(response, "model details")?.into_public_with_files()
    }

    /// Reads a bounded byte range of a file at a pinned revision, for header
    /// inspection before a full download. Redirects to other hosts drop the
    /// Authorization header (reqwest's default redirect policy).
    pub fn read_file_range(
        &self,
        repo_id: &str,
        revision: &str,
        file_path: &str,
        start: u64,
        length: u64,
        token: Option<&str>,
    ) -> Result<Vec<u8>, DataError> {
        validate_repo_id(repo_id)?;
        if revision.len() != 40 || !revision.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(DataError::new(
                "File inspection requires a pinned Hugging Face revision.",
            ));
        }
        if length == 0 || length > MAX_RANGE_BYTES {
            return Err(DataError::new(
                "File inspection reads between 1 byte and 16 MiB.",
            ));
        }
        if file_path.is_empty()
            || file_path.len() > 1024
            || file_path.contains('\\')
            || file_path.bytes().any(|byte| byte.is_ascii_control())
            || file_path
                .split('/')
                .any(|segment| segment.is_empty() || matches!(segment, "." | ".."))
        {
            return Err(DataError::new("Hugging Face file path is invalid."));
        }
        let end = start
            .checked_add(length - 1)
            .ok_or_else(|| DataError::new("File inspection range is invalid."))?;
        let mut url = self.base_url.join("../").map_err(|error| {
            DataError::new(format!("Cannot construct Hugging Face file URL: {error}"))
        })?;
        url.path_segments_mut()
            .map_err(|_| DataError::new("Cannot construct Hugging Face file URL."))?
            .pop_if_empty()
            .extend(repo_id.split('/'))
            .push("resolve")
            .push(revision)
            .extend(file_path.split('/'));
        let mut request = self
            .client
            .get(url)
            .header(RANGE, format!("bytes={start}-{end}"))
            .header(ACCEPT_ENCODING, "identity");
        if let Some(token) = token.filter(|token| !token.is_empty()) {
            request = request.bearer_auth(token);
        }
        let response = request
            .send()
            .map_err(|error| api_request_error("file inspection", error))?;
        let status = response.status();
        let skip = match status {
            reqwest::StatusCode::PARTIAL_CONTENT => 0,
            reqwest::StatusCode::OK => start,
            reqwest::StatusCode::RANGE_NOT_SATISFIABLE => return Ok(Vec::new()),
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
                return Err(DataError::new(
                    "This file is gated. Save an authorized Hugging Face token in Settings to inspect it.",
                ));
            }
            reqwest::StatusCode::NOT_FOUND => {
                return Err(DataError::new(
                    "This file is no longer available at the pinned revision.",
                ));
            }
            _ => {
                return Err(DataError::new(format!(
                    "Hugging Face file inspection failed with HTTP {status}."
                )));
            }
        };
        let mut body = Vec::new();
        response
            .take(skip + length)
            .read_to_end(&mut body)
            .map_err(|error| DataError::new(format!("Could not read file header: {error}.")))?;
        Ok(body.split_off(usize::try_from(skip).unwrap_or(usize::MAX).min(body.len())))
    }
}

#[derive(Debug, Deserialize)]
struct ApiModel {
    id: String,
    #[serde(default)]
    sha: Option<String>,
    #[serde(default)]
    downloads: Option<u64>,
    #[serde(default)]
    likes: Option<u64>,
    #[serde(default)]
    pipeline_tag: Option<String>,
    #[serde(default)]
    gated: Option<Value>,
    #[serde(default, rename = "cardData")]
    card_data: Option<CardData>,
    #[serde(default)]
    siblings: Vec<ApiFile>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    config: Option<Value>,
}

fn discovery_metadata(model: &ApiModel) -> Vec<&'static str> {
    let mut kinds = model
        .tags
        .iter()
        .filter_map(|tag| match tag.as_str() {
            "lora" => Some("lora"),
            "vae" => Some("vae"),
            "checkpoint" => Some("checkpoint"),
            "diffusion-model" => Some("diffusion-model"),
            "text-encoder" => Some("text-encoder"),
            _ => None,
        })
        .collect::<Vec<_>>();
    if let Some(config) = &model.config {
        kinds.extend(discovery_config(config));
    }
    kinds
}

fn discovery_config(config: &Value) -> Vec<&'static str> {
    let mut kinds = Vec::new();
    let mut classes = Vec::new();
    if let Some(class) = config.get("_class_name").and_then(Value::as_str) {
        classes.push(class);
    }
    if let Some(architectures) = config.get("architectures").and_then(Value::as_array) {
        classes.extend(architectures.iter().filter_map(Value::as_str));
    }
    for key in [
        "unet",
        "transformer",
        "vae",
        "text_encoder",
        "text_encoder_2",
        "text_encoder_3",
    ] {
        if let Some(class) = config
            .get(key)
            .and_then(|value| value.get(1))
            .and_then(Value::as_str)
        {
            classes.push(class);
        }
    }
    for class in classes {
        match class {
            "AutoencoderKL" | "AutoencoderTiny" => kinds.push("vae"),
            "CLIPTextModel"
            | "CLIPTextModelWithProjection"
            | "T5EncoderModel"
            | "UMT5EncoderModel" => kinds.push("text-encoder"),
            "UNet2DConditionModel" | "FluxTransformer2DModel" | "SD3Transformer2DModel" => {
                kinds.push("diffusion-model")
            }
            _ => {}
        }
    }
    if config.get("peft_type").and_then(Value::as_str) == Some("LORA") {
        kinds.push("lora");
    }
    kinds
}

fn discovery_tensors(header: &Value) -> Vec<&'static str> {
    let Some(tensors) = header.as_object() else {
        return Vec::new();
    };
    let has = |prefix: &str| tensors.keys().any(|key| key.starts_with(prefix));
    let mut kinds = Vec::new();
    if tensors.keys().any(|key| {
        key.contains(".lora_A.") || key.contains(".lora_down.") || key.starts_with("lora_unet_")
    }) {
        return vec!["lora"];
    }
    let diffusion =
        has("model.diffusion_model.") || has("double_blocks.") || has("diffusion_model.");
    let encoder = has("cond_stage_model.") || has("conditioner.embedders.");
    let vae = has("first_stage_model.");
    if diffusion && encoder && vae {
        kinds.push("checkpoint");
    } else {
        if diffusion {
            kinds.push("diffusion-model");
        }
        if encoder || has("text_model.encoder.") || has("encoder.block.") {
            kinds.push("text-encoder");
        }
        if vae || (has("decoder.") && has("encoder.") && has("quant_conv.")) {
            kinds.push("vae");
        }
    }
    kinds
}

#[derive(Debug, Deserialize)]
struct CardData {
    #[serde(default)]
    license: Option<String>,
    #[serde(default)]
    base_model: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct ApiFile {
    rfilename: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    lfs: Option<ApiLfs>,
}

#[derive(Debug, Deserialize)]
struct ApiLfs {
    /// Hub `?blobs=true` reports the LFS object checksum as `sha256`.
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    size: Option<u64>,
}

impl ApiModel {
    fn into_public(self, files: Vec<HuggingFaceFile>) -> Result<HuggingFaceModel, DataError> {
        validate_repo_id(&self.id)?;
        Ok(HuggingFaceModel {
            id: self.id,
            revision: self
                .sha
                .filter(|sha| sha.len() == 40 && sha.bytes().all(|byte| byte.is_ascii_hexdigit())),
            downloads: self.downloads,
            likes: self.likes,
            pipeline_tag: self.pipeline_tag,
            gated: parse_gated(self.gated.as_ref()),
            base_model: self
                .card_data
                .as_ref()
                .and_then(|card| card.base_model.as_ref())
                .and_then(|base| match base {
                    Value::String(value) => Some(value.clone()),
                    Value::Array(values) => {
                        values.first().and_then(Value::as_str).map(str::to_owned)
                    }
                    _ => None,
                }),
            license: self.card_data.and_then(|card| card.license),
            files,
        })
    }

    fn into_public_with_files(mut self) -> Result<HuggingFaceModel, DataError> {
        let files = std::mem::take(&mut self.siblings)
            .into_iter()
            .map(|file| HuggingFaceFile {
                path: file.rfilename,
                size_bytes: file.lfs.as_ref().and_then(|lfs| lfs.size).or(file.size),
                sha256: file
                    .lfs
                    .and_then(|lfs| lfs.sha256)
                    .filter(|sha| {
                        sha.len() == 64 && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
                    })
                    .map(|sha| sha.to_ascii_lowercase()),
            })
            .collect();
        self.into_public(files)
    }
}

fn parse_gated(gated: Option<&Value>) -> bool {
    match gated {
        Some(Value::Bool(value)) => *value,
        Some(Value::String(value)) => value != "false",
        _ => false,
    }
}

fn validate_repo_id(repo_id: &str) -> Result<(), DataError> {
    let mut segments = repo_id.split('/');
    let valid_segment = |segment: &str| {
        !segment.is_empty()
            && segment.len() <= 96
            && segment
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
            && !segment.starts_with('.')
            && !segment.ends_with('.')
    };
    if !segments.next().is_some_and(valid_segment)
        || !segments.next().is_some_and(valid_segment)
        || segments.next().is_some()
    {
        return Err(DataError::new(
            "Hugging Face model ID must use the owner/model format.",
        ));
    }
    Ok(())
}

fn parse_response<T: for<'de> Deserialize<'de>>(
    response: Response,
    operation: &str,
) -> Result<T, DataError> {
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err(DataError::new(format!(
            "Hugging Face {operation} requires access to this gated model. Sign in with an authorized account and retry."
        )));
    }
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(DataError::new(format!(
            "Hugging Face model was not found during {operation}."
        )));
    }
    if !status.is_success() {
        return Err(DataError::new(format!(
            "Hugging Face {operation} failed with HTTP {status}."
        )));
    }
    let mut body = Vec::new();
    response
        .take(MAX_API_RESPONSE_BYTES + 1)
        .read_to_end(&mut body)
        .map_err(|error| {
            DataError::new(format!(
                "Could not read Hugging Face data for {operation}: {error}."
            ))
        })?;
    if body.len() as u64 > MAX_API_RESPONSE_BYTES {
        return Err(DataError::new(format!(
            "Hugging Face response for {operation} exceeded the 32 MiB safety limit."
        )));
    }
    serde_json::from_slice(&body).map_err(|error| {
        DataError::new(format!(
            "Hugging Face returned invalid data for {operation}: {error}"
        ))
    })
}

fn api_request_error(operation: &str, error: reqwest::Error) -> DataError {
    DataError::new(format!(
        "Hugging Face {operation} request failed: {}.",
        error.without_url()
    ))
}

#[cfg(test)]
mod tests {
    use super::{discovery_config, discovery_tensors, HuggingFaceClient};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    fn serve_once(
        status: &'static str,
        body: &str,
        expected_authorization: Option<&'static str>,
    ) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let body = body.to_owned();
        let thread = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let count = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..count]).into_owned();
            if let Some(expected) = expected_authorization {
                assert!(request
                    .lines()
                    .any(|line| line.eq_ignore_ascii_case(&format!("authorization: {expected}"))));
            }
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            request
        });
        (format!("http://{address}/api/"), thread)
    }

    #[test]
    fn searches_models_with_bounded_query_and_returns_public_metadata() {
        let (base, server) = serve_once(
            "200 OK",
            r#"[{"id":"owner/model","downloads":12,"likes":3,"pipeline_tag":"text-to-image","gated":false,"cardData":{"license":"openrail"},"siblings":[]}]"#,
            None,
        );
        let client = HuggingFaceClient::with_base_url(&base).unwrap();
        let models = client.search_models(" flux ").unwrap();
        let request = server.join().unwrap();

        assert!(request.starts_with("GET /api/models?search=flux&limit=20"));
        assert_eq!(models[0].id, "owner/model");
        assert_eq!(models[0].license.as_deref(), Some("openrail"));
        assert!(!models[0].gated);
    }

    #[test]
    fn typed_discovery_uses_metadata_or_semantics_not_filenames() {
        let body = r#"[
            {"id":"owner/style","tags":["lora"]},
            {"id":"owner/encoder","config":{"architectures":["CLIPTextModel"]}},
            {"id":"owner/unknown","siblings":[{"rfilename":"vae-lora-checkpoint.safetensors"}]},
            {"id":"owner/vae","tags":["vae"]}
        ]"#;
        let (base, server) = serve_once("200 OK", body, None);
        let models = HuggingFaceClient::with_base_url(&base)
            .unwrap()
            .search_model_types(
                "model",
                &["lora".to_owned(), "text-encoder".to_owned()],
                None,
            )
            .unwrap();
        server.join().unwrap();
        assert_eq!(
            models
                .iter()
                .map(|model| model.id.as_str())
                .collect::<Vec<_>>(),
            ["owner/style", "owner/encoder"]
        );

        let (base, server) = serve_once("200 OK", body, None);
        let models = HuggingFaceClient::with_base_url(&base)
            .unwrap()
            .search_model_types("model", &[], None)
            .unwrap();
        server.join().unwrap();
        assert_eq!(
            models.len(),
            3,
            "all supported categories still excludes unknowns"
        );
        assert!(HuggingFaceClient::new()
            .unwrap()
            .search_model_types("model", &["typo".to_owned()], None)
            .is_err());
    }

    #[test]
    fn config_and_tensor_discovery_distinguish_components_from_full_checkpoints() {
        let config = serde_json::json!({
            "_class_name": "FluxPipeline",
            "transformer": ["diffusers", "FluxTransformer2DModel"],
            "text_encoder": ["transformers", "CLIPTextModel"],
            "vae": ["diffusers", "AutoencoderKL"]
        });
        assert_eq!(
            discovery_config(&config),
            ["diffusion-model", "vae", "text-encoder"]
        );
        let header = serde_json::json!({
            "model.diffusion_model.input_blocks.0.weight": {},
            "cond_stage_model.transformer.weight": {},
            "first_stage_model.encoder.weight": {}
        });
        assert_eq!(discovery_tensors(&header), ["checkpoint"]);
        assert_eq!(
            discovery_tensors(&serde_json::json!({"double_blocks.0.weight": {}})),
            ["diffusion-model"]
        );
        assert_eq!(
            discovery_tensors(&serde_json::json!({"layer.lora_A.weight": {}})),
            ["lora"]
        );
        assert!(discovery_tensors(&serde_json::json!({"unknown.weight": {}})).is_empty());
    }

    #[test]
    fn typed_discovery_inspects_only_bounded_config_at_a_pinned_revision() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let revision = "b".repeat(40);
        let search = format!(
            r#"[{{"id":"owner/model","sha":"{revision}","siblings":[{{"rfilename":"config.json"}}]}}]"#
        );
        let server = thread::spawn(move || {
            for (index, body) in [search, r#"{"_class_name":"AutoencoderKL"}"#.to_owned()]
                .into_iter()
                .enumerate()
            {
                let (mut stream, _) = listener.accept().unwrap();
                let mut bytes = [0; 4096];
                let count = stream.read(&mut bytes).unwrap();
                let request = String::from_utf8_lossy(&bytes[..count]).to_ascii_lowercase();
                if index == 1 {
                    assert!(
                        request.contains(&format!("/owner/model/resolve/{revision}/config.json"))
                    );
                    assert!(request.contains("range: bytes=0-262144"));
                    assert!(request.contains("authorization: bearer test-token"));
                }
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        let models = HuggingFaceClient::with_base_url(&format!("http://{address}/api/"))
            .unwrap()
            .search_model_types("vae", &["vae".to_owned()], Some("test-token"))
            .unwrap();
        server.join().unwrap();
        assert_eq!(models[0].id, "owner/model");
    }

    #[test]
    fn returns_file_hashes_and_uses_the_stored_token_for_gated_metadata() {
        let (base, server) = serve_once(
            "200 OK",
            r#"{"id":"owner/model","sha":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","gated":"auto","cardData":{"license":"other"},"siblings":[{"rfilename":"model.safetensors","size":50,"lfs":{"sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","size":48,"pointerSize":131}}]}"#,
            Some("Bearer test-token"),
        );
        let client = HuggingFaceClient::with_base_url(&base).unwrap();
        let model = client.get_model("owner/model", Some("test-token")).unwrap();
        let request = server.join().unwrap();

        assert!(request.starts_with("GET /api/models/owner/model?blobs=true"));
        assert!(model.gated);
        assert_eq!(
            model.revision.as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        assert_eq!(model.files[0].size_bytes, Some(48));
        assert_eq!(
            model.files[0].sha256.as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
    }

    #[test]
    fn explains_gated_and_missing_model_responses_without_echoing_credentials() {
        let (base, server) = serve_once("403 Forbidden", "{}", None);
        let client = HuggingFaceClient::with_base_url(&base).unwrap();
        let error = client
            .get_model("owner/model", Some("secret-token"))
            .unwrap_err();
        server.join().unwrap();
        assert!(error.to_string().contains("gated model"));
        assert!(!error.to_string().contains("secret-token"));

        let (base, server) = serve_once("404 Not Found", "{}", None);
        let client = HuggingFaceClient::with_base_url(&base).unwrap();
        assert!(client
            .get_model("owner/model", None)
            .unwrap_err()
            .to_string()
            .contains("not found"));
        server.join().unwrap();
    }

    #[test]
    fn reads_pinned_file_ranges_without_downloading_the_whole_file() {
        let revision = "b".repeat(40);
        let (base, server) = serve_once("206 Partial Content", "abcd", None);
        let client = HuggingFaceClient::with_base_url(&base).unwrap();
        let bytes = client
            .read_file_range(
                "owner/model",
                &revision,
                "dir/model file.safetensors",
                8,
                4,
                None,
            )
            .unwrap();
        let request = server.join().unwrap();
        assert!(request.starts_with(&format!(
            "GET /owner/model/resolve/{revision}/dir/model%20file.safetensors "
        )));
        assert!(request
            .lines()
            .any(|line| line.eq_ignore_ascii_case("range: bytes=8-11")));
        assert_eq!(bytes, b"abcd");

        let (base, server) = serve_once("200 OK", "0123456789abcdef", None);
        let client = HuggingFaceClient::with_base_url(&base).unwrap();
        let bytes = client
            .read_file_range("owner/model", &revision, "model.gguf", 8, 4, None)
            .unwrap();
        server.join().unwrap();
        assert_eq!(bytes, b"89ab", "servers ignoring Range are trimmed locally");
    }

    #[test]
    fn reads_only_a_bounded_pinned_model_card_and_surfaces_missing_cards() {
        let revision = "b".repeat(40);
        let (base, server) = serve_once("200 OK", "# Creator notes\nUse family defaults.", None);
        let client = HuggingFaceClient::with_base_url(&base).unwrap();
        assert!(client
            .read_model_card("owner/model", &revision, None)
            .unwrap()
            .contains("Creator notes"));
        let request = server.join().unwrap();
        assert!(request.starts_with(&format!("GET /owner/model/resolve/{revision}/README.md ")));
        assert!(request
            .lines()
            .any(|line| line.eq_ignore_ascii_case("range: bytes=0-262144")));
        assert!(client.read_model_card("owner/model", "main", None).is_err());
        let (base, server) = serve_once("404 Not Found", "", None);
        assert!(HuggingFaceClient::with_base_url(&base)
            .unwrap()
            .read_model_card("owner/model", &revision, None)
            .is_err());
        server.join().unwrap();
    }

    #[test]
    fn refuses_oversized_cards_without_returning_truncated_text() {
        let revision = "b".repeat(40);
        let oversized = "x".repeat(256 * 1024 + 1);
        let (base, server) = serve_once("200 OK", &oversized, None);
        let result = HuggingFaceClient::with_base_url(&base)
            .unwrap()
            .read_model_card("owner/model", &revision, None);
        server.join().unwrap();
        assert!(result.unwrap_err().to_string().contains("256 KiB"));
    }

    #[test]
    fn rejects_unsafe_file_ranges_before_network_access() {
        let client = HuggingFaceClient::new().unwrap();
        let revision = "b".repeat(40);
        assert!(client
            .read_file_range("owner/model", "main", "model.gguf", 0, 8, None)
            .is_err());
        assert!(client
            .read_file_range("owner/model", &revision, "../model.gguf", 0, 8, None)
            .is_err());
        assert!(client
            .read_file_range("owner/model", &revision, "model.gguf", 0, 0, None)
            .is_err());
        assert!(client
            .read_file_range(
                "owner/model",
                &revision,
                "model.gguf",
                0,
                64 * 1024 * 1024,
                None
            )
            .is_err());
    }

    #[test]
    fn rejects_invalid_model_ids_and_empty_searches_before_network_access() {
        let client = HuggingFaceClient::new().unwrap();
        assert!(client.get_model("../model", None).is_err());
        assert!(client.search_models(" ").is_err());
        assert!(client.search_models(&"x".repeat(201)).is_err());
    }
}
