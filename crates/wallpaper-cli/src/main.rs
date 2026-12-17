use std::path::PathBuf;
use wallpaper_core::{AppData, WallpaperBackend, WallpaperConfig};

fn main() {
    if let Err(error) = run() {
        eprintln!("wallpaper: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os();
    let program = args.next().unwrap_or_default();
    let video_argument = args.next().map(PathBuf::from);
    if args.next().is_some() {
        return Err(format!("usage: {} [video.mp4]", PathBuf::from(program).display()).into());
    }

    let app_data = AppData::open()?;
    let mut settings = app_data.load_settings()?;
    let video_path = if let Some(video_path) = video_argument {
        if !video_path.is_file() {
            return Err(format!("video file does not exist: {}", video_path.display()).into());
        }
        if !video_path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"))
        {
            return Err("V1 accepts an MP4 file".into());
        }
        app_data.import_video(&video_path)?
    } else if let Some(last_video) = settings.last_video.as_ref().filter(|path| {
        path.is_file()
            && path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"))
    }) {
        last_video.clone()
    } else {
        app_data
            .library_videos()?
            .into_iter()
            .next()
            .ok_or("no saved video; start once with a video.mp4 path to create your library")?
    };
    settings.last_video = Some(video_path.clone());
    app_data.save_settings(&settings)?;

    let config = WallpaperConfig {
        video_path,
        muted: true,
        app_data,
        settings,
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
