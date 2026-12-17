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
- On this Apple Silicon Mac, `cargo build --offline --workspace` previously succeeded for the host target. This confirms compilation only; playback has not been run.

## In progress

- V2 Windows: add event-driven pause/resume for foreground coverage, display sleep/wake, lock/unlock, and battery/battery-saver state.
- V2 Windows: determine and document the available 30 FPS cap behavior; Media Engine has no documented direct cap in this integration.
- Keep playback paused on battery and in battery saver/low power mode.

## Next

- Finish V2 event handling in both native backends and update the CLI/core policy as needed.
- Build the workspace on this Mac; Windows target compilation and runtime verification are unavailable here unless a Windows toolchain/machine is provided.
- Give the user concrete steps to measure process RAM, CPU, and GPU use during 1080p30 playback and pause/resume states.
- Stop before V3 and V4.

## Known bugs and limitations

- No MP4 was supplied, so playback has not been run on either platform.
- Windows cross-target compilation and Windows 10/11/24H2 runtime behavior have not been verified here.
- macOS resize/fullscreen event observation requires Accessibility permission. If it is unavailable, coverage is rechecked on app activation and Space changes but may not catch a resize that occurs while the same app stays active.
- CPU/GPU/private-RAM targets have not been measured. The <80 MB private RAM, <2% of one CPU core, and <5% GPU figures are targets only.
- AVFoundation and Media Foundation manage decoder selection; the current code requests native/D3D11 presentation but does not prove hardware decoding for every codec/device.
- The Windows Media Engine integration does not currently expose a documented direct maximum-frame-rate control. Do not change playback speed to imitate an FPS cap or claim one without verification.
- The macOS 30 FPS AVVideoComposition output cadence is compile-checked only; frame cadence and the composition's resource cost have not been measured.

## How to build

From the repository root:

```sh
cargo fetch
cargo build --workspace
cargo run -p wallpaper -- /path/to/video.mp4
```

`cargo build --offline --workspace` is the cached-dependency build option on this Mac. Windows compilation requires a Windows Rust target, SDK/toolchain, and verification on Windows 10/11.
