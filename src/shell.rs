use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};

use quiet_shelf::model::{App, Settings, Target, has_extension, local_path};
use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ},
        UI::Shell::{
            BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellLinkW,
            KF_FLAG_DEFAULT, SHGetKnownFolderItem, SIGDN_NORMALDISPLAY,
            SIGDN_PARENTRELATIVEPARSING, SLGP_RAWPATH, ShellLink,
        },
    },
    core::{Interface, PCWSTR},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::{DeleteObject, HBITMAP},
    Storage::FileSystem::*,
    System::{
        Com::*, Environment::ExpandEnvironmentStringsW, SystemInformation::GetSystemDirectoryW,
    },
    UI::{Shell::*, WindowsAndMessaging::*},
};

const MAX_FILE: u64 = 5 * 1024 * 1024;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

pub fn wide_string(text: &[u16]) -> String {
    String::from_utf16_lossy(&text[..text.iter().position(|ch| *ch == 0).unwrap_or(text.len())])
}

pub struct Com;

impl Com {
    pub fn new() -> Option<Self> {
        (unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) } >= 0).then_some(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

fn settings_path() -> std::io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name("QuietShelf.settings"))
}

pub fn read_settings() -> (Settings, bool) {
    match load_settings() {
        Ok(Some(settings)) => (settings, false),
        Ok(None) => (Settings::starter(), false),
        Err(_) => (Settings::starter(), true),
    }
}

fn load_settings() -> std::io::Result<Option<Settings>> {
    use std::{
        io::{Error, ErrorKind},
        os::windows::fs::MetadataExt,
    };
    let path = settings_path()?;
    let file = match OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let info = file.metadata()?;
    if !info.is_file()
        || info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || info.len() > MAX_FILE
    {
        return Err(Error::new(ErrorKind::InvalidData, "invalid settings file"));
    }
    let mut text = String::new();
    file.take(MAX_FILE + 1).read_to_string(&mut text)?;
    if text.len() as u64 <= MAX_FILE
        && let Some(settings) = Settings::deserialize(&text)
    {
        return Ok(Some(settings));
    }
    Err(Error::new(
        ErrorKind::InvalidData,
        "invalid settings format",
    ))
}

pub fn save_settings(settings: &Settings) -> bool {
    let Ok(path) = settings_path() else {
        return false;
    };
    let mut id = unsafe { std::mem::zeroed() };
    if unsafe { CoCreateGuid(&mut id) } < 0 {
        return false;
    }
    let mut name = [0; 39];
    if unsafe { StringFromGUID2(&id, name.as_mut_ptr(), name.len() as i32) } == 0 {
        return false;
    }
    let temp = path.with_file_name(format!("QuietShelf.settings{}.tmp", wide_string(&name)));
    let Ok(mut file) = OpenOptions::new().write(true).create_new(true).open(&temp) else {
        return false;
    };
    let content = settings.serialize();
    let saved = content.len() as u64 <= MAX_FILE
        && file
            .write_all(content.as_bytes())
            .and_then(|_| file.sync_all())
            .is_ok();
    drop(file);
    if saved
        && unsafe {
            MoveFileExW(
                wide_path(&temp).as_ptr(),
                wide_path(&path).as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } != 0
    {
        return true;
    }
    let _ = fs::remove_file(temp);
    false
}

fn item_name(item: &IShellItem, kind: windows::Win32::UI::Shell::SIGDN) -> String {
    unsafe {
        let Ok(value) = item.GetDisplayName(kind) else {
            return String::new();
        };
        let text = value.to_string().unwrap_or_default();
        CoTaskMemFree(value.0.cast());
        text
    }
}

pub fn catalog() -> Vec<App> {
    let Some(_com) = Com::new() else {
        return Vec::new();
    };
    let mut apps = Vec::new();
    unsafe {
        let Ok(folder): windows::core::Result<IShellItem> =
            SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
        else {
            return apps;
        };
        let Ok(items): windows::core::Result<IEnumShellItems> =
            folder.BindToHandler(None, &BHID_EnumItems)
        else {
            return apps;
        };
        let mut slot = [None];
        while items.Next(&mut slot, None).is_ok() {
            let Some(item) = slot[0].take() else {
                break;
            };
            let app = App {
                name: item_name(&item, SIGDN_NORMALDISPLAY),
                location: item_name(&item, SIGDN_PARENTRELATIVEPARSING),
                target: Target::Shell,
            };
            if !app.name.is_empty() && app.valid_target() {
                apps.push(app);
            }
        }
    }
    apps.sort_by_cached_key(|app| app.name.to_lowercase());
    let mut seen = std::collections::HashSet::new();
    apps.retain(|app| seen.insert(app.location.to_lowercase()));
    apps
}

fn local_entry(value: &str, directory: bool) -> bool {
    if !local_path(value) {
        return false;
    }
    let root = wide(&value[..3]);
    if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2..=3 | 5..=6) {
        return false;
    }
    let attributes = |name| unsafe { GetFileAttributesW(wide(name).as_ptr()) };
    let valid = |flags, folder| {
        flags != INVALID_FILE_ATTRIBUTES
            && flags & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && (flags & FILE_ATTRIBUTE_DIRECTORY != 0) == folder
    };
    value[3..]
        .match_indices('\\')
        .all(|(index, _)| valid(attributes(&value[..index + 3]), true))
        && valid(attributes(value), directory)
}

fn expand(text: &[u16]) -> String {
    unsafe {
        let size = ExpandEnvironmentStringsW(text.as_ptr(), null_mut(), 0);
        if !(2..=32768).contains(&size) {
            return String::new();
        }
        let mut expanded = vec![0; size as usize];
        if ExpandEnvironmentStringsW(text.as_ptr(), expanded.as_mut_ptr(), size) != size {
            return String::new();
        }
        wide_string(&expanded)
    }
}

fn working_dir(path: &str) -> String {
    path.rfind('\\')
        .map(|split| path[..split.max(3)].to_owned())
        .unwrap_or_default()
}

struct Program {
    path: String,
    arguments: String,
    directory: String,
    show: i32,
}

fn local_program(location: &str) -> Option<Program> {
    if !local_entry(location, false) {
        return None;
    }
    if has_extension(location, ".exe") {
        return Some(Program {
            path: location.into(),
            arguments: String::new(),
            directory: working_dir(location),
            show: SW_SHOWNORMAL,
        });
    }
    if !has_extension(location, ".lnk") {
        return None;
    }
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(PCWSTR(wide(location).as_ptr()), STGM_READ).ok()?;
        let mut buffer = vec![0u16; 32768];
        link.GetPath(&mut buffer, null_mut(), SLGP_RAWPATH.0 as u32)
            .ok()?;
        let path = expand(&buffer);
        if !has_extension(&path, ".exe") || !local_entry(&path, false) {
            return None;
        }
        buffer.fill(0);
        let arguments = if link.GetArguments(&mut buffer).is_ok() {
            wide_string(&buffer)
        } else {
            String::new()
        };
        buffer.fill(0);
        let mut directory = if link.GetWorkingDirectory(&mut buffer).is_ok() {
            expand(&buffer)
        } else {
            String::new()
        };
        if !local_entry(&directory, true) {
            directory = working_dir(&path);
        }
        let show = link
            .GetShowCmd()
            .map(|value| value.0)
            .unwrap_or(SW_SHOWNORMAL);
        Some(Program {
            path,
            arguments,
            directory,
            show,
        })
    }
}

pub fn valid_file(app: &App) -> bool {
    app.file() && app.valid_target() && local_program(&app.location).is_some()
}

fn parse_item(location: &str) -> *mut Common::ITEMIDLIST {
    let mut id = null_mut();
    let path = wide(&format!("shell:AppsFolder\\{location}"));
    if unsafe { SHParseDisplayName(path.as_ptr(), null_mut(), &mut id, 0, null_mut()) } < 0 {
        return null_mut();
    }
    id
}

pub fn launch(app: &App) -> bool {
    if !app.valid_target() {
        return false;
    }
    unsafe {
        if app.file() {
            let Some(program) = local_program(&app.location) else {
                return false;
            };
            let path = wide(&program.path);
            let args = wide(&program.arguments);
            let dir = wide(&program.directory);
            let mut request = SHELLEXECUTEINFOW {
                cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
                lpFile: path.as_ptr(),
                lpParameters: args.as_ptr(),
                lpDirectory: dir.as_ptr(),
                nShow: program.show,
                ..std::mem::zeroed()
            };
            return ShellExecuteExW(&mut request) != 0;
        }
        let id = parse_item(&app.location);
        if id.is_null() {
            return false;
        }
        let mut request = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_IDLIST | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpIDList: id.cast(),
            nShow: SW_SHOWNORMAL,
            ..std::mem::zeroed()
        };
        let success = ShellExecuteExW(&mut request) != 0;
        CoTaskMemFree(id.cast());
        success
    }
}

pub enum Icon {
    Bitmap(HBITMAP),
    Native(HICON),
}

impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            match self {
                Self::Bitmap(bitmap) => {
                    DeleteObject(*bitmap);
                }
                Self::Native(icon) => {
                    DestroyIcon(*icon);
                }
            }
        }
    }
}

pub fn icon(app: &App, size: i32) -> Option<Icon> {
    use windows::Win32::{
        Foundation::SIZE,
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
    };
    if !app.valid_target() {
        return None;
    }
    let path = if app.file() {
        local_program(&app.location)?.path
    } else {
        format!("shell:AppsFolder\\{}", app.location)
    };
    let location = wide(&path);
    let mut info = unsafe { std::mem::zeroed::<SHFILEINFOW>() };
    let flags = SHGFI_ICON | SHGFI_LARGEICON;
    unsafe {
        let factory: windows::core::Result<IShellItemImageFactory> =
            SHCreateItemFromParsingName(PCWSTR(location.as_ptr()), None);
        if let Ok(factory) = factory
            && let Ok(bitmap) = factory.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY)
        {
            return Some(Icon::Bitmap(bitmap.0));
        }
        if app.file() {
            SHGetFileInfoW(
                location.as_ptr(),
                0,
                &mut info,
                size_of::<SHFILEINFOW>() as u32,
                flags,
            );
        } else {
            let id = parse_item(&app.location);
            if id.is_null() {
                return None;
            }
            SHGetFileInfoW(
                id.cast(),
                0,
                &mut info,
                size_of::<SHFILEINFOW>() as u32,
                flags | SHGFI_PIDL,
            );
            CoTaskMemFree(id.cast());
        }
        (!info.hIcon.is_null()).then(|| Icon::Native(info.hIcon))
    }
}

pub fn open_web(owner: HWND) -> bool {
    let url = wide("https://github.com/y-alshafai/quiet-shelf/issues");
    (unsafe { ShellExecuteW(owner, null(), url.as_ptr(), null(), null(), SW_SHOWNORMAL) } as usize)
        > 32
}

pub enum Setup {
    Opened,
    Portable,
    Failed,
}

#[link(name = "msi")]
unsafe extern "system" {
    fn MsiGetProductInfoW(
        product: *const u16,
        property: *const u16,
        value: *mut u16,
        size: *mut u32,
    ) -> u32;
}

pub fn open_startup(owner: HWND) -> Setup {
    let product = match std::env::consts::ARCH {
        "aarch64" => "{E7AEB070-6193-524A-8C61-C37CA3D15FF3}",
        "x86_64" => "{A6F6AE85-DB77-597B-85D2-A99254342014}",
        _ => "{0F750976-7518-58A0-8D5C-484ABA9736EC}",
    };
    let mut folder = [0; 1024];
    let mut capacity = folder.len() as u32;
    let status = unsafe {
        MsiGetProductInfoW(
            wide(product).as_ptr(),
            wide("InstallLocation").as_ptr(),
            folder.as_mut_ptr(),
            &mut capacity,
        )
    };
    if status != 0 || capacity == 0 {
        return Setup::Portable;
    }
    let target = PathBuf::from(wide_string(&folder)).join("QuietShelf.exe");
    let Ok(current) = std::env::current_exe() else {
        return Setup::Failed;
    };
    if !target
        .to_string_lossy()
        .eq_ignore_ascii_case(&current.to_string_lossy())
    {
        return Setup::Portable;
    }
    let mut system = [0; 260];
    let length = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) };
    if length == 0 || length as usize >= system.len() {
        return Setup::Failed;
    }
    let installer = PathBuf::from(wide_string(&system)).join("msiexec.exe");
    let arguments = wide(&format!("/i {product}"));
    if (unsafe {
        ShellExecuteW(
            owner,
            null(),
            wide_path(&installer).as_ptr(),
            arguments.as_ptr(),
            null(),
            SW_SHOWNORMAL,
        )
    } as usize)
        > 32
    {
        Setup::Opened
    } else {
        Setup::Failed
    }
}
