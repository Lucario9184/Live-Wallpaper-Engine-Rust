# Hushwall

A lightweight live wallpaper for macOS. Hushwall loops a video behind your desktop icons and is built to use as little CPU and memory as possible.

It's a native Rust app. There is no Electron, webview, game engine or bundled FFmpeg. Video is decoded by the system's hardware decoder, and audio is never decoded.

> **Status:** macOS is tested and released. A Windows build exists in the source but has **never been run**, so treat Windows as experimental.

## Features

- Loops a local MP4 behind the desktop icons
- Menu bar app with no Dock icon
- Video library: choose a video, switch between videos, or go to the next one
- Scaling (fill, fit, stretch) and rotation
- Pauses automatically when the wallpaper is covered by a fullscreen or maximized window, when the screen is locked, or when the Mac sleeps
- Optional pause on battery
- Launch at login, shown in System Settings → General → Login Items
- Remembers your last video and settings

## Install (macOS)

1. Download the latest `.dmg` from the [Releases](../../releases) page.
2. Open it and drag **Hushwall** into **Applications**.
3. Open Hushwall. On first launch it asks you to choose an MP4 video.

Hushwall is not notarized by Apple, so macOS may block the first launch:

- Right-click the app and choose **Open**, or
- Go to **System Settings → Privacy & Security** and click **Open Anyway**.

If macOS says the app is damaged, remove the quarantine flag and try again:

```sh
xattr -dr com.apple.quarantine /Applications/Hushwall.app
```

**Requirements:** Apple Silicon Mac, macOS 13 or later.

## Usage

Click the Hushwall icon in the menu bar to:

- choose a video, switch videos, or go to the next one
- pause or resume
- change scaling and rotation
- turn pause on battery on or off
- turn launch at login on or off
- quit

Videos you choose are copied into the app's library. Later launches use the last saved video.

## Performance

Measured on an Apple Silicon Mac, plugged in, with Activity Monitor, with everything else minimized and a two-minute wait before reading. H.264 MP4 clips.

| Video | CPU | Energy Impact | Memory |
|---|---|---|---|
| 1080p30 | about 2.4% | about 3.5 | about 30 MB |
| 4K30 | about 2.1% | about 3.9 | about 30 MB |
| 4K60 | about 3.5–4.5% | about 7.8–8 | about 30 MB |

- While paused, CPU was about 0.4% in earlier testing (not re-measured on the latest build).
- Resolution barely matters. **Frame rate does**: 60 fps costs roughly twice as much as 30 fps. For the lowest power use, use a 30 fps video.
- Numbers are single readings from one machine and will vary with your Mac and video.
- GPU use has not been measured. Hardware video decoding usually isn't attributed to the app in Activity Monitor.

## Build from source

You need the [Rust toolchain](https://rustup.rs) and, on macOS, the Xcode Command Line Tools (`xcode-select --install`).

```sh
cargo build --release -p wallpaper
cargo run --release -p wallpaper -- /path/to/video.mp4
```

Run without a path to use the last saved video, or to be asked for one on first launch.

To create the menu bar `.app` and the `.dmg` (the app is ad-hoc signed):

```sh
./scripts/package-macos.sh
```

The output is in `dist/`.

## Project layout

- `crates/wallpaper-core` – settings, video library and shared logic
- `crates/wallpaper-macos` – macOS backend (AppKit and AVFoundation through `objc2`)
- `crates/wallpaper-windows` – Windows backend (Media Foundation and Direct3D 11)
- `crates/wallpaper-cli` – the `wallpaper` executable
- `packaging/macos` – `Info.plist` and the app icon
- `scripts` – packaging scripts

## Known limitations

- Apple Silicon only. There is no Intel build yet.
- MP4 only.
- Unsigned and not notarized (see Install).
- 60 fps clips play at their full frame rate. The earlier 30 fps cap was removed because the compositor path it needed used more CPU than it saved.
- **Windows is untested.** The Windows build is compile-checked in CI only, rotation is not applied on Windows, and there is no frame rate cap. Attaching the video behind the desktop icons on Windows 11 24H2 has not been verified.

## Contributing

Bug reports are welcome. Please include your macOS version, your chip, the video you used (resolution, frame rate and codec), and what you expected compared with what happened.
