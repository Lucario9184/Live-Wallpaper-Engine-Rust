# Progress

## Done

- Recorded the project constraints and V1–V4 plan in `AGENTS.md`.
- Initialized Git and committed the V1 workspace, macOS backend, and Windows backend as separate working steps.
- V1: added the shared Rust workspace/backend trait and MP4-only command-line input.
- V1: added macOS `AVQueuePlayer`/`AVPlayerLooper` playback in click-through desktop-level windows.
- V1: added Windows Media Foundation playback using a D3D11 device and Progman/WorkerW host lookup fallbacks.
- V2: added a shared 30 FPS target constant for native backends to use without changing playback speed.
- V2 macOS: configured a 1/30-second AVFoundation composition cadence for sources above 30 FPS without changing playback speed. The cap is now conditional; actual cadence remains unmeasured.
- V2 macOS: added event-driven checks for active Space/app changes, AX window movement/resize, screen sleep/wake, session lock/unlock, external power, and Low Power Mode. The player pauses on blockers; the desktop window remains visible to hold the last frame. The user manually tested and confirmed pause/resume on their Mac.
- V2 macOS: the host `cargo build --offline --workspace` succeeds after these changes. This confirms compilation; the user's separate manual test confirms pause/resume behavior on their Mac.
- macOS looper repair: replaced the invalid `initWithPlayer:templateItem:` call with the typed `AVPlayerLooper::playerLooperWithPlayer_templateItem` factory. `RuntimeState` now owns the retained looper for the event-loop lifetime, starts the player after looper setup, and logs the first completed loop.
- macOS selector audit: migrated AVFoundation asset, item, player, video-composition, player-layer, and looper calls to typed objc2 bindings. Checked the remaining manual AppKit, Foundation, and Core Animation selectors against the generated objc2 bindings; each selector is present in Apple's framework headers.
- V2 macOS coverage/logging: compares opaque windows above each wallpaper window, ignores this process, desktop and known system UI windows, discounts Dock/menu-bar regions, and pauses only when a monitor's usable area is at least 99.5% covered. Pause/resume logs list individual causes; coverage logs include owner, layer, and bounds. Added app lifecycle notifications plus Accessibility minimize/close notifications when permission is available.
- V2 macOS startup/resume: shows desktop-level windows and starts playback before the first blocker snapshot. Pausing leaves the player layer visible on its last frame.
- User-reported Mac manual verification: V1 playback and looping; V2 pause/resume; V3 menu, video switching, settings persistence, and the scaling/rotation checkmark fix. This is the user's test report, not a test independently observed in this work session.
- V3 step 1: added native pause/resume and quit menus: a macOS menu bar status item and a Windows notification-area icon using native OS APIs. The macOS release build passes; the user manually confirmed the macOS menu works. Windows remains uncompiled and untested.
- V3 step 2: added platform-specific app-data folders, an MP4 library that imports chosen/command-line videos, a small dependency-free TOML settings file, and no-argument startup from the last valid saved video. Added macOS and Windows menu actions for choosing, advancing, and selecting library videos. The user manually confirmed macOS video switching and settings persistence; Windows-specific code is not compiled here.
- V3 step 3: added scaling and rotation controls, pause-on-battery and launch-at-login settings, and monitor-change handling. macOS applies scaling/rotation to each player layer and rebuilds desktop windows when screens change. Windows applies scaling to Media Engine output, updates the wallpaper bounds on display changes, and saves rotation selection; its native Media Engine path has no per-wallpaper rotation control, so the image itself does not rotate. The macOS controls were build-checked; the user's manual report confirms the scaling/rotation checkmark fix. Windows-specific code is not compiled here.
- macOS menu checkmark fix: scaling and rotation selections now set the selected menu item on and all sibling choices off; launch-time checkmarks initialize from saved settings. Pause-on-battery and launch-at-login already set their own toggle states directly and did not share this bug. Release build passes; the user manually confirmed the checkmark fix on their Mac.
- macOS launch-at-login migration: replaced the hand-written user LaunchAgent with typed `objc2-service-management` `SMAppService::mainAppService()` registration. The menu state initializes from and refreshes against Service Management status, the saved setting mirrors that status, and the legacy `~/Library/LaunchAgents/com.livewallpaper.engine.plist` is removed on startup and before toggle changes. `cargo build --release -p wallpaper` passes. The rebuilt app bundle launched and rendered the saved wallpaper, but the toggle and Login Items entry were not runtime-verified. A packaging attempt produced the `.app`, but DMG creation failed here with `hdiutil: Device not configured`.
- Hushwall macOS rename and icon: renamed the README, `.app`, `.dmg`, and bundle display name, added `CFBundleIconFile`, and package the icon at `Contents/Resources/AppIcon.icns`. Preserved `com.livewallpaper.engine` and the existing `LiveWallpaperEngine` data directory for login-item and user-data compatibility. Cropped the supplied 1024 px art to the measured 694×694 tile, removed the white matte, scaled it to 824×824 and centered it on a transparent 1024×1024 canvas. Created all ten standard iconset PNG sizes; all four canvas-corner alpha values are zero, and the 32 px result was visually checked with no white fringe. `iconutil` on macOS 27.3 returned `Invalid Iconset` for the complete PNG iconset and its own extracted iconset output; the committed ICNS was assembled from the ten PNG size resources, then successfully unpacked with `iconutil` back to all ten expected sizes. The renamed `.app` was built with the icon and plist, but the packaging script's DMG step failed with `hdiutil: Device not configured`.
- macOS release build: `cargo build --release -p wallpaper --offline` succeeds. This confirms compilation only.
- macOS audio isolation: startup and video switching now build `AVPlayerItem` from an `AVMutableComposition` containing only the source video track. The player item has no audio track to decode; audio output remains muted as a secondary safeguard. Release build passes. This change's loop behavior was not confirmed in the runtime attempt below.
- macOS AVFoundation async API migration: replaced both deprecated `videoCompositionWithPropertiesOfAsset` calls with the typed completion-handler binding and replaced deprecated `tracksWithMediaType` discovery with `loadTracksWithMediaType`'s completion handler. Release build passes with zero warnings; playback was not rerun after this migration.
- macOS CPU-path adjustment: the AVMutableVideoComposition frame-rate cap is now used only when the source track's nominal rate is above 30 FPS. At 30 FPS or below, including the reported 29.97 FPS case, the item keeps only the plain video-only composition and skips the composed-frame path. Unknown/zero frame rates keep the cap conservatively. Scaling and rotation already use AVPlayerLayer `videoGravity` and CALayer transforms, so they remain independent of AVVideoComposition.
- Playback callback inspection: no recurring timers, display links, periodic/boundary time observers, or per-frame callbacks were found. Existing state notifications are OS/window/power events; the AVPlayerItem-ended notification is used only to log loop confirmation.
- User-reported macOS baseline: 1080p30 playback measured 3.0% CPU and 29.6 MB memory, reported by the user before this adjustment. The CPU figure exceeds the <2% target. Post-change CPU/memory/GPU use and cadence have not been measured.
- V2 Windows: added WinEvent foreground/window hooks, WTS lock notifications, and registered AC/battery, Battery Saver, and display-state notifications. The intended response is to pause Media Foundation and hide the wallpaper HWND; the code is not Windows-compiled or runtime-tested here.
- Real-MP4 run after audio isolation: the release app initialized media and entered its AppKit event loop on a display. It paused because windows covered the desktop and the Mac was on battery; it later resumed and paused again. The run was interrupted before the loop-confirmation event, so looping after this change is not confirmed.
- V4 macOS packaging: added a menu-bar-only `.app` bundle (`LSUIElement`), a script that builds the app and drag-to-Applications DMG, a short README, and macOS/Windows GitHub Actions artifact jobs. The macOS release build, Info.plist lint, and DMG creation succeeded on this Mac.
- V4 macOS runtime check: launched the installed bundle from `/Applications` and saw the saved video render. A temporary `RunAtLoad` LaunchAgent using the packaged executable reached `running` in `launchctl`; the test agent was removed afterward. A full logout/login and the in-app launch-at-login toggle were not tested.
- Windows compile repair: moved `BOOL` to `windows::core`, added the direct `windows-core` dependency needed by `#[implement]`, imported the missing window-style constants, and removed the unused `MF_DISABLED` import from the CI-reported failure.
- Windows follow-up compile fixes: converted both `file_uri` I/O errors into `windows_core::Error`, passed `MF_MEDIA_ENGINE_FORCEMUTE.0 as u32` to `CreateInstance`, and passed `Some(hwnd)` to `PostMessageW`. Audited the other Windows 0.62 calls with optional HWND parameters and the `file_uri` error paths; no additional mismatches were found.
- Windows unsafe menu-call fix: wrapped the Scaling heading's `AppendMenuW` call inside its `and_then` closure in an unsafe block, with a comment documenting the live menu handle and static NUL-terminated label. Scanned the other tray-menu calls and chained calls for the same issue; none were unwrapped. The macOS release build passes after this edit; it does not compile the Windows module.

## In progress

- V1–V4 implementation steps are complete and committed. The user manually tested the listed V1–V3 behavior on their Mac; this session also launched the packaged macOS app and tested its executable through a temporary RunAtLoad agent. Windows remains untested.
- macOS video-only player items, completion-handler migration, and the conditional frame-composition path are release-build checked; runtime behavior and CPU impact after the latest changes remain unverified.
- Windows FPS capping is unresolved: the integrated Media Engine API exposes no direct maximum-frame-rate control.
- The Windows compile repairs remain uncompiled locally: this Mac lacks the `x86_64-pc-windows-msvc` standard library, so `cargo check --target x86_64-pc-windows-msvc` fails before compiling the Windows crate.

## Next

1. Re-run the GitHub Actions Windows compile-only job to verify the Windows source changes.
2. Measure post-change 1080p30 RAM, CPU, GPU use, and actual cadence on macOS; compare with the user-reported 3.0% CPU / 29.6 MB baseline.
3. Test Windows on Windows 10/11, including Windows 11 24H2.

## Known bugs and limitations

- The user manually confirmed V1 playback/looping, V2 pause/resume, and V3 menu, switching, settings persistence, and scaling/rotation checkmarks on their Mac. The report was not independently observed in this work session; this command environment reports no screens.
- Windows playback and all Windows UI remain untested on Windows 10/11.
- The Windows tray implementation is present but was not compiled or run on Windows in this environment.
- macOS V3 menu, switching, persistence, and checkmark behavior are user-reported as manually tested. Launch-at-login and monitor-change behavior have only been build-checked here and still need runtime verification. Windows rotation is a saved menu preference only; the Windows Media Engine presentation path does not rotate the image.
- Launch-at-login now uses the main app's `SMAppService` registration and removes the legacy plist. Its menu action, appearance in System Settings → Login Items, and login after logout have not been runtime-verified. The saved `launch_at_login` value is only a mirror; Service Management status is authoritative.
- `iconutil -c icns` currently rejects `.iconset` inputs on the macOS 27.3 host with `Invalid Iconset`, including an iconset emitted by `iconutil -c iconset`; the checked-in `AppIcon.icns` has been unpacked by `iconutil` and its ten standard sizes verified.
- The GitHub Actions workflow was added but has not run in this repository. The Windows job is explicitly compile-only and remains unverified here.
- Windows cross-target compilation and Windows 10/11/24H2 runtime behavior have not been verified here.
- Without Accessibility permission, workspace activation/deactivation, hide/unhide, termination, and Space notifications re-check coverage. A minimize or close within an app that stays active still needs Accessibility notification support; this limitation remains.
- The targets remain unconfirmed: the user's pre-change macOS measurement was 3.0% CPU and 29.6 MB memory at 1080p30, but this exceeds the <2% CPU target. GPU use and all post-change metrics/cadence remain unmeasured; <80 MB private RAM, <2% CPU, and <5% GPU are targets only.
- macOS now creates player items from video-only compositions. The real-MP4 run after this change did not reach a loop confirmation because V2 pause conditions repeatedly stopped playback.
- Windows remains on Media Engine forced mute. Its stream-selection API promises deselection from playback, but does not guarantee that an audio decoder is never loaded; no Windows code was changed. Windows remains uncompiled and untested. See [Microsoft's SetStreamSelection documentation](https://learn.microsoft.com/en-us/windows/win32/api/mfmediaengine/nf-mfmediaengine-imfmediaengineex-setstreamselection).
- AVFoundation and Media Foundation manage decoder selection; the current code requests native/D3D11 presentation but does not prove hardware decoding for every codec/device.
- The Windows Media Engine integration does not currently expose a documented direct maximum-frame-rate control. Do not change playback speed to imitate an FPS cap or claim one without verification.
- The macOS 30 FPS AVVideoComposition frame-duration setting is compile-checked only. Actual cadence and RAM/CPU/GPU use have not been measured.
- The last macOS release build passed with zero warnings after replacing the deprecated AVFoundation composition and track-discovery calls. The conditional frame-composition path has only been compile-checked; the app has not been rerun after this CPU adjustment.
- Windows source still has not been compiled in this environment: `cargo check --offline --target x86_64-pc-windows-msvc -p wallpaper` reports missing `std` and `core` before it reaches the Windows-only native module. The host workspace build does not compile that module.
- Windows Media Engine V2 currently pauses/resumes on events but has no 30 FPS cap. Its documented `MF_TOPOLOGY_PLAYBACK_FRAMERATE` setting describes monitor refresh for a topology, not a Media Engine playback cap.

## How to build

From the repository root (pass an MP4 to choose/import it, or omit arguments to use the last saved library video):

```sh
cargo fetch
cargo build --workspace
cargo run -p wallpaper -- /path/to/video.mp4
cargo run -p wallpaper
./scripts/package-macos.sh
```

`cargo build --offline --workspace` is the cached-dependency build option on this Mac. The macOS packaging script writes the `.app` and `.dmg` under `dist/`. The Windows workflow runs `cargo build --release -p wallpaper` on `windows-latest` and uploads the executable; it does not run the app. Windows runtime verification requires Windows 10/11.
