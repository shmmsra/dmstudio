cmake_minimum_required(VERSION 3.20)
project(dmstudio_inference_worker LANGUAGES C CXX)

if(NOT DEFINED SDCPP_SOURCE_DIR OR NOT EXISTS "${SDCPP_SOURCE_DIR}/CMakeLists.txt")
    message(FATAL_ERROR "Set SDCPP_SOURCE_DIR to the pinned stable-diffusion.cpp checkout")
endif()

execute_process(
    COMMAND git -C "${SDCPP_SOURCE_DIR}" rev-parse HEAD
    OUTPUT_VARIABLE SDCPP_COMMIT
    OUTPUT_STRIP_TRAILING_WHITESPACE
    RESULT_VARIABLE GIT_RESULT
)
if(NOT GIT_RESULT EQUAL 0 OR NOT SDCPP_COMMIT STREQUAL "e41fbcf455e0fbb45e08bd535b00d6cba865e921")
    message(FATAL_ERROR "SDCPP_SOURCE_DIR must be pinned to e41fbcf455e0fbb45e08bd535b00d6cba865e921")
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
    RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin"
    LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin"
)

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
    set_target_properties(dmstudio-cuda-memory-trace PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
    add_custom_command(TARGET dmstudio-cuda-memory-trace POST_BUILD
        COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${DMS_CUPTI_RUNTIME}" "$<TARGET_FILE_DIR:dmstudio-cuda-memory-trace>")

    add_executable(dmstudio-cuda-memory-self-check tests/cuda_memory_trace.cpp)
    target_compile_definitions(dmstudio-cuda-memory-self-check PRIVATE DMS_CUDA_TRACE_SELF_CHECK)
    target_compile_features(dmstudio-cuda-memory-self-check PRIVATE cxx_std_17)
    target_link_libraries(dmstudio-cuda-memory-self-check PRIVATE CUDA::cudart CUDA::cuda_driver)
    set_target_properties(dmstudio-cuda-memory-self-check PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin")
endif()
