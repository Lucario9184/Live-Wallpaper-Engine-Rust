# Project rules

## Product constraints

- Build a live wallpaper engine in Rust for Windows 10/11 and macOS 13+.
- Keep CPU, GPU, and private RAM use very low. The 1080p30 targets are below 80 MB private RAM, below 2% of one CPU core, and below 5% GPU use. Measure these on supported machines; never present targets as measured results without evidence.
- Use a Cargo workspace with a platform-independent core and Windows/macOS backends behind a shared trait.
- Do not use Electron, Tauri, webviews, game engines, or bundled FFmpeg.
- Use hardware video decoding and avoid copying decoded frames through system memory.
- macOS backend: use `objc2`; create a click-through `NSWindow` at the desktop level; use `AVQueuePlayer` and `AVPlayerLooper`.
- Windows backend: use the `windows` crate, Media Foundation, and D3D11; attach to Progman/WorkerW, including Windows 11 24H2. Log platform failures.
- Never claim a feature works unless it has been run on the relevant platform. Clearly distinguish compiled, run, and measured status.
- Keep `PROGRESS.md` current after every small implementation step, with done, in progress, next, known bugs, and build instructions.
- Commit each working step to Git.

## Version plan

- V1: muted looping MP4 behind desktop icons; path supplied as a command-line argument.
- V2: power saving.
- V3: tray and media library.
- V4: packaging.

V1 and V2 are the existing playback and power-saving baselines; V3 implementation is complete. On macOS, keep audio out of the AVPlayerItem track graph so audio is not decoded. Do not change Windows audio handling unless no-decode behavior can be guaranteed and compile-checked. Follow the remaining ordered work in `PROGRESS.md`: replace deprecated AVFoundation composition calls, measure 1080p30 resource use and cadence on macOS, then do V4 packaging, followed by Windows testing. Preserve existing playback and pause behavior. Keep platform verification and measured results explicit.

## Engineering notes

- Keep platform-specific APIs inside their backend crates. The core owns the backend trait and shared configuration/errors.
- Prefer native media playback paths which leave decoding and presentation in hardware/system frameworks.
- V2 must pause the native player while any pause condition is active. On macOS, keep the wallpaper window visible on the last rendered frame; on Windows, the wallpaper HWND may be hidden. Resume only after all pause conditions clear.
- Use OS notifications/hooks for V2 state changes. A one-time startup state read is acceptable; recurring polling is not.
- Keep the 30 FPS cap independent of playback speed. If a platform playback API cannot enforce it, document the limitation rather than changing video speed or claiming the cap works.
- Log failures with context, including desktop host attachment, device/media initialization, and playback setup.
- Build and run what the current host permits. Windows runtime behavior requires a Windows 10/11 machine; macOS runtime behavior requires macOS 13+.
- Do not claim RAM/CPU/GPU targets are met until measured during representative 1080p30 playback on each platform.
