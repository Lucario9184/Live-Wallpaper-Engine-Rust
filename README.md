# Live Wallpaper Engine

A native Rust live wallpaper engine for macOS 13+ and Windows 10/11. It plays a looping MP4 behind desktop icons and provides native menu-bar/tray controls, a local video library, and power-saving pause rules.

## Build and use

Build and start with a video (which is imported into the app library):

```sh
cargo build --release -p wallpaper
cargo run --release -p wallpaper -- /path/to/video.mp4
```

On macOS, create a menu-bar-only `.app` and drag-install `.dmg` with:

```sh
./scripts/package-macos.sh
```

Open `dist/Live Wallpaper Engine.app` or drag it from the disk image to Applications. Later launches without arguments use the last saved video. The native menu can choose or switch videos, pause/resume, set scaling and rotation, toggle battery pause and launch at login, or quit.

For first use from the installed app, pass the video once:

```sh
open -a "/Applications/Live Wallpaper Engine.app" --args /path/to/video.mp4
```

## Known limitations

- Windows is untested; Windows rotation is not applied, and Windows has no 30 FPS cap.
- Only macOS 1080p30 resource use has been measured (user-reported, before the CPU optimization); the targets are not confirmed on Windows.
- macOS post-optimization CPU use and actual 30 FPS cadence have not yet been measured.
- The Windows build in CI is compile-only; CI does not run the Windows app.
