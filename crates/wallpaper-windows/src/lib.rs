use wallpaper_core::{BackendError, WallpaperBackend, WallpaperConfig};

pub struct WindowsBackend;

impl WallpaperBackend for WindowsBackend {
    fn run(&self, config: &WallpaperConfig) -> Result<(), BackendError> {
        #[cfg(target_os = "windows")]
        {
            let _ = config;
            Err(BackendError::new("Windows Media Foundation backend is being implemented"))
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = config;
            Err(BackendError::new("Windows backend can only run on Windows"))
        }
    }
}
