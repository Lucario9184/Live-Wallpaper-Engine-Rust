# Progress

## Done

- Recorded project constraints and the V1–V4 version plan in `AGENTS.md`.
- Initialized Git for the requested step-by-step commits.
- Added the Cargo workspace, platform-neutral configuration/backend trait, and MP4-only command-line parsing.
- Added the macOS AVQueuePlayer/AVPlayerLooper path with a click-through desktop-level window per screen.
- `cargo build --offline --workspace` succeeds on this Apple Silicon Mac (debug build).

## In progress

- Implementing the Windows Media Foundation/D3D11 and desktop attachment backend.

## Next

- Run macOS playback with a supplied MP4 and measure resources when a sample is available.
- Check Windows compilation/runtime on a Windows 10/11 machine.
- Record measured resource usage only if it can be measured during playback on the relevant hardware.

## Known bugs and limitations

- No MP4 was supplied, so video playback has not been run.
- Windows code/runtime has not been implemented or verified yet.
- CPU/GPU/private-RAM targets have not been measured.
- This environment is an Apple Silicon Mac. Windows behavior cannot be runtime-verified here.
- crates.io DNS is currently unavailable; dependency builds may be blocked unless the required crates are cached.

## How to build

From the repository root:

```sh
cargo run -p wallpaper -- /path/to/video.mp4
```

On this Mac, `cargo build --offline --workspace` succeeds with the available cached dependencies. Windows builds require the Windows target/toolchain and the `windows` crate dependency.
