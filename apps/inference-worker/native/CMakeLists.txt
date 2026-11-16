cmake_minimum_required(VERSION 3.20)
project(dmstudio_inference_worker LANGUAGES C CXX)

get_filename_component(DMS_REPO_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/../../.." ABSOLUTE)
set(SDCPP_CHECKOUT_DIR "${DMS_REPO_ROOT}/third_party/stable-diffusion.cpp")
set(SDCPP_SOURCE_DIR "${DMS_REPO_ROOT}/target/native/sdcpp-src"
    CACHE PATH "Patched copy of the pinned stable-diffusion.cpp checkout")
if(NOT EXISTS "${SDCPP_SOURCE_DIR}/CMakeLists.txt")
    message(FATAL_ERROR "Patched stable-diffusion.cpp source not found at ${SDCPP_SOURCE_DIR}; run `make native-source`")
endif()

# The pin is the submodule commit recorded in this repository's index (DMS-041).
# This only verifies the checkout; it never fetches or changes it.
function(dms_git_output out)
    execute_process(COMMAND git ${ARGN}
        OUTPUT_VARIABLE value OUTPUT_STRIP_TRAILING_WHITESPACE
        RESULT_VARIABLE result ERROR_QUIET)
    if(NOT result EQUAL 0)
        set(value "")
    endif()
    set(${out} "${value}" PARENT_SCOPE)
endfunction()

dms_git_output(SDCPP_PIN -C "${DMS_REPO_ROOT}" rev-parse :third_party/stable-diffusion.cpp)
dms_git_output(SDCPP_COMMIT -C "${SDCPP_CHECKOUT_DIR}" rev-parse HEAD)
if(NOT SDCPP_PIN MATCHES "^[0-9a-f]+$")
    message(FATAL_ERROR "Cannot read the stable-diffusion.cpp pin from ${DMS_REPO_ROOT}")
endif()
if(NOT SDCPP_COMMIT STREQUAL SDCPP_PIN)
    message(FATAL_ERROR "${SDCPP_CHECKOUT_DIR} is at '${SDCPP_COMMIT}', but the pinned commit is ${SDCPP_PIN}; run `make native-source`")
endif()

dms_git_output(GGML_PIN -C "${SDCPP_CHECKOUT_DIR}" rev-parse :ggml)
dms_git_output(GGML_COMMIT -C "${SDCPP_CHECKOUT_DIR}/ggml" rev-parse HEAD)
if(NOT GGML_PIN MATCHES "^[0-9a-f]+$" OR NOT GGML_COMMIT STREQUAL GGML_PIN)
    message(FATAL_ERROR "${SDCPP_CHECKOUT_DIR}/ggml is at '${GGML_COMMIT}', but stable-diffusion.cpp pins '${GGML_PIN}'; run `make native-source`")
endif()

if(NOT EXISTS "${SDCPP_SOURCE_DIR}/.dms-patches")
    message(FATAL_ERROR "The stable-diffusion.cpp build copy has no patch stamp; run `make native-source`")
endif()
file(READ "${SDCPP_SOURCE_DIR}/.dms-patches" SDCPP_STAMP)
string(FIND "${SDCPP_STAMP}" "${SDCPP_PIN} " SDCPP_STAMP_PIN)
if(NOT SDCPP_STAMP_PIN EQUAL 0)
    message(FATAL_ERROR "The stable-diffusion.cpp build copy does not match the pin; run `make native-source`")
endif()
file(RELATIVE_PATH SDCPP_SOURCE_RELATIVE "${DMS_REPO_ROOT}" "${SDCPP_SOURCE_DIR}")
file(GLOB SDCPP_PATCHES "${DMS_REPO_ROOT}/patches/stable-diffusion.cpp/*.patch")
if(NOT SDCPP_PATCHES)
    message(FATAL_ERROR "The required stable-diffusion.cpp patch is missing")
endif()
foreach(PATCH IN LISTS SDCPP_PATCHES)
    execute_process(
        COMMAND git -C "${DMS_REPO_ROOT}" apply --reverse --check
            "--directory=${SDCPP_SOURCE_RELATIVE}" "${PATCH}"
        RESULT_VARIABLE PATCH_RESULT ERROR_VARIABLE PATCH_ERROR)
    if(NOT PATCH_RESULT EQUAL 0)
        message(FATAL_ERROR "The stable-diffusion.cpp patch is missing or stale; run `make native-source`: ${PATCH_ERROR}")
    endif()
endforeach()

if(NOT DMS_RUNTIME_OUTPUT_DIR)
    set(DMS_RUNTIME_OUTPUT_DIR "${CMAKE_BINARY_DIR}/bin")
endif()

set(CMAKE_POSITION_INDEPENDENT_CODE ON)
set(SD_BUILD_EXAMPLES OFF CACHE BOOL "Do not build the stable-diffusion.cpp CLI" FORCE)
set(SD_BUILD_SHARED_LIBS OFF CACHE BOOL "Link the pinned runtime into the bridge" FORCE)
add_subdirectory("${SDCPP_SOURCE_DIR}" "${CMAKE_BINARY_DIR}/stable-diffusion.cpp")

add_library(dmstudio-sdcpp-bridge SHARED src/sd_cpp_bridge.cpp)
target_include_directories(dmstudio-sdcpp-bridge PRIVATE "${SDCPP_SOURCE_DIR}/include")
target_link_libraries(dmstudio-sdcpp-bridge PRIVATE stable-diffusion)
target_compile_features(dmstudio-sdcpp-bridge PRIVATE cxx_std_17)
set_target_properties(dmstudio-sdcpp-bridge PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "${DMS_RUNTIME_OUTPUT_DIR}"
    LIBRARY_OUTPUT_DIRECTORY "${DMS_RUNTIME_OUTPUT_DIR}"
)

add_executable(dmstudio-sampling-progress-self-check EXCLUDE_FROM_ALL
    tests/sampling_progress.cpp src/sd_cpp_bridge.cpp)
target_include_directories(dmstudio-sampling-progress-self-check PRIVATE
    "${SDCPP_SOURCE_DIR}/src" "${CMAKE_CURRENT_SOURCE_DIR}/src")
target_link_libraries(dmstudio-sampling-progress-self-check PRIVATE stable-diffusion)
target_compile_features(dmstudio-sampling-progress-self-check PRIVATE cxx_std_17)
set_target_properties(dmstudio-sampling-progress-self-check PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "${DMS_RUNTIME_OUTPUT_DIR}")

option(DMS_BUILD_CUDA_MEMORY_TRACE "Build native Windows test-only CUPTI allocation tracing" OFF)
if(DMS_BUILD_CUDA_MEMORY_TRACE)
    if(NOT WIN32)
        message(FATAL_ERROR "The test-only CUDA memory tracer requires native Windows")
    endif()
    find_package(CUDAToolkit 12.6 REQUIRED)
    find_path(DMS_CUPTI_INCLUDE cupti.h
        PATHS "${CUDAToolkit_LIBRARY_ROOT}/extras/CUPTI/include" REQUIRED NO_DEFAULT_PATH)
    find_library(DMS_CUPTI_LIBRARY cupti
        PATHS "${CUDAToolkit_LIBRARY_ROOT}/extras/CUPTI/lib64" REQUIRED NO_DEFAULT_PATH)
    file(GLOB DMS_CUPTI_RUNTIME "${CUDAToolkit_LIBRARY_ROOT}/extras/CUPTI/lib64/cupti64_*.dll")
    list(LENGTH DMS_CUPTI_RUNTIME DMS_CUPTI_RUNTIME_COUNT)
    if(NOT DMS_CUPTI_RUNTIME_COUNT EQUAL 1)
        message(FATAL_ERROR "Expected exactly one installed CUPTI runtime")
    endif()
    add_library(dmstudio-cuda-memory-trace SHARED tests/cuda_memory_trace.cpp)
    target_compile_features(dmstudio-cuda-memory-trace PRIVATE cxx_std_17)
    target_include_directories(dmstudio-cuda-memory-trace PRIVATE "${DMS_CUPTI_INCLUDE}")
    target_link_libraries(dmstudio-cuda-memory-trace PRIVATE CUDA::cuda_driver "${DMS_CUPTI_LIBRARY}")
    set_target_properties(dmstudio-cuda-memory-trace PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${DMS_RUNTIME_OUTPUT_DIR}")
    add_custom_command(TARGET dmstudio-cuda-memory-trace POST_BUILD
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${DMS_CUPTI_RUNTIME}" "$<TARGET_FILE_DIR:dmstudio-cuda-memory-trace>")

    add_executable(dmstudio-cuda-memory-self-check tests/cuda_memory_trace.cpp)
    target_compile_definitions(dmstudio-cuda-memory-self-check PRIVATE DMS_CUDA_TRACE_SELF_CHECK)
    target_compile_features(dmstudio-cuda-memory-self-check PRIVATE cxx_std_17)
    target_link_libraries(dmstudio-cuda-memory-self-check PRIVATE CUDA::cudart CUDA::cuda_driver)
    set_target_properties(dmstudio-cuda-memory-self-check PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${DMS_RUNTIME_OUTPUT_DIR}")
endif()
