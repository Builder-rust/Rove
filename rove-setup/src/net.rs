//! Lightweight streaming HTTPS downloader using native Windows WinHTTP.
//!
//! Preserves Windows certificate validation, supports bounded retries,
//! `Range` resume for interrupted downloads, disk-space checks, and streaming
//! SHA-256 verification without buffering the package in memory.

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
#[cfg(not(feature = "offline"))]
const WINHTTP_QUERY_CONTENT_LENGTH: u32 = 5;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(
        pszagentw: *const u16,
        dwaccesstype: u32,
        pszproxyw: *const u16,
        pszproxybypassw: *const u16,
        dwflags: u32,
    ) -> *mut c_void;
    fn WinHttpSetTimeouts(
        hinternet: *mut c_void,
        nresolvetimeout: i32,
        nconnecttimeout: i32,
        nsendtimeout: i32,
        nreceivetimeout: i32,
    ) -> i32;
    fn WinHttpConnect(
        hsess: *mut c_void,
        pswzservername: *const u16,
        nserverport: u16,
        dwreserved: u32,
    ) -> *mut c_void;
    fn WinHttpOpenRequest(
        hconnect: *mut c_void,
        pwszverb: *const u16,
        pwszobjectname: *const u16,
        pwszversion: *const u16,
        pwszreferrer: *const u16,
        ppwszaccepttypes: *const *const u16,
        dwflags: u32,
    ) -> *mut c_void;
    #[cfg(not(feature = "offline"))]
    fn WinHttpAddRequestHeaders(
        hrequest: *mut c_void,
        lpszheaders: *const u16,
        dwheaderslength: u32,
        dwmodifiers: u32,
    ) -> i32;
    fn WinHttpSendRequest(
        hrequest: *mut c_void,
        lpszheaders: *const u16,
        dwheaderslength: u32,
        lpoptional: *mut c_void,
        dwoptionallength: u32,
        dwtotallength: u32,
        dwcontext: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(hrequest: *mut c_void, lpreserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        hrequest: *mut c_void,
        dwinfolevel: u32,
        pwszname: *const u16,
        lpbuffer: *mut c_void,
        lpdwbufferlength: *mut u32,
        lpdwindex: *mut u32,
    ) -> i32;
    fn WinHttpReadData(
        hrequest: *mut c_void,
        lpbuffer: *mut c_void,
        dwnumberofbytestoread: u32,
        lpdwnumberofbytesread: *mut u32,
    ) -> i32;
    fn WinHttpCloseHandle(hinternet: *mut c_void) -> i32;
}

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn check_free_space(dir: &Path, required_bytes: u64) -> Result<()> {
    let probe = if dir.exists() {
        dir.to_path_buf()
    } else {
        dir.ancestors()
            .find(|a| a.exists())
            .unwrap_or_else(|| Path::new("C:\\"))
            .to_path_buf()
    };
    let w = wide(&probe.to_string_lossy());
    let mut free_avail: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            w.as_ptr(),
            &mut free_avail,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    ensure!(
        ok != 0,
        "Could not query free disk space for {}",
        probe.display()
    );
    ensure!(
        free_avail >= required_bytes,
        "Insufficient disk space: {} MiB free, {} MiB required",
        free_avail >> 20,
        (required_bytes >> 20).max(1)
    );
    Ok(())
}

fn parse_https_url(url: &str) -> Result<(String, u16, String)> {
    let rest = url
        .strip_prefix("https://")
        .context("Only HTTPS URLs are permitted")?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    ensure!(!host_port.is_empty(), "Missing hostname in URL");
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() => (h.to_owned(), p.parse::<u16>().context("Invalid port")?),
        _ => (host_port.to_owned(), 443),
    };
    Ok((host, port, path.to_owned()))
}

fn query_u32(req: *mut c_void, level: u32) -> Option<u32> {
    let mut val: u32 = 0;
    let mut len = std::mem::size_of::<u32>() as u32;
    let mut idx: u32 = 0;
    let ok = unsafe {
        WinHttpQueryHeaders(
            req,
            level | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut val as *mut u32).cast(),
            &mut len,
            &mut idx,
        )
    };
    if ok != 0 {
        return Some(val);
    }
    let _ = std::io::Error::last_os_error();
    None
}

pub fn fetch_text(url: &str, cancel: &AtomicBool) -> Result<String> {
    let (host, port, path) = parse_https_url(url)?;
    let mut last_err = None;
    for attempt in 0..3 {
        ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
        match fetch_text_once(&host, port, &path, cancel) {
            Ok(text) => return Ok(text),
            Err(e) => {
                last_err = Some(e);
                if attempt < 2 {
                    thread::sleep(Duration::from_millis(400 * (1 << attempt)));
                }
            }
        }
    }
    Err(last_err.unwrap())
}

fn fetch_text_once(host: &str, port: u16, path: &str, cancel: &AtomicBool) -> Result<String> {
    let agent = wide("RoveSetup/0.1");
    let sess = Handle(unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    });
    ensure!(
        !sess.0.is_null(),
        "WinHttpOpen failed: {}",
        std::io::Error::last_os_error()
    );
    unsafe { WinHttpSetTimeouts(sess.0, 10_000, 10_000, 15_000, 20_000) };

    let whost = wide(host);
    let conn = Handle(unsafe { WinHttpConnect(sess.0, whost.as_ptr(), port, 0) });
    ensure!(
        !conn.0.is_null(),
        "WinHttpConnect failed: {}",
        std::io::Error::last_os_error()
    );

    let verb = wide("GET");
    let wpath = wide(path);
    let req = Handle(unsafe {
        WinHttpOpenRequest(
            conn.0,
            verb.as_ptr(),
            wpath.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    });
    ensure!(
        !req.0.is_null(),
        "WinHttpOpenRequest failed: {}",
        std::io::Error::last_os_error()
    );
    ensure!(
        unsafe { WinHttpSendRequest(req.0, std::ptr::null(), 0, std::ptr::null_mut(), 0, 0, 0) }
            != 0,
        "HTTPS request failed: {}",
        std::io::Error::last_os_error()
    );
    ensure!(
        unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) } != 0,
        "HTTPS response failed: {}",
        std::io::Error::last_os_error()
    );
    let status = query_u32(req.0, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
    ensure!(status == 200, "Unexpected HTTP status {status}");

    let mut out = Vec::new();
    let mut buf = [0u8; 16384];
    loop {
        ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
        let mut read: u32 = 0;
        let ok =
            unsafe { WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read) };
        ensure!(
            ok != 0,
            "WinHttpReadData failed: {}",
            std::io::Error::last_os_error()
        );
        if read == 0 {
            break;
        }
        ensure!(
            out.len() + read as usize <= 1 << 20,
            "Manifest exceeds 1 MiB limit"
        );
        out.extend_from_slice(&buf[..read as usize]);
    }
    String::from_utf8(out).context("Manifest is not valid UTF-8")
}

/// Stream-download an HTTPS package to `dest`, supporting resume, progress,
/// cancellation, expected content-length, and SHA-256 verification.
#[cfg(not(feature = "offline"))]
pub fn download_verified(
    url: &str,
    dest: &Path,
    expected_size: Option<u64>,
    expected_sha256: &str,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<()> {
    let (host, port, path) = parse_https_url(url)?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if let Some(sz) = expected_size {
        check_free_space(
            dest.parent().unwrap_or(Path::new(".")),
            sz.saturating_mul(2),
        )?;
    }

    let mut last_err = None;
    for attempt in 0..3 {
        ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
        match download_once(
            &host,
            port,
            &path,
            dest,
            expected_size,
            cancel,
            &mut on_progress,
        ) {
            Ok(()) => {
                verify_file_sha256(dest, expected_sha256)?;
                return Ok(());
            }
            Err(e) => {
                last_err = Some(e);
                if attempt < 2 {
                    thread::sleep(Duration::from_millis(500 * (1 << attempt)));
                }
            }
        }
    }
    Err(last_err.unwrap())
}

#[cfg(not(feature = "offline"))]
fn download_once(
    host: &str,
    port: u16,
    path: &str,
    dest: &Path,
    expected_size: Option<u64>,
    cancel: &AtomicBool,
    on_progress: &mut impl FnMut(u64, Option<u64>),
) -> Result<()> {
    let existing = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    if let Some(exp) = expected_size
        && existing == exp
    {
        on_progress(existing, Some(exp));
        return Ok(());
    }

    let agent = wide("RoveSetup/0.1");
    let sess = Handle(unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            std::ptr::null(),
            std::ptr::null(),
            0,
        )
    });
    ensure!(
        !sess.0.is_null(),
        "WinHttpOpen failed: {}",
        std::io::Error::last_os_error()
    );
    unsafe { WinHttpSetTimeouts(sess.0, 10_000, 15_000, 30_000, 30_000) };

    let whost = wide(host);
    let conn = Handle(unsafe { WinHttpConnect(sess.0, whost.as_ptr(), port, 0) });
    ensure!(!conn.0.is_null(), "WinHttpConnect failed");

    let verb = wide("GET");
    let wpath = wide(path);
    let req = Handle(unsafe {
        WinHttpOpenRequest(
            conn.0,
            verb.as_ptr(),
            wpath.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    });
    ensure!(!req.0.is_null(), "WinHttpOpenRequest failed");

    if existing > 0 {
        let hdr = wide(&format!("Range: bytes={existing}-\r\n"));
        unsafe { WinHttpAddRequestHeaders(req.0, hdr.as_ptr(), hdr.len() as u32 - 1, 0x2000_0000) };
    }

    ensure!(
        unsafe { WinHttpSendRequest(req.0, std::ptr::null(), 0, std::ptr::null_mut(), 0, 0, 0) }
            != 0,
        "Download request failed: {}",
        std::io::Error::last_os_error()
    );
    ensure!(
        unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) } != 0,
        "Download response failed: {}",
        std::io::Error::last_os_error()
    );

    let status = query_u32(req.0, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
    let (mut file, mut done, total) = if status == 206 && existing > 0 {
        let mut f = OpenOptions::new().write(true).open(dest)?;
        f.seek(SeekFrom::End(0))?;
        let rem = query_u32(req.0, WINHTTP_QUERY_CONTENT_LENGTH).map(u64::from);
        (
            f,
            existing,
            expected_size.or_else(|| rem.map(|r| r + existing)),
        )
    } else if status == 200 {
        let f = File::create(dest)?;
        let len = query_u32(req.0, WINHTTP_QUERY_CONTENT_LENGTH).map(u64::from);
        if let (Some(exp), Some(actual)) = (expected_size, len) {
            ensure!(
                exp == actual,
                "Content-Length mismatch: expected {exp}, got {actual}"
            );
        }
        (f, 0, expected_size.or(len))
    } else {
        bail!("Unexpected HTTP status {status} while downloading package");
    };

    let mut buf = [0u8; 65536];
    loop {
        ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
        let mut read: u32 = 0;
        let ok =
            unsafe { WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read) };
        ensure!(
            ok != 0,
            "Download read error: {}",
            std::io::Error::last_os_error()
        );
        if read == 0 {
            break;
        }
        file.write_all(&buf[..read as usize])?;
        done += read as u64;
        on_progress(done, total);
    }
    file.flush()?;
    if let Some(exp) = expected_size {
        ensure!(done == exp, "Truncated download: got {done} of {exp} bytes");
    }
    Ok(())
}

#[cfg(not(feature = "offline"))]
pub fn verify_file_sha256(path: &Path, expected_hex: &str) -> Result<()> {
    let expected = expected_hex.trim().to_ascii_lowercase();
    ensure!(expected.len() == 64, "Invalid SHA-256 hex digest length");
    let mut file = File::open(path).with_context(|| format!("Opening {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    ensure!(
        actual == expected,
        "Package SHA-256 verification failed (expected {expected}, got {actual})"
    );
    Ok(())
}
