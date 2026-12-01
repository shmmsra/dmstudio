use crate::StorageState;
use axum::extract::State as AxumState;
use axum::http::{header, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::any_service;
use axum::Router;
use base64::Engine;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, ErrorCode, ImageContent, ServerCapabilities, ServerConfig,
};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::tower::{
    StreamableHttpServerConfig, StreamableHttpService,
};
use rmcp::{tool, tool_handler, tool_router, ErrorData as McpError, Json};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, RwLock};
use tauri::{AppHandle, Manager};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

pub const MCP_PORT: u16 = 39127;
const MCP_PATH: &str = "/mcp";
const MAX_REQUEST_BODY_BYTES: usize = 96 * 1024 * 1024;
const MAX_MCP_IMAGE_RESPONSE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SOURCE_IMAGE_BYTES: usize = dmstudio_worker::protocol::MAX_SOURCE_IMAGE_BYTES;
const MAX_SOURCE_BASE64_BYTES: usize = MAX_SOURCE_IMAGE_BYTES.div_ceil(3) * 4;

#[derive(Default)]
pub struct McpServerState {
    token: Arc<RwLock<String>>,
    server: std::sync::Mutex<Option<ServerTask>>,
}

struct ServerTask {
    cancellation: CancellationToken,
    _handle: tauri::async_runtime::JoinHandle<()>,
}

#[derive(Deserialize, JsonSchema)]
struct RepoIdArgs {
    repo_id: String,
}

impl McpServerState {
    pub fn set_token(&self, token: String) -> Result<(), String> {
        *self
            .token
            .write()
            .map_err(|_| "MCP token state is unavailable.".to_owned())? = token;
        Ok(())
    }

    pub fn start(&self, app: AppHandle) -> Result<(), String> {
        let mut server = self
            .server
            .lock()
            .map_err(|_| "MCP server state is unavailable.".to_owned())?;
        if server.is_some() {
            return Ok(());
        }
        let (handle, cancellation) = start(app, Arc::clone(&self.token))
            .map_err(|error| format!("Cannot start the MCP server on port {MCP_PORT}: {error}"))?;
        *server = Some(ServerTask {
            cancellation,
            _handle: handle,
        });
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), String> {
        let server = self
            .server
            .lock()
            .map_err(|_| "MCP server state is unavailable.".to_owned())?
            .take();
        if let Some(server) = server {
            server.cancellation.cancel();
            server
                ._handle
                .await
                .map_err(|error| format!("MCP server shutdown failed: {error}"))?;
        }
        Ok(())
    }

    pub fn is_running(&self) -> bool {
        self.server
            .lock()
            .map(|server| server.is_some())
            .unwrap_or(false)
    }
}

#[derive(Deserialize, JsonSchema)]
struct GenerationRequestArgs {
    request: Value,
}

#[derive(Deserialize, JsonSchema)]
struct JobIdArgs {
    id: String,
}

#[derive(Deserialize, JsonSchema)]
struct GalleryNameArgs {
    name: String,
}

#[derive(Deserialize, JsonSchema)]
struct SourceImageArgs {
    name: String,
    data_base64: String,
}

#[derive(Deserialize, JsonSchema)]
struct MaskImageArgs {
    source_sha256: String,
    data_base64: String,
}

#[derive(Deserialize, JsonSchema)]
struct SearchArgs {
    query: String,
}

#[derive(Deserialize, JsonSchema)]
struct CatalogSearchArgs {
    query: String,
    /// OR categories: checkpoint, diffusion-model, text-encoder, vae, lora.
    /// Omit for legacy defaults; [] means all supported categories.
    /// CivitAI has no diffusion-model/text-encoder type and returns no matches
    /// for those alone. Hugging Face uses bounded discovery hints, not compatibility.
    model_types: Option<Vec<String>>,
}

#[derive(Deserialize, JsonSchema)]
struct HuggingFaceDownloadArgs {
    repo_id: String,
    file_path: String,
    revision: String,
    sha256: String,
}

#[derive(Deserialize, JsonSchema)]
struct CivitaiModelArgs {
    model_id: u64,
}

#[derive(Deserialize, JsonSchema)]
struct CivitaiDownloadArgs {
    model_id: u64,
    version_id: u64,
    file_id: u64,
    file_name: String,
    sha256: String,
}

#[derive(Deserialize, JsonSchema)]
struct DependencyPlanArgs {
    recipe_id: String,
    #[serde(default)]
    detection: Option<Value>,
}

#[derive(Deserialize, JsonSchema)]
struct DependencyDownloadArgs {
    recipe_id: String,
    #[serde(default)]
    detection: Option<Value>,
    approved_plan: Value,
}

#[derive(Deserialize, JsonSchema)]
struct HuggingFaceFilesArgs {
    repo_id: String,
    revision: String,
    file_paths: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
struct HuggingFaceDescriptionArgs {
    repo_id: String,
    revision: String,
}

#[derive(Deserialize, JsonSchema)]
struct CivitaiVersionArgs {
    model_id: u64,
    version_id: u64,
}

#[derive(Deserialize, JsonSchema)]
struct CivitaiFilesArgs {
    model_id: u64,
    version_id: u64,
    file_ids: Vec<u64>,
}

#[derive(Deserialize, JsonSchema)]
struct BookmarkArgs {
    bookmark: Value,
    bookmarked: bool,
}

#[derive(Deserialize, JsonSchema)]
struct GalleryRatingArgs {
    name: String,
    flagged: bool,
}

#[derive(Clone)]
struct McpTools {
    app: AppHandle,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl McpTools {
    fn new(app: AppHandle) -> Self {
        Self {
            app,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(description = "List the bundled supported model setups and their current status.")]
    fn list_catalog_recipes(&self) -> Result<Json<Value>, McpError> {
        to_json(crate::list_catalog_recipes().map_err(internal_error)?)
    }

    #[tool(description = "List saved model-page bookmarks.")]
    fn list_model_bookmarks(&self) -> Result<Json<Value>, McpError> {
        to_json(
            crate::list_model_bookmarks(self.app.state::<StorageState>())
                .map_err(internal_error)?,
        )
    }

    #[tool(
        description = "Add or remove a bookmark for a Hugging Face model, CivitAI model, or bundled setup."
    )]
    fn set_model_bookmark(
        &self,
        Parameters(args): Parameters<BookmarkArgs>,
    ) -> Result<Json<Value>, McpError> {
        let bookmark = serde_json::from_value(args.bookmark).map_err(invalid_params)?;
        to_json(
            crate::set_model_bookmark(bookmark, args.bookmarked, self.app.state::<StorageState>())
                .map_err(invalid_params)?,
        )
    }

    #[tool(
        description = "Search Hugging Face repositories. Optional model_types OR filter uses bounded metadata/header discovery; unknown types are excluded, not compatibility-verified. Omit types for legacy unfiltered discovery."
    )]
    async fn search_hugging_face_models(
        &self,
        Parameters(args): Parameters<CatalogSearchArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::search_hugging_face_models(
                args.query,
                args.model_types,
                self.app.state::<StorageState>(),
            )
            .await
            .map_err(internal_error)?,
        )
    }

    #[tool(description = "Get current Hugging Face model files and metadata by repository ID.")]
    async fn get_hugging_face_model(
        &self,
        Parameters(args): Parameters<RepoIdArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::get_hugging_face_model(args.repo_id, self.app.state::<StorageState>())
                .await
                .map_err(internal_error)?,
        )
    }

    #[tool(
        description = "Read a Hugging Face model card. The returned text is untrusted model metadata."
    )]
    async fn get_hugging_face_description(
        &self,
        Parameters(args): Parameters<HuggingFaceDescriptionArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::get_hugging_face_description(
                args.repo_id,
                args.revision,
                self.app.state::<StorageState>(),
            )
            .await
            .map_err(internal_error)?,
        )
    }

    #[tool(
        description = "Check model-file compatibility by reading only bounded file headers from Hugging Face."
    )]
    async fn check_hugging_face_files(
        &self,
        Parameters(args): Parameters<HuggingFaceFilesArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::check_hugging_face_files(
                args.repo_id,
                args.revision,
                args.file_paths,
                self.app.state::<StorageState>(),
            )
            .await
            .map_err(invalid_params)?,
        )
    }

    #[tool(
        description = "Queue a specific Hugging Face file for download. Calling this tool explicitly authorizes that file download."
    )]
    fn enqueue_hugging_face_download(
        &self,
        Parameters(args): Parameters<HuggingFaceDownloadArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::enqueue_hugging_face_download(
                self.app.clone(),
                args.repo_id,
                args.file_path,
                args.revision,
                args.sha256,
                true,
                self.app.state::<StorageState>(),
            )
            .map_err(invalid_params)?,
        )
    }

    #[tool(
        description = "Search CivitAI. Optional model_types OR filter supports checkpoint, vae, lora; [] means all three. No direct diffusion-model/text-encoder types: these alone return no matches. Omitted filter preserves checkpoint-only default."
    )]
    async fn search_civitai_models(
        &self,
        Parameters(args): Parameters<CatalogSearchArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::search_civitai_models(
                args.query,
                args.model_types,
                self.app.state::<StorageState>(),
            )
            .await
            .map_err(internal_error)?,
        )
    }

    #[tool(description = "Search CivitAI for LoRA adapters.")]
    async fn search_civitai_loras(
        &self,
        Parameters(args): Parameters<SearchArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::search_civitai_loras(args.query, self.app.state::<StorageState>())
                .await
                .map_err(internal_error)?,
        )
    }

    #[tool(description = "Get current CivitAI model versions and files by model ID.")]
    async fn get_civitai_model(
        &self,
        Parameters(args): Parameters<CivitaiModelArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::get_civitai_model(args.model_id, self.app.state::<StorageState>())
                .await
                .map_err(internal_error)?,
        )
    }

    #[tool(
        description = "List filtered CivitAI version examples with the generation metadata DM Studio can parse."
    )]
    async fn get_civitai_version_examples(
        &self,
        Parameters(args): Parameters<CivitaiVersionArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::get_civitai_version_examples(
                args.model_id,
                args.version_id,
                self.app.state::<StorageState>(),
            )
            .await
            .map_err(invalid_params)?,
        )
    }

    #[tool(
        description = "Check CivitAI model-file compatibility by reading only bounded file headers."
    )]
    async fn check_civitai_files(
        &self,
        Parameters(args): Parameters<CivitaiFilesArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::check_civitai_files(
                args.model_id,
                args.version_id,
                args.file_ids,
                self.app.state::<StorageState>(),
            )
            .await
            .map_err(invalid_params)?,
        )
    }

    #[tool(
        description = "Queue a specific CivitAI file for download. Calling this tool explicitly authorizes that file download."
    )]
    fn enqueue_civitai_download(
        &self,
        Parameters(args): Parameters<CivitaiDownloadArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::enqueue_civitai_download(
                self.app.clone(),
                args.model_id,
                args.version_id,
                args.file_id,
                args.file_name,
                args.sha256,
                true,
                self.app.state::<StorageState>(),
            )
            .map_err(invalid_params)?,
        )
    }

    #[tool(description = "Plan the required bundled model files before a setup download.")]
    async fn get_dependency_plan(
        &self,
        Parameters(args): Parameters<DependencyPlanArgs>,
    ) -> Result<Json<Value>, McpError> {
        let detection = args
            .detection
            .map(serde_json::from_value)
            .transpose()
            .map_err(invalid_params)?;
        to_json(
            crate::get_dependency_plan(args.recipe_id, detection, self.app.state::<StorageState>())
                .await
                .map_err(invalid_params)?,
        )
    }

    #[tool(description = "Queue the explicitly approved bundled setup plan for download.")]
    async fn confirm_dependency_download(
        &self,
        Parameters(args): Parameters<DependencyDownloadArgs>,
    ) -> Result<Json<Value>, McpError> {
        let detection = args
            .detection
            .map(serde_json::from_value)
            .transpose()
            .map_err(invalid_params)?;
        let approved_plan = serde_json::from_value(args.approved_plan).map_err(invalid_params)?;
        to_json(
            crate::confirm_dependency_download(
                self.app.clone(),
                args.recipe_id,
                detection,
                approved_plan,
                true,
                self.app.state::<StorageState>(),
            )
            .await
            .map_err(invalid_params)?,
        )
    }

    #[tool(description = "List active, completed, and failed model download jobs.")]
    fn list_download_jobs(&self) -> Result<Json<Value>, McpError> {
        to_json(
            crate::list_download_jobs(self.app.state::<StorageState>()).map_err(internal_error)?,
        )
    }

    #[tool(description = "Cancel a queued or active model download by its job ID.")]
    fn cancel_download_job(
        &self,
        Parameters(args): Parameters<JobIdArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::cancel_download_job(self.app.clone(), args.id, self.app.state::<StorageState>())
                .map_err(invalid_params)?,
        )
    }

    #[tool(description = "Retry a failed model download by its job ID.")]
    fn retry_download_job(
        &self,
        Parameters(args): Parameters<JobIdArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::retry_download_job(self.app.clone(), args.id, self.app.state::<StorageState>())
                .map_err(invalid_params)?,
        )
    }

    #[tool(description = "List local model files imported into DM Studio.")]
    async fn list_local_imports(&self) -> Result<Json<Value>, McpError> {
        to_json(
            crate::list_local_imports(self.app.state::<StorageState>())
                .await
                .map_err(internal_error)?,
        )
    }

    #[tool(
        description = "List installed and generation-ready image models and their supported settings."
    )]
    async fn list_generation_options(&self) -> Result<Json<Value>, McpError> {
        let response = crate::generation::get_generation_options(
            self.app.state::<StorageState>(),
            self.app
                .state::<dmstudio_worker::supervisor::WorkerSupervisor>(),
        )
        .await
        .map_err(internal_error)?;
        to_json(response)
    }

    #[tool(
        description = "List the current generation queue, including job status and output identities."
    )]
    fn list_generation_jobs(&self) -> Result<Json<Value>, McpError> {
        to_json(crate::generation::list_generation_jobs(
            self.app.state::<crate::generation::GenerationState>(),
        ))
    }

    #[tool(
        description = "Queue an image generation or supported edit. Supply a GenerationInput JSON object using the model and settings returned by list_generation_options. For a referenceImage setup, first use save_generation_source, then include referenceImage: {sourceSha256: <checksum>} without strength, imageToImage, inpainting, or LoRA adapters."
    )]
    async fn enqueue_generation(
        &self,
        Parameters(args): Parameters<GenerationRequestArgs>,
    ) -> Result<Json<Value>, McpError> {
        let input = serde_json::from_value(args.request)
            .map_err(|error| invalid_params(format!("Invalid generation request: {error}")))?;
        let response = crate::generation::enqueue_generation(input, self.app.clone())
            .await
            .map_err(invalid_params)?;
        to_json(response)
    }

    #[tool(description = "Cancel a queued or running generation job by its job ID.")]
    fn cancel_generation(
        &self,
        Parameters(args): Parameters<JobIdArgs>,
    ) -> Result<Json<Value>, McpError> {
        let response = crate::generation::cancel_generation(
            args.id,
            self.app.state::<crate::generation::GenerationState>(),
        )
        .map_err(invalid_params)?;
        to_json(response)
    }

    #[tool(description = "Retry a failed generation job by its job ID.")]
    fn retry_generation(
        &self,
        Parameters(args): Parameters<JobIdArgs>,
    ) -> Result<Json<Value>, McpError> {
        let response = crate::generation::retry_generation(
            args.id,
            self.app.state::<crate::generation::GenerationState>(),
        )
        .map_err(invalid_params)?;
        to_json(response)
    }

    #[tool(description = "List saved Gallery images and their recorded generation metadata.")]
    async fn list_gallery_images(&self) -> Result<Json<Value>, McpError> {
        let response = crate::gallery::list_gallery_images(
            self.app.state::<crate::generation::GenerationState>(),
            self.app.state::<StorageState>(),
        )
        .await
        .map_err(internal_error)?;
        to_json(response)
    }

    #[tool(
        description = "Retain a PNG, JPEG, or BMP source image for a supported reference edit, image-to-image, or inpainting request. Pass its bytes as base64 and use the returned checksum in the generation request."
    )]
    fn save_generation_source(
        &self,
        Parameters(args): Parameters<SourceImageArgs>,
    ) -> Result<Json<Value>, McpError> {
        let bytes = decode_image_data(args.data_base64)?;
        let response = crate::generation::retain_mcp_source_image(
            &self.app.state::<crate::generation::GenerationState>(),
            bytes,
            args.name,
        )
        .map_err(invalid_params)?;
        to_json(response)
    }

    #[tool(
        description = "Retain a mask PNG for a previously saved source image. The mask dimensions must exactly match the source image."
    )]
    fn save_generation_mask(
        &self,
        Parameters(args): Parameters<MaskImageArgs>,
    ) -> Result<Json<Value>, McpError> {
        let bytes = decode_image_data(args.data_base64)?;
        let response = crate::generation::retain_mcp_mask(
            &self.app.state::<crate::generation::GenerationState>(),
            &args.source_sha256,
            &bytes,
        )
        .map_err(invalid_params)?;
        to_json(response)
    }

    #[tool(
        description = "Check whether a saved Gallery image can be re-run with the current installed models."
    )]
    async fn check_gallery_rerun(
        &self,
        Parameters(args): Parameters<GalleryNameArgs>,
    ) -> Result<Json<Value>, McpError> {
        let response = crate::gallery::check_gallery_rerun(
            args.name,
            self.app.state::<StorageState>(),
            self.app.state::<crate::generation::GenerationState>(),
        )
        .await
        .map_err(invalid_params)?;
        to_json(response)
    }

    #[tool(description = "Get detailed metadata for a saved Gallery image.")]
    async fn get_gallery_image_details(
        &self,
        Parameters(args): Parameters<GalleryNameArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::gallery::get_gallery_image_details(
                args.name,
                self.app.state::<crate::generation::GenerationState>(),
                self.app.state::<StorageState>(),
            )
            .await
            .map_err(invalid_params)?,
        )
    }

    #[tool(description = "Mark a saved Gallery image as potentially NSFW or clear that label.")]
    async fn set_gallery_image_content_rating(
        &self,
        Parameters(args): Parameters<GalleryRatingArgs>,
    ) -> Result<Json<Value>, McpError> {
        to_json(
            crate::gallery::set_gallery_image_content_rating(
                args.name,
                args.flagged,
                self.app.state::<crate::generation::GenerationState>(),
                self.app.state::<StorageState>(),
            )
            .await
            .map_err(invalid_params)?,
        )
    }

    #[tool(description = "Read a saved Gallery image as MCP image content.")]
    async fn get_gallery_image(
        &self,
        Parameters(args): Parameters<GalleryNameArgs>,
    ) -> Result<CallToolResult, McpError> {
        let generation = self.app.state::<crate::generation::GenerationState>();
        let outputs = &generation.paths.outputs_dir;
        let path = dmstudio_data::gallery::output_path(outputs, &args.name)
            .map_err(|error| invalid_params(error.to_string()))?;
        let metadata = tokio::fs::metadata(&path)
            .await
            .map_err(|error| internal_error(format!("Cannot inspect Gallery image: {error}")))?;
        if metadata.len() > MAX_MCP_IMAGE_RESPONSE_BYTES {
            return Err(invalid_params(format!(
                "Gallery images larger than {MAX_MCP_IMAGE_RESPONSE_BYTES} bytes cannot be transferred through MCP."
            )));
        }
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|error| internal_error(format!("Cannot read Gallery image: {error}")))?;
        Ok(CallToolResult::success(vec![ContentBlock::Image(
            ImageContent::new(
                base64::engine::general_purpose::STANDARD.encode(bytes),
                "image/png",
            ),
        )]))
    }
}

#[tool_handler]
impl rmcp::ServerHandler for McpTools {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::default();
        info.instructions = Some(
            "DM Studio exposes local model discovery, generation, job, and Gallery workflows. Downloads and generation use the running desktop app and its existing queues.".into(),
        );
        info.capabilities = ServerCapabilities::builder().enable_tools().build();
        info
    }
}

pub fn start(
    app: AppHandle,
    token: Arc<RwLock<String>>,
) -> Result<(tauri::async_runtime::JoinHandle<()>, CancellationToken), io::Error> {
    let address = bind_address();
    let listener = std::net::TcpListener::bind(address)?;
    listener.set_nonblocking(true)?;
    let cancellation = CancellationToken::new();
    let server_cancellation = cancellation.clone();

    let handle = tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::from_std(listener) {
            Ok(listener) => listener,
            Err(error) => {
                crate::logging::event("mcp_server_start_failed");
                log::error!("MCP listener initialization failed: {error}");
                return;
            }
        };
        let service = StreamableHttpService::new(
            move || Ok(McpTools::new(app.clone())),
            Arc::new(LocalSessionManager::default()),
            streamable_http_config(server_cancellation.clone()),
        );
        let router = Router::new()
            .route(MCP_PATH, any_service(service))
            .layer(middleware::from_fn_with_state(token, authorize));
        if let Err(error) = axum::serve(listener, router)
            .with_graceful_shutdown(server_cancellation.cancelled_owned())
            .await
        {
            crate::logging::event("mcp_server_stopped_with_error");
            log::error!("MCP server stopped unexpectedly: {error}");
        }
    });
    Ok((handle, cancellation))
}

async fn authorize(
    AxumState(token): AxumState<Arc<RwLock<String>>>,
    request: Request<axum::body::Body>,
    next: Next,
) -> Response {
    if !token.read().is_ok_and(|token| authorized(&request, &token)) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(request).await
}

fn authorized(request: &Request<axum::body::Body>, token: &str) -> bool {
    let Some(value) = request.headers().get(header::AUTHORIZATION) else {
        return false;
    };
    let Ok(value) = value.to_str() else {
        return false;
    };
    let Some(candidate) = value.strip_prefix("Bearer ") else {
        return false;
    };
    !token.is_empty() && candidate.as_bytes() == token.as_bytes()
}

fn internal_error(message: impl std::fmt::Display) -> McpError {
    McpError::new(ErrorCode::INTERNAL_ERROR, message.to_string(), None)
}

fn invalid_params(message: impl std::fmt::Display) -> McpError {
    McpError::new(ErrorCode::INVALID_PARAMS, message.to_string(), None)
}

fn decode_image_data(data_base64: String) -> Result<Vec<u8>, McpError> {
    validate_source_base64_length(data_base64.len())?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_base64)
        .map_err(|error| invalid_params(format!("Invalid base64 image data: {error}")))?;
    if bytes.len() > MAX_SOURCE_IMAGE_BYTES {
        return Err(invalid_params(
            "The image exceeds DM Studio's source image size limit.",
        ));
    }
    Ok(bytes)
}

fn bind_address() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), MCP_PORT)
}

fn allowed_hosts() -> [String; 2] {
    [
        format!("127.0.0.1:{MCP_PORT}"),
        format!("localhost:{MCP_PORT}"),
    ]
}

fn streamable_http_config(cancellation: CancellationToken) -> StreamableHttpServerConfig {
    let mut config = StreamableHttpServerConfig::default();
    config.max_request_body_bytes = MAX_REQUEST_BODY_BYTES;
    config.cancellation_token = cancellation;
    config
        .with_allowed_hosts(allowed_hosts())
        .enforce_origin_validation()
}

fn validate_source_base64_length(encoded_len: usize) -> Result<(), McpError> {
    if encoded_len > MAX_SOURCE_BASE64_BYTES {
        return Err(invalid_params(
            "The base64 image payload exceeds DM Studio's source image size limit.",
        ));
    }
    Ok(())
}

fn to_json(value: impl Serialize) -> Result<Json<Value>, McpError> {
    serde_json::to_value(value)
        .map(Json)
        .map_err(internal_error)
}

pub fn connection_url() -> String {
    format!("http://127.0.0.1:{MCP_PORT}{MCP_PATH}")
}

pub fn generate_access_token() -> Result<String, String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| format!("Cannot generate MCP token: {error}"))?;
    let mut token = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        write!(&mut token, "{byte:02x}").expect("writing to a String cannot fail");
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_search_distinguishes_legacy_defaults_from_explicit_all_types() {
        let legacy: CatalogSearchArgs =
            serde_json::from_value(serde_json::json!({"query":"model"})).unwrap();
        assert!(legacy.model_types.is_none());
        let all: CatalogSearchArgs =
            serde_json::from_value(serde_json::json!({"query":"model","model_types":[]})).unwrap();
        assert_eq!(all.model_types, Some(Vec::new()));
        let selected: CatalogSearchArgs = serde_json::from_value(
            serde_json::json!({"query":"model","model_types":["vae","lora"]}),
        )
        .unwrap();
        assert_eq!(
            selected.model_types,
            Some(vec!["vae".to_owned(), "lora".to_owned()])
        );
        let lora: SearchArgs =
            serde_json::from_value(serde_json::json!({"query":"style"})).unwrap();
        assert_eq!(lora.query, "style");
    }

    #[test]
    fn requires_exact_bearer_token() {
        let make_request = |authorization: Option<&str>| {
            let mut request = Request::new(axum::body::Body::empty());
            if let Some(authorization) = authorization {
                request
                    .headers_mut()
                    .insert(header::AUTHORIZATION, authorization.parse().unwrap());
            }
            request
        };

        assert!(authorized(&make_request(Some("Bearer secret")), "secret"));
        assert!(!authorized(&make_request(None), "secret"));
        assert!(!authorized(&make_request(Some("Basic secret")), "secret"));
        assert!(!authorized(&make_request(Some("Bearer secret ")), "secret"));
        assert!(!authorized(&make_request(Some("Bearer secret")), ""));
    }

    #[test]
    fn publishes_the_stable_loopback_endpoint() {
        assert_eq!(connection_url(), "http://127.0.0.1:39127/mcp");
    }

    #[test]
    fn binds_only_to_loopback_and_limits_http_requests() {
        assert_eq!(bind_address(), "127.0.0.1:39127".parse().unwrap());
        assert_eq!(allowed_hosts(), ["127.0.0.1:39127", "localhost:39127"]);
        let config = streamable_http_config(CancellationToken::new());
        assert_eq!(config.max_request_body_bytes, MAX_REQUEST_BODY_BYTES);
    }

    #[test]
    fn bounds_encoded_source_image_before_decoding() {
        assert!(validate_source_base64_length(MAX_SOURCE_BASE64_BYTES).is_ok());
        assert!(validate_source_base64_length(MAX_SOURCE_BASE64_BYTES + 1).is_err());
        assert!(decode_image_data("not base64".to_owned()).is_err());
    }
}
