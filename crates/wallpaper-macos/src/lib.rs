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

#[cfg(target_os = "macos")]
mod native {
    use block2::RcBlock;
    use objc2::{
        encode::{Encode, Encoding},
        msg_send,
        runtime::{AnyClass, AnyObject},
    };
    use std::{
        ffi::{CString, c_void},
        os::unix::ffi::OsStrExt,
        path::Path,
        ptr,
    };
    use wallpaper_core::{BackendError, TARGET_FPS, WallpaperConfig};

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "QuartzCore", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "CoreMedia", kind = "framework")]
    unsafe extern "C" {
        fn CMTimeMake(value: i64, timescale: i32) -> CMTime;
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> *const c_void;
        fn CGGetActiveDisplayList(
            max_displays: u32,
            active_displays: *mut u32,
            display_count: *mut u32,
        ) -> i32;
        fn CGDisplayBounds(display: u32) -> Rect;
        fn CGRectMakeWithDictionaryRepresentation(
            dictionary: *const c_void,
            rect: *mut Rect,
        ) -> bool;
        static kCGWindowBounds: *const c_void;
        static kCGWindowOwnerPID: *const c_void;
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
        fn CFNumberGetValue(number: *const c_void, number_type: i32, value: *mut i32) -> bool;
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
    #[derive(Clone, Copy)]
    struct Rect {
        origin: [f64; 2],
        size: [f64; 2],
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

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CMTime {
        value: i64,
        timescale: i32,
        flags: u32,
        epoch: i64,
    }

    unsafe impl Encode for CMTime {
        const ENCODING: Encoding = Encoding::Struct(
            "CMTime",
            &[
                Encoding::LongLong,
                Encoding::Int,
                Encoding::UInt,
                Encoding::LongLong,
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

        let video_url = file_url(&config.video_path)?;
        let asset_class = class(c"AVURLAsset")?;
        let asset_alloc: *mut AnyObject = unsafe { msg_send![asset_class, alloc] };
        let asset = require_object(
            unsafe {
                msg_send![asset_alloc, initWithURL: &*video_url, options: std::ptr::null::<AnyObject>()]
            },
            "create AVURLAsset",
        )?;
        let item_class = class(c"AVPlayerItem")?;
        let item_alloc: *mut AnyObject = unsafe { msg_send![item_class, alloc] };
        let item = require_object(
            unsafe { msg_send![item_alloc, initWithAsset: asset] },
            "create AVPlayerItem",
        )?;

        // Constrain AVFoundation's composed output cadence without changing playback speed.
        let composition_class = class(c"AVMutableVideoComposition")?;
        let composition: *mut AnyObject =
            unsafe { msg_send![composition_class, videoCompositionWithPropertiesOfAsset: asset] };
        let composition = require_object(composition, "create capped video composition")?;
        let frame_duration = unsafe { CMTimeMake(1, TARGET_FPS as i32) };
        unsafe {
            let _: () = msg_send![composition, setFrameDuration: frame_duration];
            let _: () = msg_send![item, setVideoComposition: composition];
        }

        let player_class = class(c"AVQueuePlayer")?;
        let array_class = class(c"NSArray")?;
        let items: *mut AnyObject = unsafe { msg_send![array_class, array] };
        let player_alloc: *mut AnyObject = unsafe { msg_send![player_class, alloc] };
        let player = require_object(
            unsafe { msg_send![player_alloc, initWithItems: items] },
            "create AVQueuePlayer",
        )?;
        unsafe {
            let _: () = msg_send![player, setMuted: config.muted];
            let _: () = msg_send![player, setPreventsDisplaySleepDuringVideoPlayback: false];
        }

        let looper_class = class(c"AVPlayerLooper")?;
        let looper_alloc: *mut AnyObject = unsafe { msg_send![looper_class, alloc] };
        let _looper = require_object(
            unsafe { msg_send![looper_alloc, initWithPlayer: player, templateItem: item] },
            "create AVPlayerLooper",
        )?;

        let screens: *mut AnyObject = unsafe { msg_send![class(c"NSScreen")?, screens] };
        if screens.is_null() {
            return Err(BackendError::new("NSScreen.screens returned nil"));
        }
        let screen_count: usize = unsafe { msg_send![screens, count] };
        if screen_count == 0 {
            return Err(BackendError::new("macOS reported no screens"));
        }

        let layer_class = class(c"AVPlayerLayer")?;
        let view_class = class(c"NSView")?;
        let window_class = class(c"NSWindow")?;
        let gravity = ns_string(c"AVLayerVideoGravityResizeAspectFill")?;
        let mut windows = Vec::with_capacity(screen_count);

        for index in 0..screen_count {
            let screen: *mut AnyObject = unsafe { msg_send![screens, objectAtIndex: index] };
            let frame: Rect = unsafe { msg_send![screen, frame] };
            let window_alloc: *mut AnyObject = unsafe { msg_send![window_class, alloc] };
            let window = require_object(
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
            unsafe {
                let _: () = msg_send![window, setLevel: 0i64];
                let _: () = msg_send![window, setIgnoresMouseEvents: true];
                let _: () = msg_send![window, setCollectionBehavior: 17usize];
                let _: () = msg_send![window, setOpaque: true];
                let _: () = msg_send![window, setReleasedWhenClosed: false];
            }

            let view_alloc: *mut AnyObject = unsafe { msg_send![view_class, alloc] };
            let view = require_object(
                unsafe { msg_send![view_alloc, initWithFrame: frame] },
                "create wallpaper NSView",
            )?;
            unsafe {
                let _: () = msg_send![view, setWantsLayer: true];
                let _: () = msg_send![view, setAutoresizingMask: 18usize];
                let _: () = msg_send![window, setContentView: view];
            }
            let root_layer: *mut AnyObject = unsafe { msg_send![view, layer] };
            if root_layer.is_null() {
                return Err(BackendError::new("NSView did not create a backing layer"));
            }

            let layer_alloc: *mut AnyObject = unsafe { msg_send![layer_class, alloc] };
            let player_layer = require_object(
                unsafe { msg_send![layer_alloc, initWithPlayer: player] },
                "create AVPlayerLayer",
            )?;
            unsafe {
                let _: () = msg_send![player_layer, setFrame: frame];
                let _: () = msg_send![player_layer, setAutoresizingMask: 18usize];
                let _: () = msg_send![player_layer, setVideoGravity: gravity];
                let _: () = msg_send![root_layer, addSublayer: player_layer];
                let _: () = msg_send![window, orderFrontRegardless];
            }
            windows.push(window);
        }

        let mut runtime = Box::new(RuntimeState::new(player, windows.clone()));
        let runtime_ptr = runtime.as_mut() as *mut RuntimeState;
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
            eprintln!("wallpaper: could not install power source change notification");
        }
        runtime.refresh();
        unsafe { msg_send![ns_app, run] }
        drop(windows);
        drop(runtime);
        Ok(())
    }

    #[derive(Clone, Copy)]
    enum RuntimeEvent {
        Reevaluate,
        Locked,
        Unlocked,
        Asleep,
        Awake,
    }

    struct RuntimeState {
        player: *mut AnyObject,
        windows: Vec<*mut AnyObject>,
        observers: Vec<*mut AnyObject>,
        power_source: *const c_void,
        accessibility: AccessibilityWatch,
        locked: bool,
        asleep: bool,
        on_battery: bool,
        low_power: bool,
        covered: bool,
        paused: bool,
    }

    impl RuntimeState {
        fn new(player: *mut AnyObject, windows: Vec<*mut AnyObject>) -> Self {
            Self {
                player,
                windows,
                observers: Vec::new(),
                power_source: ptr::null(),
                accessibility: AccessibilityWatch::new(),
                locked: false,
                asleep: false,
                on_battery: false,
                low_power: false,
                covered: false,
                paused: false,
            }
        }

        fn handle(&mut self, event: RuntimeEvent) {
            match event {
                RuntimeEvent::Locked => self.locked = true,
                RuntimeEvent::Unlocked => self.locked = false,
                RuntimeEvent::Asleep => self.asleep = true,
                RuntimeEvent::Awake => self.asleep = false,
                RuntimeEvent::Reevaluate => {}
            }
            self.refresh();
        }

        fn refresh(&mut self) {
            self.ensure_accessibility_watch();
            self.on_battery = on_battery_power();
            self.low_power = low_power_mode_enabled();
            self.covered = frontmost_window_covers_display();
            let should_pause =
                self.locked || self.asleep || self.on_battery || self.low_power || self.covered;
            if should_pause == self.paused {
                return;
            }

            self.paused = should_pause;
            unsafe {
                if should_pause {
                    let _: () = msg_send![self.player, pause];
                    for window in &self.windows {
                        let _: () = msg_send![*window, orderOut: ptr::null_mut::<AnyObject>()];
                    }
                    eprintln!(
                        "wallpaper: paused for covered, locked, sleeping, or power-saving state"
                    );
                } else {
                    for window in &self.windows {
                        let _: () = msg_send![*window, orderFrontRegardless];
                    }
                    let _: () = msg_send![self.player, play];
                    eprintln!("wallpaper: resumed after V2 pause conditions cleared");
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
                        "wallpaper: Accessibility permission is required for window resize/fullscreen events; coverage changes will be detected on app and Space changes"
                    );
                    self.accessibility.permission_warning_logged = true;
                }
                return;
            }

            let mut observer = ptr::null();
            let error = unsafe { AXObserverCreate(pid, Some(accessibility_event), &mut observer) };
            if error != 0 || observer.is_null() {
                eprintln!("wallpaper: create Accessibility window observer failed ({error})");
                return;
            }
            let application = unsafe { AXUIElementCreateApplication(pid) };
            if application.is_null() {
                unsafe { CFRelease(observer) };
                eprintln!("wallpaper: create Accessibility app element failed");
                return;
            }
            self.accessibility.observer = observer;
            self.accessibility.application = application;
            let source = unsafe { AXObserverGetRunLoopSource(observer) };
            if source.is_null() {
                self.accessibility.clear();
                eprintln!("wallpaper: get Accessibility observer run loop source failed");
                return;
            }
            self.accessibility.source = source;
            unsafe {
                CFRunLoopAddSource(CFRunLoopGetCurrent(), source, kCFRunLoopDefaultMode);
            }
            let runtime_ptr = self as *mut RuntimeState;
            self.accessibility
                .register(application, c"AXFocusedWindowChanged", runtime_ptr);
            self.update_focused_accessibility_window();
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
                        "wallpaper: register Accessibility {} notification failed ({error})",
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
            eprintln!("wallpaper: distributed lock state notifications are unavailable");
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

    fn frontmost_window_covers_display() -> bool {
        unsafe {
            let pid = frontmost_application_pid();
            let process_id = std::process::id() as i32;
            if pid <= 0 || pid == process_id {
                return false;
            }

            let windows = CGWindowListCopyWindowInfo(1 | 16, 0);
            if windows.is_null() {
                return false;
            }
            let mut display_ids = [0u32; 32];
            let mut display_count = 0u32;
            let display_error = CGGetActiveDisplayList(
                display_ids.len() as u32,
                display_ids.as_mut_ptr(),
                &mut display_count,
            );
            if display_error != 0 {
                CFRelease(windows);
                eprintln!("wallpaper: could not enumerate displays for coverage state");
                return false;
            }

            let mut covered = false;
            for index in 0..CFArrayGetCount(windows) {
                let info = CFArrayGetValueAtIndex(windows, index);
                if info.is_null() {
                    continue;
                }
                let owner = CFDictionaryGetValue(info, kCGWindowOwnerPID);
                let layer = CFDictionaryGetValue(info, kCGWindowLayer);
                let bounds_value = CFDictionaryGetValue(info, kCGWindowBounds);
                let mut owner_pid = 0i32;
                let mut window_layer = -1i32;
                if owner.is_null()
                    || layer.is_null()
                    || bounds_value.is_null()
                    || !CFNumberGetValue(owner, 3, &mut owner_pid)
                    || !CFNumberGetValue(layer, 3, &mut window_layer)
                    || owner_pid != pid
                    || window_layer != 0
                {
                    continue;
                }
                let mut bounds = Rect {
                    origin: [0.0; 2],
                    size: [0.0; 2],
                };
                if !CGRectMakeWithDictionaryRepresentation(bounds_value, &mut bounds) {
                    continue;
                }
                for display_id in display_ids.iter().take(display_count as usize) {
                    let screen = CGDisplayBounds(*display_id);
                    let full_width = bounds.origin[0] <= screen.origin[0] + screen.size[0] * 0.04
                        && bounds.origin[0] + bounds.size[0]
                            >= screen.origin[0] + screen.size[0] * 0.96;
                    let maximized_height = bounds.origin[1]
                        <= screen.origin[1] + screen.size[1] * 0.08
                        && bounds.origin[1] + bounds.size[1]
                            >= screen.origin[1] + screen.size[1] * 0.88;
                    if full_width && maximized_height {
                        covered = true;
                        break;
                    }
                }
                if covered {
                    break;
                }
            }
            CFRelease(windows);
            covered
        }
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
}
