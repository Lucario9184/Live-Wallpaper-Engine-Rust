# Hushwall

Hushwall is a native Rust desktop video background app for macOS 13+ and Windows 10/11. It plays a looping MP4 behind desktop icons and provides native menu-bar/tray controls, a local video library, and power-saving pause rules.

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

Open `dist/Hushwall.app` or drag it from the disk image to Applications. Later launches without arguments use the last saved video. The native menu can choose or switch videos, pause/resume, set scaling and rotation, toggle battery pause and launch at login, or quit.

For first use from the installed app, pass the video once:

```sh
open -a "/Applications/Hushwall.app" --args /path/to/video.mp4
```

## Known limitations

- Windows is untested; Windows rotation is not applied, and Windows has no 30 FPS cap.
- macOS plays 60 FPS clips at 60 FPS. The old 30 FPS cap for above-30-FPS clips was removed because the video composition it required used more CPU than it saved.
- The macOS CPU, energy, and wake-up improvements for 4K60 were measured locally with `top`, not in Activity Monitor. The user's Activity Monitor numbers for the new build are still needed to confirm the targets.
- The Windows build in CI is compile-only; CI does not run the Windows app.
