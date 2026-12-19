//! Update notification only. No release-supplied links, downloads, or execution.

use std::{
    ffi::c_void,
    ptr::null,
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;

pub(super) const RELEASE_PAGE: &str = "https://github.com/Builder-rust/Rove/releases";
const HOST: &str = "api.github.com";
const PATH: &str = "/repos/Builder-rust/Rove/releases/latest";
const MAX_BODY: usize = 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(15);

#[derive(Debug, Eq, PartialEq)]
pub(super) enum CheckResult {
    Available { version: String },
    UpToDate,
    NoStableRelease,
    Unavailable,
}

struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Option<Self> {
        (!handle.is_null()).then_some(Self(handle))
    }

    fn option(&self, option: u32, value: u32) -> bool {
        // SAFETY: Owned WinHTTP handle and initialized DWORD option value.
        unsafe { WinHttpSetOption(self.0, option, (&raw const value).cast(), 4) != 0 }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Each non-null handle is closed once. Child handles drop first.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(super) fn check(current: &str) -> CheckResult {
    match fetch() {
        Some((status, bytes)) => classify(current, status, &bytes),
        None => CheckResult::Unavailable,
    }
}

fn fetch() -> Option<(u32, Vec<u8>)> {
    let started = Instant::now();
    let agent = wide("Rove update check");
    let host = wide(HOST);
    let verb = wide("GET");
    let path = wide(PATH);
    let headers = wide("Accept: application/vnd.github+json\r\n");
    // SAFETY: Null-terminated inputs, RAII handle cleanup, and initialized,
    // size-checked output buffers. No certificate options are overridden.
    unsafe {
        // Direct HTTPS avoids proxy discovery, implicit credentials, and
        // additional requests. Proxy-only environments can report unavailable.
        let session = Handle::new(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.0, 2500, 2500, 2500, 2500) == 0
            || !session.option(WINHTTP_OPTION_CONNECT_RETRIES, 1)
        {
            return None;
        }
        let connection = Handle::new(WinHttpConnect(session.0, host.as_ptr(), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        if !request.option(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION,
        ) || !request.option(WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, 4000)
            || !request.option(WINHTTP_OPTION_MAX_RESPONSE_HEADER_SIZE, 32 * 1024)
            || WinHttpSendRequest(request.0, headers.as_ptr(), u32::MAX, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0
            || started.elapsed() >= DEADLINE
        {
            return None;
        }
        let mut status = 0u32;
        let mut length = 4u32;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut length,
            std::ptr::null_mut(),
        ) == 0
            || length != 4
        {
            return None;
        }
        if status != 200 {
            return Some((status, Vec::new()));
        }
        let mut body = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let mut read = 0u32;
            if WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut read,
            ) == 0
                || started.elapsed() >= DEADLINE
                || read as usize > chunk.len()
                || body.len() + read as usize > MAX_BODY
            {
                return None;
            }
            if read == 0 {
                return Some((status, body));
            }
            body.extend_from_slice(&chunk[..read as usize]);
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
struct Version {
    core: [u64; 3],
    prerelease: bool,
}

fn version(input: &str) -> Option<Version> {
    if input.len() > 128 {
        return None;
    }
    let input = input.strip_prefix('v').unwrap_or(input);
    let (main, build) = input
        .split_once('+')
        .map_or((input, None), |(a, b)| (a, Some(b)));
    let (core, pre) = main
        .split_once('-')
        .map_or((main, None), |(a, b)| (a, Some(b)));
    fn valid_ids(group: &str, prerelease: bool) -> bool {
        group.split('.').all(|id| {
            !id.is_empty()
                && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && (!prerelease
                    || !id.bytes().all(|b| b.is_ascii_digit())
                    || id.len() == 1
                    || !id.starts_with('0'))
        })
    }
    if pre.is_some_and(|s| !valid_ids(s, true)) || build.is_some_and(|s| !valid_ids(s, false)) {
        return None;
    }
    let mut values = core.split('.');
    let mut parts = [0u64; 3];
    for part in &mut parts {
        let digits = values.next()?;
        if digits.is_empty()
            || (digits.len() > 1 && digits.starts_with('0'))
            || !digits.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        *part = digits.parse().ok()?;
    }
    if values.next().is_some() {
        return None;
    }
    Some(Version {
        core: parts,
        prerelease: pre.is_some(),
    })
}

fn classify(current: &str, status: u32, bytes: &[u8]) -> CheckResult {
    let Some(current) = version(current) else {
        return CheckResult::Unavailable;
    };
    if status == 404 {
        return CheckResult::NoStableRelease;
    }
    if status != 200 || bytes.len() > MAX_BODY {
        return CheckResult::Unavailable;
    }
    let Ok(release) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return CheckResult::Unavailable;
    };
    if release["draft"].as_bool() != Some(false)
        || release["prerelease"].as_bool() != Some(false)
        || !release["published_at"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    {
        return CheckResult::Unavailable;
    }
    let Some(latest) = release["tag_name"].as_str().and_then(version) else {
        return CheckResult::Unavailable;
    };
    if latest.prerelease {
        return CheckResult::Unavailable;
    }
    if latest.core > current.core || (latest.core == current.core && current.prerelease) {
        let [major, minor, patch] = latest.core;
        CheckResult::Available {
            version: format!("{major}.{minor}.{patch}"),
        }
    } else {
        CheckResult::UpToDate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "tag_name": tag,
            "draft": false,
            "prerelease": false,
            "published_at": "2026-12-19T00:00:00Z",
            "html_url": "https://example.invalid/ignored"
        }))
        .unwrap()
    }

    #[test]
    fn only_newer_stable_versions_are_offered() {
        assert_eq!(
            classify("0.1.0-beta.1", 200, &release("v0.1.0")),
            CheckResult::Available {
                version: "0.1.0".into()
            }
        );
        assert_eq!(
            classify("0.1.1-beta.1", 200, &release("v0.1.0")),
            CheckResult::UpToDate
        );
        assert_eq!(
            classify("0.1.0+local", 200, &release("v0.1.0")),
            CheckResult::UpToDate
        );
        assert_eq!(
            classify("0.9.0", 200, &release("v0.10.0")),
            CheckResult::Available {
                version: "0.10.0".into()
            }
        );
    }

    #[test]
    fn malformed_tags_and_nonstable_metadata_are_unavailable() {
        for invalid in [
            "1.02.0",
            "1.2.3\n",
            "1.2.3-beta",
            "1.2.3+https://other",
            "1.2",
            "1.2.3+",
        ] {
            assert_eq!(
                classify("0.1.0", 200, &release(invalid)),
                CheckResult::Unavailable,
                "{invalid}"
            );
        }
        for key in ["draft", "prerelease"] {
            let mut item: serde_json::Value = serde_json::from_slice(&release("v1.0.0")).unwrap();
            item[key] = true.into();
            assert_eq!(
                classify("0.1.0", 200, &serde_json::to_vec(&item).unwrap()),
                CheckResult::Unavailable
            );
        }
    }

    #[test]
    fn status_and_size_distinguish_no_public_release_from_failures() {
        assert_eq!(classify("0.1.0", 404, b""), CheckResult::NoStableRelease);
        for status in [301, 302, 403, 429, 500] {
            assert_eq!(classify("0.1.0", status, b""), CheckResult::Unavailable);
        }
        assert_eq!(
            classify("0.1.0", 200, b"not JSON"),
            CheckResult::Unavailable
        );
        assert_eq!(
            classify("0.1.0", 200, &vec![0; MAX_BODY + 1]),
            CheckResult::Unavailable
        );
    }
}
