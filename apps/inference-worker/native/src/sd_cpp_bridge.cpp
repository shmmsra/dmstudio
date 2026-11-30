#include "sd_cpp_bridge.h"

#include "stable-diffusion.h"

#if !defined(DMSTUDIO_REQUIRED_LORA_VERIFICATION) || DMSTUDIO_REQUIRED_LORA_VERIFICATION != 1
#error "DM Studio requires the pinned fail-closed LoRA runtime patch"
#endif
#if !defined(DMSTUDIO_SAMPLING_PROGRESS) || DMSTUDIO_SAMPLING_PROGRESS != 1
#error "DM Studio requires the pinned sampling-progress runtime patch"
#endif

#include <cstdio>
#include <atomic>
#include <cctype>
#include <cmath>
#include <cstring>
#include <exception>
#include <fstream>
#include <string>
#include <vector>
#ifdef __APPLE__
#include <libproc.h>
#include <sys/resource.h>
#include <unistd.h>
#endif

struct dms_sd_context {
    sd_ctx_t* runtime;
};

namespace {

std::atomic<bool> generation_out_of_memory{false};

struct ProgressContext {
    dms_sd_progress_callback callback;
    void* user_data;
};

struct CompositeContext {
    const uint8_t* source;
    const uint8_t* alpha;
    int width;
    int height;
};

struct PreviewContext {
    dms_sd_preview_callback callback;
    void* user_data;
    const char* path;
    const CompositeContext* composite;
};

bool contains_case_insensitive(const char* text, const char* phrase) {
    if (text == nullptr) {
        return false;
    }
    for (const char* start = text; *start != '\0'; ++start) {
        const char* candidate = start;
        const char* expected = phrase;
        while (*candidate != '\0' && *expected != '\0' &&
               std::tolower(static_cast<unsigned char>(*candidate)) ==
                   std::tolower(static_cast<unsigned char>(*expected))) {
            ++candidate;
            ++expected;
        }
        if (*expected == '\0') {
            return true;
        }
    }
    return false;
}

bool is_memory_failure(const char* text) {
    return contains_case_insensitive(text, "out of memory") ||
           contains_case_insensitive(text, "failed to allocate") ||
           contains_case_insensitive(text, "allocation failed") ||
           contains_case_insensitive(text, "bad_alloc");
}

void set_error(char* buffer, size_t capacity, const char* message) {
    if (buffer != nullptr && capacity > 0) {
        std::snprintf(buffer, capacity, "%s", message);
    }
}

void progress_callback(int step, int steps, float, void* user_data) {
    auto* context = static_cast<ProgressContext*>(user_data);
    if (context != nullptr && context->callback != nullptr) {
        context->callback(step, steps, context->user_data);
    }
}

void suppress_progress(int, int, float, void*) {}

class ScopedRuntimeCallbacks {
public:
    explicit ScopedRuntimeCallbacks(ProgressContext* context) {
        sd_set_progress_callback(suppress_progress, nullptr);
        sd_set_sampling_progress_callback(progress_callback, context);
        sd_set_preview_callback(nullptr, PREVIEW_NONE, 0, false, false, nullptr);
    }

    ~ScopedRuntimeCallbacks() {
        sd_set_sampling_progress_callback(nullptr, nullptr);
        sd_set_preview_callback(nullptr, PREVIEW_NONE, 0, false, false, nullptr);
    }

    ScopedRuntimeCallbacks(const ScopedRuntimeCallbacks&) = delete;
    ScopedRuntimeCallbacks& operator=(const ScopedRuntimeCallbacks&) = delete;
};

void log_to_stderr(enum sd_log_level_t, const char* text, void*) {
    if (text != nullptr) {
        if (is_memory_failure(text)) {
            generation_out_of_memory.store(true);
        }
        std::fputs(text, stderr);
        std::fflush(stderr);
    }
}

bool write_ppm(
    const sd_image_t& image,
    const char* output_path,
    const CompositeContext* composite = nullptr) {
    if (image.data == nullptr || image.width <= 0 || image.height <= 0 ||
        (image.channel != 3 && image.channel != 4)) {
        return false;
    }
    if (composite != nullptr &&
        (image.channel != 3 || composite->source == nullptr || composite->alpha == nullptr ||
         composite->width <= 0 || composite->height <= 0)) {
        return false;
    }

    std::ofstream output(output_path, std::ios::binary);
    if (!output) {
        return false;
    }
    const uint32_t width = composite == nullptr ? image.width : composite->width;
    const uint32_t height = composite == nullptr ? image.height : composite->height;
    if (image.channel == 4) {
        output << "P7\nWIDTH " << width << "\nHEIGHT " << height
               << "\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n";
    } else {
        output << "P6\n" << width << " " << height << "\n255\n";
    }
    for (size_t pixel = 0; pixel < size_t(width) * height; ++pixel) {
        const uint32_t x = pixel % width;
        const uint32_t y = pixel / width;
        const size_t sx = ((uint64_t(x) * 2 + 1) * image.width) / (uint64_t(width) * 2);
        const size_t sy = ((uint64_t(y) * 2 + 1) * image.height) / (uint64_t(height) * 2);
        const uint8_t* source = image.data + (sy * image.width + sx) * image.channel;
        if (composite == nullptr) {
            output.write(reinterpret_cast<const char*>(source), image.channel);
        } else {
            const unsigned alpha = composite->alpha[pixel];
            uint8_t blended[3];
            for (int channel = 0; channel < 3; ++channel) {
                blended[channel] = static_cast<uint8_t>(
                    (unsigned(source[channel]) * alpha +
                     unsigned(composite->source[pixel * 3 + channel]) * (255 - alpha) + 127) / 255);
            }
            output.write(reinterpret_cast<const char*>(blended), 3);
        }
    }
    return output.good();
}

// Writes beside the destination and renames so readers never see a partial file.
bool write_ppm_atomically(
    const sd_image_t& image,
    const char* path,
    const CompositeContext* composite) {
    std::string temporary = std::string(path) + ".partial";
    if (!write_ppm(image, temporary.c_str(), composite)) {
        std::remove(temporary.c_str());
        return false;
    }
    std::remove(path);
    return std::rename(temporary.c_str(), path) == 0;
}

void preview_callback(int step, int frame_count, sd_image_t* frames, bool, void* user_data) {
    auto* context = static_cast<PreviewContext*>(user_data);
    if (context == nullptr || context->callback == nullptr || frames == nullptr || frame_count < 1) {
        return;
    }
    if (write_ppm_atomically(frames[0], context->path, context->composite)) {
        context->callback(step, sd_get_preview_info().total_steps, context->user_data);
    }
}

// Runtime slots a request may name (ADR-025). A new kind of model file is
// one row here plus the matching worker-protocol slot.
struct ModelSlot {
    const char* name;
    const char* sd_ctx_params_t::*field;
};
constexpr ModelSlot kModelSlots[] = {
    {"model", &sd_ctx_params_t::model_path},
    {"diffusion_model", &sd_ctx_params_t::diffusion_model_path},
    {"clip_l", &sd_ctx_params_t::clip_l_path},
    {"t5xxl", &sd_ctx_params_t::t5xxl_path},
    {"vae", &sd_ctx_params_t::vae_path},
    {"llm", &sd_ctx_params_t::llm_path},
    {"llm_vision", &sd_ctx_params_t::llm_vision_path},
    {"tokenizer", &sd_ctx_params_t::tokenizer},
};
constexpr size_t kModelSlotCount = sizeof(kModelSlots) / sizeof(kModelSlots[0]);

// Sets each file's runtime path; returns an error message, or nullptr.
const char* assign_model_files(
    sd_ctx_params_t* params,
    const dms_sd_model_file* files,
    size_t file_count) {
    if (files == nullptr || file_count == 0) {
        return "at least one model file is required";
    }
    bool assigned[kModelSlotCount] = {};
    for (size_t index = 0; index < file_count; ++index) {
        const dms_sd_model_file& file = files[index];
        if (file.slot == nullptr || file.path == nullptr || file.path[0] == '\0') {
            return "model files need a slot and a path";
        }
        size_t slot = 0;
        while (slot < kModelSlotCount && std::strcmp(kModelSlots[slot].name, file.slot) != 0) {
            ++slot;
        }
        if (slot == kModelSlotCount) {
            return "unsupported model file slot";
        }
        if (assigned[slot]) {
            return "each model file slot may appear only once";
        }
        if (std::strcmp(file.slot, "tokenizer") == 0 && std::strchr(file.path, '=') != nullptr) {
            return "tokenizer must be a single file path, not a tokenizer assignment";
        }
        assigned[slot] = true;
        params->*(kModelSlots[slot].field) = file.path;
    }
    // Slots 0 and 1 are "model" and "diffusion_model".
    if (assigned[0] == assigned[1]) {
        return "exactly one of a full checkpoint or a diffusion model is required";
    }
    return nullptr;
}

bool parse_sample_method(const char* name, sample_method_t* method) {
    if (name == nullptr) {
        return true;
    }
    *method = str_to_sample_method(name);
    return *method != SAMPLE_METHOD_COUNT;
}

bool parse_scheduler(const char* name, scheduler_t* scheduler) {
    if (name == nullptr) {
        return true;
    }
    *scheduler = str_to_scheduler(name);
    return *scheduler != SCHEDULER_COUNT;
}

}  // namespace

extern "C" int dms_sd_sampling_progress_v1(void) {
    return 1;
}

extern "C" int dms_sd_extended_components_v1(void) {
    return 1;
}

extern "C" int dms_sd_sampling_schedule_v1(void) {
    return 1;
}

static dms_sd_context* create_context(
    const dms_sd_model_file* files,
    size_t file_count,
    const char* backend,
    int offload_to_cpu,
    int threads,
    const char* flash_attention,
    bool use_loras,
    char* error,
    size_t error_capacity) {
    if (backend == nullptr) {
        set_error(error, error_capacity, "a backend is required");
        return nullptr;
    }
    if (flash_attention == nullptr ||
        (std::strcmp(flash_attention, "on") != 0 && std::strcmp(flash_attention, "off") != 0)) {
        set_error(error, error_capacity, "flash attention must be on or off");
        return nullptr;
    }

    try {
        sd_ctx_params_t params;
        sd_ctx_params_init(&params);
        if (const char* invalid = assign_model_files(&params, files, file_count)) {
            set_error(error, error_capacity, invalid);
            return nullptr;
        }
        params.backend = backend;
        if (offload_to_cpu != 0) {
            params.params_backend = "*=cpu";
        }
        params.auto_fit = offload_to_cpu == 0;
        params.n_threads = threads;
        // Metal batched CFG needs patches/ggml/0001 (upstream #2149); CUDA is unverified.
        params.batched_cfg = std::strcmp(backend, "metal") == 0;
        params.flash_attn_mode = std::strcmp(flash_attention, "on") == 0 ? "on" : "off";
        if (use_loras) {
            params.lora_apply_mode = LORA_APPLY_AT_RUNTIME;
        }
        // torch-CPU-compatible noise: a seed reproduces ComfyUI's starting noise (ADR-022).
        params.rng_type = CPU_RNG;
        sd_set_log_callback(log_to_stderr, nullptr);
        sd_set_progress_callback(suppress_progress, nullptr);
        std::fprintf(stderr, "DMS052_FLASH_ATTN mode=%s\n", params.flash_attn_mode);
        std::fflush(stderr);
        generation_out_of_memory.store(false);
        auto* runtime = new_sd_ctx(&params);
        if (runtime == nullptr) {
            if (generation_out_of_memory.exchange(false)) {
                set_error(error, error_capacity, "out_of_memory: model load ran out of memory");
            } else {
                set_error(error, error_capacity, "new_sd_ctx returned null");
            }
            return nullptr;
        }
        return new dms_sd_context{runtime};
    } catch (const std::exception& exception) {
        if (generation_out_of_memory.exchange(false) || is_memory_failure(exception.what())) {
            set_error(error, error_capacity, "out_of_memory: model load ran out of memory");
            return nullptr;
        }
        set_error(error, error_capacity, exception.what());
        return nullptr;
    } catch (...) {
        set_error(error, error_capacity, "unknown exception while loading model");
        return nullptr;
    }
}

extern "C" dms_sd_context* dms_sd_create_with_flash_attention(
    const dms_sd_model_file* files,
    size_t file_count,
    const char* backend,
    int offload_to_cpu,
    int threads,
    const char* flash_attention,
    char* error,
    size_t error_capacity) {
    return create_context(
        files, file_count, backend, offload_to_cpu, threads, flash_attention, false, error, error_capacity);
}

extern "C" dms_sd_context* dms_sd_create_with_loras(
    const dms_sd_model_file* files,
    size_t file_count,
    const char* backend,
    int offload_to_cpu,
    int threads,
    const char* flash_attention,
    char* error,
    size_t error_capacity) {
    return create_context(
        files, file_count, backend, offload_to_cpu, threads, flash_attention, true, error, error_capacity);
}

extern "C" dms_sd_context* dms_sd_create_ex(
    const dms_sd_model_file* files,
    size_t file_count,
    const char* backend,
    int offload_to_cpu,
    int threads,
    char* error,
    size_t error_capacity) {
    return dms_sd_create_with_flash_attention(
        files, file_count, backend, offload_to_cpu, threads, "on", error, error_capacity);
}

extern "C" dms_sd_context* dms_sd_create(
    const char* model_path,
    const char* backend,
    int offload_to_cpu,
    int threads,
    char* error,
    size_t error_capacity) {
    if (model_path == nullptr) {
        set_error(error, error_capacity, "model path is required");
        return nullptr;
    }
    const dms_sd_model_file file{"model", model_path};
    return dms_sd_create_ex(&file, 1, backend, offload_to_cpu, threads, error, error_capacity);
}

extern "C" int dms_sd_generate(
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
    size_t error_capacity) {
    if (context == nullptr || context->runtime == nullptr || prompt == nullptr || output_path == nullptr) {
        set_error(error, error_capacity, "context, prompt, and output path are required");
        return 1;
    }

    try {
        generation_out_of_memory.store(false);
        ProgressContext progress_context{progress, progress_user_data};
        ScopedRuntimeCallbacks callbacks(&progress_context);
        sd_img_gen_params_t params;
        sd_img_gen_params_init(&params);
        params.prompt = prompt;
        params.width = width;
        params.height = height;
        params.seed = seed;
        params.batch_count = 1;
        params.sample_params.sample_steps = steps;

        sd_image_generation_result_t* result = nullptr;
        if (!generate_image(context->runtime, &params, &result) || result == nullptr) {
            if (generation_out_of_memory.exchange(false)) {
                set_error(error, error_capacity, "inference ran out of memory");
                return 2;
            }
            set_error(error, error_capacity, "generate_image failed");
            return 1;
        }
        const bool saved = result->count > 0 && write_ppm(result->items[0].image, output_path);
        free_sd_image_generation_result(result);
        if (!saved) {
            set_error(error, error_capacity, "generation returned no image or the output image could not be written");
            return 1;
        }
        return 0;
    } catch (const std::exception& exception) {
        if (generation_out_of_memory.exchange(false) || is_memory_failure(exception.what())) {
            set_error(error, error_capacity, "inference ran out of memory");
            return 2;
        }
        set_error(error, error_capacity, exception.what());
        return 1;
    } catch (...) {
        set_error(error, error_capacity, "unknown exception during image generation");
        return 1;
    }
}

static int generate_with_adapters(
    dms_sd_context* context,
    const dms_sd_generation_params* request,
    const dms_sd_lora* loras,
    size_t lora_count,
    const dms_sd_mask_params* mask,
    const dms_sd_reference_image* reference,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity) {
    if (context == nullptr || context->runtime == nullptr || request == nullptr ||
        request->prompt == nullptr || request->output_path == nullptr) {
        set_error(error, error_capacity, "context, prompt, and output path are required");
        return 1;
    }
    sample_method_t sample_method = SAMPLE_METHOD_COUNT;
    scheduler_t scheduler = SCHEDULER_COUNT;
    if (!parse_sample_method(request->sample_method, &sample_method)) {
        set_error(error, error_capacity, "unsupported sample method");
        return 1;
    }
    if (!parse_scheduler(request->scheduler, &scheduler)) {
        set_error(error, error_capacity, "unsupported scheduler");
        return 1;
    }
    if (request->flow_shift != -1.0f &&
        (!std::isfinite(request->flow_shift) || request->flow_shift <= 0.0f)) {
        set_error(error, error_capacity, "flow shift must be a finite value greater than zero");
        return 1;
    }
    if (request->sigmas_count < 0 || request->sigmas_count > 10001 ||
        (request->sigmas_count > 0 && request->sigmas == nullptr) ||
        request->sigmas_count == 1) {
        set_error(error, error_capacity, "custom sigmas have an invalid length");
        return 1;
    }
    std::vector<float> custom_sigmas;
    if (request->sigmas_count > 0) {
        custom_sigmas.assign(request->sigmas, request->sigmas + request->sigmas_count);
        for (size_t index = 0; index < custom_sigmas.size(); ++index) {
            if (!std::isfinite(custom_sigmas[index]) ||
                custom_sigmas[index] < 0.0f || custom_sigmas[index] > 1.0f ||
                (index > 0 && custom_sigmas[index - 1] <= custom_sigmas[index])) {
                set_error(error, error_capacity, "custom sigmas must be finite values in [0, 1] and strictly descending");
                return 1;
            }
        }
        if (custom_sigmas.size() != static_cast<size_t>(request->steps) + 1) {
            set_error(error, error_capacity, "custom sigma count must be one more than the sampling steps");
            return 1;
        }
    }
    if (lora_count > 8 || (lora_count > 0 && loras == nullptr)) {
        set_error(error, error_capacity, "one to eight LoRA adapters are required");
        return 1;
    }
    if (mask != nullptr &&
        (request->init_image_data == nullptr ||
         mask->mask_data == nullptr || mask->blend_alpha == nullptr ||
         mask->width <= 0 || mask->height <= 0 ||
         mask->width != request->width || mask->height != request->height ||
         request->init_image_width != request->width ||
         request->init_image_height != request->height)) {
        set_error(error, error_capacity, "inpainting requires aligned source and mask images");
        return 1;
    }
    if (reference != nullptr &&
        (reference->data == nullptr || reference->width <= 0 || reference->height <= 0 ||
         request->init_image_data != nullptr || mask != nullptr || lora_count != 0)) {
        set_error(error, error_capacity, "reference image is invalid or combined with unsupported inputs");
        return 1;
    }
    try {
        std::vector<sd_lora_t> runtime_loras;
        runtime_loras.reserve(lora_count);
        for (size_t index = 0; index < lora_count; ++index) {
            const auto& lora = loras[index];
            if (lora.path == nullptr || lora.path[0] == '\0' ||
                !std::isfinite(lora.weight) || lora.weight < -2.0f || lora.weight > 2.0f) {
                set_error(error, error_capacity, "LoRA paths and weights are invalid");
                return 1;
            }
            runtime_loras.push_back({false, lora.weight, lora.path});
        }
        generation_out_of_memory.store(false);
        ProgressContext progress_context{progress, user_data};
        const CompositeContext composite{
            request->init_image_data,
            mask == nullptr ? nullptr : mask->blend_alpha,
            request->width,
            request->height};
        const CompositeContext* compositing = mask == nullptr ? nullptr : &composite;
        PreviewContext preview_context{preview, user_data, request->preview_path, compositing};
        ScopedRuntimeCallbacks callbacks(&progress_context);
        if (request->preview_path != nullptr && preview != nullptr) {
            sd_set_preview_callback(preview_callback, PREVIEW_PROJ, 1, true, false, &preview_context);
        } else {
            sd_set_preview_callback(nullptr, PREVIEW_NONE, 0, false, false, nullptr);
        }
        sd_img_gen_params_t params;
        sd_img_gen_params_init(&params);
        params.prompt = request->prompt;
        if (request->negative_prompt != nullptr) {
            params.negative_prompt = request->negative_prompt;
        }
        params.width = request->width;
        params.height = request->height;
        params.seed = request->seed;
        params.batch_count = 1;
        params.sample_params.sample_steps = request->steps;
        if (!custom_sigmas.empty()) {
            params.sample_params.custom_sigmas = custom_sigmas.data();
            params.sample_params.custom_sigmas_count =
                static_cast<int>(custom_sigmas.size());
        }
        if (request->flow_shift > 0.0f) {
            params.sample_params.flow_shift = request->flow_shift;
        }
        if (request->init_image_data != nullptr) {
            if (request->init_image_width <= 0 || request->init_image_height <= 0 ||
                !std::isfinite(request->strength) || request->strength < 0.05f ||
                request->strength > 1.0f) {
                set_error(error, error_capacity, "source image dimensions and strength are invalid");
                return 1;
            }
            params.init_image = {
                static_cast<uint32_t>(request->init_image_width),
                static_cast<uint32_t>(request->init_image_height),
                3,
                const_cast<uint8_t*>(request->init_image_data)};
            params.strength = request->strength;
        } else if (request->init_image_width != 0 || request->init_image_height != 0) {
            set_error(error, error_capacity, "source image data is missing");
            return 1;
        }
        if (mask != nullptr) {
            params.mask_image = {
                static_cast<uint32_t>(mask->width),
                static_cast<uint32_t>(mask->height),
                1,
                const_cast<uint8_t*>(mask->mask_data)};
        }
        sd_image_t ref_image{};
        if (reference != nullptr) {
            ref_image = {
                static_cast<uint32_t>(reference->width),
                static_cast<uint32_t>(reference->height),
                3,
                const_cast<uint8_t*>(reference->data)};
            params.ref_images = &ref_image;
            params.ref_images_count = 1;
        }
        params.sample_params.sample_method = sample_method;
        params.sample_params.scheduler = scheduler;
        params.loras = runtime_loras.data();
        params.lora_count = static_cast<uint32_t>(runtime_loras.size());
        if (request->cfg_scale >= 0.0f) {
            params.sample_params.guidance.txt_cfg = request->cfg_scale;
        }

        sd_image_generation_result_t* result = nullptr;
        const bool generated = generate_image(context->runtime, &params, &result) && result != nullptr;
        if (!generated) {
            if (generation_out_of_memory.exchange(false)) {
                set_error(error, error_capacity, "inference ran out of memory");
                return 2;
            }
            set_error(error, error_capacity, lora_count == 0
                ? "generate_image failed"
                : "generation failed or a selected LoRA could not be loaded or applied");
            return 1;
        }
        const bool saved = result->count > 0 &&
            (compositing == nullptr ||
             (result->items[0].image.width == static_cast<uint32_t>(request->width) &&
              result->items[0].image.height == static_cast<uint32_t>(request->height))) &&
            write_ppm(result->items[0].image, request->output_path, compositing);
        free_sd_image_generation_result(result);
        if (!saved) {
            set_error(error, error_capacity, "generation returned no image or the output image could not be written");
            return 1;
        }
        return 0;
    } catch (const std::exception& exception) {
        if (generation_out_of_memory.exchange(false) || is_memory_failure(exception.what())) {
            set_error(error, error_capacity, "inference ran out of memory");
            return 2;
        }
        set_error(error, error_capacity, exception.what());
        return 1;
    } catch (...) {
        set_error(error, error_capacity, "unknown exception during image generation");
        return 1;
    }
}

extern "C" int dms_sd_generate_ex(
    dms_sd_context* context,
    const dms_sd_generation_params* request,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity) {
    return generate_with_adapters(
        context, request, nullptr, 0, nullptr, nullptr, progress, preview, user_data, error, error_capacity);
}

extern "C" int dms_sd_generate_with_reference_v1(
    dms_sd_context* context,
    const dms_sd_generation_params* request,
    const dms_sd_reference_image* reference,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity) {
    if (reference == nullptr) {
        set_error(error, error_capacity, "a reference image is required");
        return 1;
    }
    return generate_with_adapters(
        context, request, nullptr, 0, nullptr, reference, progress, preview, user_data, error, error_capacity);
}

extern "C" int dms_sd_generate_with_loras(
    dms_sd_context* context,
    const dms_sd_generation_params* request,
    const dms_sd_lora* loras,
    size_t lora_count,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity) {
    if (lora_count == 0) {
        set_error(error, error_capacity, "one to eight LoRA adapters are required");
        return 1;
    }
    return generate_with_adapters(
        context, request, loras, lora_count, nullptr, nullptr, progress, preview, user_data, error, error_capacity);
}

extern "C" int dms_sd_generate_with_image_and_loras(
    dms_sd_context* context,
    const dms_sd_generation_params* request,
    const dms_sd_lora* loras,
    size_t lora_count,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity) {
    if (request == nullptr || request->init_image_data == nullptr ||
        loras == nullptr || lora_count == 0) {
        set_error(error, error_capacity, "a source image and at least one LoRA adapter are required");
        return 1;
    }
    return generate_with_adapters(
        context, request, loras, lora_count, nullptr, nullptr, progress, preview, user_data, error, error_capacity);
}

extern "C" int dms_sd_generate_with_mask_v1(
    dms_sd_context* context,
    const dms_sd_generation_params* request,
    const dms_sd_mask_params* mask,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity) {
    if (mask == nullptr) {
        set_error(error, error_capacity, "an inpainting mask is required");
        return 1;
    }
    return generate_with_adapters(
        context, request, nullptr, 0, mask, nullptr, progress, preview, user_data, error, error_capacity);
}

extern "C" int dms_sd_generate_with_mask_and_loras_v1(
    dms_sd_context* context,
    const dms_sd_generation_params* request,
    const dms_sd_mask_params* mask,
    const dms_sd_lora* loras,
    size_t lora_count,
    dms_sd_progress_callback progress,
    dms_sd_preview_callback preview,
    void* user_data,
    char* error,
    size_t error_capacity) {
    if (request == nullptr || request->init_image_data == nullptr || mask == nullptr ||
        loras == nullptr || lora_count == 0) {
        set_error(error, error_capacity, "a source image, inpainting mask, and LoRA adapter are required");
        return 1;
    }
    return generate_with_adapters(
        context, request, loras, lora_count, mask, nullptr, progress, preview, user_data, error, error_capacity);
}

extern "C" void dms_sd_cancel(dms_sd_context* context) {
    if (context != nullptr && context->runtime != nullptr) {
        sd_cancel_generation(context->runtime, SD_CANCEL_ALL);
    }
}

extern "C" void dms_sd_destroy(dms_sd_context* context) {
    if (context != nullptr) {
        free_sd_ctx(context->runtime);
        delete context;
    }
}

#ifdef __APPLE__
extern "C" int dms_sd_process_memory_footprint(
    uint64_t* current_bytes,
    uint64_t* lifetime_peak_bytes) {
    if (current_bytes == nullptr || lifetime_peak_bytes == nullptr) {
        return -1;
    }

    rusage_info_v4 usage{};
    if (proc_pid_rusage(
            getpid(),
            RUSAGE_INFO_V4,
            reinterpret_cast<rusage_info_t*>(&usage)) != 0) {
        return -1;
    }
    *current_bytes = usage.ri_phys_footprint;
    *lifetime_peak_bytes = usage.ri_lifetime_max_phys_footprint;
    return 0;
}
#endif
