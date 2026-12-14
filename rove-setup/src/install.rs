//! Core installation, verification, Windows integration, update, and
//! uninstallation logic shared by the online and offline Rove installers.

use crate::net;
use anyhow::{Context, Result, bail, ensure};
use archive_security as guard;
use std::{
    fs::{self, File},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use windows_sys::Win32::{
    Foundation::MAX_PATH,
    System::{
        Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_SZ, RegCloseKey,
            RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
        },
        SystemInformation::{
            GetNativeSystemInfo, GetVersionExW, OSVERSIONINFOW, PROCESSOR_ARCHITECTURE_AMD64,
            SYSTEM_INFO,
        },
    },
    UI::Shell::SHGetSpecialFolderPathW,
};
use zip::ZipArchive;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_MANIFEST_URL: &str =
    "https://github.com/rove-archiver/rove/releases/latest/download/rove-manifest.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseManifest {
    pub version: String,
    pub arch: String,
    pub min_windows: String,
    pub package_url: String,
    pub package_sha256: String,
    pub package_size: u64,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn check_system_requirements() -> Result<()> {
    let mut info: SYSTEM_INFO = unsafe { std::mem::zeroed() };
    unsafe { GetNativeSystemInfo(&mut info) };
    let arch = unsafe { info.Anonymous.Anonymous.wProcessorArchitecture };
    ensure!(
        arch == PROCESSOR_ARCHITECTURE_AMD64,
        "Rove requires 64-bit Windows (x64)."
    );

    let mut os: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    os.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
    if unsafe { GetVersionExW(&mut os) } != 0 {
        ensure!(
            os.dwMajorVersion >= 10,
            "Rove requires Windows 10 or Windows 11."
        );
    }
    Ok(())
}

pub fn default_install_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("Programs").join("Rove");
    }
    PathBuf::from(r"C:\Program Files\Rove")
}

pub fn app_data_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("Rove");
    }
    default_install_dir()
}

fn special_folder(csidl: i32) -> Option<PathBuf> {
    let mut buf = [0u16; MAX_PATH as usize];
    let ok = unsafe { SHGetSpecialFolderPathW(std::ptr::null_mut(), buf.as_mut_ptr(), csidl, 0) };
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

/// Parse a simple flat JSON manifest without pulling in serde_json.
pub fn parse_manifest(json: &str) -> Result<ReleaseManifest> {
    fn extract_str(src: &str, key: &str) -> Result<String> {
        let pat = format!("\"{key}\"");
        let pos = src
            .find(&pat)
            .with_context(|| format!("Missing manifest key {key}"))?;
        let rest = src[pos + pat.len()..].trim_start();
        let rest = rest.strip_prefix(':').context("Expected ':'")?.trim_start();
        let rest = rest.strip_prefix('"').context("Expected string value")?;
        let end = rest.find('"').context("Unterminated string")?;
        Ok(rest[..end].to_owned())
    }
    fn extract_u64(src: &str, key: &str) -> Result<u64> {
        let pat = format!("\"{key}\"");
        let pos = src
            .find(&pat)
            .with_context(|| format!("Missing manifest key {key}"))?;
        let rest = src[pos + pat.len()..].trim_start();
        let rest = rest.strip_prefix(':').context("Expected ':'")?.trim_start();
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits
            .parse::<u64>()
            .with_context(|| format!("Invalid integer for {key}"))
    }

    let manifest = ReleaseManifest {
        version: extract_str(json, "version")?,
        arch: extract_str(json, "arch")?,
        min_windows: extract_str(json, "min_windows")?,
        package_url: extract_str(json, "package_url")?,
        package_sha256: extract_str(json, "package_sha256")?,
        package_size: extract_u64(json, "package_size")?,
    };
    ensure!(
        manifest.arch == "x64",
        "Unsupported manifest arch: {}",
        manifest.arch
    );
    ensure!(
        manifest.package_url.starts_with("https://"),
        "Manifest package_url must use HTTPS"
    );
    ensure!(
        manifest.package_sha256.len() == 64,
        "Invalid manifest SHA-256"
    );
    Ok(manifest)
}

/// Compare semantic versions (e.g. `0.1.0-beta.1` < `0.1.0` < `0.2.0`).
pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    fn parse(v: &str) -> ((u64, u64, u64), Option<String>) {
        let v = v.trim().strip_prefix('v').unwrap_or(v.trim());
        let (core, pre) = match v.split_once('-') {
            Some((c, p)) => (c, Some(p.to_owned())),
            None => (v, None),
        };
        let mut parts = core.split('.').map(|s| s.parse::<u64>().unwrap_or(0));
        let maj = parts.next().unwrap_or(0);
        let min = parts.next().unwrap_or(0);
        let pat = parts.next().unwrap_or(0);
        ((maj, min, pat), pre)
    }
    let (c_core, c_pre) = parse(candidate);
    let (u_core, u_pre) = parse(current);
    if c_core != u_core {
        return c_core > u_core;
    }
    match (c_pre, u_pre) {
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(a), Some(b)) => a > b,
        (None, None) => false,
    }
}

pub fn installed_version() -> Option<String> {
    let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Rove");
    let mut hkey: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ, &mut hkey) } != 0 {
        return None;
    }
    let name = wide("DisplayVersion");
    let mut ty: u32 = 0;
    let mut buf = [0u16; 128];
    let mut bytes = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegQueryValueExW(
            hkey,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut ty,
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    unsafe { RegCloseKey(hkey) };
    if rc != 0 || ty != REG_SZ || bytes < 2 {
        return None;
    }
    let chars = (bytes as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..chars]))
}

pub fn extract_zip_safe<R: Read + Seek>(
    reader: R,
    dest_dir: &Path,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(usize, usize),
) -> Result<()> {
    guard::ancestors(dest_dir)?;
    let parent = dest_dir.parent().unwrap_or(dest_dir);
    let staging = parent.join(format!(".rove-stage-{}", std::process::id()));
    if staging.exists() {
        fs::remove_dir_all(&staging).ok();
    }
    fs::create_dir_all(&staging)?;

    let res = (|| -> Result<()> {
        let mut archive = ZipArchive::new(reader).context("Invalid runtime ZIP package")?;
        let total = archive.len();
        ensure!(
            total > 0 && total <= 512,
            "Unexpected runtime package entry count: {total}"
        );
        let mut total_unpacked: u64 = 0;

        for i in 0..total {
            ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
            let mut entry = archive.by_index(i)?;
            let entry_name = entry.name()?.into_owned();
            let rel = guard::safe(&entry_name)?;
            let out_path = staging.join(&rel);
            if entry.is_dir() {
                fs::create_dir_all(&out_path)?;
            } else {
                if let Some(p) = out_path.parent() {
                    fs::create_dir_all(p)?;
                }
                let mut out = File::options()
                    .write(true)
                    .create_new(true)
                    .open(&out_path)?;
                let mut buf = [0u8; 65536];
                loop {
                    ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
                    let n = entry.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    total_unpacked = total_unpacked
                        .checked_add(n as u64)
                        .context("Unpacked size overflow")?;
                    ensure!(
                        total_unpacked <= 128 << 20,
                        "Runtime package exceeds 128 MiB cap"
                    );
                    out.write_all(&buf[..n])?;
                }
            }
            on_progress(i + 1, total);
        }

        fs::create_dir_all(dest_dir)?;
        for entry in fs::read_dir(&staging)? {
            let entry = entry?;
            let target = dest_dir.join(entry.file_name());
            if target.exists() {
                if target.is_dir() {
                    fs::remove_dir_all(&target)?;
                } else {
                    fs::remove_file(&target)?;
                }
            }
            fs::rename(entry.path(), &target)?;
        }
        Ok(())
    })();

    if staging.exists() {
        fs::remove_dir_all(&staging).ok();
    }
    res
}

#[cfg(not(feature = "offline"))]
pub fn install_from_package(
    package_path: &Path,
    install_dir: &Path,
    desktop_shortcut: bool,
    explorer_integration: bool,
    no_register: bool,
    cancel: &AtomicBool,
    on_progress: impl FnMut(usize, usize),
) -> Result<()> {
    let file = File::open(package_path).context("Opening runtime package")?;
    install_from_reader(
        file,
        install_dir,
        desktop_shortcut,
        explorer_integration,
        no_register,
        cancel,
        on_progress,
    )
}

pub fn install_from_reader<R: Read + Seek>(
    reader: R,
    install_dir: &Path,
    desktop_shortcut: bool,
    explorer_integration: bool,
    no_register: bool,
    cancel: &AtomicBool,
    on_progress: impl FnMut(usize, usize),
) -> Result<()> {
    check_system_requirements()?;
    net::check_free_space(install_dir, 64 << 20)?;
    extract_zip_safe(reader, install_dir, cancel, on_progress)?;

    let desktop_exe = install_dir.join("rove-desktop.exe");
    let cli_exe = install_dir.join("rove.exe");
    ensure!(
        desktop_exe.is_file() && cli_exe.is_file(),
        "Runtime executables missing after extraction"
    );

    // Copy installer as uninstall.exe if not already running from uninstall.exe
    let self_exe = std::env::current_exe()?;
    let uninstall_exe = install_dir.join("uninstall.exe");
    if self_exe != uninstall_exe {
        fs::copy(&self_exe, &uninstall_exe).context("Installing uninstaller")?;
    }

    if !no_register {
        // Create Start Menu shortcut
        if let Some(programs) = special_folder(0x0002 /* CSIDL_PROGRAMS */) {
            let lnk = programs.join("Rove.lnk");
            create_shortcut(&lnk, &desktop_exe, install_dir, "Rove Archive Manager")?;
        }
        // Optional Desktop shortcut
        if desktop_shortcut
            && let Some(desktop) = special_folder(0x0010 /* CSIDL_DESKTOPDIRECTORY */)
        {
            let lnk = desktop.join("Rove.lnk");
            create_shortcut(&lnk, &desktop_exe, install_dir, "Rove Archive Manager")?;
        }

        register_uninstaller(install_dir, &desktop_exe, &uninstall_exe)?;
        if explorer_integration {
            register_explorer_integration(&desktop_exe, &cli_exe)?;
        }
    }
    Ok(())
}

fn reg_set_sz(subkey: &str, name: &str, value: &str) -> Result<()> {
    let sub = wide(subkey);
    let mut hkey: HKEY = std::ptr::null_mut();
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            0,
            std::ptr::null_mut(),
            0,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    ensure!(rc == 0, "RegCreateKeyExW failed for {subkey}: {rc}");
    let wname = wide(name);
    let wval = wide(value);
    let rc2 = unsafe {
        RegSetValueExW(
            hkey,
            wname.as_ptr(),
            0,
            REG_SZ,
            wval.as_ptr().cast(),
            (wval.len() * 2) as u32,
        )
    };
    unsafe { RegCloseKey(hkey) };
    ensure!(
        rc2 == 0,
        "RegSetValueExW failed for {subkey}\\{name}: {rc2}"
    );
    Ok(())
}

fn reg_set_dword(subkey: &str, name: &str, value: u32) -> Result<()> {
    let sub = wide(subkey);
    let mut hkey: HKEY = std::ptr::null_mut();
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            0,
            std::ptr::null_mut(),
            0,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    ensure!(rc == 0, "RegCreateKeyExW failed for {subkey}: {rc}");
    let wname = wide(name);
    let rc2 = unsafe {
        RegSetValueExW(
            hkey,
            wname.as_ptr(),
            0,
            REG_DWORD,
            (&value as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    unsafe { RegCloseKey(hkey) };
    ensure!(rc2 == 0, "RegSetValueExW failed: {rc2}");
    Ok(())
}

fn reg_delete_tree(subkey: &str) {
    let sub = wide(subkey);
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, sub.as_ptr());
    }
}

fn register_uninstaller(
    install_dir: &Path,
    desktop_exe: &Path,
    uninstall_exe: &Path,
) -> Result<()> {
    let key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Rove";
    reg_set_sz(key, "DisplayName", "Rove")?;
    reg_set_sz(key, "DisplayVersion", APP_VERSION)?;
    reg_set_sz(key, "Publisher", "Rove Contributors")?;
    reg_set_sz(
        key,
        "DisplayIcon",
        &format!("\"{}\",0", desktop_exe.display()),
    )?;
    reg_set_sz(key, "InstallLocation", &install_dir.to_string_lossy())?;
    reg_set_sz(
        key,
        "UninstallString",
        &format!("\"{}\" --uninstall", uninstall_exe.display()),
    )?;
    reg_set_dword(key, "NoModify", 1)?;
    reg_set_dword(key, "NoRepair", 1)?;
    reg_set_dword(key, "EstimatedSize", 11000)?;
    Ok(())
}

fn register_explorer_integration(desktop_exe: &Path, cli_exe: &Path) -> Result<()> {
    let d = desktop_exe.display();
    let c = cli_exe.display();
    let app_key = r"Software\Classes\Applications\rove-desktop.exe";
    reg_set_sz(app_key, "FriendlyAppName", "Rove")?;
    reg_set_sz(
        &format!(r"{app_key}\DefaultIcon"),
        "",
        &format!("\"{d}\",0"),
    )?;
    reg_set_sz(
        &format!(r"{app_key}\shell\open\command"),
        "",
        &format!("\"{d}\" \"%1\""),
    )?;

    for ext in [".zip", ".7z", ".rar", ".tar", ".gz", ".xz", ".lz4"] {
        reg_set_sz(
            &format!(r"Software\Classes\{ext}\OpenWithProgids"),
            "Rove.Archive",
            "",
        )?;
    }
    reg_set_sz(r"Software\Classes\Rove.Archive", "", "Rove Archive")?;
    reg_set_sz(
        r"Software\Classes\Rove.Archive\DefaultIcon",
        "",
        &format!("\"{d}\",0"),
    )?;
    reg_set_sz(
        r"Software\Classes\Rove.Archive\shell\open\command",
        "",
        &format!("\"{d}\" \"%1\""),
    )?;

    // Classic Explorer submenu (does not alter user's default archive handler)
    for root in [
        r"Software\Classes\*\shell\Rove",
        r"Software\Classes\Directory\shell\Rove",
    ] {
        reg_set_sz(root, "MUIVerb", "Rove")?;
        reg_set_sz(root, "Icon", &format!("\"{d}\",0"))?;
        reg_set_sz(root, "SubCommands", "")?;
        reg_set_sz(&format!(r"{root}\shell\01open"), "MUIVerb", "Open in Rove")?;
        reg_set_sz(
            &format!(r"{root}\shell\01open\command"),
            "",
            &format!("\"{d}\" \"%1\""),
        )?;
        reg_set_sz(
            &format!(r"{root}\shell\02create"),
            "MUIVerb",
            "Add to archive...",
        )?;
        reg_set_sz(
            &format!(r"{root}\shell\02create\command"),
            "",
            &format!("\"{c}\" create \"%1.zip\" \"%1\""),
        )?;
    }
    Ok(())
}

pub fn uninstall(install_dir: &Path, remove_user_data: bool) -> Result<()> {
    if let Some(programs) = special_folder(0x0002) {
        let lnk = programs.join("Rove.lnk");
        if lnk.exists() {
            fs::remove_file(&lnk).ok();
        }
    }
    if let Some(desktop) = special_folder(0x0010) {
        let lnk = desktop.join("Rove.lnk");
        if lnk.exists() {
            fs::remove_file(&lnk).ok();
        }
    }

    reg_delete_tree(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Rove");
    reg_delete_tree(r"Software\Classes\Applications\rove-desktop.exe");
    reg_delete_tree(r"Software\Classes\Rove.Archive");
    reg_delete_tree(r"Software\Classes\*\shell\Rove");
    reg_delete_tree(r"Software\Classes\Directory\shell\Rove");

    if install_dir.exists() {
        for entry in fs::read_dir(install_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.file_name().is_some_and(|n| n == "uninstall.exe") {
                continue;
            }
            if path.is_dir() {
                fs::remove_dir_all(&path).ok();
            } else {
                fs::remove_file(&path).ok();
            }
        }
        // Schedule self-deletion of uninstall.exe + empty folder if running from it
        let self_exe = std::env::current_exe().ok();
        let uninstall_exe = install_dir.join("uninstall.exe");
        if self_exe.as_deref() == Some(uninstall_exe.as_path()) {
            let _ = std::process::Command::new("cmd")
                .args([
                    "/C",
                    "ping 127.0.0.1 -n 2 > nul & del /f /q",
                    &uninstall_exe.to_string_lossy(),
                    "& rmdir",
                    &install_dir.to_string_lossy(),
                ])
                .spawn();
        } else {
            fs::remove_dir_all(install_dir).ok();
        }
    }

    if remove_user_data {
        let data = app_data_dir();
        if data.exists() {
            fs::remove_dir_all(&data).ok();
        }
    }
    Ok(())
}

// Minimal COM IShellLinkW + IPersistFile shortcut creation without extra crates.
fn create_shortcut(lnk_path: &Path, target: &Path, work_dir: &Path, desc: &str) -> Result<()> {
    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }
    const CLSID_SHELL_LINK: Guid = Guid {
        data1: 0x00021401,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_ISHELL_LINK_W: Guid = Guid {
        data1: 0x000214F9,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IPERSIST_FILE: Guid = Guid {
        data1: 0x0000010B,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    #[repr(C)]
    struct UnknownVtbl {
        query_interface: unsafe extern "system" fn(
            *mut std::ffi::c_void,
            *const Guid,
            *mut *mut std::ffi::c_void,
        ) -> i32,
        add_ref: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
        release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32,
    }

    #[repr(C)]
    struct ShellLinkWVtbl {
        base: UnknownVtbl,
        _get_path: usize,
        _get_id_list: usize,
        _set_id_list: usize,
        set_description: unsafe extern "system" fn(*mut std::ffi::c_void, *const u16) -> i32,
        _get_working_dir: usize,
        set_working_directory: unsafe extern "system" fn(*mut std::ffi::c_void, *const u16) -> i32,
        _get_args: usize,
        _set_args: usize,
        _get_hotkey: usize,
        _set_hotkey: usize,
        _get_show_cmd: usize,
        _set_show_cmd: usize,
        _get_icon_loc: usize,
        set_icon_location: unsafe extern "system" fn(*mut std::ffi::c_void, *const u16, i32) -> i32,
        _set_rel_path: usize,
        _resolve: usize,
        set_path: unsafe extern "system" fn(*mut std::ffi::c_void, *const u16) -> i32,
    }

    #[repr(C)]
    struct PersistFileVtbl {
        base: UnknownVtbl,
        _get_class_id: usize,
        _is_dirty: usize,
        _load: usize,
        save: unsafe extern "system" fn(*mut std::ffi::c_void, *const u16, i32) -> i32,
    }

    unsafe {
        let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut psl: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr = CoCreateInstance(
            (&CLSID_SHELL_LINK as *const Guid).cast(),
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            (&IID_ISHELL_LINK_W as *const Guid).cast(),
            &mut psl,
        );
        if hr < 0 || psl.is_null() {
            CoUninitialize();
            bail!("CoCreateInstance(IShellLinkW) failed: 0x{hr:08x}");
        }
        let vtbl = &*(*(psl as *const *const ShellLinkWVtbl));
        let wtarget = wide(&target.to_string_lossy());
        let wdir = wide(&work_dir.to_string_lossy());
        let wdesc = wide(desc);
        (vtbl.set_path)(psl, wtarget.as_ptr());
        (vtbl.set_working_directory)(psl, wdir.as_ptr());
        (vtbl.set_description)(psl, wdesc.as_ptr());
        (vtbl.set_icon_location)(psl, wtarget.as_ptr(), 0);

        let mut ppf: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr2 = (vtbl.base.query_interface)(psl, &IID_IPERSIST_FILE, &mut ppf);
        if hr2 >= 0 && !ppf.is_null() {
            let pvtbl = &*(*(ppf as *const *const PersistFileVtbl));
            let wlnk = wide(&lnk_path.to_string_lossy());
            (pvtbl.save)(ppf, wlnk.as_ptr(), 1);
            (pvtbl.base.release)(ppf);
        }
        (vtbl.base.release)(psl);
        CoUninitialize();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    #[test]
    fn manifest_and_semver_checks() {
        let raw = r#"{
          "version": "0.1.0-beta.2",
          "arch": "x64",
          "min_windows": "10.0",
          "package_url": "https://example.com/Rove-Runtime-x64.zip",
          "package_sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
          "package_size": 4480000
        }"#;
        let m = parse_manifest(raw).unwrap();
        assert_eq!(m.version, "0.1.0-beta.2");
        assert_eq!(m.package_size, 4480000);
        assert!(is_newer_version("0.1.0-beta.2", "0.1.0-beta.1"));
        assert!(is_newer_version("0.1.0", "0.1.0-beta.1"));
        assert!(!is_newer_version("0.1.0-beta.1", "0.1.0"));
    }

    #[test]
    fn zip_slip_rejected_during_extract() {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            zw.start_file("../escape.txt", SimpleFileOptions::default())
                .unwrap();
            zw.write_all(b"bad").unwrap();
            zw.finish().unwrap();
        }
        buf.set_position(0);
        let tmp = std::env::temp_dir().join(format!("rove-setup-test-{}", std::process::id()));
        let cancel = AtomicBool::new(false);
        let err = extract_zip_safe(buf, &tmp, &cancel, |_, _| {}).unwrap_err();
        assert!(err.to_string().contains("Unsafe path"));
        fs::remove_dir_all(&tmp).ok();
    }
}
