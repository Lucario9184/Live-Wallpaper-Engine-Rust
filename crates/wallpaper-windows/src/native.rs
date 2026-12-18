use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::{
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
use wallpaper_core::{AppData, AppSettings, BackendError, ScalingMode, WallpaperConfig};
use windows::{
    Win32::{
        Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Direct3D::{
                D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_11_1,
            },
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
            },
            Dxgi::IDXGIAdapter,
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        },
        Media::MediaFoundation::{
            CLSID_MFMediaEngineClassFactory, IMFAttributes, IMFDXGIDeviceManager, IMFMediaEngine,
            IMFMediaEngineClassFactory, IMFMediaEngineEx, IMFMediaEngineNotify,
            IMFMediaEngineNotify_Impl, MF_MEDIA_ENGINE_CALLBACK, MF_MEDIA_ENGINE_DXGI_MANAGER,
            MF_MEDIA_ENGINE_EVENT_ERROR, MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA,
            MF_MEDIA_ENGINE_EVENT_RESOURCELOST, MF_MEDIA_ENGINE_EVENT_STREAMRENDERINGERROR,
            MF_MEDIA_ENGINE_FORCEMUTE, MF_MEDIA_ENGINE_PLAYBACK_HWND, MF_VERSION,
            MFCreateAttributes, MFCreateDXGIDeviceManager, MFSTARTUP_FULL, MFShutdown, MFStartup,
            MFVideoNormalizedRect,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            LibraryLoader::GetModuleHandleW,
            Power::{
                GetSystemPowerStatus, HPOWERNOTIFY, POWERBROADCAST_SETTING,
                RegisterPowerSettingNotification, SYSTEM_POWER_STATUS,
                UnregisterPowerSettingNotification,
            },
            Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW},
            RemoteDesktop::{
                NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
                WTSUnRegisterSessionNotification,
            },
            SystemServices::{
                GUID_ACDC_POWER_SOURCE, GUID_CONSOLE_DISPLAY_STATE, GUID_POWER_SAVING_STATUS,
            },
            Threading::{GetCurrentProcessId, GetCurrentThreadId},
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Controls::Dialogs::{
                GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
                OFN_PATHMUSTEXIST, OPENFILENAMEW,
            },
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                DestroyWindow, DispatchMessageW, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_SHOW, EVENT_OBJECT_STATECHANGE, EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EnumWindows, FindWindowExW,
                FindWindowW, GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW,
                GetSystemMetrics, GetWindowRect, GetWindowThreadProcessId, HWND_BOTTOM,
                IDI_APPLICATION, IsZoomed, LoadIconW, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
                OBJID_WINDOW, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND,
                PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE, PostMessageW, PostQuitMessage,
                PostThreadMessageW, RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
                SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SendMessageW,
                SetForegroundWindow, SetWindowPos, ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD,
                TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WINEVENT_OUTOFCONTEXT,
                WINEVENT_SKIPOWNPROCESS, WM_APP, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_LBUTTONUP,
                WM_NULL, WM_POWERBROADCAST, WM_RBUTTONUP, WM_WTSSESSION_CHANGE, WNDCLASSW,
                WS_CHILD, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT, WS_VISIBLE,
            },
        },
    },
    core::{
        BOOL, BSTR, Error as WindowsError, IUnknown, Interface, PCWSTR, PWSTR,
        Result as WindowsResult, implement, w,
    },
};

const PROGMAN_SPAWN_WORKERW: u32 = 0x052C;
const STATE_CHANGE_MESSAGE: u32 = WM_APP + 1;
const TRAY_CALLBACK_MESSAGE: u32 = WM_APP + 2;
const TRAY_ICON_ID: u32 = 1;
const TRAY_COMMAND_PAUSE: usize = 1001;
const TRAY_COMMAND_QUIT: usize = 1002;
const TRAY_COMMAND_CHOOSE_VIDEO: usize = 1003;
const TRAY_COMMAND_NEXT_VIDEO: usize = 1004;
const TRAY_COMMAND_LIBRARY_BASE: usize = 2000;
const TRAY_COMMAND_SCALE_FILL: usize = 1010;
const TRAY_COMMAND_SCALE_FIT: usize = 1011;
const TRAY_COMMAND_SCALE_STRETCH: usize = 1012;
const TRAY_COMMAND_ROTATE_0: usize = 1020;
const TRAY_COMMAND_ROTATE_90: usize = 1021;
const TRAY_COMMAND_ROTATE_180: usize = 1022;
const TRAY_COMMAND_ROTATE_270: usize = 1023;
const TRAY_COMMAND_PAUSE_ON_BATTERY: usize = 1030;
const TRAY_COMMAND_LAUNCH_AT_LOGIN: usize = 1031;
const DISPLAY_STATE_OFF: u8 = 0;
const BATTERY_POWER_SOURCE: u8 = 1;

static ON_BATTERY: AtomicBool = AtomicBool::new(false);
static BATTERY_SAVER: AtomicBool = AtomicBool::new(false);
static DISPLAY_ASLEEP: AtomicBool = AtomicBool::new(false);
static SESSION_LOCKED: AtomicBool = AtomicBool::new(false);
static FOREGROUND_COVERS_WALLPAPER: AtomicBool = AtomicBool::new(false);
static MANUAL_PAUSED: AtomicBool = AtomicBool::new(false);
static PAUSE_ON_BATTERY: AtomicBool = AtomicBool::new(true);
static PENDING_SETTING_ACTION: AtomicU32 = AtomicU32::new(0);
static WALLPAPER_HWND: AtomicIsize = AtomicIsize::new(0);
static MEDIA_METADATA_READY: AtomicBool = AtomicBool::new(false);
static EVENT_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static APP_DATA: OnceLock<AppData> = OnceLock::new();
static LIBRARY_MENU_PATHS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static PENDING_VIDEO_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn run(config: &WallpaperConfig) -> Result<(), BackendError> {
    let _ = APP_DATA.set(config.app_data.clone());
    PAUSE_ON_BATTERY.store(config.settings.pause_on_battery, Ordering::SeqCst);
    let _com = ComApartment::initialize()?;
    let _media_foundation = MediaFoundation::initialize()?;

    let (device, _device_context, dxgi_manager) = create_d3d11_device()?;
    // Keep the device alive alongside the manager and media engine for the entire loop.
    let _device = device;
    let (hwnd, _window) = create_wallpaper_window()?;
    WALLPAPER_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    WALLPAPER_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    let _event_system = EventSystem::install()?;

    let callback: IMFMediaEngineNotify = EngineEvents.into();
    let mut attributes: Option<IMFAttributes> = None;
    unsafe { MFCreateAttributes(&mut attributes, 3) }
        .map_err(|error| logged("create Media Foundation attributes", error))?;
    let attributes = attributes.ok_or_else(|| {
        logged_message(
            "create Media Foundation attributes",
            "returned no attribute store",
        )
    })?;

    unsafe {
        attributes
            .SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &callback)
            .map_err(|error| logged("set Media Engine callback", error))?;
        attributes
            .SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &dxgi_manager)
            .map_err(|error| logged("set D3D11 DXGI device manager", error))?;
        attributes
            .SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, hwnd.0 as usize as u64)
            .map_err(|error| logged("set Media Engine desktop window", error))?;
    }

    let factory: IMFMediaEngineClassFactory = unsafe {
        CoCreateInstance(
            &CLSID_MFMediaEngineClassFactory,
            None::<&IUnknown>,
            CLSCTX_INPROC_SERVER,
        )
    }
    .map_err(|error| logged("create Media Engine factory", error))?;
    let engine: IMFMediaEngine =
        unsafe { factory.CreateInstance(MF_MEDIA_ENGINE_FORCEMUTE.0 as u32, &attributes) }
            .map_err(|error| logged("create Media Foundation playback engine", error))?;

    let media_uri = file_uri(&config.video_path)
        .map_err(|error| logged("convert MP4 path to a Media Foundation URL", error.into()))?;
    unsafe {
        engine
            .SetSource(&BSTR::from(media_uri))
            .map_err(|error| logged("open MP4 in Media Foundation", error))?;
        engine
            .SetLoop(true)
            .map_err(|error| logged("enable looping playback", error))?;
        engine
            .SetMuted(config.muted)
            .map_err(|error| logged("mute Media Foundation playback", error))?;
    }
    let mut paused = false;
    let mut initialized = false;
    reconcile_playback(&engine, hwnd, &mut paused, &mut initialized)?;
    eprintln!("wallpaper: Windows Media Foundation playback ready (D3D11 device attached)");

    let mut settings = config.settings.clone();
    message_loop(
        &engine,
        hwnd,
        &mut paused,
        &mut initialized,
        &config.app_data,
        &mut settings,
    )
    .map_err(|error| logged("run wallpaper window message loop", error))?;
    unsafe {
        engine
            .Shutdown()
            .map_err(|error| logged("shut down Media Foundation playback", error))?;
    }
    Ok(())
}

fn create_d3d11_device()
-> Result<(ID3D11Device, ID3D11DeviceContext, IMFDXGIDeviceManager), BackendError> {
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
    ];
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;
    let mut selected_level = D3D_FEATURE_LEVEL_11_0;
    unsafe {
        D3D11CreateDevice(
            None::<&IDXGIAdapter>,
            D3D_DRIVER_TYPE_HARDWARE,
            windows::Win32::Foundation::HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            Some(&mut selected_level),
            Some(&mut context),
        )
    }
    .map_err(|error| logged("create hardware D3D11 video device", error))?;
    let device = device.ok_or_else(|| {
        logged_message("create hardware D3D11 video device", "returned no device")
    })?;
    let context = context.ok_or_else(|| {
        logged_message(
            "create hardware D3D11 video device",
            "returned no immediate context",
        )
    })?;

    let mut reset_token = 0u32;
    let mut manager: Option<IMFDXGIDeviceManager> = None;
    unsafe { MFCreateDXGIDeviceManager(&mut reset_token, &mut manager) }
        .map_err(|error| logged("create Media Foundation DXGI device manager", error))?;
    let manager = manager.ok_or_else(|| {
        logged_message(
            "create Media Foundation DXGI device manager",
            "returned no manager",
        )
    })?;
    unsafe { manager.ResetDevice(&device, reset_token) }
        .map_err(|error| logged("attach D3D11 device to Media Foundation", error))?;
    eprintln!(
        "wallpaper: hardware D3D11 video device selected at feature level {selected_level:?}"
    );
    Ok((device, context, manager))
}

fn create_wallpaper_window() -> Result<(HWND, WallpaperWindow), BackendError> {
    let progman = unsafe { FindWindowW(w!("Progman"), None) }
        .map_err(|error| logged("find Progman desktop window", error))?;
    if progman.0.is_null() {
        return Err(logged_message(
            "find Progman desktop window",
            "window was not found",
        ));
    }

    // Ask Explorer to expose its wallpaper host. Try the common message variants used
    // across Windows 10/11 shell builds; the following lookup handles 24H2's child-host layout.
    unsafe {
        let _ = SendMessageW(
            progman,
            PROGMAN_SPAWN_WORKERW,
            Some(WPARAM(0xD)),
            Some(LPARAM(1)),
        );
        let _ = SendMessageW(
            progman,
            PROGMAN_SPAWN_WORKERW,
            Some(WPARAM(0xD)),
            Some(LPARAM(0)),
        );
        let _ = SendMessageW(
            progman,
            PROGMAN_SPAWN_WORKERW,
            Some(WPARAM(0)),
            Some(LPARAM(0)),
        );
    }

    let mut host = HWND::default();
    unsafe {
        EnumWindows(
            Some(find_worker_behind_icons),
            LPARAM(&mut host as *mut HWND as isize),
        )
    }
    .map_err(|error| logged("enumerate Progman/WorkerW desktop hosts", error))?;
    if host.0.is_null() {
        host =
            unsafe { FindWindowExW(Some(progman), None, w!("WorkerW"), None).unwrap_or_default() };
        if !host.0.is_null() {
            eprintln!("wallpaper: using the Windows 11 24H2 Progman child WorkerW fallback");
        }
    }
    if host.0.is_null() {
        eprintln!("wallpaper: no WorkerW found; attaching to Progman fallback");
        host = progman;
    }

    let width = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let height = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
    if width <= 0 || height <= 0 {
        return Err(logged_message(
            "read virtual desktop dimensions",
            "Windows returned an empty desktop size",
        ));
    }
    let module = unsafe { GetModuleHandleW(None) }
        .map_err(|error| logged("get wallpaper process module handle", error))?;
    let instance = HINSTANCE(module.0);
    let ex_style = WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
    let style = WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS;
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            w!("STATIC"),
            w!(""),
            style,
            0,
            0,
            width,
            height,
            Some(host),
            None,
            Some(instance),
            None,
        )
    }
    .map_err(|error| logged("create click-through desktop wallpaper window", error))?;

    unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_BOTTOM),
            0,
            0,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    }
    .map_err(|error| logged("place wallpaper beneath desktop icons", error))?;
    eprintln!(
        "wallpaper: attached wallpaper window to desktop host HWND {:?}",
        host
    );
    Ok((hwnd, WallpaperWindow(hwnd)))
}

struct EventSystem {
    hwnd: HWND,
    power_notifications: Vec<HPOWERNOTIFY>,
    win_event_hooks: Vec<HWINEVENTHOOK>,
    session_notifications_registered: bool,
    tray_icon: Option<TrayIcon>,
}

impl EventSystem {
    fn install() -> Result<Self, BackendError> {
        EVENT_THREAD_ID.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
        let mut power_status = SYSTEM_POWER_STATUS::default();
        if let Err(error) = unsafe { GetSystemPowerStatus(&mut power_status) } {
            eprintln!("wallpaper: read initial Windows power state failed: {error}");
            ON_BATTERY.store(true, Ordering::SeqCst);
        } else {
            ON_BATTERY.store(power_status.ACLineStatus != 1, Ordering::SeqCst);
            BATTERY_SAVER.store(power_status.SystemStatusFlag != 0, Ordering::SeqCst);
        }
        DISPLAY_ASLEEP.store(false, Ordering::SeqCst);
        SESSION_LOCKED.store(false, Ordering::SeqCst);
        FOREGROUND_COVERS_WALLPAPER.store(foreground_window_covers_wallpaper(), Ordering::SeqCst);

        let hwnd = create_power_event_window()?;
        let mut events = Self {
            hwnd,
            power_notifications: Vec::new(),
            win_event_hooks: Vec::new(),
            session_notifications_registered: false,
            tray_icon: None,
        };

        events.tray_icon = Some(TrayIcon::install(hwnd)?);

        unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) }
            .map_err(|error| logged("register Windows lock/unlock notifications", error))?;
        events.session_notifications_registered = true;

        for setting in [
            &GUID_ACDC_POWER_SOURCE,
            &GUID_POWER_SAVING_STATUS,
            &GUID_CONSOLE_DISPLAY_STATE,
        ] {
            let notification = unsafe {
                RegisterPowerSettingNotification(
                    HANDLE(hwnd.0),
                    setting,
                    windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_WINDOW_HANDLE,
                )
            }
            .map_err(|error| logged("register Windows power setting notification", error))?;
            events.power_notifications.push(notification);
        }

        let event_ids = [
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZEEND,
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_HIDE,
            EVENT_OBJECT_STATECHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
        ];
        for event in event_ids {
            let hook = unsafe {
                SetWinEventHook(
                    event,
                    event,
                    None,
                    Some(window_event_callback),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            if hook.0.is_null() {
                return Err(logged_message(
                    "register Windows foreground/window event hook",
                    &format!("SetWinEventHook failed for event {event}"),
                ));
            }
            events.win_event_hooks.push(hook);
        }

        eprintln!("wallpaper: Windows foreground, lock, display, and power events registered");
        Ok(events)
    }
}

impl Drop for EventSystem {
    fn drop(&mut self) {
        if let Some(mut tray_icon) = self.tray_icon.take() {
            tray_icon.remove();
        }
        for hook in self.win_event_hooks.drain(..) {
            if !unsafe { UnhookWinEvent(hook) }.as_bool() {
                eprintln!("wallpaper: remove Windows foreground/window event hook failed");
            }
        }
        for notification in self.power_notifications.drain(..) {
            if let Err(error) = unsafe { UnregisterPowerSettingNotification(notification) } {
                eprintln!("wallpaper: unregister Windows power notification failed: {error}");
            }
        }
        if self.session_notifications_registered {
            if let Err(error) = unsafe { WTSUnRegisterSessionNotification(self.hwnd) } {
                eprintln!("wallpaper: unregister Windows session notification failed: {error}");
            }
        }
        if let Err(error) = unsafe { DestroyWindow(self.hwnd) } {
            eprintln!("wallpaper: destroy Windows power event window failed: {error}");
        }
    }
}

struct TrayIcon {
    data: NOTIFYICONDATAW,
    registered: bool,
}

impl TrayIcon {
    fn install(hwnd: HWND) -> Result<Self, BackendError> {
        let icon = unsafe { LoadIconW(None, IDI_APPLICATION) }
            .map_err(|error| logged("load Windows tray icon", error))?;
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY_CALLBACK_MESSAGE,
            hIcon: icon,
            ..Default::default()
        };
        let tip = "Live Wallpaper".encode_utf16().collect::<Vec<_>>();
        data.szTip[..tip.len()].copy_from_slice(&tip);
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool() {
            return Err(logged(
                "add Windows notification area icon",
                WindowsError::from_thread(),
            ));
        }
        eprintln!("wallpaper: Windows tray menu is available");
        Ok(Self {
            data,
            registered: true,
        })
    }

    fn remove(&mut self) {
        if self.registered {
            if !unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data) }.as_bool() {
                eprintln!("wallpaper: remove Windows tray icon failed");
            }
            self.registered = false;
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.remove();
    }
}

fn create_power_event_window() -> Result<HWND, BackendError> {
    let module = unsafe { GetModuleHandleW(None) }
        .map_err(|error| logged("get event window module handle", error))?;
    let instance = HINSTANCE(module.0);
    let window_class = WNDCLASSW {
        lpfnWndProc: Some(power_event_window_proc),
        hInstance: instance,
        lpszClassName: w!("LiveWallpaperPowerEventWindow"),
        ..Default::default()
    };
    if unsafe { RegisterClassW(&window_class) } == 0 {
        return Err(logged(
            "register Windows power event window class",
            WindowsError::from_thread(),
        ));
    }
    unsafe {
        CreateWindowExW(
            Default::default(),
            w!("LiveWallpaperPowerEventWindow"),
            w!(""),
            Default::default(),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
    .map_err(|error| logged("create hidden Windows power event window", error))
}

fn reconcile_playback(
    engine: &IMFMediaEngine,
    hwnd: HWND,
    paused: &mut bool,
    initialized: &mut bool,
) -> Result<(), BackendError> {
    let should_pause = MANUAL_PAUSED.load(Ordering::SeqCst)
        || (PAUSE_ON_BATTERY.load(Ordering::SeqCst) && ON_BATTERY.load(Ordering::SeqCst))
        || BATTERY_SAVER.load(Ordering::SeqCst)
        || DISPLAY_ASLEEP.load(Ordering::SeqCst)
        || SESSION_LOCKED.load(Ordering::SeqCst)
        || FOREGROUND_COVERS_WALLPAPER.load(Ordering::SeqCst);
    if *initialized && should_pause == *paused {
        return Ok(());
    }

    if should_pause {
        unsafe { engine.Pause() }
            .map_err(|error| logged("pause Media Foundation playback", error))?;
        unsafe { ShowWindow(hwnd, SW_HIDE) };
        eprintln!("wallpaper: paused for covered, locked, sleeping, or power-saving state");
    } else {
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        unsafe { engine.Play() }
            .map_err(|error| logged("resume Media Foundation playback", error))?;
        eprintln!("wallpaper: resumed after V2 pause conditions cleared");
    }
    *paused = should_pause;
    *initialized = true;
    Ok(())
}

fn switch_media_source(
    engine: &IMFMediaEngine,
    hwnd: HWND,
    paused: &mut bool,
    initialized: &mut bool,
    app_data: &AppData,
    settings: &mut AppSettings,
    selected_path: &Path,
) -> Result<(), BackendError> {
    let path = app_data.import_video(selected_path).map_err(|error| {
        logged_message("import selected MP4 into video library", &error.to_string())
    })?;
    let media_uri = file_uri(&path)
        .map_err(|error| {
            logged(
                "convert selected MP4 path to a Media Foundation URL",
                error.into(),
            )
        })?;
    unsafe {
        engine
            .Pause()
            .map_err(|error| logged("pause before changing wallpaper video", error))?;
        engine
            .SetSource(&BSTR::from(media_uri))
            .map_err(|error| logged("open selected MP4 in Media Foundation", error))?;
        engine
            .SetLoop(true)
            .map_err(|error| logged("enable looping for selected MP4", error))?;
    }
    settings.last_video = Some(path);
    if let Err(error) = app_data.save_settings(settings) {
        eprintln!("wallpaper: save last-used video setting failed: {error}");
    }
    *initialized = false;
    reconcile_playback(engine, hwnd, paused, initialized)
}

fn foreground_window_covers_wallpaper() -> bool {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return false;
    }
    let mut process_id = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process_id)) };
    if process_id == unsafe { GetCurrentProcessId() } {
        return false;
    }

    let mut class_name = [0u16; 128];
    let class_len = unsafe { GetClassNameW(hwnd, &mut class_name) };
    if class_len > 0 {
        let class_name = String::from_utf16_lossy(&class_name[..class_len as usize]);
        if class_name == "Progman" || class_name == "WorkerW" || class_name == "SHELLDLL_DefView" {
            return false;
        }
    }
    if unsafe { IsZoomed(hwnd) }.as_bool() {
        return true;
    }

    let mut window_rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut window_rect) }.is_err() {
        return false;
    }
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if monitor.0.is_null() {
        return false;
    }
    let mut monitor_info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(monitor, &mut monitor_info) }.as_bool() {
        return false;
    }
    let screen = monitor_info.rcMonitor;
    window_rect.left <= screen.left + 2
        && window_rect.top <= screen.top + 2
        && window_rect.right >= screen.right - 2
        && window_rect.bottom >= screen.bottom - 2
}

fn set_flag(flag: &AtomicBool, value: bool) -> bool {
    flag.swap(value, Ordering::SeqCst) != value
}

fn notify_state_change() {
    let thread_id = EVENT_THREAD_ID.load(Ordering::SeqCst);
    if thread_id != 0 {
        if let Err(error) =
            unsafe { PostThreadMessageW(thread_id, STATE_CHANGE_MESSAGE, WPARAM(0), LPARAM(0)) }
        {
            eprintln!("wallpaper: post V2 state update to Windows loop failed: {error}");
        }
    }
}

unsafe extern "system" fn window_event_callback(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object_id: i32,
    child_id: i32,
    _event_thread_id: u32,
    _event_time: u32,
) {
    if hwnd.0.is_null() {
        return;
    }
    if matches!(
        event,
        EVENT_OBJECT_SHOW
            | EVENT_OBJECT_HIDE
            | EVENT_OBJECT_STATECHANGE
            | EVENT_OBJECT_LOCATIONCHANGE
    ) && (object_id != OBJID_WINDOW.0 || child_id != 0)
    {
        return;
    }
    if set_flag(
        &FOREGROUND_COVERS_WALLPAPER,
        foreground_window_covers_wallpaper(),
    ) {
        notify_state_change();
    }
}

unsafe extern "system" fn power_event_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_DISPLAYCHANGE {
        let wallpaper = HWND(WALLPAPER_HWND.load(Ordering::SeqCst) as *mut _);
        let width = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        let height = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        if !wallpaper.0.is_null() && width > 0 && height > 0 {
            if let Err(error) = unsafe {
                SetWindowPos(
                    wallpaper,
                    Some(HWND_BOTTOM),
                    0,
                    0,
                    width,
                    height,
                    SWP_NOACTIVATE,
                )
            } {
                eprintln!(
                    "wallpaper: resize desktop wallpaper after monitor change failed: {error}"
                );
            }
            notify_state_change();
        }
        return LRESULT(0);
    }
    if message == TRAY_CALLBACK_MESSAGE {
        if matches!(
            lparam.0 as u32,
            WM_RBUTTONUP | WM_CONTEXTMENU | WM_LBUTTONUP
        ) {
            show_tray_menu(hwnd);
        }
        return LRESULT(0);
    }
    if message == WM_POWERBROADCAST {
        let event = wparam.0 as u32;
        let mut changed = false;
        if event == PBT_POWERSETTINGCHANGE && lparam.0 != 0 {
            let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
            if setting.DataLength > 0 {
                let value = setting.Data[0];
                if setting.PowerSetting == GUID_ACDC_POWER_SOURCE {
                    changed |= set_flag(&ON_BATTERY, value == BATTERY_POWER_SOURCE || value == 2);
                } else if setting.PowerSetting == GUID_POWER_SAVING_STATUS {
                    changed |= set_flag(&BATTERY_SAVER, value != 0);
                } else if setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                    changed |= set_flag(&DISPLAY_ASLEEP, value == DISPLAY_STATE_OFF);
                }
            }
        } else if event == PBT_APMSUSPEND {
            changed |= set_flag(&DISPLAY_ASLEEP, true);
        } else if event == PBT_APMRESUMEAUTOMATIC || event == PBT_APMRESUMESUSPEND {
            changed |= set_flag(&DISPLAY_ASLEEP, false);
        }
        if changed {
            notify_state_change();
        }
        return LRESULT(1);
    }
    if message == WM_WTSSESSION_CHANGE {
        let change = wparam.0 as u32;
        let changed = if change == windows::Win32::UI::WindowsAndMessaging::WTS_SESSION_LOCK {
            set_flag(&SESSION_LOCKED, true)
        } else if change == windows::Win32::UI::WindowsAndMessaging::WTS_SESSION_UNLOCK {
            set_flag(&SESSION_LOCKED, false)
        } else {
            false
        };
        if changed {
            notify_state_change();
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn show_tray_menu(hwnd: HWND) {
    let menu = match unsafe { CreatePopupMenu() } {
        Ok(menu) => menu,
        Err(error) => {
            eprintln!("wallpaper: create tray menu failed: {error}");
            return;
        }
    };
    let mut menu_failed = false;
    for (id, label) in [
        (TRAY_COMMAND_CHOOSE_VIDEO, "Choose video…"),
        (TRAY_COMMAND_NEXT_VIDEO, "Next video"),
    ] {
        if let Err(error) = append_text_menu_item(menu, id, label) {
            eprintln!("wallpaper: populate tray menu failed: {error}");
            menu_failed = true;
            break;
        }
    }
    let app_data = APP_DATA.get();
    let settings = app_data
        .and_then(|data| data.load_settings().ok())
        .unwrap_or_default();
    let videos = app_data
        .and_then(|data| data.library_videos().ok())
        .unwrap_or_default();
    if !videos.is_empty() && !menu_failed {
        let _ = unsafe {
            AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())
                .and_then(|()| AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("Library")))
        }
        .map_err(|error| {
            eprintln!("wallpaper: add library heading to tray menu failed: {error}");
            menu_failed = true;
        });
        let current = app_data.and_then(|data| data.load_settings().ok()?.last_video);
        *LIBRARY_MENU_PATHS
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = videos.clone();
        for (index, path) in videos.iter().take(60_000).enumerate() {
            if menu_failed {
                break;
            }
            let marker = if current.as_ref() == Some(path) {
                "* "
            } else {
                "  "
            };
            let label = format!(
                "{marker}{}",
                path.file_name().unwrap_or_default().to_string_lossy()
            );
            if let Err(error) =
                append_text_menu_item(menu, TRAY_COMMAND_LIBRARY_BASE + index, &label)
            {
                eprintln!("wallpaper: add library video to tray menu failed: {error}");
                menu_failed = true;
            }
        }
    }
    if !menu_failed {
        let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) }
            .and_then(|()| {
                // `menu` is live here, and `w!` supplies a static, NUL-terminated label.
                unsafe { AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("Scaling")) }
            })
            .map_err(|error| {
                eprintln!("wallpaper: add scaling heading to tray menu failed: {error}");
                menu_failed = true;
            });
        for (id, label, selected) in [
            (
                TRAY_COMMAND_SCALE_FILL,
                "Fill",
                settings.scaling == ScalingMode::Fill,
            ),
            (
                TRAY_COMMAND_SCALE_FIT,
                "Fit",
                settings.scaling == ScalingMode::Fit,
            ),
            (
                TRAY_COMMAND_SCALE_STRETCH,
                "Stretch",
                settings.scaling == ScalingMode::Stretch,
            ),
        ] {
            if menu_failed {
                break;
            }
            let label = format!("{} {label}", if selected { "*" } else { " " });
            if let Err(error) = append_text_menu_item(menu, id, &label) {
                eprintln!("wallpaper: add scaling choice to tray menu failed: {error}");
                menu_failed = true;
            }
        }
        if !menu_failed {
            let _ = unsafe { AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("Rotation")) }.map_err(
                |error| {
                    eprintln!("wallpaper: add rotation heading to tray menu failed: {error}");
                    menu_failed = true;
                },
            );
        }
        for (id, degrees) in [
            (TRAY_COMMAND_ROTATE_0, 0),
            (TRAY_COMMAND_ROTATE_90, 90),
            (TRAY_COMMAND_ROTATE_180, 180),
            (TRAY_COMMAND_ROTATE_270, 270),
        ] {
            if menu_failed {
                break;
            }
            let label = format!(
                "{} {degrees}°",
                if settings.rotation_degrees == degrees {
                    "*"
                } else {
                    " "
                }
            );
            if let Err(error) = append_text_menu_item(menu, id, &label) {
                eprintln!("wallpaper: add rotation choice to tray menu failed: {error}");
                menu_failed = true;
            }
        }
        if !menu_failed {
            let pause_label = format!(
                "Pause on battery: {}",
                if settings.pause_on_battery {
                    "On"
                } else {
                    "Off"
                }
            );
            let launch_label = format!(
                "Launch at login: {}",
                if settings.launch_at_login {
                    "On"
                } else {
                    "Off"
                }
            );
            for (id, label) in [
                (TRAY_COMMAND_PAUSE_ON_BATTERY, pause_label),
                (TRAY_COMMAND_LAUNCH_AT_LOGIN, launch_label),
            ] {
                if let Err(error) = append_text_menu_item(menu, id, &label) {
                    eprintln!("wallpaper: add tray setting failed: {error}");
                    menu_failed = true;
                    break;
                }
            }
        }
    }
    let pause_label = if MANUAL_PAUSED.load(Ordering::SeqCst) {
        "Resume"
    } else {
        "Pause"
    };
    if !menu_failed {
        let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) }
            .and_then(|()| append_text_menu_item(menu, TRAY_COMMAND_PAUSE, pause_label))
            .and_then(|()| append_text_menu_item(menu, TRAY_COMMAND_QUIT, "Quit"))
            .map_err(|error| {
                eprintln!("wallpaper: populate tray menu failed: {error}");
                menu_failed = true;
            });
    }
    if menu_failed {
        let _ = unsafe { DestroyMenu(menu) };
        return;
    }

    let mut cursor = POINT::default();
    if let Err(error) = unsafe { GetCursorPos(&mut cursor) } {
        eprintln!("wallpaper: read cursor for tray menu failed: {error}");
        let _ = unsafe { DestroyMenu(menu) };
        return;
    }
    unsafe { SetForegroundWindow(hwnd) };
    let selected = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            cursor.x,
            cursor.y,
            Some(0),
            hwnd,
            None,
        )
    }
    .0 as usize;
    let _ = unsafe { PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0)) };
    let _ = unsafe { DestroyMenu(menu) };

    if selected == TRAY_COMMAND_CHOOSE_VIDEO {
        if let Some(path) = choose_video_path(hwnd) {
            queue_video_change(path);
        }
    } else if selected == TRAY_COMMAND_NEXT_VIDEO {
        if let Some(path) = next_library_video() {
            queue_video_change(path);
        }
    } else if selected >= TRAY_COMMAND_LIBRARY_BASE {
        let index = selected - TRAY_COMMAND_LIBRARY_BASE;
        let path = LIBRARY_MENU_PATHS
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(index)
            .cloned();
        if let Some(path) = path {
            queue_video_change(path);
        }
    } else if selected == TRAY_COMMAND_PAUSE {
        let should_pause = !MANUAL_PAUSED.load(Ordering::SeqCst);
        MANUAL_PAUSED.store(should_pause, Ordering::SeqCst);
        notify_state_change();
    } else if selected == TRAY_COMMAND_QUIT {
        unsafe { PostQuitMessage(0) };
    } else if matches!(
        selected,
        TRAY_COMMAND_SCALE_FILL
            | TRAY_COMMAND_SCALE_FIT
            | TRAY_COMMAND_SCALE_STRETCH
            | TRAY_COMMAND_ROTATE_0
            | TRAY_COMMAND_ROTATE_90
            | TRAY_COMMAND_ROTATE_180
            | TRAY_COMMAND_ROTATE_270
            | TRAY_COMMAND_PAUSE_ON_BATTERY
            | TRAY_COMMAND_LAUNCH_AT_LOGIN
    ) {
        PENDING_SETTING_ACTION.store(selected as u32, Ordering::SeqCst);
        notify_state_change();
    }
}

fn append_text_menu_item(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: usize,
    text: &str,
) -> WindowsResult<()> {
    let wide = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    unsafe { AppendMenuW(menu, MF_STRING, id, PCWSTR(wide.as_ptr())) }
}

fn apply_setting_menu_action(
    engine: &IMFMediaEngine,
    hwnd: HWND,
    paused: &mut bool,
    initialized: &mut bool,
    app_data: &AppData,
    settings: &mut AppSettings,
    action: u32,
) -> Result<(), BackendError> {
    match action as usize {
        TRAY_COMMAND_SCALE_FILL => settings.scaling = ScalingMode::Fill,
        TRAY_COMMAND_SCALE_FIT => settings.scaling = ScalingMode::Fit,
        TRAY_COMMAND_SCALE_STRETCH => settings.scaling = ScalingMode::Stretch,
        TRAY_COMMAND_ROTATE_0 => settings.rotation_degrees = 0,
        TRAY_COMMAND_ROTATE_90 => settings.rotation_degrees = 90,
        TRAY_COMMAND_ROTATE_180 => settings.rotation_degrees = 180,
        TRAY_COMMAND_ROTATE_270 => settings.rotation_degrees = 270,
        TRAY_COMMAND_PAUSE_ON_BATTERY => {
            settings.pause_on_battery = !settings.pause_on_battery;
            PAUSE_ON_BATTERY.store(settings.pause_on_battery, Ordering::SeqCst);
        }
        TRAY_COMMAND_LAUNCH_AT_LOGIN => {
            let enabled = !settings.launch_at_login;
            set_windows_launch_at_login(enabled)?;
            settings.launch_at_login = enabled;
        }
        _ => return Ok(()),
    }

    if action as usize == TRAY_COMMAND_ROTATE_0
        || action as usize == TRAY_COMMAND_ROTATE_90
        || action as usize == TRAY_COMMAND_ROTATE_180
        || action as usize == TRAY_COMMAND_ROTATE_270
    {
        eprintln!(
            "wallpaper: selected rotation saved, but Windows Media Engine does not expose a per-wallpaper rotation control; the video image is unchanged"
        );
    }
    if let Err(error) = app_data.save_settings(settings) {
        eprintln!("wallpaper: save wallpaper settings failed: {error}");
    }
    if matches!(
        action as usize,
        TRAY_COMMAND_SCALE_FILL | TRAY_COMMAND_SCALE_FIT | TRAY_COMMAND_SCALE_STRETCH
    ) {
        apply_windows_scaling(engine, hwnd, settings.scaling)?;
    }
    if action as usize == TRAY_COMMAND_PAUSE_ON_BATTERY {
        reconcile_playback(engine, hwnd, paused, initialized)?;
    }
    Ok(())
}

fn apply_windows_scaling(
    engine: &IMFMediaEngine,
    _hwnd: HWND,
    scaling: ScalingMode,
) -> Result<(), BackendError> {
    let media_engine_ex = engine
        .cast::<IMFMediaEngineEx>()
        .map_err(|error| logged("get Media Engine video controls", error))?;
    let mut video_width = 0u32;
    let mut video_height = 0u32;
    unsafe {
        engine
            .GetNativeVideoSize(Some(&mut video_width), Some(&mut video_height))
            .map_err(|error| logged("read native wallpaper video size", error))?;
    }
    let display_width = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
    let display_height = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
    if video_width == 0 || video_height == 0 || display_width <= 0 || display_height <= 0 {
        return Err(logged_message(
            "apply Windows wallpaper scaling",
            "video or virtual desktop dimensions are not available yet",
        ));
    }

    let mut source = MFVideoNormalizedRect {
        left: 0.0,
        top: 0.0,
        right: 1.0,
        bottom: 1.0,
    };
    let mut destination = RECT {
        left: 0,
        top: 0,
        right: display_width,
        bottom: display_height,
    };
    let video_ratio = video_width as f64 / video_height as f64;
    let display_ratio = display_width as f64 / display_height as f64;
    match scaling {
        ScalingMode::Fill if video_ratio > display_ratio => {
            let visible_width = (display_ratio / video_ratio) as f32;
            source.left = (1.0 - visible_width) / 2.0;
            source.right = 1.0 - source.left;
        }
        ScalingMode::Fill if video_ratio < display_ratio => {
            let visible_height = (video_ratio / display_ratio) as f32;
            source.top = (1.0 - visible_height) / 2.0;
            source.bottom = 1.0 - source.top;
        }
        ScalingMode::Fit if video_ratio > display_ratio => {
            let fitted_height = (display_width as f64 / video_ratio).round() as i32;
            destination.top = (display_height - fitted_height) / 2;
            destination.bottom = destination.top + fitted_height;
        }
        ScalingMode::Fit if video_ratio < display_ratio => {
            let fitted_width = (display_height as f64 * video_ratio).round() as i32;
            destination.left = (display_width - fitted_width) / 2;
            destination.right = destination.left + fitted_width;
        }
        ScalingMode::Fill | ScalingMode::Fit | ScalingMode::Stretch => {}
    }
    unsafe {
        media_engine_ex
            .UpdateVideoStream(Some(&source), Some(&destination), None)
            .map_err(|error| logged("set Windows wallpaper scaling", error))?;
    }
    Ok(())
}

fn set_windows_launch_at_login(enabled: bool) -> Result<(), BackendError> {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let value_name = w!("LiveWallpaperEngine");
    if enabled {
        let executable = std::env::current_exe().map_err(|error| {
            logged_message(
                "locate wallpaper executable for startup",
                &error.to_string(),
            )
        })?;
        let command = format!("\"{}\"", executable.to_string_lossy());
        let wide = command
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let result = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                value_name,
                REG_SZ.0,
                Some(wide.as_ptr().cast()),
                (wide.len() * std::mem::size_of::<u16>()) as u32,
            )
        };
        if result.0 != 0 {
            return Err(logged_message(
                "enable launch at login",
                &format!("Registry error {}", result.0),
            ));
        }
    } else {
        let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, value_name) };
        if result.0 != 0 && result.0 != 2 {
            return Err(logged_message(
                "disable launch at login",
                &format!("Registry error {}", result.0),
            ));
        }
    }
    Ok(())
}

fn queue_video_change(path: PathBuf) {
    *PENDING_VIDEO_PATH
        .lock()
        .unwrap_or_else(|poison| poison.into_inner()) = Some(path);
    notify_state_change();
}

fn next_library_video() -> Option<PathBuf> {
    let app_data = APP_DATA.get()?;
    let settings = app_data.load_settings().ok()?;
    let videos = app_data.library_videos().ok()?;
    if videos.is_empty() {
        return None;
    }
    let next = videos
        .iter()
        .position(|path| settings.last_video.as_ref() == Some(path))
        .map_or(0, |index| (index + 1) % videos.len());
    videos.get(next).cloned()
}

fn choose_video_path(hwnd: HWND) -> Option<PathBuf> {
    let filter = "MP4 videos\0*.mp4\0\0".encode_utf16().collect::<Vec<_>>();
    let mut file = vec![0u16; 32_768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        lpstrDefExt: w!("mp4"),
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut dialog) }.as_bool() {
        return None;
    }
    let length = file
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(file.len());
    Some(PathBuf::from(std::ffi::OsString::from_wide(
        &file[..length],
    )))
}

unsafe extern "system" fn find_worker_behind_icons(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if lparam.0 == 0 {
        return BOOL(0);
    }
    let output = unsafe { &mut *(lparam.0 as *mut HWND) };
    let shell_view = unsafe { FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), None) };
    if shell_view.is_ok_and(|window| !window.0.is_null()) {
        if let Ok(worker) = unsafe { FindWindowExW(None, Some(hwnd), w!("WorkerW"), None) } {
            if !worker.0.is_null() {
                *output = worker;
                return BOOL(0);
            }
        }
    }
    BOOL(1)
}

fn message_loop(
    engine: &IMFMediaEngine,
    hwnd: HWND,
    paused: &mut bool,
    initialized: &mut bool,
    app_data: &AppData,
    settings: &mut AppSettings,
) -> WindowsResult<()> {
    let mut message = MSG::default();
    loop {
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 == 0 {
            return Ok(());
        }
        if result.0 < 0 {
            return Err(WindowsError::from_thread());
        }
        if message.message == STATE_CHANGE_MESSAGE {
            let setting_action = PENDING_SETTING_ACTION.swap(0, Ordering::SeqCst);
            if setting_action != 0 {
                if let Err(error) = apply_setting_menu_action(
                    engine,
                    hwnd,
                    paused,
                    initialized,
                    app_data,
                    settings,
                    setting_action,
                ) {
                    eprintln!("wallpaper: apply tray setting failed: {error}");
                }
            }
            if MEDIA_METADATA_READY.swap(false, Ordering::SeqCst) {
                if let Err(error) = apply_windows_scaling(engine, hwnd, settings.scaling) {
                    eprintln!("wallpaper: apply wallpaper scaling failed: {error}");
                }
            }
            let pending_video = PENDING_VIDEO_PATH
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .take();
            if let Some(path) = pending_video {
                if let Err(error) = switch_media_source(
                    engine,
                    hwnd,
                    paused,
                    initialized,
                    app_data,
                    settings,
                    &path,
                ) {
                    eprintln!("wallpaper: switch wallpaper video failed: {error}");
                }
            } else if let Err(error) = reconcile_playback(engine, hwnd, paused, initialized) {
                eprintln!("wallpaper: update playback state failed: {error}");
            }
            continue;
        }
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

fn file_uri(path: &Path) -> Result<String, std::io::Error> {
    let canonical = std::fs::canonicalize(path)?;
    let mut absolute = canonical.to_string_lossy().replace('\\', "/");
    if let Some(path) = absolute.strip_prefix("//?/UNC/") {
        absolute = format!("//{path}");
    } else if let Some(path) = absolute.strip_prefix("//?/") {
        absolute = path.to_owned();
    }
    let prefix = if absolute.starts_with("//") {
        "file:"
    } else {
        "file:///"
    };
    let mut uri = String::with_capacity(prefix.len() + absolute.len());
    uri.push_str(prefix);
    for byte in absolute.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                uri.push(byte as char);
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    Ok(uri)
}

#[implement(IMFMediaEngineNotify)]
struct EngineEvents;

impl IMFMediaEngineNotify_Impl for EngineEvents_Impl {
    fn EventNotify(&self, event: u32, _param1: usize, param2: u32) -> WindowsResult<()> {
        if event == MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA.0 as u32 {
            MEDIA_METADATA_READY.store(true, Ordering::SeqCst);
            notify_state_change();
        }
        if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32
            || event == MF_MEDIA_ENGINE_EVENT_RESOURCELOST.0 as u32
            || event == MF_MEDIA_ENGINE_EVENT_STREAMRENDERINGERROR.0 as u32
        {
            eprintln!("wallpaper: Media Foundation playback event {event} (detail {param2})");
        }
        Ok(())
    }
}

struct ComApartment;

impl ComApartment {
    fn initialize() -> Result<Self, BackendError> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(|error| logged("initialize COM apartment", error))?;
        Ok(Self)
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct MediaFoundation;

impl MediaFoundation {
    fn initialize() -> Result<Self, BackendError> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }
            .map_err(|error| logged("start Media Foundation", error))?;
        Ok(Self)
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        if let Err(error) = unsafe { MFShutdown() } {
            eprintln!("wallpaper: Media Foundation shutdown failed: {error}");
        }
    }
}

struct WallpaperWindow(HWND);

impl Drop for WallpaperWindow {
    fn drop(&mut self) {
        if let Err(error) = unsafe { DestroyWindow(self.0) } {
            eprintln!("wallpaper: destroy desktop wallpaper window failed: {error}");
        }
    }
}

fn logged(stage: &str, error: WindowsError) -> BackendError {
    logged_message(stage, &error.to_string())
}

fn logged_message(stage: &str, detail: &str) -> BackendError {
    let message = format!("{stage}: {detail}");
    eprintln!("wallpaper: {message}");
    BackendError::new(message)
}
