#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <cuda.h>
#include <cuda_runtime_api.h>
#include <cstdio>
#include <cstdlib>

#ifdef DMS_CUDA_TRACE_SELF_CHECK

static void check(bool passed, const char* operation) {
    if (!passed) {
        std::fprintf(stderr, "CUDA allocation self-check failed: %s\n", operation);
        std::exit(1);
    }
}

int main() {
    void* device = nullptr;
    void* host = nullptr;
    CUdeviceptr direct = 0;
    check(cudaMalloc(&device, 16 * 1024 * 1024) == cudaSuccess, "cudaMalloc");
    check(cudaMallocHost(&host, 8 * 1024 * 1024) == cudaSuccess, "cudaMallocHost");
    check(cuMemAlloc(&direct, 4 * 1024 * 1024) == CUDA_SUCCESS, "cuMemAlloc");
    CUmemAllocationProp properties{};
    properties.type = CU_MEM_ALLOCATION_TYPE_PINNED;
    properties.location.type = CU_MEM_LOCATION_TYPE_DEVICE;
    properties.location.id = 0;
    size_t granularity = 0;
    check(cuMemGetAllocationGranularity(&granularity, &properties, CU_MEM_ALLOC_GRANULARITY_MINIMUM) == CUDA_SUCCESS,
          "cuMemGetAllocationGranularity");
    CUmemGenericAllocationHandle handle = 0;
    CUdeviceptr address = 0;
    check(cuMemCreate(&handle, granularity, &properties, 0) == CUDA_SUCCESS, "cuMemCreate");
    check(cuMemAddressReserve(&address, granularity, 0, 0, 0) == CUDA_SUCCESS, "cuMemAddressReserve");
    check(cuMemMap(address, granularity, 0, handle, 0) == CUDA_SUCCESS, "cuMemMap");
    // Releasing the handle does not free physical memory while a mapping holds it.
    check(cuMemRelease(handle) == CUDA_SUCCESS, "cuMemRelease");
    check(cuMemUnmap(address, granularity) == CUDA_SUCCESS, "cuMemUnmap");
    check(cuMemAddressFree(address, granularity) == CUDA_SUCCESS, "cuMemAddressFree");
    check(cuMemFree(direct) == CUDA_SUCCESS, "cuMemFree");
    check(cudaFreeHost(host) == cudaSuccess, "cudaFreeHost");
    check(cudaFree(device) == cudaSuccess, "cudaFree");
    std::printf("CUDA allocation self-check passed; VMM granularity=%zu\n", granularity);
}

#else

#include <cupti.h>
#include <cstdint>
#include <cstring>
#include <initializer_list>
#include <mutex>
#include <share.h>
#include <vector>
#include "../src/sd_cpp_bridge.h"

namespace {

struct Trace {
    std::mutex mutex;
    FILE* file = nullptr;
    uint64_t sequence = 0;
};

// Keep callback state alive until process termination; no CUDA teardown from DllMain.
Trace* trace = nullptr;
bool tracing_ready = false;
CUpti_SubscriberHandle subscriber;
thread_local unsigned runtime_depth = 0;
thread_local unsigned driver_depth = 0;

bool starts(const char* name, const char* prefix) {
    return std::strncmp(name, prefix, std::strlen(prefix)) == 0;
}

bool memory_operation(const char* name) {
    for (const char* prefix : {
             "cudaMalloc", "cudaFree", "cudaHostAlloc", "cudaHostRegister", "cudaHostUnregister",
             "cudaMemPool", "cudaIpcOpenMemHandle", "cudaIpcCloseMemHandle", "cudaImportExternalMemory",
             "cudaExternalMemoryGetMapped", "cudaDestroyExternalMemory",
             "cuMemAlloc", "cuMemFree", "cuMemHostAlloc", "cuMemHostRegister", "cuMemHostUnregister",
             "cuMemCreate", "cuMemRelease", "cuMemMap", "cuMemUnmap", "cuMemImport", "cuMemRetain",
             "cuMemPool", "cuArrayCreate", "cuArray3DCreate", "cuArrayDestroy", "cuMipmappedArray",
             "cuIpcOpenMemHandle", "cuIpcCloseMemHandle", "cuImportExternalMemory",
             "cuExternalMemoryGetMapped", "cuDestroyExternalMemory"}) {
        if (starts(name, prefix)) {
            return true;
        }
    }
    return false;
}

void emit(const char* event, const char* api, const char* kind, uint64_t id, uint64_t bytes,
          uint64_t address = 0, uint64_t offset = 0, unsigned flags = 0, int status = 0) {
    std::lock_guard<std::mutex> lock(trace->mutex);
    const int written = std::fprintf(
        trace->file,
        "{\"event\":\"%s\",\"api\":\"%s\",\"kind\":\"%s\",\"id\":%llu,\"bytes\":%llu,"
        "\"address\":%llu,\"offset\":%llu,\"flags\":%u,\"status\":%d,\"sequence\":%llu,\"ticks\":%llu}\n",
        event, api, kind, static_cast<unsigned long long>(id), static_cast<unsigned long long>(bytes),
        static_cast<unsigned long long>(address), static_cast<unsigned long long>(offset), flags, status,
        static_cast<unsigned long long>(++trace->sequence), static_cast<unsigned long long>(GetTickCount64()));
    if (written < 0 || std::fflush(trace->file) != 0) {
        std::fputs("CUDA memory trace write failed\n", stderr);
        std::abort();
    }
}

uint64_t pointer(void* value) {
    return static_cast<uint64_t>(reinterpret_cast<uintptr_t>(value));
}

void CUPTIAPI callback(void*, CUpti_CallbackDomain domain, CUpti_CallbackId cbid, const void* data) {
    const auto* info = static_cast<const CUpti_CallbackData*>(data);
    if (info->functionName == nullptr || !memory_operation(info->functionName)) {
        return;
    }
    unsigned& depth = domain == CUPTI_CB_DOMAIN_RUNTIME_API ? runtime_depth : driver_depth;
    if (info->callbackSite == CUPTI_API_ENTER) {
        ++depth;
        return;
    }
    if (depth == 0) {
        emit("error", info->functionName, "unbalanced_callback", 0, 0);
        return;
    }
    --depth;
    if (depth != 0 || (domain == CUPTI_CB_DOMAIN_DRIVER_API && runtime_depth != 0)) {
        return; // Runtime and nested driver callbacks describe the same allocation.
    }
    const char* api = info->functionName;
    if (info->functionReturnValue == nullptr) {
        emit("error", api, "missing_status", 0, 0);
        return;
    }
    const int status = *static_cast<const int*>(info->functionReturnValue);
    if (status != 0) {
        emit("api_error", api, "", 0, 0, 0, 0, 0, status);
        return;
    }
    const void* params = info->functionParams;
    if (domain == CUPTI_CB_DOMAIN_RUNTIME_API) {
        switch (cbid) {
            case CUPTI_RUNTIME_TRACE_CBID_cudaMalloc_v3020: {
                const auto* p = static_cast<const cudaMalloc_v3020_params*>(params);
                emit("alloc", api, "device", pointer(*p->devPtr), p->size);
                return;
            }
            case CUPTI_RUNTIME_TRACE_CBID_cudaMallocManaged_v6000: {
                const auto* p = static_cast<const cudaMallocManaged_v6000_params*>(params);
                emit("alloc", api, "managed", pointer(*p->devPtr), p->size, 0, 0, p->flags);
                return;
            }
            case CUPTI_RUNTIME_TRACE_CBID_cudaMallocHost_v3020: {
                const auto* p = static_cast<const cudaMallocHost_v3020_params*>(params);
                emit("alloc", api, "host", pointer(*p->ptr), p->size);
                return;
            }
            case CUPTI_RUNTIME_TRACE_CBID_cudaHostAlloc_v3020: {
                const auto* p = static_cast<const cudaHostAlloc_v3020_params*>(params);
                emit("alloc", api, "host", pointer(*p->pHost), p->size, 0, 0, p->flags);
                return;
            }
            case CUPTI_RUNTIME_TRACE_CBID_cudaFree_v3020: {
                const auto* p = static_cast<const cudaFree_v3020_params*>(params);
                emit("free", api, "device_or_managed", pointer(p->devPtr), 0);
                return;
            }
            case CUPTI_RUNTIME_TRACE_CBID_cudaFreeHost_v3020: {
                const auto* p = static_cast<const cudaFreeHost_v3020_params*>(params);
                emit("free", api, "host", pointer(p->ptr), 0);
                return;
            }
        }
    } else {
        switch (cbid) {
            case CUPTI_DRIVER_TRACE_CBID_cuMemAlloc_v2: {
                const auto* p = static_cast<const cuMemAlloc_v2_params*>(params);
                emit("alloc", api, "device", *p->dptr, p->bytesize);
                return;
            }
            case CUPTI_DRIVER_TRACE_CBID_cuMemAllocHost_v2: {
                const auto* p = static_cast<const cuMemAllocHost_v2_params*>(params);
                emit("alloc", api, "host", pointer(*p->pp), p->bytesize);
                return;
            }
            case CUPTI_DRIVER_TRACE_CBID_cuMemHostAlloc:
            case CUPTI_DRIVER_TRACE_CBID_cuMemHostAlloc_v2: {
                const auto* p = static_cast<const cuMemHostAlloc_params*>(params);
                emit("alloc", api, "host", pointer(*p->pp), p->bytesize, 0, 0, p->Flags);
                return;
            }
            case CUPTI_DRIVER_TRACE_CBID_cuMemAllocManaged: {
                const auto* p = static_cast<const cuMemAllocManaged_params*>(params);
                emit("alloc", api, "managed", *p->dptr, p->bytesize, 0, 0, p->flags);
                return;
            }
            case CUPTI_DRIVER_TRACE_CBID_cuMemFree_v2: {
                const auto* p = static_cast<const cuMemFree_v2_params*>(params);
                emit("free", api, "device_or_managed", p->dptr, 0);
                return;
            }
            case CUPTI_DRIVER_TRACE_CBID_cuMemFreeHost: {
                const auto* p = static_cast<const cuMemFreeHost_params*>(params);
                emit("free", api, "host", pointer(p->p), 0);
                return;
            }
            case CUPTI_DRIVER_TRACE_CBID_cuMemCreate: {
                const auto* p = static_cast<const cuMemCreate_params*>(params);
                if (p->prop->location.type != CU_MEM_LOCATION_TYPE_DEVICE ||
                    p->prop->type != CU_MEM_ALLOCATION_TYPE_PINNED || p->prop->location.id != 0) {
                    emit("unsupported", api, "vmm_location_or_type", 0, 0);
                } else {
                    emit("vmm_create", api, "device", *p->handle, p->size);
                }
                return;
            }
            case CUPTI_DRIVER_TRACE_CBID_cuMemMap: {
                const auto* p = static_cast<const cuMemMap_params*>(params);
                emit("vmm_map", api, "device", p->handle, p->size, p->ptr, p->offset);
                return;
            }
            case CUPTI_DRIVER_TRACE_CBID_cuMemRelease: {
                const auto* p = static_cast<const cuMemRelease_params*>(params);
                emit("vmm_release", api, "device", p->handle, 0);
                return;
            }
            case CUPTI_DRIVER_TRACE_CBID_cuMemUnmap: {
                const auto* p = static_cast<const cuMemUnmap_params*>(params);
                emit("vmm_unmap", api, "device", 0, p->size, p->ptr);
                return;
            }
        }
    }
    emit("unsupported", api, "", 0, 0);
}

bool check(CUptiResult result, const char* operation) {
    if (result != CUPTI_SUCCESS) {
        const char* message = nullptr;
        cuptiGetResultString(result, &message);
        std::fprintf(stderr, "CUDA memory tracing %s failed: %s (%d)\n",
                     operation, message == nullptr ? "unknown CUPTI error" : message, result);
        emit("error", operation, "cupti_initialization", 0, 0, 0, 0, 0, result);
        return false;
    }
    return true;
}

void finish_trace() {
    if (tracing_ready) {
        if (!check(cuptiUnsubscribe(subscriber), "unsubscribe")) {
            std::abort();
        }
        emit("finished", "CUPTI", "", 0, 0);
        tracing_ready = false;
    }
}

} // namespace

extern "C" __declspec(dllexport) int InitializeInjection() {
    if (trace != nullptr) {
        return tracing_ready ? 1 : 0;
    }
    const char* path = std::getenv("DMS_CUDA_MEMORY_TRACE");
    if (path == nullptr) {
        std::fputs("Set DMS_CUDA_MEMORY_TRACE for CUDA injection\n", stderr);
        return 0;
    }
    trace = new Trace();
    trace->file = _fsopen(path, "wb", _SH_DENYWR);
    if (trace->file == nullptr) {
        std::fputs("Cannot open DMS_CUDA_MEMORY_TRACE output\n", stderr);
        return 0;
    }
    std::fprintf(trace->file, "{\"event\":\"initialized\",\"schemaVersion\":1,\"pid\":%lu}\n",
                 GetCurrentProcessId());
    if (std::fflush(trace->file) != 0) {
        std::fputs("Cannot flush CUDA trace initialization\n", stderr);
        return 0;
    }
    if (!check(cuptiSubscribe(&subscriber, callback, nullptr), "subscribe")) {
        return 0;
    }
    if (!check(cuptiEnableDomain(1, subscriber, CUPTI_CB_DOMAIN_DRIVER_API), "driver_callbacks") ||
        !check(cuptiEnableDomain(1, subscriber, CUPTI_CB_DOMAIN_RUNTIME_API), "runtime_callbacks")) {
        if (!check(cuptiUnsubscribe(subscriber), "failed_initialization_unsubscribe")) {
            std::abort();
        }
        return 0;
    }
    emit("ready", "CUPTI", "", 0, 0);
    tracing_ready = true;
    return 1;
}

namespace {

struct Bridge {
    decltype(&dms_sd_sampling_progress_v1) sampling_progress = nullptr;
    decltype(&dms_sd_create) create = nullptr;
    decltype(&dms_sd_create_ex) create_ex = nullptr;
    decltype(&dms_sd_create_with_flash_attention) create_with_flash_attention = nullptr;
    decltype(&dms_sd_create_with_loras) create_with_loras = nullptr;
    decltype(&dms_sd_generate) generate = nullptr;
    decltype(&dms_sd_generate_ex) generate_ex = nullptr;
    decltype(&dms_sd_generate_with_loras) generate_with_loras = nullptr;
    decltype(&dms_sd_cancel) cancel = nullptr;
    decltype(&dms_sd_destroy) destroy = nullptr;
    bool ready = false;
};

Bridge bridge;
std::once_flag bridge_initialization;

void load_bridge() {
    if (!InitializeInjection()) {
        std::fputs("Test-only tracing proxy initialization failed\n", stderr);
        return;
    }
    const DWORD length = GetEnvironmentVariableW(L"DMS_CUDA_TRACE_BRIDGE", nullptr, 0);
    if (length == 0) {
        emit("error", "proxy", "missing_bridge_path", 0, 0);
        finish_trace();
        return;
    }
    std::vector<wchar_t> path(length);
    if (GetEnvironmentVariableW(L"DMS_CUDA_TRACE_BRIDGE", path.data(), length) != length - 1) {
        emit("error", "proxy", "invalid_bridge_path", 0, 0);
        finish_trace();
        return;
    }
    HMODULE library = LoadLibraryW(path.data());
    if (library == nullptr) {
        emit("error", "proxy", "bridge_load_failed", 0, 0, 0, 0, 0, GetLastError());
        finish_trace();
        return;
    }
    bridge.sampling_progress = reinterpret_cast<decltype(bridge.sampling_progress)>(
        GetProcAddress(library, "dms_sd_sampling_progress_v1"));
    bridge.create = reinterpret_cast<decltype(bridge.create)>(GetProcAddress(library, "dms_sd_create"));
    bridge.create_ex = reinterpret_cast<decltype(bridge.create_ex)>(GetProcAddress(library, "dms_sd_create_ex"));
    bridge.create_with_flash_attention = reinterpret_cast<decltype(bridge.create_with_flash_attention)>(
        GetProcAddress(library, "dms_sd_create_with_flash_attention"));
    bridge.create_with_loras = reinterpret_cast<decltype(bridge.create_with_loras)>(
        GetProcAddress(library, "dms_sd_create_with_loras"));
    bridge.generate = reinterpret_cast<decltype(bridge.generate)>(GetProcAddress(library, "dms_sd_generate"));
    bridge.generate_ex = reinterpret_cast<decltype(bridge.generate_ex)>(GetProcAddress(library, "dms_sd_generate_ex"));
    bridge.generate_with_loras = reinterpret_cast<decltype(bridge.generate_with_loras)>(
        GetProcAddress(library, "dms_sd_generate_with_loras"));
    bridge.cancel = reinterpret_cast<decltype(bridge.cancel)>(GetProcAddress(library, "dms_sd_cancel"));
    bridge.destroy = reinterpret_cast<decltype(bridge.destroy)>(GetProcAddress(library, "dms_sd_destroy"));
    bridge.ready = bridge.sampling_progress && bridge.create && bridge.create_ex &&
                   bridge.create_with_flash_attention && bridge.create_with_loras &&
                   bridge.generate && bridge.generate_ex && bridge.generate_with_loras &&
                   bridge.cancel && bridge.destroy;
    if (!bridge.ready) {
        emit("error", "proxy", "missing_bridge_exports", 0, 0);
        finish_trace();
    }
}

} // namespace

extern "C" int dms_sd_sampling_progress_v1() {
    std::call_once(bridge_initialization, load_bridge);
    if (!bridge.ready || !tracing_ready) {
        return 0;
    }
    const int version = bridge.sampling_progress();
    if (version != 1) {
        emit("error", "proxy", "unsupported_sampling_progress", 0, 0);
        finish_trace();
    }
    return version;
}

extern "C" dms_sd_context* dms_sd_create(
    const char* model, const char* backend, int offload, int threads, char* error, size_t capacity) {
    std::call_once(bridge_initialization, load_bridge);
    if (!bridge.ready || !tracing_ready) {
        if (error != nullptr && capacity > 0) {
            std::snprintf(error, capacity, "test-only CUDA tracing proxy failed to initialize; inspect stderr and trace");
        }
        finish_trace();
        return nullptr;
    }
    auto* context = bridge.create(model, backend, offload, threads, error, capacity);
    if (context == nullptr) {
        finish_trace();
    }
    return context;
}

extern "C" dms_sd_context* dms_sd_create_ex(
    const dms_sd_model_file* files, size_t count, const char* backend, int offload, int threads,
    char* error, size_t capacity) {
    std::call_once(bridge_initialization, load_bridge);
    if (!bridge.ready || !tracing_ready) {
        if (error != nullptr && capacity > 0) {
            std::snprintf(error, capacity, "test-only CUDA tracing proxy failed to initialize; inspect stderr and trace");
        }
        finish_trace();
        return nullptr;
    }
    auto* context = bridge.create_ex(files, count, backend, offload, threads, error, capacity);
    if (context == nullptr) {
        finish_trace();
    }
    return context;
}

extern "C" dms_sd_context* dms_sd_create_with_flash_attention(
    const dms_sd_model_file* files, size_t count, const char* backend, int offload, int threads,
    const char* flash_attention, char* error, size_t capacity) {
    std::call_once(bridge_initialization, load_bridge);
    if (!bridge.ready || !tracing_ready) {
        if (error != nullptr && capacity > 0) {
            std::snprintf(error, capacity, "test-only CUDA tracing proxy failed to initialize; inspect stderr and trace");
        }
        finish_trace();
        return nullptr;
    }
    auto* context = bridge.create_with_flash_attention(
        files, count, backend, offload, threads, flash_attention, error, capacity);
    if (context == nullptr) {
        finish_trace();
    }
    return context;
}

extern "C" dms_sd_context* dms_sd_create_with_loras(
    const dms_sd_model_file* files, size_t count, const char* backend, int offload, int threads,
    const char* flash_attention, char* error, size_t capacity) {
    std::call_once(bridge_initialization, load_bridge);
    if (!bridge.ready || !tracing_ready) {
        if (error != nullptr && capacity > 0) {
            std::snprintf(error, capacity, "test-only CUDA tracing proxy failed to initialize; inspect stderr and trace");
        }
        finish_trace();
        return nullptr;
    }
    auto* context = bridge.create_with_loras(
        files, count, backend, offload, threads, flash_attention, error, capacity);
    if (context == nullptr) {
        finish_trace();
    }
    return context;
}

extern "C" int dms_sd_generate(
    dms_sd_context* context, const char* prompt, const char* output, int width, int height,
    int steps, long long seed, dms_sd_progress_callback progress, void* user, char* error, size_t capacity) {
    if (!bridge.ready) {
        if (error != nullptr && capacity > 0) {
            std::snprintf(error, capacity, "test-only CUDA tracing proxy is not initialized");
        }
        return 1;
    }
    return bridge.generate(context, prompt, output, width, height, steps, seed, progress, user, error, capacity);
}

extern "C" int dms_sd_generate_ex(
    dms_sd_context* context, const dms_sd_generation_params* params, dms_sd_progress_callback progress,
    dms_sd_preview_callback preview, void* user, char* error, size_t capacity) {
    if (!bridge.ready) {
        if (error != nullptr && capacity > 0) {
            std::snprintf(error, capacity, "test-only CUDA tracing proxy is not initialized");
        }
        return 1;
    }
    return bridge.generate_ex(context, params, progress, preview, user, error, capacity);
}

extern "C" int dms_sd_generate_with_loras(
    dms_sd_context* context, const dms_sd_generation_params* params,
    const dms_sd_lora* loras, size_t count, dms_sd_progress_callback progress,
    dms_sd_preview_callback preview, void* user, char* error, size_t capacity) {
    if (!bridge.ready) {
        if (error != nullptr && capacity > 0) {
            std::snprintf(error, capacity, "test-only CUDA tracing proxy is not initialized");
        }
        return 1;
    }
    return bridge.generate_with_loras(context, params, loras, count, progress, preview, user, error, capacity);
}

extern "C" void dms_sd_cancel(dms_sd_context* context) {
    if (bridge.ready) {
        bridge.cancel(context);
    } else {
        std::fputs("Cannot cancel through an uninitialized CUDA tracing proxy\n", stderr);
    }
}

extern "C" void dms_sd_destroy(dms_sd_context* context) {
    if (bridge.ready) {
        bridge.destroy(context);
        // The worker unloads this proxy next; CUPTI must not retain its callbacks.
        finish_trace();
    } else {
        std::fputs("Cannot destroy through an uninitialized CUDA tracing proxy\n", stderr);
    }
}

#endif
