# Progress

## Done

- Recorded project constraints and the V1–V4 version plan in `AGENTS.md`.
- Initialized Git for the requested step-by-step commits.
- Added the Cargo workspace, platform-neutral configuration/backend trait, and MP4-only command-line parsing.
- Added the macOS AVQueuePlayer/AVPlayerLooper path with a click-through desktop-level window per screen.
- `cargo build --offline --workspace` succeeds on this Apple Silicon Mac (debug build).
- Added the Windows Media Foundation Media Engine path with a D3D11 DXGI device manager, muted looping, and Progman/WorkerW lookup fallbacks.
- `cargo fmt --all -- --check` and `git diff --check` pass.
- Windows-only `windows` crate dependency is scoped to Windows builds.

## In progress

- Verifying platform behavior with real MP4 playback and measuring CPU, GPU, and private RAM.

## Next

- Run macOS playback with a supplied MP4 and measure resources.
- Install a Windows Rust target/toolchain, compile the Windows backend, and verify attachment/playback on Windows 10, 11, and 24H2.
- Record measured resource usage only if it can be measured during playback on the relevant hardware.

## Known bugs and limitations

- No MP4 was supplied, so video playback has not been run.
- No Windows target standard library or `rustup` tool is installed here, so Windows compilation and runtime remain unverified.
- No Windows 10/11/24H2 machine is available here to validate the undocumented Progman/WorkerW host behavior.
- No MP4 was supplied, so playback has not been run on either platform.
- CPU/GPU/private-RAM targets have not been measured.
- AVFoundation and Media Foundation manage decoder selection; the current code requests native/D3D11 presentation but does not prove or enforce hardware decoding for every codec/device.
- This environment is an Apple Silicon Mac. Windows behavior cannot be runtime-verified here.
- crates.io DNS is currently unavailable; dependency builds may be blocked unless the required crates are cached.

## How to build

From the repository root, after fetching dependencies:

```sh
cargo fetch
cargo build --workspace
cargo run -p wallpaper -- /path/to/video.mp4
```

`cargo build --offline --workspace` succeeds on this Mac with the fetched dependencies. Windows compilation requires the Windows target standard library and a Windows SDK/toolchain.
