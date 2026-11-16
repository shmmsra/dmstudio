#include "sd_cpp_bridge.h"
#include "core/util.h"

#include <cstdio>
#include <cstdlib>
#include <utility>
#include <vector>

struct dms_sd_context {
    sd_ctx_t* runtime;
};

using Updates = std::vector<std::pair<int, int>>;

static void require(bool condition, const char* message) {
    if (!condition) {
        std::fprintf(stderr, "%s\n", message);
        std::exit(1);
    }
}

static void runtime_progress(int step, int steps, float, void* data) {
    static_cast<Updates*>(data)->emplace_back(step, steps);
}

static void bridge_progress(int step, int steps, void* data) {
    static_cast<Updates*>(data)->emplace_back(step, steps);
}

int main() {
    Updates general;
    Updates sampling;
    sd_set_progress_callback(runtime_progress, &general);
    sd_set_sampling_progress_callback(runtime_progress, &sampling);
    pretty_bytes_progress(1, 196, 128, 1.0f);
    pretty_sampling_progress(0, 12, 0.0f);
    pretty_progress(2, 140, 0.1f);
    pretty_sampling_progress(1, 12, 0.1f);
    require(general == Updates{{1, 196}, {0, 12}, {2, 140}, {1, 12}},
            "the existing general callback must retain every event");
    require(sampling == Updates{{0, 12}, {1, 12}},
            "the sampling callback must exclude loading and tiling");
    sd_set_sampling_progress_callback(nullptr, nullptr);
    pretty_sampling_progress(2, 12, 0.1f);
    require(general.back() == std::make_pair(2, 12) && sampling.size() == 2,
            "clearing the sampling callback must preserve general progress");

    uint8_t pixel[3] = {};
    dms_sd_generation_params request{};
    request.prompt = "test";
    request.output_path = "unused.ppm";
    request.preview_path = "unused.preview.ppm";
    request.width = 512;
    request.height = 512;
    request.init_image_data = pixel;
    request.init_image_width = 0;
    request.init_image_height = 512;
    request.strength = 0.5f;
    dms_sd_context context{reinterpret_cast<sd_ctx_t*>(&request)};
    char error[256] = {};
    const int result = dms_sd_generate_ex(
        &context, &request, bridge_progress, bridge_progress, &sampling, error, sizeof(error));
    require(result != 0, "invalid source dimensions must fail");
    require(sd_get_sampling_progress_callback() == nullptr,
            "sampling callback must be cleared on an early error");
    require(sd_get_preview_callback() == nullptr,
            "preview callback must be cleared on an early error");
    sd_set_progress_callback(nullptr, nullptr);
    std::puts("sampling progress self-check passed");
    return 0;
}
