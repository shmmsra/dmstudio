#ifndef DMSTUDIO_SD_CPP_BRIDGE_H
#define DMSTUDIO_SD_CPP_BRIDGE_H

#include <stddef.h>
#include <stdint.h>

#ifdef _WIN32
#define DMS_SD_EXPORT __declspec(dllexport)
#else
#define DMS_SD_EXPORT __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif

typedef struct dms_sd_context dms_sd_context;
typedef void (*dms_sd_progress_callback)(int step, int steps, void* user_data);
/* Called after a preview image has been written to preview_path. */
typedef void (*dms_sd_preview_callback)(int step, int steps, void* user_data);

/* Optional fields use NULL (strings) or a negative cfg_scale to request the
 * pinned runtime's model defaults. */
typedef struct dms_sd_generation_params {
    const char* prompt;
    const char* negative_prompt;
    const char* output_path;
    const char* preview_path;
    const char* sample_method;
    const char* scheduler;
    int width;
    int height;
    int steps;
    float cfg_scale;
    long long seed;
    const uint8_t* init_image_data;
    int init_image_width;
    int init_image_height;
    float strength;
    const float* sigmas;
    int sigmas_count;
    float flow_shift;
} dms_sd_generation_params;

/* One file to load into a runtime slot: "model" (a full checkpoint), or
 * "diffusion_model" with optional "clip_l", "t5xxl", and "vae". A request
 * names exactly one of "model" or "diffusion_model" and each slot once. */
typedef struct dms_sd_model_file {
    const char* slot;
    const char* path;
} dms_sd_model_file;

typedef struct dms_sd_lora {
    const char* path;
    float weight;
} dms_sd_lora;

/* Binary runtime mask and post-generation blend alpha at output dimensions. */
typedef struct dms_sd_mask_params {
    const uint8_t* mask_data;
    const uint8_t* blend_alpha;
    int width;
    int height;
} dms_sd_mask_params;

typedef struct dms_sd_reference_image {
    const uint8_t* data;
    int width;
    int height;
} dms_sd_reference_image;

/* Returns 1 when progress callbacks report sampling steps only. */
DMS_SD_EXPORT int dms_sd_sampling_progress_v1(void);
DMS_SD_EXPORT int dms_sd_extended_components_v1(void);
DMS_SD_EXPORT int dms_sd_sampling_schedule_v1(void);
DMS_SD_EXPORT dms_sd_context* dms_sd_create(
    const char* model_path,
    const char* backend,
    int offload_to_cpu,
    int threads,
    char* error,
    size_t error_capacity);
DMS_SD_EXPORT dms_sd_context* dms_sd_create_ex(
    const dms_sd_model_file* files,
    size_t file_count,
    const char* backend,
    int offload_to_cpu,
    int threads,
    char* error,
    size_t error_capacity);
DMS_SD_EXPORT dms_sd_context* dms_sd_create_with_flash_attention(
    const dms_sd_model_file* files,
    size_t file_count,
    const char* backend,
    int offload_to_cpu,
    int threads,
    const char* flash_attention,
    char* error,
    size_t error_capacity);
DMS_SD_EXPORT dms_sd_context* dms_sd_create_with_loras(
    const dms_sd_model_file* files,
    size_t file_count,
    const char* backend,
    int offload_to_cpu,
    int threads,
    const char* flash_attention,
    char* error,
    size_t error_capacity);
DMS_SD_EXPORT int dms_sd_generate(
    dms_sd_context* context,
    const char* prompt,
    const char* output_path,
    int width,
    int height,
    int steps,
    long long seed,
    dms_sd_progress_callback progress,
    void* progress_user_data,
    char* error,
    size_t error_capacity);
DMS_SD_EXPORT int dms_sd_generate_ex(
    dms_sd_context* context,
    const dms_sd_generation_params* params,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity);
DMS_SD_EXPORT int dms_sd_generate_with_reference_v1(
    dms_sd_context* context,
    const dms_sd_generation_params* params,
    const dms_sd_reference_image* reference,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity);
DMS_SD_EXPORT int dms_sd_generate_with_loras(
    dms_sd_context* context,
    const dms_sd_generation_params* params,
    const dms_sd_lora* loras,
    size_t lora_count,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity);
DMS_SD_EXPORT int dms_sd_generate_with_image_and_loras(
    dms_sd_context* context,
    const dms_sd_generation_params* params,
    const dms_sd_lora* loras,
    size_t lora_count,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity);
DMS_SD_EXPORT int dms_sd_generate_with_mask_v1(
    dms_sd_context* context,
    const dms_sd_generation_params* params,
    const dms_sd_mask_params* mask,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity);
DMS_SD_EXPORT int dms_sd_generate_with_mask_and_loras_v1(
    dms_sd_context* context,
    const dms_sd_generation_params* params,
    const dms_sd_mask_params* mask,
    const dms_sd_lora* loras,
    size_t lora_count,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity);
DMS_SD_EXPORT void dms_sd_cancel(dms_sd_context* context);
DMS_SD_EXPORT void dms_sd_destroy(dms_sd_context* context);
#ifdef __APPLE__
DMS_SD_EXPORT int dms_sd_process_memory_footprint(
    uint64_t* current_bytes,
    uint64_t* lifetime_peak_bytes);
#endif

#ifdef __cplusplus
}
#endif

#endif
