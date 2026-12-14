#![windows_subsystem = "windows"]

mod install;
mod net;

use anyhow::Result;
use std::{
    ffi::c_void,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
use windows_sys::Win32::{
    Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::DwmSetWindowAttribute,
        Gdi::{
            BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreatePen,
            CreateSolidBrush, DEFAULT_CHARSET, DeleteObject, DrawFocusRect, DrawTextW, EndPaint,
            FillRect, HBRUSH, HFONT, InvalidateRect, LineTo, MoveToEx, OUT_DEFAULT_PRECIS,
            PAINTSTRUCT, PS_SOLID, Polygon, RoundRect, SelectObject, SetBkMode, SetTextColor,
            TRANSPARENT,
        },
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{
            DRAWITEMSTRUCT, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx,
            ODS_DISABLED, ODS_FOCUS, ODS_SELECTED,
        },
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{EnableWindow, SetFocus},
        WindowsAndMessaging::{
            BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_OWNERDRAW, BS_PUSHBUTTON,
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, ES_AUTOHSCROLL,
            GWLP_USERDATA, GetClientRect, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
            GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, LoadCursorW, LoadIconW, MB_ICONERROR,
            MB_ICONINFORMATION, MB_OK, MB_YESNO, MSG, MessageBoxW, PostMessageW, PostQuitMessage,
            RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, SendMessageW, SetWindowLongPtrW,
            SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage, WM_APP, WM_CLOSE,
            WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DPICHANGED,
            WM_DRAWITEM, WM_ERASEBKGND, WM_PAINT, WM_SETFONT, WNDCLASSW, WS_CAPTION, WS_CHILD,
            WS_CLIPCHILDREN, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
        },
    },
};

const BG: u32 = 0x18181F;
const SURFACE: u32 = 0x22222C;
const BORDER: u32 = 0x34343F;
const ACCENT: u32 = 0x7C3AED;
const ACCENT_LIGHT: u32 = 0xA78BFA;
const ACCENT_DARK: u32 = 0x5B2D9C;
const TEXT: u32 = 0xF4F4F5;
const TEXT_MUTED: u32 = 0xA1A1AA;
const DISABLED_BG: u32 = 0x3E3842;

const ID_PATH_EDIT: i32 = 101;
const ID_DESKTOP_CHK: i32 = 102;
const ID_EXPLORER_CHK: i32 = 103;
const ID_CANCEL_BTN: i32 = 104;
const ID_INSTALL_BTN: i32 = 105;

const WM_APP_PROGRESS: u32 = WM_APP + 1;
const WM_APP_DONE: u32 = WM_APP + 2;

#[inline]
const fn rgb(hex: u32) -> COLORREF {
    ((hex & 0xFF) << 16) | (hex & 0x00FF00) | ((hex >> 16) & 0xFF)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn get_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; len as usize + 1];
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

#[derive(Default)]
struct CliArgs {
    uninstall: bool,
    quiet: bool,
    dir: Option<PathBuf>,
    local_package: Option<PathBuf>,
    manifest_url: Option<String>,
    desktop_shortcut: Option<bool>,
    explorer: Option<bool>,
    remove_data: bool,
    check_update: bool,
    version: bool,
    no_register: bool,
}

fn parse_args() -> CliArgs {
    let mut out = CliArgs::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--uninstall" => out.uninstall = true,
            "--quiet" => out.quiet = true,
            "--desktop-shortcut" => out.desktop_shortcut = Some(true),
            "--no-desktop-shortcut" => out.desktop_shortcut = Some(false),
            "--explorer" => out.explorer = Some(true),
            "--no-explorer" => out.explorer = Some(false),
            "--remove-data" => out.remove_data = true,
            "--check-update" => out.check_update = true,
            "--version" | "-V" => out.version = true,
            "--no-register" => out.no_register = true,
            "--dir" => out.dir = it.next().map(PathBuf::from),
            "--local-package" => out.local_package = it.next().map(PathBuf::from),
            "--manifest-url" => out.manifest_url = it.next(),
            _ => {}
        }
    }
    if std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.file_name()
                .map(|n| n.eq_ignore_ascii_case("uninstall.exe"))
        })
        .unwrap_or(false)
    {
        out.uninstall = true;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn run_install_pipeline(
    install_dir: &Path,
    desktop_shortcut: bool,
    explorer: bool,
    no_register: bool,
    local_package: Option<&PathBuf>,
    manifest_url: &str,
    cancel: &AtomicBool,
    mut on_status: impl FnMut(u32, &str),
) -> Result<()> {
    #[cfg(feature = "offline")]
    {
        let _ = (local_package, manifest_url);
        const PAYLOAD: &[u8] = include_bytes!("../../dist/runtime/Rove-Runtime-x64.zip");
        on_status(25, "Extracting offline runtime package...");
        let res = install::install_from_reader(
            std::io::Cursor::new(PAYLOAD),
            install_dir,
            desktop_shortcut,
            explorer,
            no_register,
            cancel,
            |done, total| {
                let pct = 25 + ((done * 75) / total.max(1)) as u32;
                on_status(pct, &format!("Installing files ({done}/{total})..."));
            },
        );
        on_status(100, "Installation complete.");
        return res;
    }

    #[cfg(not(feature = "offline"))]
    {
        use anyhow::Context;
        if let Some(pkg) = local_package {
            on_status(25, "Verifying local package...");
            install::install_from_package(
                pkg,
                install_dir,
                desktop_shortcut,
                explorer,
                no_register,
                cancel,
                |done, total| {
                    let pct = 25 + ((done * 75) / total.max(1)) as u32;
                    on_status(pct, &format!("Installing files ({done}/{total})..."));
                },
            )?;
            on_status(100, "Installation complete.");
            return Ok(());
        }

        on_status(5, "Checking release metadata...");
        let manifest_text =
            net::fetch_text(manifest_url, cancel).context("Could not download release manifest")?;
        let manifest = install::parse_manifest(&manifest_text)?;
        if let Some(current) = install::installed_version()
            && !install::is_newer_version(&manifest.version, &current)
            && manifest.version != current
        {
            anyhow::bail!(
                "Refusing downgrade from installed {current} to {}",
                manifest.version
            );
        }

        let pkg_path = install::app_data_dir()
            .join("cache")
            .join(format!("Rove-Runtime-{}.zip", manifest.version));
        on_status(10, "Downloading Rove runtime...");
        net::download_verified(
            &manifest.package_url,
            &pkg_path,
            Some(manifest.package_size),
            &manifest.package_sha256,
            cancel,
            |done, total| {
                let pct = match total {
                    Some(t) if t > 0 => 10 + ((done * 60) / t) as u32,
                    _ => 30,
                };
                on_status(
                    pct.min(70),
                    &format!("Downloading {:.2} MiB...", done as f64 / 1_048_576.0),
                );
            },
        )?;

        on_status(72, "Extracting and registering Rove...");
        install::install_from_package(
            &pkg_path,
            install_dir,
            desktop_shortcut,
            explorer,
            no_register,
            cancel,
            |done, total| {
                let pct = 72 + ((done * 28) / total.max(1)) as u32;
                on_status(pct, &format!("Installing files ({done}/{total})..."));
            },
        )?;
        on_status(100, "Installation complete.");
        Ok(())
    }
}

struct UiState {
    dpi: i32,
    bg_brush: HBRUSH,
    surface_brush: HBRUSH,
    title_font: HFONT,
    sub_font: HFONT,
    body_font: HFONT,
    btn_font: HFONT,
    edit: HWND,
    chk_desktop: HWND,
    chk_explorer: HWND,
    btn_cancel: HWND,
    btn_install: HWND,
    progress_pct: u32,
    installing: bool,
    finished: bool,
    status_text: String,
    cancel: Arc<AtomicBool>,
    install_dir: PathBuf,
    local_package: Option<PathBuf>,
    manifest_url: String,
}

impl UiState {
    fn px(&self, v: i32) -> i32 {
        (v * self.dpi + 48) / 96
    }
}

impl Drop for UiState {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.bg_brush);
            DeleteObject(self.surface_brush);
            DeleteObject(self.title_font);
            DeleteObject(self.sub_font);
            DeleteObject(self.body_font);
            DeleteObject(self.btn_font);
        }
    }
}

fn make_font(dpi: i32, size: i32, weight: i32) -> HFONT {
    let h = -((size * dpi + 48) / 96);
    let face = wide("Segoe UI");
    unsafe {
        CreateFontW(
            h,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            OUT_DEFAULT_PRECIS.into(),
            CLIP_DEFAULT_PRECIS.into(),
            CLEARTYPE_QUALITY.into(),
            0,
            face.as_ptr(),
        )
    }
}

unsafe fn layout_controls(hwnd: HWND, s: &UiState) {
    let p = |v| s.px(v);
    unsafe {
        SetWindowPos(
            s.edit,
            null_mut(),
            p(24),
            p(118),
            p(432),
            p(28),
            0x0004 | 0x0010,
        );
        SetWindowPos(
            s.chk_desktop,
            null_mut(),
            p(24),
            p(164),
            p(260),
            p(22),
            0x0004 | 0x0010,
        );
        SetWindowPos(
            s.chk_explorer,
            null_mut(),
            p(24),
            p(192),
            p(280),
            p(22),
            0x0004 | 0x0010,
        );
        SetWindowPos(
            s.btn_cancel,
            null_mut(),
            p(264),
            p(266),
            p(92),
            p(32),
            0x0004 | 0x0010,
        );
        SetWindowPos(
            s.btn_install,
            null_mut(),
            p(364),
            p(266),
            p(92),
            p(32),
            0x0004 | 0x0010,
        );
        for h in [
            s.edit,
            s.chk_desktop,
            s.chk_explorer,
            s.btn_cancel,
            s.btn_install,
        ] {
            SendMessageW(h, WM_SETFONT, s.body_font as usize, 1);
        }
        SendMessageW(s.btn_install, WM_SETFONT, s.btn_font as usize, 1);
        InvalidateRect(hwnd, null(), 1);
    }
}

unsafe fn draw_logo(dc: windows_sys::Win32::Graphics::Gdi::HDC, x: i32, y: i32, size: i32) {
    // Stylized purple Rove 'R' mark matching assets/Rove.svg & mockup
    let brush = unsafe { CreateSolidBrush(rgb(ACCENT_LIGHT)) };
    let pen = unsafe { CreatePen(PS_SOLID, 1, rgb(ACCENT_LIGHT)) };
    let old_b = unsafe { SelectObject(dc, brush) };
    let old_p = unsafe { SelectObject(dc, pen) };
    let s = |v: i32| x + (v * size) / 48;
    let t = |v: i32| y + (v * size) / 48;
    let pts = [
        POINT { x: s(6), y: t(4) },
        POINT { x: s(28), y: t(4) },
        POINT { x: s(40), y: t(14) },
        POINT { x: s(40), y: t(22) },
        POINT { x: s(28), y: t(30) },
        POINT { x: s(41), y: t(44) },
        POINT { x: s(30), y: t(44) },
        POINT { x: s(18), y: t(30) },
        POINT { x: s(15), y: t(30) },
        POINT { x: s(15), y: t(44) },
        POINT { x: s(6), y: t(44) },
    ];
    unsafe { Polygon(dc, pts.as_ptr(), pts.len() as i32) };

    let hole = unsafe { CreateSolidBrush(rgb(BG)) };
    let hpen = unsafe { CreatePen(PS_SOLID, 1, rgb(BG)) };
    unsafe {
        SelectObject(dc, hole);
        SelectObject(dc, hpen);
    }
    let hpts = [
        POINT { x: s(15), y: t(12) },
        POINT { x: s(26), y: t(12) },
        POINT { x: s(31), y: t(16) },
        POINT { x: s(31), y: t(19) },
        POINT { x: s(26), y: t(22) },
        POINT { x: s(15), y: t(22) },
    ];
    unsafe {
        Polygon(dc, hpts.as_ptr(), hpts.len() as i32);
        SelectObject(dc, old_b);
        SelectObject(dc, old_p);
        DeleteObject(brush);
        DeleteObject(pen);
        DeleteObject(hole);
        DeleteObject(hpen);
    }
}

unsafe fn draw_owner_item(dis: &DRAWITEMSTRUCT, s: &UiState) {
    let dc = dis.hDC;
    let rc = dis.rcItem;
    let id = dis.CtlID as i32;
    let disabled = (dis.itemState & ODS_DISABLED) != 0;
    let pressed = (dis.itemState & ODS_SELECTED) != 0;

    if id == ID_DESKTOP_CHK || id == ID_EXPLORER_CHK {
        unsafe { FillRect(dc, &rc, s.bg_brush) };
        let checked = unsafe { SendMessageW(dis.hwndItem, BM_GETCHECK, 0, 0) } == 1;
        let box_sz = s.px(16);
        let top = rc.top + ((rc.bottom - rc.top - box_sz) / 2);
        let box_rc = RECT {
            left: rc.left,
            top,
            right: rc.left + box_sz,
            bottom: top + box_sz,
        };
        let fill_color = if checked { ACCENT } else { SURFACE };
        let border_color = if checked { ACCENT } else { BORDER };
        let b = unsafe { CreateSolidBrush(rgb(fill_color)) };
        let p = unsafe { CreatePen(PS_SOLID, 1, rgb(border_color)) };
        unsafe {
            let ob = SelectObject(dc, b);
            let op = SelectObject(dc, p);
            RoundRect(
                dc,
                box_rc.left,
                box_rc.top,
                box_rc.right,
                box_rc.bottom,
                s.px(4),
                s.px(4),
            );
            SelectObject(dc, ob);
            SelectObject(dc, op);
            DeleteObject(b);
            DeleteObject(p);
        }
        if checked {
            let cp = unsafe { CreatePen(PS_SOLID, s.px(2).max(2), rgb(TEXT)) };
            unsafe {
                let op = SelectObject(dc, cp);
                MoveToEx(dc, box_rc.left + s.px(4), box_rc.top + s.px(8), null_mut());
                LineTo(dc, box_rc.left + s.px(7), box_rc.top + s.px(11));
                LineTo(dc, box_rc.left + s.px(12), box_rc.top + s.px(5));
                SelectObject(dc, op);
                DeleteObject(cp);
            }
        }
        let label = wide(&get_text(dis.hwndItem));
        let mut tr = RECT {
            left: box_rc.right + s.px(8),
            top: rc.top,
            right: rc.right,
            bottom: rc.bottom,
        };
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, rgb(TEXT));
            SelectObject(dc, s.body_font);
            DrawTextW(
                dc,
                label.as_ptr(),
                -1,
                &mut tr,
                0x0024, /* DT_SINGLELINE | DT_VCENTER */
            );
            if (dis.itemState & ODS_FOCUS) != 0 {
                DrawFocusRect(dc, &tr);
            }
        }
        return;
    }

    let primary = id == ID_INSTALL_BTN;
    let bg_col = if disabled {
        DISABLED_BG
    } else if primary {
        if pressed { ACCENT_DARK } else { ACCENT }
    } else if pressed {
        BORDER
    } else {
        SURFACE
    };
    let br_col = if primary && !disabled { ACCENT } else { BORDER };
    let b = unsafe { CreateSolidBrush(rgb(bg_col)) };
    let p = unsafe { CreatePen(PS_SOLID, 1, rgb(br_col)) };
    unsafe {
        FillRect(dc, &rc, s.bg_brush);
        let ob = SelectObject(dc, b);
        let op = SelectObject(dc, p);
        RoundRect(dc, rc.left, rc.top, rc.right, rc.bottom, s.px(6), s.px(6));
        SelectObject(dc, ob);
        SelectObject(dc, op);
        DeleteObject(b);
        DeleteObject(p);
    }
    let label = wide(&get_text(dis.hwndItem));
    let mut tr = rc;
    unsafe {
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, rgb(if disabled { TEXT_MUTED } else { TEXT }));
        SelectObject(dc, if primary { s.btn_font } else { s.body_font });
        DrawTextW(
            dc,
            label.as_ptr(),
            -1,
            &mut tr,
            0x0025, /* DT_CENTER | DT_SINGLELINE | DT_VCENTER */
        );
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut UiState;
    match msg {
        WM_CREATE => {
            let cs = unsafe {
                &*(lp as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW)
            };
            let state_ptr = cs.lpCreateParams as *mut UiState;
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize) };
            let s = unsafe { &mut *state_ptr };
            let dark: i32 = 1;
            unsafe { DwmSetWindowAttribute(hwnd, 20, (&dark as *const i32).cast(), 4) };

            let inst = cs.hInstance;
            let edit_cls = wide("EDIT");
            let btn_cls = wide("BUTTON");
            let def_path = wide(&s.install_dir.to_string_lossy());
            let lbl_desk = wide("Create desktop shortcut");
            let lbl_exp = wide("Integrate with Windows Explorer");
            let lbl_cancel = wide("Cancel");
            let lbl_install = wide("Install");

            unsafe {
                s.edit = CreateWindowExW(
                    0x0000_0200,
                    edit_cls.as_ptr(),
                    def_path.as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    0,
                    0,
                    0,
                    0,
                    hwnd,
                    ID_PATH_EDIT as HmenuT,
                    inst,
                    null(),
                );
                s.chk_desktop = CreateWindowExW(
                    0,
                    btn_cls.as_ptr(),
                    lbl_desk.as_ptr(),
                    WS_CHILD
                        | WS_VISIBLE
                        | WS_TABSTOP
                        | BS_AUTOCHECKBOX as u32
                        | BS_OWNERDRAW as u32,
                    0,
                    0,
                    0,
                    0,
                    hwnd,
                    ID_DESKTOP_CHK as HmenuT,
                    inst,
                    null(),
                );
                s.chk_explorer = CreateWindowExW(
                    0,
                    btn_cls.as_ptr(),
                    lbl_exp.as_ptr(),
                    WS_CHILD
                        | WS_VISIBLE
                        | WS_TABSTOP
                        | BS_AUTOCHECKBOX as u32
                        | BS_OWNERDRAW as u32,
                    0,
                    0,
                    0,
                    0,
                    hwnd,
                    ID_EXPLORER_CHK as HmenuT,
                    inst,
                    null(),
                );
                SendMessageW(s.chk_desktop, BM_SETCHECK, 1, 0);
                SendMessageW(s.chk_explorer, BM_SETCHECK, 1, 0);
                s.btn_cancel = CreateWindowExW(
                    0,
                    btn_cls.as_ptr(),
                    lbl_cancel.as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                    0,
                    0,
                    0,
                    0,
                    hwnd,
                    ID_CANCEL_BTN as HmenuT,
                    inst,
                    null(),
                );
                s.btn_install = CreateWindowExW(
                    0,
                    btn_cls.as_ptr(),
                    lbl_install.as_ptr(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32 | BS_OWNERDRAW as u32,
                    0,
                    0,
                    0,
                    0,
                    hwnd,
                    ID_INSTALL_BTN as HmenuT,
                    inst,
                    null(),
                );
                layout_controls(hwnd, s);
                SetFocus(s.btn_install);
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT if !ptr.is_null() => {
            let s = unsafe { &*ptr };
            let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
            let dc = unsafe { BeginPaint(hwnd, &mut ps) };
            let mut rc: RECT = unsafe { std::mem::zeroed() };
            unsafe {
                GetClientRect(hwnd, &mut rc);
                FillRect(dc, &rc, s.bg_brush);
                draw_logo(dc, s.px(24), s.px(24), s.px(48));
                SetBkMode(dc, TRANSPARENT as i32);

                let title = wide("Install Rove");
                let mut tr = RECT {
                    left: s.px(86),
                    top: s.px(22),
                    right: s.px(456),
                    bottom: s.px(52),
                };
                SelectObject(dc, s.title_font);
                SetTextColor(dc, rgb(TEXT));
                DrawTextW(dc, title.as_ptr(), -1, &mut tr, 0x0020);

                let sub = wide("Powerful compression. Minimal footprint.");
                let mut sr = RECT {
                    left: s.px(86),
                    top: s.px(54),
                    right: s.px(456),
                    bottom: s.px(74),
                };
                SelectObject(dc, s.sub_font);
                SetTextColor(dc, rgb(TEXT_MUTED));
                DrawTextW(dc, sub.as_ptr(), -1, &mut sr, 0x0020);

                let loc = wide("Installation location");
                let mut lr = RECT {
                    left: s.px(24),
                    top: s.px(94),
                    right: s.px(456),
                    bottom: s.px(114),
                };
                SelectObject(dc, s.body_font);
                SetTextColor(dc, rgb(TEXT));
                DrawTextW(dc, loc.as_ptr(), -1, &mut lr, 0x0020);

                let status = wide(&s.status_text);
                let mut fr = RECT {
                    left: s.px(24),
                    top: s.px(226),
                    right: s.px(456),
                    bottom: s.px(244),
                };
                SetTextColor(dc, rgb(TEXT_MUTED));
                DrawTextW(dc, status.as_ptr(), -1, &mut fr, 0x0020);

                if s.installing || s.finished {
                    let bar_bg = RECT {
                        left: s.px(24),
                        top: s.px(248),
                        right: s.px(456),
                        bottom: s.px(254),
                    };
                    FillRect(dc, &bar_bg, s.surface_brush);
                    let fill_w =
                        ((bar_bg.right - bar_bg.left) * s.progress_pct.min(100) as i32) / 100;
                    if fill_w > 0 {
                        let fill_rc = RECT {
                            left: bar_bg.left,
                            top: bar_bg.top,
                            right: bar_bg.left + fill_w,
                            bottom: bar_bg.bottom,
                        };
                        let ab = CreateSolidBrush(rgb(ACCENT));
                        FillRect(dc, &fill_rc, ab);
                        DeleteObject(ab);
                    }
                }
                EndPaint(hwnd, &ps);
            }
            0
        }
        WM_CTLCOLOREDIT if !ptr.is_null() => {
            let s = unsafe { &*ptr };
            unsafe {
                SetTextColor(wp as _, rgb(TEXT));
                windows_sys::Win32::Graphics::Gdi::SetBkColor(wp as _, rgb(SURFACE));
            }
            s.surface_brush as isize
        }
        WM_CTLCOLORSTATIC if !ptr.is_null() => {
            let s = unsafe { &*ptr };
            unsafe {
                SetTextColor(wp as _, rgb(TEXT));
                windows_sys::Win32::Graphics::Gdi::SetBkColor(wp as _, rgb(BG));
            }
            s.bg_brush as isize
        }
        WM_DRAWITEM if !ptr.is_null() => {
            let s = unsafe { &*ptr };
            let dis = unsafe { &*(lp as *const DRAWITEMSTRUCT) };
            unsafe { draw_owner_item(dis, s) };
            1
        }
        WM_COMMAND if !ptr.is_null() => {
            let s = unsafe { &mut *ptr };
            let id = (wp & 0xFFFF) as i32;
            match id {
                ID_DESKTOP_CHK | ID_EXPLORER_CHK => {
                    let h = if id == ID_DESKTOP_CHK {
                        s.chk_desktop
                    } else {
                        s.chk_explorer
                    };
                    let cur = unsafe { SendMessageW(h, BM_GETCHECK, 0, 0) };
                    unsafe {
                        SendMessageW(h, BM_SETCHECK, if cur == 1 { 0 } else { 1 }, 0);
                        InvalidateRect(h, null(), 0);
                    }
                }
                ID_CANCEL_BTN => {
                    if s.installing {
                        s.cancel.store(true, Ordering::Relaxed);
                        s.status_text = "Cancelling...".into();
                        unsafe { InvalidateRect(hwnd, null(), 0) };
                    } else {
                        unsafe { DestroyWindow(hwnd) };
                    }
                }
                ID_INSTALL_BTN => {
                    if s.finished {
                        let exe = s.install_dir.join("rove-desktop.exe");
                        let _ = std::process::Command::new(exe).spawn();
                        unsafe { DestroyWindow(hwnd) };
                        return 0;
                    }
                    if s.installing {
                        return 0;
                    }
                    let dir = PathBuf::from(get_text(s.edit).trim());
                    if dir.as_os_str().is_empty() {
                        return 0;
                    }
                    s.install_dir = dir.clone();
                    s.installing = true;
                    s.progress_pct = 5;
                    s.status_text = "Starting installation...".into();
                    let desk = unsafe { SendMessageW(s.chk_desktop, BM_GETCHECK, 0, 0) } == 1;
                    let exp = unsafe { SendMessageW(s.chk_explorer, BM_GETCHECK, 0, 0) } == 1;
                    unsafe {
                        EnableWindow(s.edit, 0);
                        EnableWindow(s.chk_desktop, 0);
                        EnableWindow(s.chk_explorer, 0);
                        EnableWindow(s.btn_install, 0);
                        InvalidateRect(hwnd, null(), 0);
                    }
                    let cancel = Arc::clone(&s.cancel);
                    let local_pkg = s.local_package.clone();
                    let manifest_url = s.manifest_url.clone();
                    let hwnd_num = hwnd as usize;
                    thread::spawn(move || {
                        let res = run_install_pipeline(
                            &dir,
                            desk,
                            exp,
                            false,
                            local_pkg.as_ref(),
                            &manifest_url,
                            &cancel,
                            |pct, msg| {
                                let payload = Box::into_raw(Box::new(msg.to_owned())) as LPARAM;
                                unsafe {
                                    PostMessageW(
                                        hwnd_num as HWND,
                                        WM_APP_PROGRESS,
                                        pct as WPARAM,
                                        payload,
                                    )
                                };
                            },
                        );
                        let done_msg = match res {
                            Ok(()) => Box::into_raw(Box::new(Ok::<(), String>(()))) as LPARAM,
                            Err(e) => Box::into_raw(Box::new(Err::<(), String>(format!("{e:#}"))))
                                as LPARAM,
                        };
                        unsafe { PostMessageW(hwnd_num as HWND, WM_APP_DONE, 0, done_msg) };
                    });
                }
                _ => {}
            }
            0
        }
        WM_APP_PROGRESS if !ptr.is_null() => {
            let s = unsafe { &mut *ptr };
            let msg = unsafe { Box::from_raw(lp as *mut String) };
            s.progress_pct = wp as u32;
            s.status_text = *msg;
            unsafe { InvalidateRect(hwnd, null(), 0) };
            0
        }
        WM_APP_DONE if !ptr.is_null() => {
            let s = unsafe { &mut *ptr };
            let res = unsafe { Box::from_raw(lp as *mut Result<(), String>) };
            s.installing = false;
            match *res {
                Ok(()) => {
                    s.finished = true;
                    s.progress_pct = 100;
                    s.status_text = "Rove is installed and ready.".into();
                    let launch = wide("Launch Rove");
                    let close = wide("Close");
                    unsafe {
                        SetWindowTextW(s.btn_install, launch.as_ptr());
                        SetWindowTextW(s.btn_cancel, close.as_ptr());
                        EnableWindow(s.btn_install, 1);
                        InvalidateRect(hwnd, null(), 0);
                    }
                }
                Err(err) => {
                    s.progress_pct = 0;
                    s.status_text = "Installation did not complete.".into();
                    unsafe {
                        EnableWindow(s.edit, 1);
                        EnableWindow(s.chk_desktop, 1);
                        EnableWindow(s.chk_explorer, 1);
                        EnableWindow(s.btn_install, 1);
                        InvalidateRect(hwnd, null(), 0);
                        let werr = wide(&err);
                        let wtitle = wide("Rove Setup");
                        MessageBoxW(hwnd, werr.as_ptr(), wtitle.as_ptr(), MB_OK | MB_ICONERROR);
                    }
                }
            }
            0
        }
        WM_DPICHANGED if !ptr.is_null() => {
            let s = unsafe { &mut *ptr };
            s.dpi = (wp & 0xFFFF) as i32;
            unsafe { layout_controls(hwnd, s) };
            0
        }
        WM_CLOSE => {
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            if !ptr.is_null() {
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(ptr));
                }
            }
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

type HmenuT = *mut c_void;

fn show_msg(title: &str, text: &str, flags: u32) -> i32 {
    let wt = wide(title);
    let tx = wide(text);
    unsafe { MessageBoxW(null_mut(), tx.as_ptr(), wt.as_ptr(), flags) }
}

fn main() {
    let args = parse_args();
    if args.version {
        println!("rove-setup {}", install::APP_VERSION);
        return;
    }

    let manifest_url = args
        .manifest_url
        .or_else(|| std::env::var("ROVE_MANIFEST_URL").ok())
        .unwrap_or_else(|| install::DEFAULT_MANIFEST_URL.to_owned());

    if args.check_update {
        let cancel = AtomicBool::new(false);
        let res = (|| -> Result<String> {
            let text = net::fetch_text(&manifest_url, &cancel)?;
            let m = install::parse_manifest(&text)?;
            let cur =
                install::installed_version().unwrap_or_else(|| install::APP_VERSION.to_owned());
            if install::is_newer_version(&m.version, &cur) {
                Ok(format!(
                    "Update available: {} (installed: {cur})",
                    m.version
                ))
            } else {
                Ok(format!("Rove is up to date ({cur})."))
            }
        })();
        match res {
            Ok(msg) if !args.quiet => {
                show_msg("Rove Update Check", &msg, MB_OK | MB_ICONINFORMATION);
            }
            Err(e) if !args.quiet => {
                show_msg("Rove Update Check", &format!("{e:#}"), MB_OK | MB_ICONERROR);
            }
            Ok(_) => {}
            Err(_) => std::process::exit(1),
        }
        return;
    }

    if args.uninstall {
        let dir = args.dir.unwrap_or_else(install::default_install_dir);
        if !args.quiet {
            let ans = show_msg(
                "Uninstall Rove",
                "Remove Rove, its shortcuts, and Explorer integrations from this PC?\nYour archives will not be touched.",
                MB_YESNO | MB_ICONINFORMATION,
            );
            if ans != 6
            /* IDYES */
            {
                return;
            }
        }
        let remove_data = if args.remove_data {
            true
        } else if !args.quiet {
            show_msg(
                "Uninstall Rove",
                "Also remove Rove preferences and cached files?",
                MB_YESNO | MB_ICONINFORMATION,
            ) == 6
        } else {
            false
        };
        if let Err(e) = install::uninstall(&dir, remove_data) {
            if !args.quiet {
                show_msg("Uninstall Rove", &format!("{e:#}"), MB_OK | MB_ICONERROR);
            }
            std::process::exit(1);
        }
        if !args.quiet {
            show_msg(
                "Uninstall Rove",
                "Rove has been uninstalled.",
                MB_OK | MB_ICONINFORMATION,
            );
        }
        return;
    }

    if args.quiet {
        let dir = args.dir.unwrap_or_else(install::default_install_dir);
        let cancel = AtomicBool::new(false);
        let res = run_install_pipeline(
            &dir,
            args.desktop_shortcut.unwrap_or(false),
            args.explorer.unwrap_or(false),
            args.no_register,
            args.local_package.as_ref(),
            &manifest_url,
            &cancel,
            |_, _| {},
        );
        if let Err(e) = res {
            eprintln!("Rove Setup error: {e:#}");
            std::process::exit(1);
        }
        return;
    }

    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&icc);
    }

    let inst: HINSTANCE = unsafe { GetModuleHandleW(null()) };
    let cls = wide("RoveSetupWindow");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(wnd_proc),
        hInstance: inst,
        hIcon: unsafe { LoadIconW(inst, std::ptr::dangling::<u16>()) },
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        lpszClassName: cls.as_ptr(),
        ..Default::default()
    };
    unsafe { RegisterClassW(&wc) };

    let dpi = 96;
    let state = Box::new(UiState {
        dpi,
        bg_brush: unsafe { CreateSolidBrush(rgb(BG)) },
        surface_brush: unsafe { CreateSolidBrush(rgb(SURFACE)) },
        title_font: make_font(dpi, 22, 700),
        sub_font: make_font(dpi, 12, 400),
        body_font: make_font(dpi, 13, 400),
        btn_font: make_font(dpi, 13, 600),
        edit: null_mut(),
        chk_desktop: null_mut(),
        chk_explorer: null_mut(),
        btn_cancel: null_mut(),
        btn_install: null_mut(),
        progress_pct: 0,
        installing: false,
        finished: false,
        status_text: format!("Free and open source · v{}", install::APP_VERSION),
        cancel: Arc::new(AtomicBool::new(false)),
        install_dir: args.dir.unwrap_or_else(install::default_install_dir),
        local_package: args.local_package,
        manifest_url,
    });

    let title = wide("Rove Setup");
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    let cw = 480;
    let ch = 320;
    let sx = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let sy = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            style,
            (sx - cw) / 2,
            (sy - ch) / 2,
            cw + 16,
            ch + 39,
            null_mut(),
            null_mut(),
            inst,
            Box::into_raw(state).cast(),
        )
    };
    if hwnd.is_null() {
        return;
    }
    let real_dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
    if real_dpi != 96 {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut UiState;
        if !ptr.is_null() {
            let s = unsafe { &mut *ptr };
            s.dpi = real_dpi;
            unsafe {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    (sx - s.px(cw)) / 2,
                    (sy - s.px(ch)) / 2,
                    s.px(cw) + 16,
                    s.px(ch) + 39,
                    0x0004,
                );
                layout_controls(hwnd, s);
            }
        }
    }
    unsafe { ShowWindow(hwnd, SW_SHOW) };

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
