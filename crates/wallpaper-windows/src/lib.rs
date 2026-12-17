use wallpaper_core::{BackendError, WallpaperBackend, WallpaperConfig};

pub struct WindowsBackend;

impl WallpaperBackend for WindowsBackend {
    fn run(&self, config: &WallpaperConfig) -> Result<(), BackendError> {
        #[cfg(target_os = "windows")]
        {
            native::run(config)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = config;
            Err(BackendError::new("Windows backend can only run on Windows"))
        }
    }
}

#[cfg(target_os = "windows")]
mod native;
