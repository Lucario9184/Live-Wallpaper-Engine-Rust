# Progress

## Done

- Recorded the project constraints and V1–V4 plan in `AGENTS.md`.
- Initialized Git and committed the V1 workspace, macOS backend, and Windows backend as separate working steps.
- V1: added the shared Rust workspace/backend trait and MP4-only command-line input.
- V1: added macOS `AVQueuePlayer`/`AVPlayerLooper` playback in click-through desktop-level windows.
- V1: added Windows Media Foundation playback using a D3D11 device and Progman/WorkerW host lookup fallbacks.
- V2: added a shared 30 FPS target constant for native backends to use without changing playback speed.
- V2 macOS: added AVFoundation composition output at 30 FPS without changing video playback speed.
- V2 macOS: added event-driven checks for active Space/app changes, AX window movement/resize, screen sleep/wake, session lock/unlock, external power, and Low Power Mode. The player pauses on blockers; the desktop window remains visible to hold the last frame.
- V2 macOS: the host `cargo build --offline --workspace` succeeds after these changes. This confirms compilation only; pause/resume behavior has not been run.
- macOS looper repair: replaced the invalid `initWithPlayer:templateItem:` call with the typed `AVPlayerLooper::playerLooperWithPlayer_templateItem` factory. `RuntimeState` now owns the retained looper for the event-loop lifetime, starts the player after looper setup, and logs the first completed loop.
- macOS selector audit: migrated AVFoundation asset, item, player, video-composition, player-layer, and looper calls to typed objc2 bindings. Checked the remaining manual AppKit, Foundation, and Core Animation selectors against the generated objc2 bindings; each selector is present in Apple's framework headers.
- V2 macOS coverage/logging: compares opaque windows above each wallpaper window, ignores this process, desktop and known system UI windows, discounts Dock/menu-bar regions, and pauses only when a monitor's usable area is at least 99.5% covered. Pause/resume logs list individual causes; coverage logs include owner, layer, and bounds. Added app lifecycle notifications plus Accessibility minimize/close notifications when permission is available.
- V2 macOS startup/resume: shows desktop-level windows and starts playback before the first blocker snapshot. Pausing leaves the player layer visible on its last frame.
- macOS release build: `cargo build --release -p wallpaper --offline` succeeds. This confirms compilation only.
- V2 Windows: added WinEvent foreground/window hooks, WTS lock notifications, and registered AC/battery, Battery Saver, and display-state notifications. The intended response is to pause Media Foundation and hide the wallpaper HWND; the code is not Windows-compiled or runtime-tested here.
- Attempted real-video run with a local 29.97-second MP4. The run created the looper and called `play()`, then exited because `NSScreen.screens` returned zero screens in this command environment. Looping is not confirmed.
- Re-ran `cargo run --release -p wallpaper --offline -- /Users/shobhitmac/Downloads/snowfall-in-forest.3840x2160.mp4` after the coverage changes; it exited with code 2 and `macOS reported no screens` before windows or pause conditions could be observed. V2 pause/resume behavior is not runtime-verified here.

## In progress

- Verify the macOS observer behavior on macOS 13+ with a 1080p30 MP4 and Accessibility permission enabled.
- Re-run the real MP4 in a display-attached macOS session; verify the empty desktop stays unpaused, then verify fullscreen/maximized coverage, minimized/closed windows, lock/sleep, and power transitions before claiming V2 works.
- Verify the Windows backend on Windows 10/11, including Windows 11 24H2, with a Windows Rust target installed.
- Windows FPS capping is unresolved: the integrated Media Engine API exposes no direct maximum-frame-rate control.

## Next

- V2 remains incomplete on Windows until the 30 FPS cap is implemented through a suitable renderer and the Windows backend is compiled and exercised.
- Verify macOS state transitions and measure resource use with a supplied 1080p30 MP4.
- Compile and verify the Windows backend on Windows 10/11, including 24H2, then measure resource use there.
- Stop before V3 and V4.

## Known bugs and limitations

- macOS runtime playback and V2 behavior are unverified. `cargo run --release -p wallpaper -- <video>` exits before window creation because this runner reports no screens; use a display-attached macOS session before claiming runtime success.
- Windows playback has not been run on Windows 10/11.
- Windows cross-target compilation and Windows 10/11/24H2 runtime behavior have not been verified here.
- Without Accessibility permission, workspace activation/deactivation, hide/unhide, termination, and Space notifications re-check coverage. A minimize or close within an app that stays active still needs Accessibility notification support; this limitation remains.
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
