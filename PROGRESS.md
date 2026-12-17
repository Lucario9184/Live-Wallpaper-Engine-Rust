# Progress

## Done

- Recorded project constraints and the V1–V4 version plan in `AGENTS.md`.
- Initialized Git for the requested step-by-step commits.

## In progress

- Creating the Cargo workspace, shared backend contract, command-line entry point, and native V1 backends.

## Next

- Build and run the macOS path where possible; check Windows compilation if a Windows target/toolchain is available.
- Record measured resource usage only if it can be measured during playback on the relevant hardware.

## Known bugs and limitations

- No implementation has been verified yet.
- This environment is an Apple Silicon Mac. Windows behavior cannot be runtime-verified here.
- crates.io DNS is currently unavailable; dependency builds may be blocked unless the required crates are cached.

## How to build

Not available yet; workspace manifests are in progress.
