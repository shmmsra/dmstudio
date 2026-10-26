cmake_minimum_required(VERSION 3.20)
project(dms_021_spike LANGUAGES C CXX)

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
set(SD_BUILD_EXAMPLES ON CACHE BOOL "Build sd-cli for the DMS-021 comparison" FORCE)
set(SD_BUILD_SHARED_LIBS OFF CACHE BOOL "Link the pinned runtime into the FFI bridge" FORCE)

add_subdirectory("${SDCPP_SOURCE_DIR}" "${CMAKE_BINARY_DIR}/stable-diffusion.cpp")

add_library(dms-sdcpp-bridge SHARED src/sd_cpp_bridge.cpp)
target_include_directories(dms-sdcpp-bridge PRIVATE "${SDCPP_SOURCE_DIR}/include")
target_link_libraries(dms-sdcpp-bridge PRIVATE stable-diffusion)
target_compile_features(dms-sdcpp-bridge PRIVATE cxx_std_17)
set_target_properties(dms-sdcpp-bridge PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin"
    LIBRARY_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin"
)
