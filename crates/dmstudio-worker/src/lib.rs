pub mod backend;
pub mod fill;
pub mod inpaint;
pub mod protocol;
pub mod queue;
pub mod supervisor;

/// The native runtime DM Studio's worker bridge is built from.
pub const RUNTIME_NAME: &str = "stable-diffusion.cpp";
/// The runtime commit this repository pins (the `third_party/stable-diffusion.cpp`
/// submodule); `make native` refuses to build the bridge from any other commit.
pub const PINNED_RUNTIME_VERSION: &str = "e41fbcf455e0fbb45e08bd535b00d6cba865e921";
