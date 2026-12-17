use std::path::PathBuf;

/// V2's requested maximum composition/presentation cadence.
pub const TARGET_FPS: u32 = 30;

/// Platform-neutral inputs for a single looping wallpaper.
#[derive(Debug, Clone)]
pub struct WallpaperConfig {
    pub video_path: PathBuf,
    pub muted: bool,
}

/// Platform-specific implementation of the V1 wallpaper lifecycle.
pub trait WallpaperBackend {
    fn run(&self, config: &WallpaperConfig) -> Result<(), BackendError>;
}

#[derive(Debug)]
pub struct BackendError {
    message: String,
}

impl BackendError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for BackendError {}
