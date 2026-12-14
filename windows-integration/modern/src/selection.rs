//! Selection and dispatch. No archive I/O, extraction, network access,
//! subprocess polling or state persisted by the Explorer extension.
use super::interfaces::{Raw, ShellItem, ShellItemArray};
use std::{
    ffi::{OsStr, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    process::Command,
    ptr::null_mut,
};
use windows_sys::{
    Win32::{
        Foundation::{E_FAIL, E_INVALIDARG, E_POINTER},
        System::{
            Com::CoTaskMemFree,
            LibraryLoader::{
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
                GetModuleHandleExW,
            },
        },
        UI::Shell::{SHStrDupW, SIGDN_FILESYSPATH},
    },
    core::{HRESULT, PWSTR},
};

pub type Result<T> = std::result::Result<T, HRESULT>;

/// The caller passes an IShellItemArray that stays alive for the callback.
/// No pointer obtained here survives that callback.
pub unsafe fn single(items: Raw, require_archive: bool) -> Result<PathBuf> {
    if items.is_null() {
        return Err(E_INVALIDARG);
    }
    // SAFETY: items is a live IShellItemArray, obtained from IExplorerCommand.
    let array = unsafe { &**items.cast::<*const ShellItemArray>() };
    let mut n = 0;
    if unsafe { (array.get_count)(items, &mut n) } < 0 || n != 1 {
        return Err(E_INVALIDARG);
    }
    let mut item = null_mut();
    let hr = unsafe { (array.get_item_at)(items, 0, &mut item) };
    if hr < 0 || item.is_null() {
        return Err(E_INVALIDARG);
    }
    // SAFETY: GetItemAt returned an owned IShellItem reference. The shell
    // allocates a distinct null-terminated name with CoTaskMemAlloc.
    let table = unsafe { &**item.cast::<*const ShellItem>() };
    let mut value = null_mut();
    let hr = unsafe { (table.get_display_name)(item, SIGDN_FILESYSPATH, &mut value) };
    unsafe { (table.base.Release)(item) };
    if hr < 0 || value.is_null() {
        return Err(E_INVALIDARG);
    }
    let mut len = 0;
    // Win32 paths cannot exceed 32,767 UTF-16 units, including the NUL.
    while len < 32767 && unsafe { *value.add(len) } != 0 {
        len += 1
    }
    let name = OsString::from_wide(unsafe { std::slice::from_raw_parts(value, len) });
    unsafe { CoTaskMemFree(value.cast()) };
    let path = PathBuf::from(name);
    if len == 32767 || !path.is_absolute() {
        return Err(E_INVALIDARG);
    }
    if require_archive {
        if archive_stem(&path).is_none() {
            return Err(E_INVALIDARG);
        }
        // Some shell providers expose ZIP files with folder-like attributes.
        // The filesystem type is authoritative: accept a real archive file
        // and reject a directory, even when it has an archive-looking name.
        if path.is_dir() {
            return Err(E_INVALIDARG);
        }
    }
    Ok(path)
}

/// Get every selected local path in one Explorer callback.
pub unsafe fn many(items: Raw, require_archive: bool) -> Result<Vec<PathBuf>> {
    if items.is_null() {
        return Err(E_INVALIDARG);
    }
    // SAFETY: items is a live IShellItemArray for the duration of this callback.
    let array = unsafe { &**items.cast::<*const ShellItemArray>() };
    let mut n = 0;
    if unsafe { (array.get_count)(items, &mut n) } < 0 || !(1..=4096).contains(&n) {
        return Err(E_INVALIDARG);
    }
    let mut paths = Vec::with_capacity(n as usize);
    for index in 0..n {
        let mut item = null_mut();
        let hr = unsafe { (array.get_item_at)(items, index, &mut item) };
        if hr < 0 || item.is_null() {
            return Err(E_INVALIDARG);
        }
        let table = unsafe { &**item.cast::<*const ShellItem>() };
        let mut value = null_mut();
        let hr = unsafe { (table.get_display_name)(item, SIGDN_FILESYSPATH, &mut value) };
        unsafe { (table.base.Release)(item) };
        if hr < 0 || value.is_null() {
            return Err(E_INVALIDARG);
        }
        let mut len = 0;
        while len < 32767 && unsafe { *value.add(len) } != 0 {
            len += 1;
        }
        let name = OsString::from_wide(unsafe { std::slice::from_raw_parts(value, len) });
        unsafe { CoTaskMemFree(value.cast()) };
        if len == 32767 {
            return Err(E_INVALIDARG);
        }
        let path = PathBuf::from(name);
        if !path.is_absolute() {
            return Err(E_INVALIDARG);
        }
        if require_archive
            && (path.is_dir() || archive_stem(&path).is_none())
        {
            return Err(E_INVALIDARG);
        }
        paths.push(path);
    }
    Ok(paths)
}

pub fn archive_stem(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    [".7z.001", ".tar.zst", ".zip.001", ".zip", ".rar", ".7z", ".tar", ".gz", ".xz", ".lz4"]
        .iter()
        .find_map(|suffix| {
            let pos = name.len().checked_sub(suffix.len())?;
            let ext = name.get(pos..)?;
            (pos > 0 && ext.eq_ignore_ascii_case(suffix)).then(|| name[..pos].to_owned())
        })
}

pub fn title(stem: &str) -> String {
    let mut label = stem.chars().take(55).collect::<String>();
    if label.len() < stem.len() {
        label.push('…')
    }
    format!("Extract to “{}”", label.replace('&', "&&"))
}

/// Locate the COM DLL itself, never the host EXE, working directory or PATH.
pub fn module() -> Result<PathBuf> {
    let mut handle = null_mut();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: this DLL cannot be unloaded while a COM client holds a reference.
    // The flags request a borrowed handle using an address within this image.
    if unsafe { GetModuleHandleExW(flags, module as *const () as *const u16, &mut handle) } == 0 {
        return Err(E_FAIL);
    }
    let mut buf = vec![0u16; 260];
    loop {
        let count =
            unsafe { GetModuleFileNameW(handle, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if count == 0 {
            return Err(E_FAIL);
        }
        if count < buf.len() {
            return Ok(OsString::from_wide(&buf[..count]).into());
        }
        if buf.len() >= 32768 {
            return Err(E_FAIL);
        }
        buf.resize(32768, 0);
    }
}

pub unsafe fn duplicate(value: &OsStr, out: *mut PWSTR) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let wide: Vec<_> = value.encode_wide().chain([0]).collect();
    // SHStrDupW transfers a CoTaskMemFree-compatible string to Explorer.
    unsafe { SHStrDupW(wide.as_ptr(), out) }
}

pub fn launch_many(verb: &str, paths: &[PathBuf]) -> Result<()> {
    let exe = module()?.with_file_name("rove-desktop.exe");
    let home = exe.parent().ok_or(E_FAIL)?;
    let mut command = Command::new(&exe);
    command.current_dir(home).arg(verb);
    for path in paths {
        command.arg(path);
    }
    command.spawn().map(drop).map_err(|_| E_FAIL)
}

#[test]
fn compound_extensions() {
    assert_eq!(
        archive_stem(Path::new("A.目.TAR.Zst")).as_deref(),
        Some("A.目")
    );
    assert_eq!(archive_stem(Path::new("A.目.7Z")).as_deref(), Some("A.目"));
    assert_eq!(archive_stem(Path::new("zip")), None);
    assert_eq!(archive_stem(Path::new("test.zip.exe")), None);
    assert_eq!(archive_stem(Path::new("ø文件")), None);
    assert_eq!(title("a&b"), "Extract to “a&&b”");
}
