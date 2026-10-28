#include "sd_cpp_bridge.h"

#include "stable-diffusion.h"

#include <cstdio>
#include <atomic>
#include <cctype>
#include <exception>
#include <fstream>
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

void log_to_stderr(enum sd_log_level_t, const char* text, void*) {
    if (text != nullptr) {
        if (is_memory_failure(text)) {
            generation_out_of_memory.store(true);
        }
        std::fputs(text, stderr);
        std::fflush(stderr);
    }
}

bool write_ppm(const sd_image_t& image, const char* output_path) {
    if (image.data == nullptr || image.width <= 0 || image.height <= 0 || image.channel < 3) {
        return false;
    }

    std::ofstream output(output_path, std::ios::binary);
    if (!output) {
        return false;
    }
    output << "P6\n" << image.width << " " << image.height << "\n255\n";
    for (int pixel = 0; pixel < image.width * image.height; ++pixel) {
        const uint8_t* source = image.data + pixel * image.channel;
        output.write(reinterpret_cast<const char*>(source), 3);
    }
    return output.good();
}

}  // namespace

extern "C" dms_sd_context* dms_sd_create(
    const char* model_path,
    const char* backend,
    int offload_to_cpu,
    int threads,
    char* error,
    size_t error_capacity) {
    if (model_path == nullptr || backend == nullptr) {
        set_error(error, error_capacity, "model path and backend are required");
        return nullptr;
    }

    try {
        sd_ctx_params_t params;
        sd_ctx_params_init(&params);
        params.model_path = model_path;
        params.backend = backend;
        if (offload_to_cpu != 0) {
            params.params_backend = "*=cpu";
        }
        params.auto_fit = offload_to_cpu == 0;
        params.n_threads = threads;
        params.batched_cfg = false;
        sd_set_log_callback(log_to_stderr, nullptr);
        sd_set_progress_callback(suppress_progress, nullptr);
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
        sd_set_progress_callback(progress_callback, &progress_context);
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
            set_error(error, error_capacity, "generation returned no image or the PPM could not be written");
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
