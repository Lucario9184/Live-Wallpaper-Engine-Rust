use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

/// V2's requested maximum composition/presentation cadence.
pub const TARGET_FPS: u32 = 30;
const APP_DATA_NAME: &str = "Hushwall";
const LEGACY_APP_DATA_NAME: &str = "LiveWallpaperEngine";

/// Shared fit behavior used by native platform renderers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalingMode {
    Fill,
    Fit,
    Stretch,
}

impl ScalingMode {
    fn from_toml(value: &str) -> Option<Self> {
        match value {
            "fill" => Some(Self::Fill),
            "fit" => Some(Self::Fit),
            "stretch" => Some(Self::Stretch),
            _ => None,
        }
    }

    fn as_toml(self) -> &'static str {
        match self {
            Self::Fill => "fill",
            Self::Fit => "fit",
            Self::Stretch => "stretch",
        }
    }
}

/// The small set of persistent user preferences stored in settings.toml.
#[derive(Clone, Debug)]
pub struct AppSettings {
    pub last_video: Option<PathBuf>,
    pub scaling: ScalingMode,
    pub rotation_degrees: u16,
    pub pause_on_battery: bool,
    pub launch_at_login: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            last_video: None,
            scaling: ScalingMode::Fill,
            rotation_degrees: 0,
            pause_on_battery: true,
            launch_at_login: false,
        }
    }
}

/// User data directories and the MP4 library shared by the platform backends.
#[derive(Clone, Debug)]
pub struct AppData {
    pub root: PathBuf,
    pub library: PathBuf,
    settings_file: PathBuf,
}

impl AppData {
    pub fn open() -> io::Result<Self> {
        let root = app_data_root()?;
        let library = root.join("library");
        fs::create_dir_all(&library)?;
        Ok(Self {
            settings_file: root.join("settings.toml"),
            root,
            library,
        })
    }

    pub fn load_settings(&self) -> io::Result<AppSettings> {
        match fs::read_to_string(&self.settings_file) {
            Ok(contents) => {
                let mut settings = parse_settings(&contents);
                self.retarget_migrated_video(&mut settings);
                Ok(settings)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(AppSettings::default()),
            Err(error) => Err(error),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> io::Result<()> {
        let last_video = settings
            .last_video
            .as_ref()
            .map(|path| quote_toml_string(&path.to_string_lossy()))
            .unwrap_or_else(|| "\"\"".to_string());
        let content = format!(
            "last_video = {last_video}\nscaling = \"{}\"\nrotation_degrees = {}\npause_on_battery = {}\nlaunch_at_login = {}\n",
            settings.scaling.as_toml(),
            settings.rotation_degrees % 360,
            settings.pause_on_battery,
            settings.launch_at_login,
        );
        fs::write(&self.settings_file, content)
    }

    pub fn library_videos(&self) -> io::Result<Vec<PathBuf>> {
        let mut videos = fs::read_dir(&self.library)?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"))
            })
            .collect::<Vec<_>>();
        videos.sort_by_key(|path| path.file_name().unwrap_or_default().to_ascii_lowercase());
        Ok(videos)
    }

    /// Copy a chosen MP4 into the local library, unless it is already there.
    pub fn import_video(&self, source: &Path) -> io::Result<PathBuf> {
        if !source.is_file() || !is_mp4(source) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "choose an existing MP4 video",
            ));
        }
        let source = fs::canonicalize(source)?;
        let library = fs::canonicalize(&self.library)?;
        if source.starts_with(&library) {
            return Ok(source);
        }

        let name = source
            .file_name()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "video path has no name"))?;
        let stem = source.file_stem().unwrap_or_default().to_string_lossy();
        let extension = source.extension().unwrap_or_default().to_string_lossy();
        for suffix in 0u32.. {
            let filename = if suffix == 0 {
                name.to_os_string()
            } else {
                format!("{stem} ({suffix}).{extension}").into()
            };
            let destination = self.library.join(filename);
            if destination.exists() {
                if fs::canonicalize(&destination).ok().as_ref() == Some(&source) {
                    return Ok(destination);
                }
                continue;
            }
            fs::copy(&source, &destination)?;
            return Ok(destination);
        }
        unreachable!("the numbered library filename space is exhausted")
    }

    fn retarget_migrated_video(&self, settings: &mut AppSettings) {
        let Some(legacy_root) = self
            .root
            .parent()
            .map(|parent| parent.join(LEGACY_APP_DATA_NAME))
        else {
            return;
        };
        let Some(legacy_video) = settings
            .last_video
            .as_ref()
            .and_then(|path| path.strip_prefix(&legacy_root).ok())
        else {
            return;
        };
        let migrated_video = self.root.join(legacy_video);
        if migrated_video.is_file() {
            settings.last_video = Some(migrated_video);
        }
    }
}

fn app_data_root() -> io::Result<PathBuf> {
    #[cfg(target_os = "macos")]
    if let Some(home) = env::var_os("HOME") {
        return app_data_root_at(
            &PathBuf::from(home)
                .join("Library")
                .join("Application Support"),
        );
    }

    #[cfg(target_os = "windows")]
    if let Some(local_data) = env::var_os("LOCALAPPDATA") {
        return app_data_root_at(&PathBuf::from(local_data));
    }

    #[cfg(target_os = "linux")]
    if let Some(xdg_data) = env::var_os("XDG_DATA_HOME") {
        return app_data_root_at(&PathBuf::from(xdg_data));
    }

    if let Some(home) = env::var_os("HOME") {
        return app_data_root_at(&PathBuf::from(home).join(".local").join("share"));
    }
    if let Some(profile) = env::var_os("USERPROFILE") {
        return app_data_root_at(&PathBuf::from(profile).join("AppData").join("Local"));
    }
    app_data_root_at(&env::current_dir()?)
}

fn app_data_root_at(parent: &Path) -> io::Result<PathBuf> {
    let root = parent.join(APP_DATA_NAME);
    let legacy_root = parent.join(LEGACY_APP_DATA_NAME);
    if fs::symlink_metadata(&legacy_root).is_ok_and(|metadata| metadata.is_dir()) {
        // Keep the old tree in place so any absolute paths held by older app versions
        // remain valid while the settings path is moved to the new directory.
        copy_missing_legacy_data(&legacy_root, &root)?;
    }
    Ok(root)
}

fn copy_missing_legacy_data(source: &Path, destination: &Path) -> io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() && (destination_path.is_dir() || !destination_path.exists()) {
            copy_missing_legacy_data(&source_path, &destination_path)?;
        } else if file_type.is_file() && !destination_path.exists() {
            fs::copy(source_path, destination_path)?;
        }
    }
    Ok(())
}

fn is_mp4(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"))
}

fn parse_settings(contents: &str) -> AppSettings {
    let mut settings = AppSettings::default();
    for line in contents.lines() {
        let line = without_toml_comment(line).trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "last_video" => {
                if let Some(path) = parse_toml_string(value) {
                    settings.last_video = (!path.is_empty()).then(|| PathBuf::from(path));
                }
            }
            "scaling" => {
                if let Some(scaling) = parse_toml_string(value)
                    .as_deref()
                    .and_then(ScalingMode::from_toml)
                {
                    settings.scaling = scaling;
                }
            }
            "rotation_degrees" => {
                if let Ok(rotation) = value.parse::<u16>()
                    && rotation % 90 == 0
                {
                    settings.rotation_degrees = rotation % 360;
                }
            }
            "pause_on_battery" => {
                if let Ok(enabled) = value.parse::<bool>() {
                    settings.pause_on_battery = enabled;
                }
            }
            "launch_at_login" => {
                if let Ok(enabled) = value.parse::<bool>() {
                    settings.launch_at_login = enabled;
                }
            }
            _ => {}
        }
    }
    settings
}

fn without_toml_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (index, character) in line.char_indices() {
        if escaped {
            escaped = false;
        } else if character == '\\' && quoted {
            escaped = true;
        } else if character == '"' {
            quoted = !quoted;
        } else if character == '#' && !quoted {
            return &line[..index];
        }
    }
    line
}

fn parse_toml_string(value: &str) -> Option<String> {
    let mut characters = value.strip_prefix('"')?.strip_suffix('"')?.chars();
    let mut output = String::new();
    while let Some(character) = characters.next() {
        if character == '\\' {
            output.push(match characters.next()? {
                'b' => '\u{0008}',
                't' => '\t',
                'n' => '\n',
                'f' => '\u{000c}',
                'r' => '\r',
                '"' => '"',
                '\\' => '\\',
                _ => return None,
            });
        } else {
            output.push(character);
        }
    }
    Some(output)
}

fn quote_toml_string(value: &str) -> String {
    let mut output = String::from("\"");
    for character in value.chars() {
        match character {
            '\u{0008}' => output.push_str("\\b"),
            '\t' => output.push_str("\\t"),
            '\n' => output.push_str("\\n"),
            '\u{000c}' => output.push_str("\\f"),
            '\r' => output.push_str("\\r"),
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            _ => output.push(character),
        }
    }
    output.push('"');
    output
}

/// Platform-neutral inputs for one looping wallpaper session.
#[derive(Debug, Clone)]
pub struct WallpaperConfig {
    pub video_path: PathBuf,
    pub muted: bool,
    pub app_data: AppData,
    pub settings: AppSettings,
}

/// Platform-specific implementation of the wallpaper lifecycle.
pub trait WallpaperBackend {
    fn run(&self, config: &WallpaperConfig) -> Result<(), BackendError>;
}

#[derive(Debug)]
pub struct BackendError {
    message: String,
}

impl BackendError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for BackendError {}
