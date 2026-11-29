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
const MAX_SHOWCASE_IMAGES: usize = 24;
const MAX_IMAGE_RESOURCES: usize = 32;
const MAX_EXAMPLE_TEXT_BYTES: usize = 8192;
/// CivitAI IDs are database integers; keep them within JavaScript's exact range.
const MAX_ID: u64 = (1 << 53) - 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CivitaiModelKind {
    Checkpoint,
    Lora,
    Vae,
}

impl CivitaiModelKind {
    fn api_name(self) -> &'static str {
        match self {
            Self::Checkpoint => "Checkpoint",
            Self::Lora => "LORA",
            Self::Vae => "VAE",
        }
    }

    fn from_api_name(name: Option<&str>) -> Result<Self, DataError> {
        match name {
            Some("Checkpoint") => Ok(Self::Checkpoint),
            Some("LORA") => Ok(Self::Lora),
            Some("VAE") => Ok(Self::Vae),
            _ => Err(DataError::new(
                "Only CivitAI checkpoints, VAEs and LoRA adapters are supported.",
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CivitaiModel {
    pub id: u64,
    pub name: String,
    pub kind: CivitaiModelKind,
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

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CivitaiVersionExamples {
    pub model_id: u64,
    pub version_id: u64,
    pub images: Vec<CivitaiExampleImage>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CivitaiExampleImage {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub nsfw_level: Option<u32>,
    pub metadata: CivitaiExampleMetadata,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CivitaiExampleMetadata {
    pub prompt: Option<String>,
    pub negative_prompt: Option<String>,
    pub seed: Option<CivitaiExampleSeed>,
    pub sampler: Option<String>,
    pub scheduler: Option<String>,
    pub steps: Option<u32>,
    pub cfg_scale: Option<f64>,
    pub model: Option<String>,
    pub model_hash: Option<String>,
    pub version: Option<String>,
    pub size: Option<String>,
    pub resources: Vec<CivitaiExampleResource>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CivitaiExampleSeed {
    Number(u32),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CivitaiExampleResource {
    pub kind: Option<String>,
    pub name: Option<String>,
    pub hash: Option<String>,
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
    pub auto_v2: Option<String>,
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
        self.search_kind(query, include_mature, CivitaiModelKind::Checkpoint)
    }

    /// Searches LoRA listings under the same mature-content policy.
    pub fn search_loras(
        &self,
        query: &str,
        include_mature: bool,
    ) -> Result<Vec<CivitaiModel>, DataError> {
        self.search_kind(query, include_mature, CivitaiModelKind::Lora)
    }

    fn search_kind(
        &self,
        query: &str,
        include_mature: bool,
        kind: CivitaiModelKind,
    ) -> Result<Vec<CivitaiModel>, DataError> {
        self.search_kinds(query, include_mature, &[kind])
    }

    /// OR search across provider-supported categories. CivitAI does not expose
    /// diffusion-model or text-encoder types; these never become an unfiltered query.
    pub fn search_model_types(
        &self,
        query: &str,
        include_mature: bool,
        model_types: &[String],
    ) -> Result<Vec<CivitaiModel>, DataError> {
        crate::hugging_face::validate_model_types(model_types)?;
        let all = model_types.is_empty();
        let kinds = [
            ("checkpoint", CivitaiModelKind::Checkpoint),
            ("vae", CivitaiModelKind::Vae),
            ("lora", CivitaiModelKind::Lora),
        ]
        .into_iter()
        .filter(|(name, _)| all || model_types.iter().any(|value| value == name))
        .map(|(_, kind)| kind)
        .collect::<Vec<_>>();
        self.search_kinds(query, include_mature, &kinds)
    }

    fn search_kinds(
        &self,
        query: &str,
        include_mature: bool,
        kinds: &[CivitaiModelKind],
    ) -> Result<Vec<CivitaiModel>, DataError> {
        let query = query.trim();
        if query.is_empty() || query.len() > 200 {
            return Err(DataError::new(
                "Enter a CivitAI search term between 1 and 200 characters.",
            ));
        }
        if kinds.is_empty() {
            return Ok(Vec::new());
        }
        let mut url = self.base_url.join("v1/models").map_err(|error| {
            DataError::new(format!("Cannot construct CivitAI search URL: {error}"))
        })?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs
                .append_pair("query", query)
                .append_pair("limit", &MAX_SEARCH_RESULTS.to_string());
            for kind in kinds {
                pairs.append_pair("types", kind.api_name());
            }
            pairs.append_pair("sort", "Most Downloaded");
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
            .filter(|model| {
                kinds
                    .iter()
                    .any(|kind| model.kind.as_deref() == Some(kind.api_name()))
            })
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
        model.into_public()
    }

    /// Downloads an example image so it can be used as a source image.
    /// Formats other than PNG, JPEG and BMP are refused before reading.
    pub fn download_example_image(&self, url: &str) -> Result<Vec<u8>, DataError> {
        let url = approved_example_url(url)?;
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(120))
            .user_agent(concat!("dmstudio/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 5 {
                    attempt.error("too many redirects")
                } else if is_civitai_host(attempt.url()) {
                    attempt.follow()
                } else {
                    attempt.error("redirected outside CivitAI")
                }
            }))
            .build()
            .map_err(|error| {
                DataError::new(format!("Cannot initialize CivitAI client: {error}"))
            })?;
        fetch_example_image(&client, url, MAX_EXAMPLE_IMAGE_BYTES)
    }

    /// Reads public examples for a selected model version. The model detail
    /// read enforces the mature-content setting and confirms the version belongs
    /// to the requested model before the separate version endpoint is queried.
    pub fn get_version_examples(
        &self,
        model_id: u64,
        version_id: u64,
        include_mature: bool,
    ) -> Result<CivitaiVersionExamples, DataError> {
        validate_id(model_id, "model")?;
        validate_id(version_id, "model version")?;
        let model = self.get_model(model_id, None, include_mature)?;
        if !model
            .versions
            .iter()
            .any(|version| version.id == version_id)
        {
            return Err(DataError::new(
                "CivitAI model version does not belong to this model.",
            ));
        }
        let url = self
            .base_url
            .join(&format!("v1/model-versions/{version_id}"))
            .map_err(|error| {
                DataError::new(format!("Cannot construct CivitAI version URL: {error}"))
            })?;
        let response = self
            .client
            .get(url)
            .send()
            .map_err(|error| api_request_error("version examples", error))?;
        let version = parse_response::<ApiVersionExamples>(response, "version examples")?;
        if version.id != version_id || version.model_id != model_id {
            return Err(DataError::new(
                "CivitAI returned examples for a different model version.",
            ));
        }
        let images = version
            .images
            .into_iter()
            .take(MAX_SHOWCASE_IMAGES)
            .map(ApiExampleImage::into_public)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(CivitaiVersionExamples {
            model_id,
            version_id,
            images,
        })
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
struct ApiVersionExamples {
    id: u64,
    model_id: u64,
    #[serde(default)]
    images: Vec<ApiExampleImage>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiExampleImage {
    url: String,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    nsfw_level: Option<u32>,
    #[serde(default)]
    meta: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiExampleResource {
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    hash: Option<String>,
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
        let kind = CivitaiModelKind::from_api_name(self.kind.as_deref())?;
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
            kind,
            creator: self.creator.and_then(|creator| creator.username),
            description: self.description,
            nsfw: self.nsfw,
            availability: self.availability,
            commercial_use,
            versions: self
                .model_versions
                .into_iter()
                .map(|version| {
                    let mut version = version.into_public()?;
                    if kind == CivitaiModelKind::Lora {
                        for file in &mut version.files {
                            if !file.name.to_ascii_lowercase().ends_with(".safetensors")
                                || file.format.as_deref() != Some("SafeTensor")
                            {
                                file.blocked_reason = Some(
                                    "Only SafeTensors LoRA adapters can be downloaded.".to_owned(),
                                );
                            }
                        }
                    }
                    Ok::<CivitaiVersion, DataError>(version)
                })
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

/// Example images are only read from CivitAI's image host.
fn approved_example_url(text: &str) -> Result<Url, DataError> {
    let url = Url::parse(text)
        .map_err(|_| DataError::new("CivitAI returned an invalid example image URL."))?;
    if url.scheme() != "https"
        || url.host_str() != Some("image.civitai.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || text.len() > 2048
    {
        return Err(DataError::new(
            "CivitAI returned an example image URL outside the approved image host.",
        ));
    }
    Ok(url)
}

/// CivitAI serves originals from other civitai.com hosts after a redirect.
fn is_civitai_host(url: &Url) -> bool {
    url.scheme() == "https"
        && url
            .host_str()
            .is_some_and(|host| host == "civitai.com" || host.ends_with(".civitai.com"))
}

impl ApiExampleImage {
    fn into_public(self) -> Result<CivitaiExampleImage, DataError> {
        let url = approved_example_url(&self.url)?;
        let width = bounded_dimension(self.width, "width")?;
        let height = bounded_dimension(self.height, "height")?;
        if self.nsfw_level.is_some_and(|level| level > 31) {
            return Err(DataError::new(
                "CivitAI returned an invalid example image rating.",
            ));
        }
        let mut warnings = Vec::new();
        let metadata: HashMap<String, Value> = match self.meta {
            None | Some(Value::Null) => HashMap::new(),
            Some(Value::Object(metadata)) => metadata.into_iter().collect(),
            Some(_) => {
                warnings.push("CivitAI supplied unreadable generation metadata.".to_owned());
                HashMap::new()
            }
        };
        let prompt = metadata_text(&metadata, "prompt", &mut warnings)?;
        let negative_prompt = metadata_text(&metadata, "negativePrompt", &mut warnings)?;
        let sampler = metadata_text(&metadata, "sampler", &mut warnings)?;
        let scheduler = metadata_text(&metadata, "scheduler", &mut warnings)?;
        let model = metadata_text(&metadata, "Model", &mut warnings)?;
        let model_hash = metadata_text(&metadata, "Model hash", &mut warnings)?;
        let version = metadata_text(&metadata, "Version", &mut warnings)?;
        let size = metadata_text(&metadata, "Size", &mut warnings)?;
        let seed = metadata_seed(&metadata, &mut warnings)?;
        let steps = metadata_u32(&metadata, "steps", &mut warnings);
        let cfg_scale = metadata_f64(&metadata, "cfgScale", &mut warnings);
        let resources = match metadata.get("resources") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(resources)) if resources.len() <= MAX_IMAGE_RESOURCES => resources
                .iter()
                .map(|resource| {
                    let value = match serde_json::from_value::<ApiExampleResource>(resource.clone())
                    {
                        Ok(value) => value,
                        Err(_) => {
                            warnings
                                .push("CivitAI supplied unreadable resource metadata.".to_owned());
                            return Ok(None);
                        }
                    };
                    Ok(Some(CivitaiExampleResource {
                        kind: bounded_metadata_text(value.kind, "resource type")?,
                        name: bounded_metadata_text(value.name, "resource name")?,
                        hash: bounded_metadata_text(value.hash, "resource hash")?,
                    }))
                })
                .collect::<Result<Vec<_>, DataError>>()?
                .into_iter()
                .flatten()
                .collect(),
            Some(Value::Array(_)) => {
                return Err(DataError::new(
                    "CivitAI returned too many resources for an example image.",
                ));
            }
            Some(_) => {
                warnings.push("CivitAI supplied unreadable resource metadata.".to_owned());
                Vec::new()
            }
        };
        Ok(CivitaiExampleImage {
            url: url.to_string(),
            width,
            height,
            nsfw_level: self.nsfw_level,
            metadata: CivitaiExampleMetadata {
                prompt,
                negative_prompt,
                seed,
                sampler,
                scheduler,
                steps,
                cfg_scale,
                model,
                model_hash,
                version,
                size,
                resources,
                warnings,
            },
        })
    }
}

fn bounded_dimension(value: Option<u32>, field: &str) -> Result<Option<u32>, DataError> {
    if value.is_some_and(|dimension| dimension == 0 || dimension > 16_384) {
        return Err(DataError::new(format!(
            "CivitAI returned an invalid example image {field}."
        )));
    }
    Ok(value)
}

fn bounded_metadata_text(value: Option<String>, field: &str) -> Result<Option<String>, DataError> {
    if value
        .as_ref()
        .is_some_and(|text| text.len() > MAX_EXAMPLE_TEXT_BYTES)
    {
        return Err(DataError::new(format!(
            "CivitAI returned oversized example {field}."
        )));
    }
    Ok(value.filter(|text| !text.trim().is_empty()))
}

fn metadata_text(
    metadata: &HashMap<String, Value>,
    field: &str,
    warnings: &mut Vec<String>,
) -> Result<Option<String>, DataError> {
    match metadata.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => bounded_metadata_text(Some(value.clone()), field),
        Some(_) => {
            warn_metadata(warnings, field);
            Ok(None)
        }
    }
}

fn warn_metadata(warnings: &mut Vec<String>, field: &str) {
    warnings.push(format!(
        "CivitAI supplied unusable {field} metadata; this field is unavailable."
    ));
}

fn metadata_seed(
    metadata: &HashMap<String, Value>,
    warnings: &mut Vec<String>,
) -> Result<Option<CivitaiExampleSeed>, DataError> {
    let text = match metadata.get("seed") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Number(value)) => value.to_string(),
        Some(Value::String(value)) => {
            bounded_metadata_text(Some(value.clone()), "seed")?;
            value.trim().to_owned()
        }
        Some(_) => {
            warn_metadata(warnings, "seed");
            return Ok(None);
        }
    };
    if let Ok(seed) = text.parse::<u32>() {
        return Ok(Some(CivitaiExampleSeed::Number(seed)));
    }
    if let Ok(seed) = text.parse::<f64>() {
        if seed.is_finite() {
            if (0.0..=u32::MAX as f64).contains(&seed) && seed.fract() == 0.0 {
                return Ok(Some(CivitaiExampleSeed::Number(seed as u32)));
            }
            warnings.push("CivitAI supplied a seed outside the supported local integer range; it is shown unchanged and cannot be re-run.".to_owned());
            return Ok(Some(CivitaiExampleSeed::Text(text)));
        }
    }
    warn_metadata(warnings, "seed");
    Ok(None)
}

fn metadata_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(value) => value.as_f64(),
        Value::String(value) => value.trim().parse().ok(),
        _ => None,
    }
}

fn metadata_u32(
    metadata: &HashMap<String, Value>,
    field: &str,
    warnings: &mut Vec<String>,
) -> Option<u32> {
    match metadata.get(field) {
        None | Some(Value::Null) => None,
        Some(value) => match metadata_number(value) {
            Some(number) if (0.0..=u32::MAX as f64).contains(&number) && number.fract() == 0.0 => {
                Some(number as u32)
            }
            _ => {
                warn_metadata(warnings, field);
                None
            }
        },
    }
}

fn metadata_f64(
    metadata: &HashMap<String, Value>,
    field: &str,
    warnings: &mut Vec<String>,
) -> Option<f64> {
    match metadata.get(field) {
        None | Some(Value::Null) => None,
        Some(value) => match metadata_number(value) {
            Some(number) if number.is_finite() && (0.0..=100.0).contains(&number) => Some(number),
            _ => {
                warn_metadata(warnings, field);
                None
            }
        },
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
        let auto_v2 = self
            .hashes
            .as_ref()
            .and_then(|hashes| hashes.get("AutoV2"))
            .and_then(Value::as_str)
            .filter(|hash| hash.len() == 10 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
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
            auto_v2,
            primary: self.primary.unwrap_or(false),
            pickle_scan: self.pickle_scan_result,
            virus_scan: self.virus_scan_result,
            blocked_reason: None,
        };
        file.blocked_reason = download_block_reason(&file).map(str::to_owned);
        Ok(file)
    }
}

/// Files are downloadable only when they are scanned, checksummed model
/// weights in a format the resolver reads.
fn download_block_reason(file: &CivitaiFile) -> Option<&'static str> {
    if !matches!(file.kind.as_deref(), Some("Model" | "Pruned Model" | "VAE")) {
        return Some("Only model weight files can be downloaded from CivitAI.");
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

/// Matches the largest source image the generation worker accepts.
pub const MAX_EXAMPLE_IMAGE_BYTES: u64 = 64 * 1024 * 1024;

fn fetch_example_image(client: &Client, url: Url, max_bytes: u64) -> Result<Vec<u8>, DataError> {
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT, "image/png, image/jpeg, image/bmp")
        .send()
        .map_err(|error| api_request_error("example image", error))?;
    if !response.status().is_success() {
        return Err(DataError::new(format!(
            "CivitAI example image request failed with HTTP {}.",
            response.status().as_u16()
        )));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(|value| value.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(
        content_type.as_str(),
        "image/png" | "image/jpeg" | "image/jpg" | "image/bmp" | "application/octet-stream" | ""
    ) {
        return Err(DataError::new(format!(
            "This example is served as {content_type}, which cannot be used as a source image. Source images must be PNG, JPEG, or BMP."
        )));
    }
    if response
        .content_length()
        .is_some_and(|length| length > max_bytes)
    {
        return Err(example_too_large());
    }
    let mut bytes = Vec::new();
    response
        .take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            DataError::new(format!("Cannot read the CivitAI example image: {error}."))
        })?;
    if bytes.len() as u64 > max_bytes {
        return Err(example_too_large());
    }
    Ok(bytes)
}

fn example_too_large() -> DataError {
    DataError::new("This example image is larger than the 64 MiB source image limit.")
}

fn api_request_error(operation: &str, error: reqwest::Error) -> DataError {
    DataError::new(format!(
        "CivitAI {operation} request failed: {}.",
        error.without_url()
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        fetch_example_image, is_civitai_host, ApiExampleImage, CivitaiClient, CivitaiExampleSeed,
        CivitaiFile, CivitaiModel, CivitaiModelKind,
    };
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

    fn serve_sequence(bodies: Vec<String>) -> (String, thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let thread = thread::spawn(move || {
            bodies
                .into_iter()
                .map(|body| {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut request = [0; 4096];
                    let count = stream.read(&mut request).unwrap();
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .unwrap();
                    String::from_utf8_lossy(&request[..count]).into_owned()
                })
                .collect()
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

    fn serve_image(
        content_type: &'static str,
        body: &'static [u8],
    ) -> (reqwest::Url, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let thread = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let count = stream.read(&mut request).unwrap();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(body).unwrap();
            String::from_utf8_lossy(&request[..count]).into_owned()
        });
        (
            reqwest::Url::parse(&format!("http://{address}/x.jpeg")).unwrap(),
            thread,
        )
    }

    #[test]
    fn example_images_download_only_supported_formats_within_the_size_limit() {
        let client = reqwest::blocking::Client::new();
        let (url, server) = serve_image("image/png", b"png-bytes");
        assert_eq!(
            fetch_example_image(&client, url, 64).unwrap(),
            b"png-bytes".to_vec()
        );
        assert!(server
            .join()
            .unwrap()
            .to_ascii_lowercase()
            .contains("accept: image/png, image/jpeg, image/bmp"));

        let (url, server) = serve_image("image/webp", b"webp");
        let error = fetch_example_image(&client, url, 64)
            .unwrap_err()
            .to_string();
        assert!(error.contains("image/webp") && error.contains("PNG, JPEG, or BMP"));
        server.join().unwrap();

        let (url, server) = serve_image("image/jpeg", b"too-large");
        assert!(fetch_example_image(&client, url, 4)
            .unwrap_err()
            .to_string()
            .contains("64 MiB"));
        let _ = server.join();

        let civitai = CivitaiClient::new().unwrap();
        for outside in [
            "https://example.com/x.jpeg",
            "http://image.civitai.com/x.jpeg",
            "https://image.civitai.com:8443/x.jpeg",
        ] {
            assert!(
                civitai.download_example_image(outside).is_err(),
                "{outside}"
            );
        }
        for (url, allowed) in [
            ("https://blobs-b2.civitai.com/file/x", true),
            ("https://civitai.com/x", true),
            ("http://blobs-b2.civitai.com/file/x", false),
            ("https://civitai.com.example.com/x", false),
            ("https://evilcivitai.com/x", false),
        ] {
            assert_eq!(
                is_civitai_host(&reqwest::Url::parse(url).unwrap()),
                allowed,
                "{url}"
            );
        }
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
    fn searches_multiple_types_as_or_and_keeps_mature_and_file_safety_checks() {
        let safe = file_json(5, "vae.safetensors", "VAE", "SafeTensor", "Success");
        let unsafe_file = file_json(6, "vae.safetensors", "VAE", "SafeTensor", "Pending");
        let body = format!(
            r#"{{"items":[{},{},{},{}]}}"#,
            model_json(1, false, "VAE", &[safe.clone(), unsafe_file]),
            model_json(2, false, "LORA", &[]),
            model_json(3, false, "Checkpoint", &[]),
            model_json(4, true, "VAE", &[safe])
        );
        let (base, server) = serve_once("200 OK", body);
        let models = CivitaiClient::with_base_url(&base)
            .unwrap()
            .search_model_types(
                "component",
                false,
                &[
                    "vae".to_owned(),
                    "lora".to_owned(),
                    "diffusion-model".to_owned(),
                ],
            )
            .unwrap();
        let request = server.join().unwrap();
        assert!(request.contains("types=VAE&types=LORA"));
        assert!(!request.contains("types=Checkpoint"));
        assert!(request.contains("nsfw=false"));
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].kind, CivitaiModelKind::Vae);
        assert!(models[0].versions[0].files[0].blocked_reason.is_none());
        assert!(models[0].versions[0].files[1].blocked_reason.is_some());
    }

    #[test]
    fn empty_types_include_supported_types_but_unsupported_only_never_broadens() {
        let (base, server) = serve_once("200 OK", r#"{"items":[]}"#.to_owned());
        CivitaiClient::with_base_url(&base)
            .unwrap()
            .search_model_types("model", true, &[])
            .unwrap();
        let request = server.join().unwrap();
        assert!(request.contains("types=Checkpoint&types=VAE&types=LORA"));
        assert!(!request.contains("nsfw=false"));
        let client = CivitaiClient::with_base_url("http://127.0.0.1:1/api/").unwrap();
        assert!(client
            .search_model_types(
                "model",
                false,
                &["text-encoder".to_owned(), "diffusion-model".to_owned()]
            )
            .unwrap()
            .is_empty());
        assert!(client
            .search_model_types("model", false, &["typo".to_owned()])
            .is_err());
    }

    #[test]
    fn searches_and_reads_only_safe_lora_resources() {
        let safe = file_json(5, "adapter.safetensors", "Model", "SafeTensor", "Success");
        let gguf = file_json(6, "adapter.gguf", "Model", "GGUF", "Success");
        let body = format!(
            r#"{{"items":[{},{},{}]}}"#,
            model_json(1, false, "LORA", &[safe.clone(), gguf]),
            model_json(2, true, "LORA", std::slice::from_ref(&safe)),
            model_json(3, false, "Checkpoint", std::slice::from_ref(&safe)),
        );
        let (base, server) = serve_once("200 OK", body);
        let models = CivitaiClient::with_base_url(&base)
            .unwrap()
            .search_loras("style", false)
            .unwrap();
        let request = server.join().unwrap();
        assert!(request.contains("types=LORA"));
        assert!(request.contains("nsfw=false"));
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].kind, CivitaiModelKind::Lora);
        assert!(models[0].versions[0].files[0].blocked_reason.is_none());
        assert!(models[0].versions[0].files[1].blocked_reason.is_some());

        let (base, server) = serve_once("200 OK", model_json(1, false, "LORA", &[safe]));
        let model = CivitaiClient::with_base_url(&base)
            .unwrap()
            .get_model(1, None, false)
            .unwrap();
        server.join().unwrap();
        assert_eq!(model.kind, CivitaiModelKind::Lora);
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
        assert!(reasons[4].contains("model weight files"));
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
    fn loads_bounded_public_examples_for_the_selected_version_without_a_key() {
        let model = model_json(1, false, "Checkpoint", &[]);
        let version = r#"{"id":10,"modelId":1,"images":[{"url":"https://image.civitai.com/images/example.jpeg","width":1024,"height":768,"nsfwLevel":2,"meta":{"prompt":"a landscape","negativePrompt":"blur","seed":123,"sampler":"Euler","scheduler":"Karras","steps":24,"cfgScale":7,"Model":"Model 1","Model hash":"abc","Version":"v1","Size":"1024x768","resources":[{"type":"Checkpoint","hash":"abc","name":"Model 1"}]}}]}"#;
        let (base, server) = serve_sequence(vec![model, version.to_owned()]);
        let examples = CivitaiClient::with_base_url(&base)
            .unwrap()
            .get_version_examples(1, 10, false)
            .unwrap();
        let requests = server.join().unwrap();
        assert!(requests[0].starts_with("GET /api/v1/models/1 "));
        assert!(requests[1].starts_with("GET /api/v1/model-versions/10 "));
        assert!(!requests
            .iter()
            .any(|request| request.contains("Authorization:")));
        assert_eq!(examples.model_id, 1);
        assert_eq!(examples.version_id, 10);
        assert_eq!(examples.images.len(), 1);
        let image = &examples.images[0];
        assert_eq!(image.url, "https://image.civitai.com/images/example.jpeg");
        assert_eq!(image.nsfw_level, Some(2));
        assert_eq!(image.metadata.prompt.as_deref(), Some("a landscape"));
        assert_eq!(image.metadata.seed, Some(CivitaiExampleSeed::Number(123)));
        assert_eq!(image.metadata.steps, Some(24));
        assert_eq!(
            image.metadata.resources[0].kind.as_deref(),
            Some("Checkpoint")
        );
    }

    #[test]
    fn rejects_example_urls_outside_civitais_image_host() {
        let model = model_json(1, false, "Checkpoint", &[]);
        let version =
            r#"{"id":10,"modelId":1,"images":[{"url":"https://example.com/image.jpeg"}]}"#;
        let (base, server) = serve_sequence(vec![model, version.to_owned()]);
        let error = CivitaiClient::with_base_url(&base)
            .unwrap()
            .get_version_examples(1, 10, false)
            .unwrap_err();
        server.join().unwrap();
        assert!(error
            .to_string()
            .contains("outside the approved image host"));
    }

    #[test]
    fn accepts_public_image_rating_bits_but_rejects_blocked_ratings() {
        for rating in [0, 1, 2, 4, 8, 16, 31] {
            let image = serde_json::from_value::<ApiExampleImage>(serde_json::json!({
                "url": "https://image.civitai.com/example.jpeg", "nsfwLevel": rating
            }))
            .unwrap()
            .into_public()
            .unwrap();
            assert_eq!(image.nsfw_level, Some(rating));
        }
        for rating in [32, 33, 63] {
            assert!(
                serde_json::from_value::<ApiExampleImage>(serde_json::json!({
                    "url": "https://image.civitai.com/example.jpeg", "nsfwLevel": rating
                }))
                .unwrap()
                .into_public()
                .is_err()
            );
        }
    }

    #[test]
    fn keeps_images_with_string_large_and_negative_seeds() {
        for (seed, expected) in [
            (serde_json::json!("123"), serde_json::json!(123)),
            (
                serde_json::json!(4294967296_u64),
                serde_json::json!("4294967296"),
            ),
            (
                serde_json::json!(369558361399480_u64),
                serde_json::json!("369558361399480"),
            ),
            (
                serde_json::json!(18446744073709551615_u64),
                serde_json::json!("18446744073709551615"),
            ),
            (serde_json::json!(-1), serde_json::json!("-1")),
        ] {
            let image = serde_json::from_value::<ApiExampleImage>(serde_json::json!({
                "url": "https://image.civitai.com/example.jpeg",
                "meta": {"seed": seed, "steps": "24", "cfgScale": "7.5"}
            }))
            .unwrap()
            .into_public()
            .unwrap();
            let metadata = serde_json::to_value(&image.metadata).unwrap();
            assert_eq!(metadata["seed"], expected);
            assert_eq!(image.metadata.steps, Some(24));
            assert_eq!(image.metadata.cfg_scale, Some(7.5));
            assert_eq!(
                metadata["warnings"].as_array().unwrap().is_empty(),
                expected.is_number()
            );
        }
    }

    #[test]
    fn reports_unusable_optional_metadata_without_losing_the_image() {
        for meta in [
            serde_json::json!({
                "seed": "unknown", "steps": {}, "cfgScale": false,
                "prompt": ["unexpected"], "resources": [{"type": 42}]
            }),
            serde_json::json!("unexpected metadata"),
        ] {
            let image = serde_json::from_value::<ApiExampleImage>(serde_json::json!({
                "url": "https://image.civitai.com/example.jpeg", "meta": meta
            }))
            .unwrap()
            .into_public()
            .unwrap();
            assert!(image.metadata.seed.is_none());
            assert!(!serde_json::to_value(&image.metadata).unwrap()["warnings"]
                .as_array()
                .unwrap()
                .is_empty());
        }
    }

    #[test]
    fn summarizes_commercial_use_permissions_for_provenance() {
        let mut model = CivitaiModel {
            id: 1,
            name: "Model".to_owned(),
            kind: CivitaiModelKind::Checkpoint,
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
