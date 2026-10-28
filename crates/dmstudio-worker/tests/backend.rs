use dmstudio_worker::backend::{Backend, BackendError};

#[test]
fn resolves_only_the_backend_supported_by_the_current_os() {
    #[cfg(target_os = "macos")]
    assert_eq!(Backend::for_current_platform().unwrap(), Backend::Metal);

    #[cfg(target_os = "windows")]
    assert_eq!(Backend::for_current_platform().unwrap(), Backend::Cuda);

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    assert!(matches!(
        Backend::for_current_platform(),
        Err(BackendError::UnsupportedPlatform(_))
    ));
}

#[test]
fn never_silently_substitutes_an_unknown_backend() {
    assert!(matches!(
        Backend::parse("vulkan"),
        Err(BackendError::UnsupportedBackend(_))
    ));
}
