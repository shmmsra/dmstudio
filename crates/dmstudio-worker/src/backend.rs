use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Metal,
    Cuda,
}

impl Backend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Metal => "metal",
            Self::Cuda => "cuda",
        }
    }

    pub fn parse(value: &str) -> Result<Self, BackendError> {
        match value {
            "metal" => Ok(Self::Metal),
            "cuda" => Ok(Self::Cuda),
            other => Err(BackendError::UnsupportedBackend(other.to_owned())),
        }
    }

    pub fn for_current_platform() -> Result<Self, BackendError> {
        #[cfg(target_os = "macos")]
        {
            Ok(Self::Metal)
        }
        #[cfg(target_os = "windows")]
        {
            Ok(Self::Cuda)
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Err(BackendError::UnsupportedPlatform(
                std::env::consts::OS.to_owned(),
            ))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    UnsupportedBackend(String),
    UnsupportedPlatform(String),
}

impl fmt::Display for BackendError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedBackend(backend) => {
                write!(formatter, "inference backend '{backend}' is not supported")
            }
            Self::UnsupportedPlatform(platform) => write!(
                formatter,
                "inference worker runtime is not validated on {platform}"
            ),
        }
    }
}

impl std::error::Error for BackendError {}
