use std::path::PathBuf;
use wallpaper_core::{WallpaperBackend, WallpaperConfig};

fn main() {
    if let Err(error) = run() {
        eprintln!("wallpaper: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os();
    let program = args.next().unwrap_or_default();
    let Some(video_path) = args.next() else {
        return Err(format!("usage: {} <video.mp4>", PathBuf::from(program).display()).into());
    };
    if args.next().is_some() {
        return Err("expected exactly one MP4 path".into());
    }

    let video_path = PathBuf::from(video_path);
    if !video_path.is_file() {
        return Err(format!("video file does not exist: {}", video_path.display()).into());
    }
    if !video_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"))
    {
        return Err("V1 accepts an MP4 file".into());
    }

    let config = WallpaperConfig {
        video_path,
        muted: true,
    };

    #[cfg(target_os = "macos")]
    let backend = wallpaper_macos::MacosBackend;
    #[cfg(target_os = "windows")]
    let backend = wallpaper_windows::WindowsBackend;
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return Err("V1 currently supports macOS 13+ and Windows 10/11".into());

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    backend.run(&config).map_err(Into::into)
}
