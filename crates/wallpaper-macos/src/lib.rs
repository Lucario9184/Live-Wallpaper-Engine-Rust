use wallpaper_core::{BackendError, WallpaperBackend, WallpaperConfig};

pub struct MacosBackend;

impl WallpaperBackend for MacosBackend {
    fn run(&self, config: &WallpaperConfig) -> Result<(), BackendError> {
        #[cfg(target_os = "macos")]
        {
            native::run(config)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = config;
            Err(BackendError::new("macOS backend can only run on macOS"))
        }
    }
}

/// Show an MP4-only file picker from the main thread. Works before the app event loop starts.
#[cfg(target_os = "macos")]
pub fn pick_video_blocking() -> Option<std::path::PathBuf> {
    native::pick_video_blocking()
}

/// Show the no-video alert. Returns true for "Choose Video…", false for "Quit".
#[cfg(target_os = "macos")]
pub fn confirm_choose_video() -> bool {
    native::confirm_choose_video()
}

#[cfg(target_os = "macos")]
mod native {
    use block2::RcBlock;
    use objc2::sel;
    use objc2::{
        DefinedClass, MainThreadMarker, MainThreadOnly, define_class,
        encode::{Encode, Encoding},
        msg_send,
        rc::Retained,
        runtime::{AnyClass, AnyObject, ProtocolObject},
    };
    use objc2_app_kit::{
        NSAlert, NSAlertFirstButtonReturn, NSApplication, NSControlStateValueOff,
        NSControlStateValueOn, NSImage, NSMenu,
        NSMenuDelegate, NSMenuItem, NSModalResponseOK, NSOpenPanel, NSStatusBar, NSStatusItem,
        NSWindow,
    };
    use objc2_av_foundation::{
        AVLayerVideoGravityResize, AVLayerVideoGravityResizeAspect,
        AVLayerVideoGravityResizeAspectFill, AVMediaTypeVideo, AVMutableComposition,
        AVMutableVideoComposition, AVPlayerItem, AVPlayerLayer, AVPlayerLooper, AVQueuePlayer,
        AVURLAsset,
    };
    use objc2_core_foundation::CGAffineTransform;
    use objc2_core_media::CMTime as AvCMTime;
    use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol, NSString, NSURL};
    use objc2_quartz_core::CALayer;
    use objc2_service_management::{SMAppService, SMAppServiceStatus};
    use std::{
        ffi::{CStr, CString, c_char, c_void},
        os::unix::ffi::OsStrExt,
        path::{Path, PathBuf},
        ptr,
    };
    use wallpaper_core::{
        AppData, AppSettings, BackendError, ScalingMode, TARGET_FPS, WallpaperConfig,
    };

    const CG_WINDOW_LIST_ON_SCREEN_ABOVE_WINDOW: u32 = 1 << 1;
    const CG_WINDOW_LEVEL_DESKTOP_KEY: i32 = 2;
    const CF_NUMBER_SINT32_TYPE: i32 = 3;
    const CF_NUMBER_FLOAT64_TYPE: i32 = 6;
    const MIN_VISIBLE_AREA_COVERAGE: f64 = 0.995;

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "QuartzCore", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> *const c_void;
        fn CGDisplayBounds(display: u32) -> Rect;
        fn CGRectMakeWithDictionaryRepresentation(
            dictionary: *const c_void,
            rect: *mut Rect,
        ) -> bool;
        fn CGWindowLevelForKey(key: i32) -> i32;
        static kCGWindowBounds: *const c_void;
        static kCGWindowAlpha: *const c_void;
        static kCGWindowName: *const c_void;
        static kCGWindowOwnerPID: *const c_void;
        static kCGWindowOwnerName: *const c_void;
        static kCGWindowLayer: *const c_void;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
        fn CFDictionaryGetValue(dictionary: *const c_void, key: *const c_void) -> *const c_void;
        fn CFStringCreateWithCString(
            allocator: *const c_void,
            string: *const std::ffi::c_char,
            encoding: u32,
        ) -> *const c_void;
        fn CFEqual(left: *const c_void, right: *const c_void) -> bool;
        fn CFNumberGetValue(number: *const c_void, number_type: i32, value: *mut c_void) -> bool;
        fn CFStringGetCString(
            string: *const c_void,
            buffer: *mut c_char,
            buffer_size: isize,
            encoding: u32,
        ) -> bool;
        fn CFRelease(value: *const c_void);
        fn CFRunLoopGetCurrent() -> *const c_void;
        fn CFRunLoopAddSource(run_loop: *const c_void, source: *const c_void, mode: *const c_void);
        fn CFRunLoopRemoveSource(
            run_loop: *const c_void,
            source: *const c_void,
            mode: *const c_void,
        );
        static kCFRunLoopDefaultMode: *const c_void;
    }
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXUIElementCreateApplication(pid: i32) -> *const c_void;
        fn AXUIElementCopyAttributeValue(
            element: *const c_void,
            attribute: *const c_void,
            value: *mut *const c_void,
        ) -> i32;
        fn AXObserverCreate(
            pid: i32,
            callback: Option<
                unsafe extern "C" fn(*const c_void, *const c_void, *const c_void, *mut c_void),
            >,
            observer: *mut *const c_void,
        ) -> i32;
        fn AXObserverAddNotification(
            observer: *const c_void,
            element: *const c_void,
            notification: *const c_void,
            refcon: *mut c_void,
        ) -> i32;
        fn AXObserverRemoveNotification(
            observer: *const c_void,
            element: *const c_void,
            notification: *const c_void,
        ) -> i32;
        fn AXObserverGetRunLoopSource(observer: *const c_void) -> *const c_void;
    }
    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPSCopyExternalPowerAdapterDetails() -> *const c_void;
        fn IOPSNotificationCreateRunLoopSource(
            callback: Option<unsafe extern "C" fn(*mut c_void)>,
            context: *mut c_void,
        ) -> *const c_void;
    }

    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Rect {
        origin: [f64; 2],
        size: [f64; 2],
    }

    #[derive(Clone, Copy, Debug)]
    struct WallpaperDisplay {
        window_id: u32,
        display_id: u32,
        bounds: Rect,
    }

    struct WallpaperWindows {
        windows: Vec<Retained<NSWindow>>,
        displays: Vec<WallpaperDisplay>,
        player_layers: Vec<Retained<AVPlayerLayer>>,
    }

    struct VideoOnlyAsset {
        composition: Retained<AVMutableComposition>,
        nominal_frame_rate: f32,
    }

    #[derive(Clone, Debug, PartialEq)]
    struct CoveringWindow {
        owner: String,
        layer: i32,
        bounds: Rect,
        alpha: f64,
    }

    #[derive(Clone, Debug, PartialEq)]
    struct CoverageBlocker {
        display_id: u32,
        coverage: f64,
        windows: Vec<CoveringWindow>,
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    struct PauseConditions {
        coverage: Option<CoverageBlocker>,
        locked: bool,
        asleep: bool,
        on_battery: bool,
        low_power: bool,
        manual_paused: bool,
    }

    impl PauseConditions {
        fn is_blocked(&self) -> bool {
            self.coverage.is_some()
                || self.locked
                || self.asleep
                || self.on_battery
                || self.low_power
                || self.manual_paused
        }

        fn describe(&self) -> String {
            let mut reasons = Vec::new();
            if let Some(coverage) = &self.coverage {
                let windows = coverage
                    .windows
                    .iter()
                    .map(|window| {
                        format!(
                            "owner={:?}, layer={}, bounds={}, alpha={:.2}",
                            window.owner,
                            window.layer,
                            format_rect(window.bounds),
                            window.alpha
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                reasons.push(format!(
                    "monitor {} covered {:.1}% of visible area by [{}]",
                    coverage.display_id,
                    coverage.coverage * 100.0,
                    windows
                ));
            }
            if self.locked {
                reasons.push("session locked".to_string());
            }
            if self.asleep {
                reasons.push("display asleep".to_string());
            }
            if self.on_battery {
                reasons.push("on battery".to_string());
            }
            if self.low_power {
                reasons.push("Low Power Mode enabled".to_string());
            }
            if self.manual_paused {
                reasons.push("paused from menu".to_string());
            }
            if reasons.is_empty() {
                "no pause conditions".to_string()
            } else {
                reasons.join("; ")
            }
        }
    }

    unsafe impl Encode for Rect {
        const ENCODING: Encoding = Encoding::Struct(
            "CGRect",
            &[
                Encoding::Struct("CGPoint", &[Encoding::Double, Encoding::Double]),
                Encoding::Struct("CGSize", &[Encoding::Double, Encoding::Double]),
            ],
        );
    }

    pub fn run(config: &WallpaperConfig) -> Result<(), BackendError> {
        // Keep temporary Objective-C strings and convenience-factory results alive
        // for the entire native event loop.
        let pool_class = class(c"NSAutoreleasePool")?;
        let pool_alloc: *mut AnyObject = unsafe { msg_send![pool_class, alloc] };
        let _pool = require_object(
            unsafe { msg_send![pool_alloc, init] },
            "create autorelease pool",
        )?;

        let app_class = class(c"NSApplication")?;
        let ns_app: *mut AnyObject = unsafe { msg_send![app_class, sharedApplication] };
        if ns_app.is_null() {
            return Err(BackendError::new(
                "NSApplication.sharedApplication returned nil",
            ));
        }
        // Accessory policy keeps the wallpaper process out of the Dock and app switcher.
        unsafe {
            let _: () = msg_send![ns_app, setActivationPolicy: 1i64];
            let _: () = msg_send![ns_app, finishLaunching];
        }

        let main_thread = MainThreadMarker::new()
            .ok_or_else(|| BackendError::new("Hushwall setup must run on the main thread"))?;
        if let Err(error) = remove_legacy_launch_agent() {
            eprintln!("Hushwall: remove legacy launch-at-login item failed: {error}");
        }
        let mut settings = config.settings.clone();
        if settings.launch_at_login && launch_at_login_status() == SMAppServiceStatus::NotRegistered
        {
            if let Err(error) = set_launch_at_login(true) {
                eprintln!(
                    "Hushwall: could not restore launch-at-login registration for this app bundle: {error}"
                );
            }
        }
        settings.launch_at_login = launch_at_login_status() == SMAppServiceStatus::Enabled;

        let video_url = file_url(&config.video_path)?;
        let source_asset =
            unsafe { AVURLAsset::URLAssetWithURL_options(&*video_url.cast::<NSURL>(), None) };
        let video_asset = video_only_composition(&source_asset)?;
        let item =
            unsafe { AVPlayerItem::playerItemWithAsset(&video_asset.composition, main_thread) };
        apply_frame_rate_cap_if_needed(
            &video_asset.composition,
            &item,
            video_asset.nominal_frame_rate,
        )?;

        let items = NSArray::<AVPlayerItem>::new();
        let player = unsafe { AVQueuePlayer::queuePlayerWithItems(&items, main_thread) };
        unsafe {
            player.setMuted(config.muted);
            player.setPreventsDisplaySleepDuringVideoPlayback(false);
        }
        // The typed class method is the documented factory; initWithPlayer:templateItem:
        // is not an AVPlayerLooper initializer. Retain the looper through the event loop.
        let looper = unsafe { AVPlayerLooper::playerLooperWithPlayer_templateItem(&player, &item) };

        let wallpaper_windows = create_wallpaper_windows(&player, &settings)?;

        // Show the wallpaper and start its player before taking the initial power and
        // coverage snapshot, so an empty desktop is not mistaken for a blocker.
        unsafe { player.play() };

        let mut runtime = Box::new(RuntimeState::new(
            Retained::as_ptr(&player).cast::<AnyObject>(),
            wallpaper_windows.windows,
            wallpaper_windows.displays,
            wallpaper_windows.player_layers,
            looper,
            config.app_data.clone(),
            settings.clone(),
            config.video_path.clone(),
        ));
        let runtime_ptr = runtime.as_mut() as *mut RuntimeState;
        let library_videos = config
            .app_data
            .library_videos()
            .map_err(|error| BackendError::new(format!("read Hushwall video library: {error}")))?;
        let menu = MacMenu::new(main_thread, runtime_ptr, &library_videos, &settings)?;
        runtime.pause_menu_item = Retained::as_ptr(&menu.pause_item);
        runtime.pause_battery_menu_item = Retained::as_ptr(&menu.pause_battery_item);
        runtime.launch_login_menu_item = Retained::as_ptr(&menu.launch_login_item);
        runtime.library_menu = Retained::as_ptr(&menu.library_menu);
        runtime.menu_target = Retained::as_ptr(&menu.target);
        runtime.scaling_menu_items = menu
            .scaling_menu_items
            .iter()
            .map(Retained::as_ptr)
            .collect();
        runtime.rotation_menu_items = menu
            .rotation_menu_items
            .iter()
            .map(Retained::as_ptr)
            .collect();
        let _menu = menu;
        register_power_and_workspace_events(runtime_ptr, &mut runtime)?;
        let power_source = unsafe {
            IOPSNotificationCreateRunLoopSource(
                Some(power_source_changed),
                runtime_ptr.cast::<c_void>(),
            )
        };
        if !power_source.is_null() {
            unsafe {
                CFRunLoopAddSource(CFRunLoopGetCurrent(), power_source, kCFRunLoopDefaultMode);
            }
            runtime.power_source = power_source;
        } else {
            eprintln!("Hushwall: could not install power source change notification");
        }
        runtime.refresh();
        unsafe { msg_send![ns_app, run] }
        drop(runtime);
        Ok(())
    }

    fn video_only_composition(source_asset: &AVURLAsset) -> Result<VideoOnlyAsset, BackendError> {
        let video_type = unsafe { AVMediaTypeVideo }
            .ok_or_else(|| BackendError::new("AVFoundation video media type is unavailable"))?;
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        let completion = RcBlock::new(
            move |tracks: *mut NSArray<objc2_av_foundation::AVAssetTrack>, error: *mut NSError| {
                let result = if !error.is_null() {
                    Err("load MP4 video track failed")
                } else if tracks.is_null() {
                    Err("load MP4 video track returned no tracks")
                } else {
                    let video_track = unsafe { &*tracks }.firstObject();
                    match video_track {
                        None => Err("MP4 contains no video track"),
                        Some(video_track) => match unsafe { AVMediaTypeVideo } {
                            None => Err("AVFoundation video media type is unavailable"),
                            Some(video_type) => {
                                let video_asset = unsafe { AVMutableComposition::composition() };
                                let composition_track = unsafe {
                                    video_asset.addMutableTrackWithMediaType_preferredTrackID(
                                        video_type,
                                        objc2_core_media::kCMPersistentTrackID_Invalid,
                                    )
                                };
                                match composition_track {
                                    None => Err("create video-only composition track failed"),
                                    Some(composition_track) => {
                                        let inserted = unsafe {
                                            composition_track.insertTimeRange_ofTrack_atTime_error(
                                                video_track.timeRange(),
                                                &video_track,
                                                AvCMTime::new(0, 1),
                                            )
                                        };
                                        match inserted {
                                            Ok(()) => Ok((video_asset, unsafe {
                                                video_track.nominalFrameRate()
                                            })),
                                            Err(_) => Err(
                                                "insert video track into silent composition failed",
                                            ),
                                        }
                                    }
                                }
                            }
                        },
                    }
                };
                send_video_only_asset(&sender, result);
            },
        );
        unsafe {
            source_asset.loadTracksWithMediaType_completionHandler(video_type, &completion);
        }
        receive_video_only_asset(receiver)
    }

    fn send_video_only_asset(
        sender: &std::sync::mpsc::SyncSender<Result<(usize, f32), &'static str>>,
        result: Result<(Retained<AVMutableComposition>, f32), &'static str>,
    ) {
        let result = result.map(|(composition, frame_rate)| {
            (Retained::into_raw(composition) as usize, frame_rate)
        });
        if let Err(send_error) = sender.send(result)
            && let Ok((raw, _)) = send_error.0
        {
            // SAFETY: The pointer was converted from a retained object above and
            // the receiver has gone away, so reclaim its +1 retain count here.
            drop(unsafe { Retained::<AVMutableComposition>::from_raw(raw as *mut _) });
        }
    }

    fn receive_video_only_asset(
        receiver: std::sync::mpsc::Receiver<Result<(usize, f32), &'static str>>,
    ) -> Result<VideoOnlyAsset, BackendError> {
        let (raw, nominal_frame_rate) = receiver
            .recv()
            .map_err(|_| BackendError::new("load MP4 video track completion handler disconnected"))?
            .map_err(|error| BackendError::new(error))?;
        // SAFETY: The completion handler sent this pointer only after converting
        // a +1 retained AVMutableComposition to a raw pointer.
        let composition = unsafe { Retained::<AVMutableComposition>::from_raw(raw as *mut _) }
            .ok_or_else(|| BackendError::new("load MP4 video track returned nil composition"))?;
        Ok(VideoOnlyAsset {
            composition,
            nominal_frame_rate,
        })
    }

    fn apply_frame_rate_cap_if_needed(
        asset: &AVMutableComposition,
        item: &AVPlayerItem,
        nominal_frame_rate: f32,
    ) -> Result<(), BackendError> {
        // AVVideoComposition renders composed frames at frameDuration. Skip that
        // per-frame compositor path when the source already fits the 30 FPS cap.
        // Keep the cap for unknown frame rates as a conservative fallback.
        if nominal_frame_rate.is_finite()
            && nominal_frame_rate > 0.0
            && nominal_frame_rate <= TARGET_FPS as f32
        {
            return Ok(());
        }
        let composition = video_composition_for_asset(asset)?;
        let frame_duration = unsafe { AvCMTime::new(1, TARGET_FPS as i32) };
        unsafe {
            composition.setFrameDuration(frame_duration);
            item.setVideoComposition(Some(&composition));
        }
        Ok(())
    }

    fn video_composition_for_asset(
        asset: &AVMutableComposition,
    ) -> Result<Retained<AVMutableVideoComposition>, BackendError> {
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        let completion = RcBlock::new(
            move |composition: *mut AVMutableVideoComposition, error: *mut NSError| {
                let result = if !error.is_null() || composition.is_null() {
                    Err("create AVFoundation video composition failed")
                } else {
                    unsafe { Retained::retain(composition) }
                        .ok_or("retain AVFoundation video composition failed")
                };
                send_retained_av_object(&sender, result);
            },
        );
        unsafe {
            AVMutableVideoComposition::videoCompositionWithPropertiesOfAsset_completionHandler(
                asset,
                &completion,
            );
        }
        receive_retained_av_object(receiver, "create AVFoundation video composition")
    }

    fn send_retained_av_object<T: objc2::Message>(
        sender: &std::sync::mpsc::SyncSender<Result<usize, &'static str>>,
        result: Result<Retained<T>, &'static str>,
    ) {
        let result = result.map(|object| Retained::into_raw(object) as usize);
        if let Err(send_error) = sender.send(result)
            && let Ok(raw) = send_error.0
        {
            // SAFETY: The pointer was converted from a retained object above and
            // the receiver has gone away, so reclaim its +1 retain count here.
            drop(unsafe { Retained::<T>::from_raw(raw as *mut T) });
        }
    }

    fn receive_retained_av_object<T: objc2::Message>(
        receiver: std::sync::mpsc::Receiver<Result<usize, &'static str>>,
        operation: &str,
    ) -> Result<Retained<T>, BackendError> {
        let raw = receiver
            .recv()
            .map_err(|_| BackendError::new(format!("{operation} completion handler disconnected")))?
            .map_err(|error| BackendError::new(error))?;
        // SAFETY: The completion handler sent this pointer only after converting
        // a +1 retained AVFoundation object to a raw pointer.
        unsafe { Retained::<T>::from_raw(raw as *mut T) }
            .ok_or_else(|| BackendError::new(format!("{operation} returned nil")))
    }

    fn create_wallpaper_windows(
        player: &AVQueuePlayer,
        settings: &AppSettings,
    ) -> Result<WallpaperWindows, BackendError> {
        let screens: *mut AnyObject = unsafe { msg_send![class(c"NSScreen")?, screens] };
        if screens.is_null() {
            return Err(BackendError::new("NSScreen.screens returned nil"));
        }
        let screen_count: usize = unsafe { msg_send![screens, count] };
        if screen_count == 0 {
            return Err(BackendError::new("macOS reported no screens"));
        }

        let view_class = class(c"NSView")?;
        let window_class = class(c"NSWindow")?;
        let screen_number_key = ns_string(c"NSScreenNumber")?;
        let desktop_window_level = unsafe { CGWindowLevelForKey(CG_WINDOW_LEVEL_DESKTOP_KEY) };
        let mut windows = Vec::with_capacity(screen_count);
        let mut displays = Vec::with_capacity(screen_count);
        let mut player_layers = Vec::with_capacity(screen_count);

        for index in 0..screen_count {
            let screen: *mut AnyObject = unsafe { msg_send![screens, objectAtIndex: index] };
            let frame: Rect = unsafe { msg_send![screen, frame] };
            let device_description: *mut AnyObject =
                unsafe { msg_send![screen, deviceDescription] };
            if device_description.is_null() {
                return Err(BackendError::new("NSScreen.deviceDescription returned nil"));
            }
            let display_number: *mut AnyObject =
                unsafe { msg_send![device_description, objectForKey: screen_number_key] };
            if display_number.is_null() {
                return Err(BackendError::new(
                    "NSScreen.deviceDescription has no NSScreenNumber",
                ));
            }
            let display_id: u32 = unsafe { msg_send![display_number, unsignedIntValue] };
            let display_bounds = unsafe { CGDisplayBounds(display_id) };

            let window_alloc: *mut AnyObject = unsafe { msg_send![window_class, alloc] };
            let window_ptr = require_object(
                unsafe {
                    msg_send![window_alloc,
                        initWithContentRect: frame,
                        styleMask: 0usize,
                        backing: 2usize,
                        defer: false
                    ]
                },
                "create desktop NSWindow",
            )?;
            let window = unsafe { Retained::<NSWindow>::from_raw(window_ptr.cast()) }
                .expect("NSWindow initializer returned a non-null object");
            unsafe {
                let _: () = msg_send![window_ptr, setLevel: desktop_window_level as isize];
                let _: () = msg_send![window_ptr, setIgnoresMouseEvents: true];
                let _: () = msg_send![window_ptr, setCollectionBehavior: 17usize];
                let _: () = msg_send![window_ptr, setOpaque: true];
                let _: () = msg_send![window_ptr, setReleasedWhenClosed: false];
            }

            let view_alloc: *mut AnyObject = unsafe { msg_send![view_class, alloc] };
            let view = require_object(
                unsafe { msg_send![view_alloc, initWithFrame: frame] },
                "create Hushwall NSView",
            )?;
            unsafe {
                let _: () = msg_send![view, setWantsLayer: true];
                let _: () = msg_send![view, setAutoresizingMask: 18usize];
                let _: () = msg_send![window_ptr, setContentView: view];
            }
            let root_layer: *mut AnyObject = unsafe { msg_send![view, layer] };
            if root_layer.is_null() {
                return Err(BackendError::new("NSView did not create a backing layer"));
            }
            // setContentView retains the view; balance initWithFrame's ownership here.
            drop(
                unsafe { Retained::<NSObject>::from_raw(view.cast()) }
                    .expect("NSView initializer returned a non-null object"),
            );

            let player_layer = unsafe { AVPlayerLayer::playerLayerWithPlayer(Some(player)) };
            unsafe { player_layer.setVideoGravity(scaling_gravity(settings.scaling)) };
            let player_layer_ptr = Retained::as_ptr(&player_layer).cast::<AnyObject>();
            let layer = unsafe { &*(player_layer_ptr.cast::<CALayer>()) };
            layer.setAffineTransform(rotation_transform(settings.rotation_degrees));
            unsafe {
                let _: () = msg_send![player_layer_ptr, setFrame: frame];
                let _: () = msg_send![player_layer_ptr, setAutoresizingMask: 18usize];
                let _: () = msg_send![root_layer, addSublayer: player_layer_ptr];
                let _: () = msg_send![window_ptr, orderFrontRegardless];
            }
            let window_number: isize = unsafe { msg_send![window_ptr, windowNumber] };
            if window_number < 0 {
                return Err(BackendError::new(
                    "Hushwall desktop window has no WindowServer window number",
                ));
            }
            displays.push(WallpaperDisplay {
                window_id: window_number as u32,
                display_id,
                bounds: display_bounds,
            });
            windows.push(window);
            player_layers.push(player_layer);
        }

        Ok(WallpaperWindows {
            windows,
            displays,
            player_layers,
        })
    }

    fn scaling_gravity(scaling: ScalingMode) -> &'static objc2_av_foundation::AVLayerVideoGravity {
        unsafe {
            match scaling {
                ScalingMode::Fill => {
                    AVLayerVideoGravityResizeAspectFill.expect("AVFoundation constant")
                }
                ScalingMode::Fit => AVLayerVideoGravityResizeAspect.expect("AVFoundation constant"),
                ScalingMode::Stretch => AVLayerVideoGravityResize.expect("AVFoundation constant"),
            }
        }
    }

    fn rotation_transform(rotation_degrees: u16) -> CGAffineTransform {
        let radians = f64::from(rotation_degrees % 360).to_radians();
        let (sin, cos) = radians.sin_cos();
        CGAffineTransform {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            tx: 0.0,
            ty: 0.0,
        }
    }

    fn legacy_launch_agent_path() -> std::io::Result<PathBuf> {
        let home = std::env::var_os("HOME")
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "HOME is not set"))?;
        Ok(PathBuf::from(home)
            .join("Library")
            .join("LaunchAgents")
            .join("com.livewallpaper.engine.plist"))
    }

    fn remove_legacy_launch_agent() -> std::io::Result<()> {
        match std::fs::remove_file(legacy_launch_agent_path()?) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn launch_at_login_status() -> SMAppServiceStatus {
        unsafe { SMAppService::mainAppService().status() }
    }

    fn launch_at_login_title(status: SMAppServiceStatus) -> &'static str {
        if status == SMAppServiceStatus::RequiresApproval {
            "Launch at Login — Needs approval in System Settings"
        } else {
            "Launch at Login"
        }
    }

    fn set_launch_at_login(enabled: bool) -> Result<(), String> {
        remove_legacy_launch_agent()
            .map_err(|error| format!("remove legacy LaunchAgent plist: {error}"))?;

        let service = unsafe { SMAppService::mainAppService() };
        unsafe {
            if enabled {
                service.registerAndReturnError()
            } else {
                service.unregisterAndReturnError()
            }
        }
        .map_err(|error| format!("{error:?}"))
    }

    #[derive(Clone, Copy)]
    enum RuntimeEvent {
        Reevaluate,
        ScreensChanged,
        Locked,
        Unlocked,
        Asleep,
        Awake,
        PlaybackItemEnded,
    }

    struct RuntimeState {
        player: *const AnyObject,
        looper: Option<Retained<AVPlayerLooper>>,
        windows: Vec<Retained<NSWindow>>,
        displays: Vec<WallpaperDisplay>,
        player_layers: Vec<Retained<AVPlayerLayer>>,
        app_data: AppData,
        settings: AppSettings,
        current_video: PathBuf,
        library_menu: *const NSMenu,
        menu_target: *const MenuTarget,
        pause_menu_item: *const NSMenuItem,
        pause_battery_menu_item: *const NSMenuItem,
        launch_login_menu_item: *const NSMenuItem,
        scaling_menu_items: Vec<*const NSMenuItem>,
        rotation_menu_items: Vec<*const NSMenuItem>,
        observers: Vec<*mut AnyObject>,
        power_source: *const c_void,
        accessibility: AccessibilityWatch,
        locked: bool,
        asleep: bool,
        conditions: PauseConditions,
        loop_confirmation_logged: bool,
        manual_paused: bool,
    }

    impl RuntimeState {
        fn new(
            player: *const AnyObject,
            windows: Vec<Retained<NSWindow>>,
            displays: Vec<WallpaperDisplay>,
            player_layers: Vec<Retained<AVPlayerLayer>>,
            looper: Retained<AVPlayerLooper>,
            app_data: AppData,
            settings: AppSettings,
            current_video: PathBuf,
        ) -> Self {
            Self {
                player,
                looper: Some(looper),
                windows,
                displays,
                player_layers,
                app_data,
                settings,
                current_video,
                library_menu: ptr::null(),
                menu_target: ptr::null(),
                pause_menu_item: ptr::null(),
                pause_battery_menu_item: ptr::null(),
                launch_login_menu_item: ptr::null(),
                scaling_menu_items: Vec::new(),
                rotation_menu_items: Vec::new(),
                observers: Vec::new(),
                power_source: ptr::null(),
                accessibility: AccessibilityWatch::new(),
                locked: false,
                asleep: false,
                conditions: PauseConditions::default(),
                loop_confirmation_logged: false,
                manual_paused: false,
            }
        }

        fn handle(&mut self, event: RuntimeEvent) {
            match event {
                RuntimeEvent::Locked => self.locked = true,
                RuntimeEvent::Unlocked => self.locked = false,
                RuntimeEvent::Asleep => self.asleep = true,
                RuntimeEvent::Awake => self.asleep = false,
                RuntimeEvent::Reevaluate => {}
                RuntimeEvent::ScreensChanged => self.rebuild_screens(),
                RuntimeEvent::PlaybackItemEnded => {
                    let loop_count = self
                        .looper
                        .as_ref()
                        .map(|looper| unsafe { looper.loopCount() })
                        .unwrap_or(0);
                    if loop_count > 0 && !self.loop_confirmation_logged {
                        self.loop_confirmation_logged = true;
                        eprintln!(
                            "Hushwall: AVPlayerLooper confirmed looping (count: {loop_count})"
                        );
                    }
                }
            }
            self.refresh();
        }

        fn refresh(&mut self) {
            self.ensure_accessibility_watch();
            let previous = self.conditions.clone();
            let current = PauseConditions {
                coverage: coverage_blocker_for_displays(&self.displays),
                locked: self.locked,
                asleep: self.asleep,
                on_battery: self.settings.pause_on_battery && on_battery_power(),
                low_power: low_power_mode_enabled(),
                manual_paused: self.manual_paused,
            };
            let was_blocked = previous.is_blocked();
            let is_blocked = current.is_blocked();
            self.conditions = current.clone();
            unsafe {
                if !was_blocked && is_blocked {
                    let _: () = msg_send![self.player, pause];
                    eprintln!("Hushwall: paused; reasons: {}", current.describe());
                } else if was_blocked && !is_blocked {
                    for window in &self.windows {
                        let _: () = msg_send![Retained::as_ptr(window), orderFrontRegardless];
                    }
                    let _: () = msg_send![self.player, play];
                    eprintln!("Hushwall: resumed; cleared: {}", previous.describe());
                } else if was_blocked && current != previous {
                    eprintln!(
                        "Hushwall: pause conditions changed; active reasons: {}",
                        current.describe()
                    );
                }
            }
        }

        fn ensure_accessibility_watch(&mut self) {
            let pid = frontmost_application_pid();
            if pid == self.accessibility.watched_pid {
                return;
            }
            self.accessibility.clear();
            self.accessibility.watched_pid = pid;
            if pid <= 0 || !unsafe { AXIsProcessTrusted() } {
                if pid > 0 && !self.accessibility.permission_warning_logged {
                    eprintln!(
                        "Hushwall: Accessibility permission is needed for focused-window minimize/close events; app activation, deactivation, hide, termination, and Space events remain available"
                    );
                    self.accessibility.permission_warning_logged = true;
                }
                return;
            }

            let mut observer = ptr::null();
            let error = unsafe { AXObserverCreate(pid, Some(accessibility_event), &mut observer) };
            if error != 0 || observer.is_null() {
                eprintln!("Hushwall: create Accessibility window observer failed ({error})");
                return;
            }
            let application = unsafe { AXUIElementCreateApplication(pid) };
            if application.is_null() {
                unsafe { CFRelease(observer) };
                eprintln!("Hushwall: create Accessibility app element failed");
                return;
            }
            self.accessibility.observer = observer;
            self.accessibility.application = application;
            let source = unsafe { AXObserverGetRunLoopSource(observer) };
            if source.is_null() {
                self.accessibility.clear();
                eprintln!("Hushwall: get Accessibility observer run loop source failed");
                return;
            }
            self.accessibility.source = source;
            unsafe {
                CFRunLoopAddSource(CFRunLoopGetCurrent(), source, kCFRunLoopDefaultMode);
            }
            let runtime_ptr = self as *mut RuntimeState;
            self.accessibility
                .register(application, c"AXFocusedWindowChanged", runtime_ptr);
            self.accessibility
                .register(application, c"AXWindowCreated", runtime_ptr);
            self.update_focused_accessibility_window();
        }

        fn toggle_manual_pause(&mut self) {
            self.manual_paused = !self.manual_paused;
            self.refresh();
            if !self.pause_menu_item.is_null() {
                let title = NSString::from_str(if self.manual_paused {
                    "Resume"
                } else {
                    "Pause"
                });
                unsafe { &*self.pause_menu_item }.setTitle(&title);
            }
        }

        fn apply_visual_settings(&self) {
            let gravity = scaling_gravity(self.settings.scaling);
            let transform = rotation_transform(self.settings.rotation_degrees);
            for player_layer in &self.player_layers {
                unsafe { player_layer.setVideoGravity(gravity) };
                let layer = unsafe { &*(Retained::as_ptr(player_layer).cast::<CALayer>()) };
                layer.setAffineTransform(transform);
            }
        }

        fn set_scaling(&mut self, scaling: ScalingMode) {
            self.settings.scaling = scaling;
            self.update_visual_menu_states();
            self.apply_visual_settings();
            self.save_settings();
        }

        fn set_rotation(&mut self, degrees: u16) {
            if !matches!(degrees, 0 | 90 | 180 | 270) {
                return;
            }
            self.settings.rotation_degrees = degrees;
            self.update_visual_menu_states();
            self.apply_visual_settings();
            self.save_settings();
        }

        fn update_visual_menu_states(&self) {
            let selected_scaling = match self.settings.scaling {
                ScalingMode::Fill => 0,
                ScalingMode::Fit => 1,
                ScalingMode::Stretch => 2,
            };
            for (index, item) in self.scaling_menu_items.iter().enumerate() {
                if !item.is_null() {
                    unsafe { &**item }.setState(if index == selected_scaling {
                        NSControlStateValueOn
                    } else {
                        NSControlStateValueOff
                    });
                }
            }
            for (index, item) in self.rotation_menu_items.iter().enumerate() {
                if !item.is_null() {
                    let degrees = [0, 90, 180, 270].get(index).copied();
                    unsafe { &**item }.setState(
                        if degrees == Some(self.settings.rotation_degrees) {
                            NSControlStateValueOn
                        } else {
                            NSControlStateValueOff
                        },
                    );
                }
            }
        }

        fn toggle_pause_on_battery(&mut self) {
            self.settings.pause_on_battery = !self.settings.pause_on_battery;
            if !self.pause_battery_menu_item.is_null() {
                unsafe { &*self.pause_battery_menu_item }.setState(
                    if self.settings.pause_on_battery {
                        NSControlStateValueOn
                    } else {
                        NSControlStateValueOff
                    },
                );
            }
            self.save_settings();
            self.refresh();
        }

        fn toggle_launch_at_login(&mut self) {
            let was_enabled = launch_at_login_status() == SMAppServiceStatus::Enabled;
            let operation = set_launch_at_login(!was_enabled);
            let status = launch_at_login_status();
            self.set_launch_at_login_menu_status(status);
            self.save_settings();

            if let Err(error) = operation {
                eprintln!(
                    "Hushwall: change launch-at-login setting failed: {error} (status: {status:?})"
                );
            } else {
                eprintln!("Hushwall: launch-at-login status after toggle: {status:?}");
            }
        }

        fn refresh_launch_at_login_menu(&mut self) {
            self.set_launch_at_login_menu_status(launch_at_login_status());
        }

        fn set_launch_at_login_menu_status(&mut self, status: SMAppServiceStatus) {
            let enabled = status == SMAppServiceStatus::Enabled;
            self.settings.launch_at_login = enabled;
            if !self.launch_login_menu_item.is_null() {
                let item = unsafe { &*self.launch_login_menu_item };
                item.setState(if enabled {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                let title = NSString::from_str(launch_at_login_title(status));
                item.setTitle(&title);
            }
        }

        fn save_settings(&self) {
            if let Err(error) = self.app_data.save_settings(&self.settings) {
                eprintln!("Hushwall: save Hushwall settings failed: {error}");
            }
        }

        fn rebuild_screens(&mut self) {
            let player = unsafe { &*(self.player as *const AVQueuePlayer) };
            match create_wallpaper_windows(player, &self.settings) {
                Ok(new_windows) => {
                    let old_windows = std::mem::replace(&mut self.windows, new_windows.windows);
                    self.displays = new_windows.displays;
                    self.player_layers = new_windows.player_layers;
                    for window in old_windows {
                        window.orderOut(None);
                        window.close();
                    }
                    eprintln!("Hushwall: rebuilt desktop windows for monitor changes");
                }
                Err(error) => eprintln!(
                    "Hushwall: rebuild desktop windows after monitor change failed: {error}"
                ),
            }
        }

        fn choose_video(&mut self) {
            let mtm = MainThreadMarker::new().unwrap();
            let panel = NSOpenPanel::openPanel(mtm);
            let title = NSString::from_str("Choose a video for Hushwall");
            let prompt = NSString::from_str("Choose Video");
            panel.setTitle(Some(&title));
            panel.setPrompt(Some(&prompt));
            panel.setCanChooseFiles(true);
            panel.setCanChooseDirectories(false);
            if panel.runModal() != NSModalResponseOK {
                return;
            }
            let Some(url) = panel.URLs().firstObject() else {
                eprintln!("Hushwall: video chooser returned no URL");
                return;
            };
            let Some(path) = url.path() else {
                eprintln!("Hushwall: selected video URL has no filesystem path");
                return;
            };
            self.switch_to_video(PathBuf::from(path.to_string()));
        }

        fn next_video(&mut self) {
            let videos = match self.app_data.library_videos() {
                Ok(videos) => videos,
                Err(error) => {
                    eprintln!("Hushwall: read video library failed: {error}");
                    return;
                }
            };
            if videos.is_empty() {
                return;
            }
            let next_index = videos
                .iter()
                .position(|path| path == &self.current_video)
                .map_or(0, |index| (index + 1) % videos.len());
            self.switch_to_video(videos[next_index].clone());
        }

        fn select_library_video(&mut self, index: usize) {
            match self.app_data.library_videos() {
                Ok(videos) => {
                    if let Some(path) = videos.get(index) {
                        self.switch_to_video(path.clone());
                    }
                }
                Err(error) => eprintln!("Hushwall: read video library failed: {error}"),
            }
        }

        fn switch_to_video(&mut self, selected_path: PathBuf) {
            let path = match self.app_data.import_video(&selected_path) {
                Ok(path) => path,
                Err(error) => {
                    eprintln!("Hushwall: import selected MP4 into video library failed: {error}");
                    return;
                }
            };
            let url = match file_url(&path) {
                Ok(url) => url,
                Err(error) => {
                    eprintln!("Hushwall: prepare selected video failed: {error}");
                    return;
                }
            };
            let source_asset =
                unsafe { AVURLAsset::URLAssetWithURL_options(&*url.cast::<NSURL>(), None) };
            let video_asset = match video_only_composition(&source_asset) {
                Ok(asset) => asset,
                Err(error) => {
                    eprintln!("Hushwall: create video-only composition failed: {error}");
                    return;
                }
            };
            let item = unsafe {
                AVPlayerItem::playerItemWithAsset(
                    &video_asset.composition,
                    MainThreadMarker::new().unwrap(),
                )
            };
            if let Err(error) = apply_frame_rate_cap_if_needed(
                &video_asset.composition,
                &item,
                video_asset.nominal_frame_rate,
            ) {
                eprintln!("Hushwall: configure selected video frame rate failed: {error}");
                return;
            }

            let player = unsafe { &*(self.player as *const AVQueuePlayer) };
            if let Some(old_looper) = self.looper.take() {
                unsafe { old_looper.disableLooping() };
                unsafe { player.pause() };
                unsafe { player.removeAllItems() };
                drop(old_looper);
            }
            let looper =
                unsafe { AVPlayerLooper::playerLooperWithPlayer_templateItem(player, &item) };
            self.looper = Some(looper);
            self.current_video = path.clone();
            self.settings.last_video = Some(path);
            self.loop_confirmation_logged = false;
            if let Err(error) = self.app_data.save_settings(&self.settings) {
                eprintln!("Hushwall: save last-used video setting failed: {error}");
            }
            self.update_library_menu();
            if self.conditions.is_blocked() {
                unsafe { player.pause() };
            } else {
                unsafe { player.play() };
            }
            self.refresh();
        }

        fn update_library_menu(&self) {
            if self.library_menu.is_null() || self.menu_target.is_null() {
                return;
            }
            let videos = match self.app_data.library_videos() {
                Ok(videos) => videos,
                Err(error) => {
                    eprintln!("Hushwall: refresh video library menu failed: {error}");
                    return;
                }
            };
            let mtm = MainThreadMarker::new().unwrap();
            let menu = unsafe { &*self.library_menu };
            menu.removeAllItems();
            let target = unsafe { &*self.menu_target };
            if videos.is_empty() {
                let title = NSString::from_str("No videos yet");
                let key = NSString::from_str("");
                let item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &title,
                        None,
                        &key,
                    )
                };
                item.setEnabled(false);
                menu.addItem(&item);
                return;
            }
            for (index, path) in videos.iter().enumerate() {
                let title = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                menu.addItem(&MacMenu::video_item(mtm, &title, index, target));
            }
        }

        fn update_focused_accessibility_window(&mut self) {
            if self.accessibility.observer.is_null() || self.accessibility.application.is_null() {
                return;
            }
            let attribute = create_cf_string(c"AXFocusedWindow");
            if attribute.is_null() {
                return;
            }
            let mut focused_window = ptr::null();
            let error = unsafe {
                AXUIElementCopyAttributeValue(
                    self.accessibility.application,
                    attribute,
                    &mut focused_window,
                )
            };
            unsafe { CFRelease(attribute) };
            if error != 0 || focused_window.is_null() {
                return;
            }
            if !self.accessibility.focused_window.is_null()
                && unsafe { CFEqual(self.accessibility.focused_window, focused_window) }
            {
                unsafe { CFRelease(focused_window) };
                return;
            }
            self.accessibility.remove_focused_window_notifications();
            self.accessibility.focused_window = focused_window;
            let runtime_ptr = self as *mut RuntimeState;
            for notification in [
                c"AXMoved",
                c"AXResized",
                c"AXWindowMiniaturized",
                c"AXWindowDeminiaturized",
                c"AXFullScreenChanged",
                c"AXUIElementDestroyed",
            ] {
                self.accessibility
                    .register(focused_window, notification, runtime_ptr);
            }
        }

        fn accessibility_event(&mut self) {
            self.update_focused_accessibility_window();
            self.refresh();
        }
    }

    struct MenuTargetIvars {
        runtime: std::cell::Cell<*mut RuntimeState>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = MenuTargetIvars]
        struct MenuTarget;

        unsafe impl NSObjectProtocol for MenuTarget {}

        unsafe impl NSMenuDelegate for MenuTarget {
            #[unsafe(method(menuWillOpen:))]
            #[allow(non_snake_case)]
            fn menuWillOpen(&self, _menu: &NSMenu) {
                if let Some(runtime) = unsafe { self.ivars().runtime.get().as_mut() } {
                    runtime.refresh_launch_at_login_menu();
                }
            }
        }

        impl MenuTarget {
            #[unsafe(method(togglePause:))]
            fn toggle_pause(&self, _sender: &AnyObject) {
                let runtime = self.ivars().runtime.get();
                if let Some(runtime) = unsafe { runtime.as_mut() } {
                    runtime.toggle_manual_pause();
                }
            }

            #[unsafe(method(chooseVideo:))]
            fn choose_video(&self, _sender: &AnyObject) {
                if let Some(runtime) = unsafe { self.ivars().runtime.get().as_mut() } {
                    runtime.choose_video();
                }
            }

            #[unsafe(method(nextVideo:))]
            fn next_video(&self, _sender: &AnyObject) {
                if let Some(runtime) = unsafe { self.ivars().runtime.get().as_mut() } {
                    runtime.next_video();
                }
            }

            #[unsafe(method(playLibraryVideo:))]
            fn play_library_video(&self, sender: &AnyObject) {
                if let Some(runtime) = unsafe { self.ivars().runtime.get().as_mut() } {
                    let item = unsafe { &*(sender as *const AnyObject as *const NSMenuItem) };
                    runtime.select_library_video(item.tag().max(0) as usize);
                }
            }

            #[unsafe(method(setScaling:))]
            fn set_scaling(&self, sender: &AnyObject) {
                let Some(runtime) = (unsafe { self.ivars().runtime.get().as_mut() }) else {
                    return;
                };
                let item = unsafe { &*(sender as *const AnyObject as *const NSMenuItem) };
                match item.tag() {
                    0 => runtime.set_scaling(ScalingMode::Fill),
                    1 => runtime.set_scaling(ScalingMode::Fit),
                    2 => runtime.set_scaling(ScalingMode::Stretch),
                    _ => {}
                }
            }

            #[unsafe(method(setRotation:))]
            fn set_rotation(&self, sender: &AnyObject) {
                let Some(runtime) = (unsafe { self.ivars().runtime.get().as_mut() }) else {
                    return;
                };
                let item = unsafe { &*(sender as *const AnyObject as *const NSMenuItem) };
                runtime.set_rotation(item.tag().max(0) as u16);
            }

            #[unsafe(method(togglePauseOnBattery:))]
            fn toggle_pause_on_battery(&self, _sender: &AnyObject) {
                if let Some(runtime) = unsafe { self.ivars().runtime.get().as_mut() } {
                    runtime.toggle_pause_on_battery();
                }
            }

            #[unsafe(method(toggleLaunchAtLogin:))]
            fn toggle_launch_at_login(&self, _sender: &AnyObject) {
                if let Some(runtime) = unsafe { self.ivars().runtime.get().as_mut() } {
                    runtime.toggle_launch_at_login();
                }
            }

            #[unsafe(method(openLoginItems:))]
            fn open_login_items(&self, _sender: &AnyObject) {
                unsafe { SMAppService::openSystemSettingsLoginItems() };
            }

            #[unsafe(method(quit:))]
            fn quit(&self, sender: &AnyObject) {
                let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
                app.terminate(Some(sender));
            }
        }
    );

    impl MenuTarget {
        fn new(mtm: MainThreadMarker, runtime: *mut RuntimeState) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(MenuTargetIvars {
                runtime: std::cell::Cell::new(runtime),
            });
            unsafe { msg_send![super(this), init] }
        }
    }

    struct MacMenu {
        status_bar: Retained<NSStatusBar>,
        status_item: Retained<NSStatusItem>,
        target: Retained<MenuTarget>,
        pause_item: Retained<NSMenuItem>,
        pause_battery_item: Retained<NSMenuItem>,
        launch_login_item: Retained<NSMenuItem>,
        library_menu: Retained<NSMenu>,
        scaling_menu_items: Vec<Retained<NSMenuItem>>,
        rotation_menu_items: Vec<Retained<NSMenuItem>>,
    }

    impl MacMenu {
        fn new(
            mtm: MainThreadMarker,
            runtime: *mut RuntimeState,
            videos: &[PathBuf],
            settings: &AppSettings,
        ) -> Result<Self, BackendError> {
            let target = MenuTarget::new(mtm, runtime);
            let status_bar = NSStatusBar::systemStatusBar();
            let status_item = status_bar.statusItemWithLength(-1.0);
            let button = status_item.button(mtm).ok_or_else(|| {
                BackendError::new("macOS status item did not create a menu bar button")
            })?;
            let tooltip = NSString::from_str("Hushwall");
            let symbol_name = NSString::from_str("play.rectangle.fill");
            if let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &symbol_name,
                Some(&tooltip),
            ) {
                image.setTemplate(true);
                button.setImage(Some(&image));
                button.setTitle(&NSString::from_str(""));
            } else {
                button.setTitle(&NSString::from_str("Hushwall"));
            }
            button.setToolTip(Some(&tooltip));

            let menu_title = NSString::from_str("Hushwall");
            let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &menu_title);
            let choose_item = Self::action_item(mtm, "Choose Video…", sel!(chooseVideo:), &target);
            let next_item = Self::action_item(mtm, "Next Video", sel!(nextVideo:), &target);
            let pause_item = Self::action_item(mtm, "Pause", sel!(togglePause:), &target);
            let library_title = NSString::from_str("Library");
            let library_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &library_title);
            for (index, path) in videos.iter().enumerate() {
                let title = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                library_menu.addItem(&Self::video_item(mtm, &title, index, &target));
            }
            if videos.is_empty() {
                let empty_title = NSString::from_str("No videos yet");
                let key = NSString::from_str("");
                let empty_item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &empty_title,
                        None,
                        &key,
                    )
                };
                empty_item.setEnabled(false);
                library_menu.addItem(&empty_item);
            }
            let library_item = Self::plain_item(mtm, "Library");
            library_item.setSubmenu(Some(&library_menu));

            let scaling_menu =
                NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Scaling"));
            let mut scaling_menu_items = Vec::with_capacity(3);
            for (index, (title, scaling)) in [
                ("Fill", ScalingMode::Fill),
                ("Fit", ScalingMode::Fit),
                ("Stretch", ScalingMode::Stretch),
            ]
            .into_iter()
            .enumerate()
            {
                let item = Self::tagged_action_item(
                    mtm,
                    title,
                    sel!(setScaling:),
                    index as isize,
                    &target,
                );
                item.setState(if settings.scaling == scaling {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                scaling_menu.addItem(&item);
                scaling_menu_items.push(item);
            }
            let scaling_item = Self::plain_item(mtm, "Scaling");
            scaling_item.setSubmenu(Some(&scaling_menu));

            let rotation_menu =
                NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Rotation"));
            let mut rotation_menu_items = Vec::with_capacity(4);
            for degrees in [0u16, 90, 180, 270] {
                let item = Self::tagged_action_item(
                    mtm,
                    &format!("{degrees}°"),
                    sel!(setRotation:),
                    degrees as isize,
                    &target,
                );
                item.setState(if settings.rotation_degrees == degrees {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                rotation_menu.addItem(&item);
                rotation_menu_items.push(item);
            }
            let rotation_item = Self::plain_item(mtm, "Rotation");
            rotation_item.setSubmenu(Some(&rotation_menu));

            let pause_battery_item = Self::action_item(
                mtm,
                "Pause on Battery",
                sel!(togglePauseOnBattery:),
                &target,
            );
            pause_battery_item.setState(if settings.pause_on_battery {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            let launch_status = launch_at_login_status();
            let launch_login_item = Self::action_item(
                mtm,
                launch_at_login_title(launch_status),
                sel!(toggleLaunchAtLogin:),
                &target,
            );
            launch_login_item.setState(if launch_status == SMAppServiceStatus::Enabled {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            let open_login_items_item = Self::action_item(
                mtm,
                "Open Login Items in System Settings…",
                sel!(openLoginItems:),
                &target,
            );

            let quit_item = Self::action_item(mtm, "Quit Hushwall", sel!(quit:), &target);
            menu.addItem(&choose_item);
            menu.addItem(&next_item);
            menu.addItem(&library_item);
            menu.addItem(&scaling_item);
            menu.addItem(&rotation_item);
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            menu.addItem(&pause_item);
            menu.addItem(&pause_battery_item);
            menu.addItem(&launch_login_item);
            menu.addItem(&open_login_items_item);
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            menu.addItem(&quit_item);
            menu.setDelegate(Some(ProtocolObject::from_ref(&*target)));
            status_item.setMenu(Some(&menu));

            Ok(Self {
                status_bar,
                status_item,
                target,
                pause_item,
                pause_battery_item,
                launch_login_item,
                library_menu,
                scaling_menu_items,
                rotation_menu_items,
            })
        }

        fn plain_item(mtm: MainThreadMarker, title: &str) -> Retained<NSMenuItem> {
            let title = NSString::from_str(title);
            let key = NSString::from_str("");
            unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &title,
                    None,
                    &key,
                )
            }
        }

        fn video_item(
            mtm: MainThreadMarker,
            title: &str,
            index: usize,
            target: &MenuTarget,
        ) -> Retained<NSMenuItem> {
            let item = Self::action_item(mtm, title, sel!(playLibraryVideo:), target);
            item.setTag(index as isize);
            item
        }

        fn tagged_action_item(
            mtm: MainThreadMarker,
            title: &str,
            action: objc2::runtime::Sel,
            tag: isize,
            target: &MenuTarget,
        ) -> Retained<NSMenuItem> {
            let item = Self::action_item(mtm, title, action, target);
            item.setTag(tag);
            item
        }

        fn action_item(
            mtm: MainThreadMarker,
            title: &str,
            action: objc2::runtime::Sel,
            target: &MenuTarget,
        ) -> Retained<NSMenuItem> {
            let title = NSString::from_str(title);
            let key = NSString::from_str("");
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &title,
                    Some(action),
                    &key,
                )
            };
            let target_object = unsafe { &*(target as *const MenuTarget as *const AnyObject) };
            unsafe {
                item.setTarget(Some(target_object));
                item.setAction(Some(action));
            }
            item
        }
    }

    impl Drop for MacMenu {
        fn drop(&mut self) {
            self.status_bar.removeStatusItem(&self.status_item);
        }
    }

    impl Drop for RuntimeState {
        fn drop(&mut self) {
            self.accessibility.clear();
            if !self.power_source.is_null() {
                unsafe {
                    CFRunLoopRemoveSource(
                        CFRunLoopGetCurrent(),
                        self.power_source,
                        kCFRunLoopDefaultMode,
                    );
                    CFRelease(self.power_source);
                }
            }
        }
    }

    struct AccessibilityWatch {
        observer: *const c_void,
        source: *const c_void,
        application: *const c_void,
        focused_window: *const c_void,
        watched_pid: i32,
        registrations: Vec<(*const c_void, *const c_void)>,
        permission_warning_logged: bool,
    }

    impl AccessibilityWatch {
        fn new() -> Self {
            Self {
                observer: ptr::null(),
                source: ptr::null(),
                application: ptr::null(),
                focused_window: ptr::null(),
                watched_pid: 0,
                registrations: Vec::new(),
                permission_warning_logged: false,
            }
        }

        fn register(
            &mut self,
            element: *const c_void,
            notification_name: &'static std::ffi::CStr,
            runtime: *mut RuntimeState,
        ) {
            let notification = create_cf_string(notification_name);
            if notification.is_null() {
                return;
            }
            let error = unsafe {
                AXObserverAddNotification(self.observer, element, notification, runtime.cast())
            };
            if error == 0 {
                self.registrations.push((element, notification));
            } else {
                unsafe { CFRelease(notification) };
                // A window may not support every notification. Resize and move failures are
                // still reported because they are needed to detect maximization changes.
                if notification_name.to_bytes() == b"AXResized"
                    || notification_name.to_bytes() == b"AXMoved"
                {
                    eprintln!(
                        "Hushwall: register Accessibility {} notification failed ({error})",
                        notification_name.to_string_lossy()
                    );
                }
            }
        }

        fn remove_focused_window_notifications(&mut self) {
            let Some(observer) = (!self.observer.is_null()).then_some(self.observer) else {
                return;
            };
            let mut retained = Vec::new();
            for (element, notification) in self.registrations.drain(..) {
                if element == self.focused_window {
                    unsafe {
                        let _ = AXObserverRemoveNotification(observer, element, notification);
                        CFRelease(notification);
                    }
                } else {
                    retained.push((element, notification));
                }
            }
            self.registrations = retained;
            if !self.focused_window.is_null() {
                unsafe { CFRelease(self.focused_window) };
                self.focused_window = ptr::null();
            }
        }

        fn clear(&mut self) {
            if !self.observer.is_null() {
                for (element, notification) in self.registrations.drain(..) {
                    unsafe {
                        let _ = AXObserverRemoveNotification(self.observer, element, notification);
                        CFRelease(notification);
                    }
                }
                if !self.source.is_null() {
                    unsafe {
                        CFRunLoopRemoveSource(
                            CFRunLoopGetCurrent(),
                            self.source,
                            kCFRunLoopDefaultMode,
                        );
                    }
                }
                unsafe { CFRelease(self.observer) };
            }
            if !self.focused_window.is_null() {
                unsafe { CFRelease(self.focused_window) };
            }
            if !self.application.is_null() {
                unsafe { CFRelease(self.application) };
            }
            self.observer = ptr::null();
            self.source = ptr::null();
            self.focused_window = ptr::null();
            self.application = ptr::null();
        }
    }

    fn register_power_and_workspace_events(
        runtime_ptr: *mut RuntimeState,
        runtime: &mut RuntimeState,
    ) -> Result<(), BackendError> {
        let appkit_workspace: *mut AnyObject =
            unsafe { msg_send![class(c"NSWorkspace")?, sharedWorkspace] };
        let workspace_center: *mut AnyObject =
            unsafe { msg_send![appkit_workspace, notificationCenter] };
        let default_center: *mut AnyObject =
            unsafe { msg_send![class(c"NSNotificationCenter")?, defaultCenter] };
        let distributed_center: *mut AnyObject =
            unsafe { msg_send![class(c"NSDistributedNotificationCenter")?, defaultCenter] };
        let main_queue: *mut AnyObject =
            unsafe { msg_send![class(c"NSOperationQueue")?, mainQueue] };
        if workspace_center.is_null() || default_center.is_null() || main_queue.is_null() {
            return Err(BackendError::new("create macOS event notification centers"));
        }

        add_notification(
            workspace_center,
            c"NSWorkspaceDidActivateApplicationNotification",
            main_queue,
            runtime_ptr,
            RuntimeEvent::Reevaluate,
            runtime,
        )?;
        for notification in [
            c"NSWorkspaceDidDeactivateApplicationNotification",
            c"NSWorkspaceDidTerminateApplicationNotification",
            c"NSWorkspaceDidHideApplicationNotification",
            c"NSWorkspaceDidUnhideApplicationNotification",
        ] {
            add_notification(
                workspace_center,
                notification,
                main_queue,
                runtime_ptr,
                RuntimeEvent::Reevaluate,
                runtime,
            )?;
        }
        add_notification(
            workspace_center,
            c"NSWorkspaceActiveSpaceDidChangeNotification",
            main_queue,
            runtime_ptr,
            RuntimeEvent::Reevaluate,
            runtime,
        )?;
        add_notification(
            workspace_center,
            c"NSWorkspaceScreensDidSleepNotification",
            main_queue,
            runtime_ptr,
            RuntimeEvent::Asleep,
            runtime,
        )?;
        add_notification(
            workspace_center,
            c"NSWorkspaceScreensDidWakeNotification",
            main_queue,
            runtime_ptr,
            RuntimeEvent::Awake,
            runtime,
        )?;
        add_notification(
            default_center,
            c"NSProcessInfoPowerStateDidChangeNotification",
            main_queue,
            runtime_ptr,
            RuntimeEvent::Reevaluate,
            runtime,
        )?;
        add_notification(
            default_center,
            c"NSApplicationDidChangeScreenParametersNotification",
            main_queue,
            runtime_ptr,
            RuntimeEvent::ScreensChanged,
            runtime,
        )?;
        add_notification(
            default_center,
            c"AVPlayerItemDidPlayToEndTimeNotification",
            main_queue,
            runtime_ptr,
            RuntimeEvent::PlaybackItemEnded,
            runtime,
        )?;
        if !distributed_center.is_null() {
            add_notification(
                distributed_center,
                c"com.apple.screenIsLocked",
                main_queue,
                runtime_ptr,
                RuntimeEvent::Locked,
                runtime,
            )?;
            add_notification(
                distributed_center,
                c"com.apple.screenIsUnlocked",
                main_queue,
                runtime_ptr,
                RuntimeEvent::Unlocked,
                runtime,
            )?;
        } else {
            eprintln!("Hushwall: distributed lock state notifications are unavailable");
        }
        Ok(())
    }

    fn add_notification(
        center: *mut AnyObject,
        name: &'static std::ffi::CStr,
        queue: *mut AnyObject,
        runtime_ptr: *mut RuntimeState,
        event: RuntimeEvent,
        runtime: &mut RuntimeState,
    ) -> Result<(), BackendError> {
        let label = name.to_string_lossy();
        let name_object = ns_string(name)?;
        let block = RcBlock::new(move |_notification: *mut AnyObject| {
            let runtime = unsafe { &mut *runtime_ptr };
            runtime.handle(event);
        });
        let observer: *mut AnyObject = unsafe {
            msg_send![center,
                addObserverForName: name_object,
                object: ptr::null_mut::<AnyObject>(),
                queue: queue,
                usingBlock: RcBlock::as_ptr(&block),
            ]
        };
        if observer.is_null() {
            return Err(BackendError::new(format!(
                "register macOS notification {} returned nil",
                label
            )));
        }
        runtime.observers.push(observer);
        Ok(())
    }

    fn on_battery_power() -> bool {
        let adapter = unsafe { IOPSCopyExternalPowerAdapterDetails() };
        if adapter.is_null() {
            true
        } else {
            unsafe { CFRelease(adapter) };
            false
        }
    }

    fn low_power_mode_enabled() -> bool {
        unsafe {
            let process_info: *mut AnyObject =
                msg_send![class(c"NSProcessInfo").unwrap(), processInfo];
            !process_info.is_null() && msg_send![process_info, isLowPowerModeEnabled]
        }
    }

    fn frontmost_application_pid() -> i32 {
        unsafe {
            let Ok(workspace_class) = class(c"NSWorkspace") else {
                return 0;
            };
            let workspace: *mut AnyObject = msg_send![workspace_class, sharedWorkspace];
            if workspace.is_null() {
                return 0;
            }
            let app: *mut AnyObject = msg_send![workspace, frontmostApplication];
            if app.is_null() {
                0
            } else {
                msg_send![app, processIdentifier]
            }
        }
    }

    fn coverage_blocker_for_displays(displays: &[WallpaperDisplay]) -> Option<CoverageBlocker> {
        let own_pid = std::process::id() as i32;
        for display in displays {
            // The list is ordered front-to-back and excludes windows below this wallpaper
            // window, so desktop icons and background windows cannot be mistaken for blockers.
            let window_list = unsafe {
                CGWindowListCopyWindowInfo(CG_WINDOW_LIST_ON_SCREEN_ABOVE_WINDOW, display.window_id)
            };
            if window_list.is_null() {
                eprintln!(
                    "Hushwall: could not list windows above the desktop on monitor {}",
                    display.display_id
                );
                continue;
            }

            let mut visible_windows = Vec::new();
            let mut chrome_rectangles = Vec::new();
            let mut blockers = Vec::new();
            for index in 0..unsafe { CFArrayGetCount(window_list) } {
                let info = unsafe { CFArrayGetValueAtIndex(window_list, index) };
                if info.is_null() {
                    continue;
                }
                let owner_pid_value = unsafe { CFDictionaryGetValue(info, kCGWindowOwnerPID) };
                let layer_value = unsafe { CFDictionaryGetValue(info, kCGWindowLayer) };
                let alpha_value = unsafe { CFDictionaryGetValue(info, kCGWindowAlpha) };
                let bounds_value = unsafe { CFDictionaryGetValue(info, kCGWindowBounds) };
                let owner_value = unsafe { CFDictionaryGetValue(info, kCGWindowOwnerName) };
                let name_value = unsafe { CFDictionaryGetValue(info, kCGWindowName) };
                let (Some(owner_pid), Some(layer), Some(bounds)) = (
                    cf_number_i32(owner_pid_value),
                    cf_number_i32(layer_value),
                    cf_rect(bounds_value),
                ) else {
                    continue;
                };
                if owner_pid == own_pid {
                    continue;
                }

                let owner = cf_string_to_string(owner_value);
                let name = cf_string_to_string(name_value);
                if is_desktop_window(&owner, &name, bounds, display.bounds) {
                    continue;
                }
                let Some(clipped_bounds) = rect_intersection(bounds, display.bounds) else {
                    continue;
                };

                if is_display_chrome_window(&owner, &name, bounds, display.bounds) {
                    chrome_rectangles.push(clipped_bounds);
                    continue;
                }
                if is_system_window_owner(&owner) || layer != 0 {
                    continue;
                }
                let Some(alpha) = cf_number_f64(alpha_value) else {
                    continue;
                };
                if alpha < 0.98 {
                    continue;
                }

                visible_windows.push(clipped_bounds);
                blockers.push(CoveringWindow {
                    owner,
                    layer,
                    bounds,
                    alpha,
                });
            }
            unsafe { CFRelease(window_list) };

            let display_area = rect_area(display.bounds);
            let chrome_area = union_area(&chrome_rectangles);
            let visible_area = (display_area - chrome_area).max(0.0);
            if visible_area <= 0.0 {
                continue;
            }

            let covered_area = union_area(&visible_windows);
            let covered_chrome_area = union_area(
                &visible_windows
                    .iter()
                    .flat_map(|window| {
                        chrome_rectangles
                            .iter()
                            .filter_map(|chrome| rect_intersection(*window, *chrome))
                    })
                    .collect::<Vec<_>>(),
            );
            let coverage =
                ((covered_area - covered_chrome_area).max(0.0) / visible_area).clamp(0.0, 1.0);
            if coverage >= MIN_VISIBLE_AREA_COVERAGE {
                return Some(CoverageBlocker {
                    display_id: display.display_id,
                    coverage,
                    windows: blockers,
                });
            }
        }
        None
    }

    fn cf_number_i32(value: *const c_void) -> Option<i32> {
        if value.is_null() {
            return None;
        }
        let mut number = 0i32;
        unsafe {
            CFNumberGetValue(
                value,
                CF_NUMBER_SINT32_TYPE,
                (&mut number as *mut i32).cast(),
            )
        }
        .then_some(number)
    }

    fn cf_number_f64(value: *const c_void) -> Option<f64> {
        if value.is_null() {
            return None;
        }
        let mut number = 0.0f64;
        unsafe {
            CFNumberGetValue(
                value,
                CF_NUMBER_FLOAT64_TYPE,
                (&mut number as *mut f64).cast(),
            )
        }
        .then_some(number)
    }

    fn cf_rect(value: *const c_void) -> Option<Rect> {
        if value.is_null() {
            return None;
        }
        let mut bounds = Rect {
            origin: [0.0; 2],
            size: [0.0; 2],
        };
        unsafe { CGRectMakeWithDictionaryRepresentation(value, &mut bounds) }.then_some(bounds)
    }

    fn cf_string_to_string(value: *const c_void) -> String {
        if value.is_null() {
            return "<unknown>".to_string();
        }
        let mut buffer = [0 as c_char; 512];
        let success = unsafe {
            CFStringGetCString(
                value,
                buffer.as_mut_ptr(),
                buffer.len() as isize,
                0x0800_0100,
            )
        };
        if !success {
            return "<unavailable>".to_string();
        }
        unsafe { CStr::from_ptr(buffer.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    }

    fn is_desktop_window(owner: &str, name: &str, bounds: Rect, display: Rect) -> bool {
        let owner = owner.to_ascii_lowercase();
        let name = name.trim().to_ascii_lowercase();
        let name_missing = name.is_empty() || name == "<unknown>" || name == "<unavailable>";
        if owner == "finder" && (name_missing || name.contains("desktop")) {
            return true;
        }
        owner == "dock"
            && (name.contains("desktop")
                || (name_missing && rect_area(bounds) >= rect_area(display) * 0.90))
    }

    fn is_display_chrome_window(owner: &str, name: &str, bounds: Rect, display: Rect) -> bool {
        if matches!(
            owner.to_ascii_lowercase().as_str(),
            "dock" | "systemuiserver" | "control center" | "notification center"
        ) {
            return true;
        }

        let owner = owner.to_ascii_lowercase();
        let name = name.to_ascii_lowercase();
        let is_system_menu_bar = matches!(owner.as_str(), "window server" | "windowmanager")
            && (name.contains("menu bar") || name.contains("menubar"))
            && bounds.size[0] >= display.size[0] * 0.5
            && bounds.size[1] <= display.size[1] * 0.10;
        is_system_menu_bar
    }

    fn is_system_window_owner(owner: &str) -> bool {
        matches!(
            owner.to_ascii_lowercase().as_str(),
            "window server" | "loginwindow" | "windowmanager" | "spotlight"
        )
    }

    fn rect_intersection(left: Rect, right: Rect) -> Option<Rect> {
        let min_x = left.origin[0].max(right.origin[0]);
        let min_y = left.origin[1].max(right.origin[1]);
        let max_x = (left.origin[0] + left.size[0]).min(right.origin[0] + right.size[0]);
        let max_y = (left.origin[1] + left.size[1]).min(right.origin[1] + right.size[1]);
        (max_x > min_x && max_y > min_y).then_some(Rect {
            origin: [min_x, min_y],
            size: [max_x - min_x, max_y - min_y],
        })
    }

    fn rect_area(rect: Rect) -> f64 {
        rect.size[0].max(0.0) * rect.size[1].max(0.0)
    }

    fn union_area(rectangles: &[Rect]) -> f64 {
        let mut x_edges = rectangles
            .iter()
            .filter(|rect| rect.size[0] > 0.0 && rect.size[1] > 0.0)
            .flat_map(|rect| [rect.origin[0], rect.origin[0] + rect.size[0]])
            .collect::<Vec<_>>();
        x_edges.sort_by(f64::total_cmp);
        x_edges.dedup_by(|left, right| *left == *right);

        let mut area = 0.0;
        for edge in x_edges.windows(2) {
            let width = edge[1] - edge[0];
            if width <= 0.0 {
                continue;
            }
            let mut intervals = rectangles
                .iter()
                .filter(|rect| {
                    rect.size[0] > 0.0
                        && rect.size[1] > 0.0
                        && rect.origin[0] < edge[1]
                        && rect.origin[0] + rect.size[0] > edge[0]
                })
                .map(|rect| (rect.origin[1], rect.origin[1] + rect.size[1]))
                .collect::<Vec<_>>();
            intervals.sort_by(|left, right| left.0.total_cmp(&right.0));

            let mut covered_height = 0.0;
            let mut current: Option<(f64, f64)> = None;
            for interval in intervals {
                match current {
                    Some((start, end)) if interval.0 <= end => {
                        current = Some((start, end.max(interval.1)));
                    }
                    Some((start, end)) => {
                        covered_height += end - start;
                        current = Some(interval);
                    }
                    None => current = Some(interval),
                }
            }
            if let Some((start, end)) = current {
                covered_height += end - start;
            }
            area += width * covered_height;
        }
        area
    }

    fn format_rect(bounds: Rect) -> String {
        format!(
            "x={:.0}, y={:.0}, width={:.0}, height={:.0}",
            bounds.origin[0], bounds.origin[1], bounds.size[0], bounds.size[1]
        )
    }

    fn create_cf_string(value: &'static std::ffi::CStr) -> *const c_void {
        unsafe { CFStringCreateWithCString(ptr::null(), value.as_ptr(), 0x0800_0100) }
    }

    unsafe extern "C" fn accessibility_event(
        _observer: *const c_void,
        _element: *const c_void,
        _notification: *const c_void,
        refcon: *mut c_void,
    ) {
        let runtime = unsafe { &mut *refcon.cast::<RuntimeState>() };
        runtime.accessibility_event();
    }

    unsafe extern "C" fn power_source_changed(context: *mut c_void) {
        let runtime = unsafe { &mut *(context.cast::<RuntimeState>()) };
        runtime.refresh();
    }

    fn class(name: &'static std::ffi::CStr) -> Result<&'static AnyClass, BackendError> {
        AnyClass::get(name).ok_or_else(|| {
            BackendError::new(format!(
                "Objective-C class {} is unavailable",
                name.to_string_lossy()
            ))
        })
    }

    fn require_object(object: *mut AnyObject, stage: &str) -> Result<*mut AnyObject, BackendError> {
        if object.is_null() {
            return Err(BackendError::new(format!("{stage} returned nil")));
        }
        Ok(object)
    }

    fn ns_string(value: &'static std::ffi::CStr) -> Result<*mut AnyObject, BackendError> {
        let string_class = class(c"NSString")?;
        let string: *mut AnyObject =
            unsafe { msg_send![string_class, stringWithUTF8String: value.as_ptr()] };
        if string.is_null() {
            return Err(BackendError::new(
                "NSString.stringWithUTF8String returned nil",
            ));
        }
        Ok(string)
    }

    fn file_url(path: &Path) -> Result<*mut AnyObject, BackendError> {
        let path_string = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| BackendError::new("video path contains an embedded NUL byte"))?;
        let path_class = class(c"NSString")?;
        let borrowed_path: *mut AnyObject =
            unsafe { msg_send![path_class, stringWithUTF8String: path_string.as_ptr()] };
        if borrowed_path.is_null() {
            return Err(BackendError::new(
                "NSString could not represent the video path",
            ));
        }
        let url_class = class(c"NSURL")?;
        let borrowed_url: *mut AnyObject =
            unsafe { msg_send![url_class, fileURLWithPath: borrowed_path] };
        if borrowed_url.is_null() {
            return Err(BackendError::new("NSURL could not create a file URL"));
        }
        Ok(borrowed_url)
    }

    /// Show an MP4-only picker from the main thread. Also works before the app event loop starts.
    pub fn pick_video_blocking() -> Option<PathBuf> {
        let mtm = MainThreadMarker::new()?;
        let app = NSApplication::sharedApplication(mtm);
        unsafe {
            let _: () = msg_send![&*app, setActivationPolicy: 1i64];
            let _: () = msg_send![&*app, finishLaunching];
        }
        let panel = NSOpenPanel::openPanel(mtm);
        let title = NSString::from_str("Choose a video for Hushwall");
        let prompt = NSString::from_str("Choose Video");
        panel.setTitle(Some(&title));
        panel.setPrompt(Some(&prompt));
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(false);
        let mp4 = NSString::from_str("mp4");
        let types = NSArray::from_slice(&[&*mp4]);
        #[allow(deprecated)]
        panel.setAllowedFileTypes(Some(&types));
        unsafe {
            let _: () = msg_send![&*panel, makeKeyAndOrderFront: ptr::null::<AnyObject>()];
            let _: () = msg_send![&*panel, orderFrontRegardless];
            let _: () = msg_send![&*app, activateIgnoringOtherApps: true];
        }
        app.activate();
        if panel.runModal() != NSModalResponseOK {
            return None;
        }
        let url = panel.URLs().firstObject()?;
        let path = url.path()?;
        Some(PathBuf::from(path.to_string()))
    }

    /// Show the no-video alert. Returns true for "Choose Video…", false for "Quit".
    pub fn confirm_choose_video() -> bool {
        let Some(mtm) = MainThreadMarker::new() else {
            return false;
        };
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str("Hushwall needs a video to start"));
        alert.addButtonWithTitle(&NSString::from_str("Choose Video…"));
        alert.addButtonWithTitle(&NSString::from_str("Quit"));
        alert.runModal() == NSAlertFirstButtonReturn
    }
}
