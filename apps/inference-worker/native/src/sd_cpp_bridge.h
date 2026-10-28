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

DMS_SD_EXPORT dms_sd_context* dms_sd_create(
    const char* model_path,
    const char* backend,
    int offload_to_cpu,
    int threads,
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
