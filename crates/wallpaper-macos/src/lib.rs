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
    use objc2::{
        encode::{Encode, Encoding},
        msg_send,
        runtime::{AnyClass, AnyObject},
    };
    use std::{ffi::CString, os::unix::ffi::OsStrExt, path::Path};
    use wallpaper_core::{BackendError, WallpaperConfig};

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "QuartzCore", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "Foundation", kind = "framework")]
    unsafe extern "C" {}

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

        unsafe {
            let _: () = msg_send![player, play];
            let _: () = msg_send![ns_app, run];
        }
        drop(windows);
        Ok(())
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
