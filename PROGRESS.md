# Progress

## Done

- Recorded the project constraints and V1–V4 plan in `AGENTS.md`.
- Initialized Git and committed the V1 workspace, macOS backend, and Windows backend as separate working steps.
- V1: added the shared Rust workspace/backend trait and MP4-only command-line input.
- V1: added macOS `AVQueuePlayer`/`AVPlayerLooper` playback in click-through desktop-level windows.
- V1: added Windows Media Foundation playback using a D3D11 device and Progman/WorkerW host lookup fallbacks.
- V2: added a shared 30 FPS target constant for native backends to use without changing playback speed.
- V2 macOS: added AVFoundation composition output at 30 FPS without changing video playback speed.
- V2 macOS: added event-driven checks for active Space/app changes, AX window movement/resize, screen sleep/wake, session lock/unlock, external power, and Low Power Mode. The player is paused and desktop windows are hidden while a blocker is active.
- V2 macOS: the host `cargo build --offline --workspace` succeeds after these changes. This confirms compilation only; no playback or pause/resume behavior has been run.
- V2 Windows: added WinEvent foreground/window hooks, WTS lock notifications, and registered AC/battery, Battery Saver, and display-state notifications. The intended response is to pause Media Foundation and hide the wallpaper HWND; the code is not Windows-compiled or runtime-tested here.
- On this Apple Silicon Mac, `cargo build --offline --workspace` previously succeeded for the host target. This confirms compilation only; playback has not been run.

## In progress

- Verify the macOS observer behavior on macOS 13+ with a 1080p30 MP4 and Accessibility permission enabled.
- Verify the Windows backend on Windows 10/11, including Windows 11 24H2, with a Windows Rust target installed.
- Windows FPS capping is unresolved: the integrated Media Engine API exposes no direct maximum-frame-rate control.

## Next

- V2 remains incomplete on Windows until the 30 FPS cap is implemented through a suitable renderer and the Windows backend is compiled and exercised.
- Verify macOS state transitions and measure resource use with a supplied 1080p30 MP4.
- Compile and verify the Windows backend on Windows 10/11, including 24H2, then measure resource use there.
- Stop before V3 and V4.

## Known bugs and limitations

- No MP4 was supplied, so playback has not been run on either platform.
- Windows cross-target compilation and Windows 10/11/24H2 runtime behavior have not been verified here.
- macOS resize/fullscreen event observation requires Accessibility permission. If it is unavailable, coverage is rechecked on app activation and Space changes but may not catch a resize that occurs while the same app stays active.
- CPU/GPU/private-RAM targets have not been measured. The <80 MB private RAM, <2% of one CPU core, and <5% GPU figures are targets only.
- AVFoundation and Media Foundation manage decoder selection; the current code requests native/D3D11 presentation but does not prove hardware decoding for every codec/device.
- The Windows Media Engine integration does not currently expose a documented direct maximum-frame-rate control. Do not change playback speed to imitate an FPS cap or claim one without verification.
- The macOS 30 FPS AVVideoComposition output cadence is compile-checked only; frame cadence and the composition's resource cost have not been measured.
- Windows source has not been compiled because this environment has no Windows target standard library (`cargo check --target x86_64-pc-windows-msvc --offline` reports missing `std` and `core`). The host workspace build does not compile the Windows-only native module.
- Windows Media Engine V2 currently pauses/resumes on events but has no 30 FPS cap. Its documented `MF_TOPOLOGY_PLAYBACK_FRAMERATE` setting describes monitor refresh for a topology, not a Media Engine playback cap.

## How to build

From the repository root:

```sh
cargo fetch
cargo build --workspace
cargo run -p wallpaper -- /path/to/video.mp4
```

`cargo build --offline --workspace` is the cached-dependency build option on this Mac. Windows compilation requires a Windows Rust target, SDK/toolchain, and verification on Windows 10/11.
