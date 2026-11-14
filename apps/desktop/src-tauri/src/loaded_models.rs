//! Settings view of the models the inference worker keeps loaded, with
//! controls to unload them and limit how many stay loaded.

use crate::{generation, StorageState, API_VERSION, WORKER_IDLE_TTL};
use dmstudio_worker::backend::Backend;
use dmstudio_worker::protocol::{
    ComponentSlot, ModelComponent, ResidentModel, DEFAULT_RESIDENT_LIMIT, MAX_RESIDENT_LIMIT,
};
use dmstudio_worker::supervisor::{WorkerError, WorkerSupervisor};
use serde::Serialize;
use std::path::Path;
use tauri::State;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedModel {
    /// Opaque identity used to unload this model.
    key: String,
    /// The Models tab id, when the files belong to a known model.
    model_id: Option<String>,
    display_name: String,
    offload_to_cpu: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedModelsResponse {
    api_version: &'static str,
    /// Most recently used first.
    models: Vec<LoadedModel>,
    busy: bool,
    max_loaded_models: Option<u32>,
    default_max_loaded_models: u32,
    max_loaded_model_choices: Vec<u32>,
    idle_unload_minutes: u64,
}

fn backend_limits() -> (u32, Vec<u32>) {
    match Backend::for_current_platform() {
        Ok(Backend::Cuda) => (1, vec![1]),
        _ => (DEFAULT_RESIDENT_LIMIT, (1..=MAX_RESIDENT_LIMIT).collect()),
    }
}

fn key(model: &ResidentModel) -> String {
    serde_json::to_string(model).unwrap_or_default()
}

fn sorted(components: &[ModelComponent]) -> Vec<(ComponentSlot, &str)> {
    let mut files = components
        .iter()
        .map(|component| (component.slot, component.path.as_str()))
        .collect::<Vec<_>>();
    files.sort();
    files
}

fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_owned())
}

fn describe(storage: &StorageState, worker: &WorkerSupervisor) -> LoadedModelsResponse {
    let snapshot = worker.resident_models();
    let known = if snapshot.models.is_empty() {
        Vec::new()
    } else {
        generation::ready_model_files(&storage.registry, &storage.component_store)
            .unwrap_or_default()
    };
    let models = snapshot
        .models
        .iter()
        .map(|resident| {
            let matched = known.iter().find(|(_, _, (path, components))| {
                if resident.components.is_empty() {
                    path.as_ref()
                        .is_some_and(|path| path.to_string_lossy() == resident.model_path)
                } else {
                    sorted(components) == sorted(&resident.components)
                }
            });
            let fallback = || {
                let path = resident
                    .components
                    .first()
                    .map_or(resident.model_path.as_str(), |component| {
                        component.path.as_str()
                    });
                file_name(path)
            };
            LoadedModel {
                key: key(resident),
                model_id: matched.map(|(id, ..)| id.clone()),
                display_name: matched.map_or_else(fallback, |(_, name, ..)| name.clone()),
                offload_to_cpu: resident.offload_to_cpu,
            }
        })
        .collect();
    let (default_max_loaded_models, max_loaded_model_choices) = backend_limits();
    LoadedModelsResponse {
        api_version: API_VERSION,
        models,
        busy: snapshot.busy,
        max_loaded_models: snapshot.limit,
        default_max_loaded_models,
        max_loaded_model_choices,
        idle_unload_minutes: WORKER_IDLE_TTL.as_secs() / 60,
    }
}

fn message(error: WorkerError) -> String {
    match error {
        WorkerError::Busy => "An image is being generated. Try again when it finishes.".to_owned(),
        other => other.to_string(),
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| format!("Loaded models task failed: {error}"))?
}

#[tauri::command]
pub fn get_loaded_models(
    storage: State<'_, StorageState>,
    worker: State<'_, WorkerSupervisor>,
) -> LoadedModelsResponse {
    describe(&storage, &worker)
}

#[tauri::command]
pub async fn unload_loaded_model(
    key: String,
    storage: State<'_, StorageState>,
    worker: State<'_, WorkerSupervisor>,
) -> Result<LoadedModelsResponse, String> {
    let supervisor = worker.inner().clone();
    blocking(move || {
        let Some(model) = supervisor
            .resident_models()
            .models
            .into_iter()
            .find(|model| self::key(model) == key)
        else {
            return Ok(());
        };
        supervisor.unload_model(&model).map_err(message)
    })
    .await?;
    Ok(describe(&storage, &worker))
}

#[tauri::command]
pub async fn unload_all_loaded_models(
    storage: State<'_, StorageState>,
    worker: State<'_, WorkerSupervisor>,
) -> Result<LoadedModelsResponse, String> {
    let supervisor = worker.inner().clone();
    blocking(move || supervisor.unload_all().map_err(message)).await?;
    Ok(describe(&storage, &worker))
}

#[tauri::command]
pub async fn set_max_loaded_models(
    max_loaded_models: Option<u32>,
    storage: State<'_, StorageState>,
    worker: State<'_, WorkerSupervisor>,
) -> Result<LoadedModelsResponse, String> {
    let (_, choices) = backend_limits();
    if max_loaded_models.is_some_and(|max| !choices.contains(&max)) {
        return Err("Choose one of the offered loaded model limits.".to_owned());
    }
    let mut settings = storage
        .registry
        .get_settings()
        .map_err(|error| error.to_string())?;
    settings.max_loaded_models = max_loaded_models;
    storage
        .registry
        .set_settings(&settings)
        .map_err(|error| error.to_string())?;
    let supervisor = worker.inner().clone();
    blocking(move || {
        supervisor
            .set_resident_limit(max_loaded_models)
            .map_err(message)
    })
    .await?;
    Ok(describe(&storage, &worker))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_sets_match_regardless_of_order_and_unknown_files_show_their_name() {
        let component = |slot, path: &str| ModelComponent {
            slot,
            path: path.to_owned(),
        };
        let a = [
            component(ComponentSlot::Vae, "/m/vae.safetensors"),
            component(ComponentSlot::DiffusionModel, "/m/flux.gguf"),
        ];
        let b = [a[1].clone(), a[0].clone()];
        assert_eq!(sorted(&a), sorted(&b));
        assert_ne!(sorted(&a), sorted(&a[..1]));
        assert_eq!(file_name("/m/flux.gguf"), "flux.gguf");
    }
}
