use std::path::Path;
use wallpaper_core::{BackendError, WallpaperConfig};
use windows::{
    Win32::{
        Foundation::{BOOL, HINSTANCE, HWND, LPARAM, WPARAM},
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
        },
        Media::MediaFoundation::{
            CLSID_MFMediaEngineClassFactory, IMFAttributes, IMFDXGIDeviceManager, IMFMediaEngine,
            IMFMediaEngineClassFactory, IMFMediaEngineNotify, IMFMediaEngineNotify_Impl,
            MF_MEDIA_ENGINE_CALLBACK, MF_MEDIA_ENGINE_DXGI_MANAGER, MF_MEDIA_ENGINE_EVENT_ERROR,
            MF_MEDIA_ENGINE_EVENT_RESOURCELOST, MF_MEDIA_ENGINE_EVENT_STREAMRENDERINGERROR,
            MF_MEDIA_ENGINE_FORCEMUTE, MF_MEDIA_ENGINE_PLAYBACK_HWND, MF_VERSION,
            MFCreateAttributes, MFCreateDXGIDeviceManager, MFSTARTUP_FULL, MFShutdown, MFStartup,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            LibraryLoader::GetModuleHandleW,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, EnumWindows, FindWindowExW,
            FindWindowW, GetMessageW, GetSystemMetrics, HWND_BOTTOM, MSG, SM_CXVIRTUALSCREEN,
            SM_CYVIRTUALSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SendMessageW, SetWindowPos,
            TranslateMessage, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
            WS_VISIBLE,
        },
    },
    core::{BSTR, Error as WindowsError, IUnknown, Result as WindowsResult, implement, w},
};

const PROGMAN_SPAWN_WORKERW: u32 = 0x052C;

pub fn run(config: &WallpaperConfig) -> Result<(), BackendError> {
    let _com = ComApartment::initialize()?;
    let _media_foundation = MediaFoundation::initialize()?;

    let (device, _device_context, dxgi_manager) = create_d3d11_device()?;
    // Keep the device alive alongside the manager and media engine for the entire loop.
    let _device = device;
    let (hwnd, _window) = create_wallpaper_window()?;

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
        unsafe { factory.CreateInstance(MF_MEDIA_ENGINE_FORCEMUTE, &attributes) }
            .map_err(|error| logged("create Media Foundation playback engine", error))?;

    let media_uri = file_uri(&config.video_path)
        .map_err(|error| logged("convert MP4 path to a Media Foundation URL", error))?;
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
        engine
            .Play()
            .map_err(|error| logged("start Media Foundation playback", error))?;
    }
    eprintln!("wallpaper: Windows Media Foundation playback started (D3D11 device attached)");

    message_loop().map_err(|error| logged("run wallpaper window message loop", error))?;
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
    if progman.0 == 0 {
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
    if host.0 == 0 {
        host =
            unsafe { FindWindowExW(Some(progman), None, w!("WorkerW"), None).unwrap_or_default() };
        if host.0 != 0 {
            eprintln!("wallpaper: using the Windows 11 24H2 Progman child WorkerW fallback");
        }
    }
    if host.0 == 0 {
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

unsafe extern "system" fn find_worker_behind_icons(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if lparam.0 == 0 {
        return BOOL(0);
    }
    let output = unsafe { &mut *(lparam.0 as *mut HWND) };
    let shell_view = unsafe { FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), None) };
    if shell_view.is_ok_and(|window| window.0 != 0) {
        if let Ok(worker) = unsafe { FindWindowExW(None, Some(hwnd), w!("WorkerW"), None) } {
            if worker.0 != 0 {
                *output = worker;
                return BOOL(0);
            }
        }
    }
    BOOL(1)
}

fn message_loop() -> WindowsResult<()> {
    let mut message = MSG::default();
    loop {
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 == 0 {
            return Ok(());
        }
        if result.0 < 0 {
            return Err(WindowsError::from_thread());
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
        if event == MF_MEDIA_ENGINE_EVENT_ERROR
            || event == MF_MEDIA_ENGINE_EVENT_RESOURCELOST
            || event == MF_MEDIA_ENGINE_EVENT_STREAMRENDERINGERROR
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
