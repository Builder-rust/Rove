//! SDK-backed controls, drawing, and modal dispatch for native dialogs.
#![allow(unsafe_op_in_unsafe_fn)]

use std::{
    cell::Cell,
    ffi::{OsStr, OsString},
    num::NonZeroIsize,
    os::windows::ffi::{OsStrExt, OsStringExt},
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Registry::*, SystemServices::*},
        UI::{
            Accessibility::*, Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
            WindowsAndMessaging::*,
        },
    },
    w,
};

#[derive(Clone, Copy)]
pub struct LogRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl LogRect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    fn bottom(self) -> i32 {
        self.y + self.h
    }

    fn right(self) -> i32 {
        self.x + self.w
    }
}

const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
// MAKEINTRESOURCEW(1): the Rove icon group embedded by rove.rc.
const ROVE_ICON: *const u16 = std::ptr::without_provenance(1);
static ROVE_SMALL_ICON: OnceLock<usize> = OnceLock::new();
pub const PAD: i32 = 18;
pub const GAP: i32 = 8;

#[derive(Clone, Copy)]
struct Palette {
    background: u32,
    control: u32,
    surface: u32,
    border: u32,
    text: u32,
    muted: u32,
    focus: u32,
    error: u32,
    accent: u32,
    on_accent: u32,
    dark: bool,
}

impl Palette {
    unsafe fn system() -> Self {
        let mut contrast = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        if SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            (&mut contrast as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
            && contrast.dwFlags & HCF_HIGHCONTRASTON != 0
        {
            let system = |id| color(GetSysColor(id));
            return Self {
                background: system(COLOR_WINDOW),
                control: system(COLOR_WINDOW),
                surface: system(COLOR_BTNFACE),
                border: system(COLOR_WINDOWTEXT),
                text: system(COLOR_WINDOWTEXT),
                muted: system(COLOR_WINDOWTEXT),
                focus: system(COLOR_WINDOWTEXT),
                error: system(COLOR_WINDOWTEXT),
                accent: system(COLOR_HIGHLIGHT),
                on_accent: system(COLOR_HIGHLIGHTTEXT),
                dark: false,
            };
        }
        let mut light = 1u32;
        let mut bytes = size_of::<u32>() as u32;
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut light as *mut u32).cast(),
            &mut bytes,
        );
        if light == 0 {
            Self {
                background: 0x18181F,
                control: 0x24242E,
                surface: 0x22222B,
                border: 0x41414D,
                text: 0xF4F4F5,
                muted: 0xA1A1AA,
                focus: 0xA78BFA,
                error: 0xF87171,
                accent: 0x7C3AED,
                on_accent: 0xFFFFFF,
                dark: true,
            }
        } else {
            Self {
                background: 0xF7F7FB,
                control: 0xFFFFFF,
                surface: 0xECECF4,
                border: 0xB2B1C2,
                text: 0x21212D,
                muted: 0x555569,
                focus: 0x6631C6,
                error: 0xB42336,
                accent: 0x7030D4,
                on_accent: 0xFFFFFF,
                dark: false,
            }
        }
    }
}

pub struct Ui {
    pub hwnd: HWND,
    owner: HWND,
    restore_owner: Cell<bool>,
    dpi: Cell<u32>,
    palette: Cell<Palette>,
    font: Cell<HFONT>,
    heading: Cell<HFONT>,
    primary: i32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Skin {
    Button,
    Primary,
    Check,
    Combo,
    Edit,
    Multiline,
    Tabs,
}

impl Ui {
    /// The caller attaches dialog state after constructing the controls and
    /// keeps it alive until the HWND and all child subclasses are destroyed.
    pub unsafe fn new(
        owner: HWND,
        class: *const u16,
        title: &str,
        procedure: WNDPROC,
        primary: i32,
    ) -> Result<Self, String> {
        let module = GetModuleHandleW(null());
        let icon = LoadIconW(module, ROVE_ICON);
        // Keep the small icon alive for the registered classes. Avoid LR_SHARED
        // here: a shared resource lookup can return an already cached large icon.
        let small_icon = *ROVE_SMALL_ICON.get_or_init(|| {
            LoadImageW(
                module,
                ROVE_ICON,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                0,
            ) as usize
        }) as HICON;
        let window_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: procedure,
            hInstance: module,
            hIcon: icon,
            hIconSm: small_icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassExW(&window_class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut cursor = POINT::default();
        GetCursorPos(&mut cursor);
        let monitor = if owner.is_null() {
            MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY)
        } else {
            MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST)
        };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info);
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class,
            wide(title).as_ptr(),
            STYLE,
            info.rcWork.left,
            info.rcWork.top,
            1,
            1,
            owner,
            null_mut(),
            module,
            null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let ui = Self {
            hwnd,
            owner,
            restore_owner: Cell::new(false),
            dpi: Cell::new(GetDpiForWindow(hwnd).max(96)),
            palette: Cell::new(Palette::system()),
            font: Cell::new(null_mut()),
            heading: Cell::new(null_mut()),
            primary,
        };
        ui.refresh_title();
        ui.update_fonts();
        Ok(ui)
    }

    pub fn px(&self, n: i32) -> i32 {
        ((n as i64 * self.dpi.get() as i64 + 48) / 96) as i32
    }

    pub fn rect(&self, r: LogRect) -> RECT {
        RECT {
            left: self.px(r.x),
            top: self.px(r.y),
            right: self.px(r.right()),
            bottom: self.px(r.bottom()),
        }
    }

    pub unsafe fn measure(&self, text: &str, heading: bool) -> (i32, i32) {
        let dc = GetDC(self.hwnd);
        let old = SelectObject(
            dc,
            if heading {
                self.heading.get()
            } else {
                self.font.get()
            },
        );
        let text = wide(text);
        let mut size = SIZE::default();
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32 - 1, &mut size);
        SelectObject(dc, old);
        ReleaseDC(self.hwnd, dc);
        let dpi = self.dpi.get() as i32;
        (
            (size.cx * 96 + dpi - 1) / dpi,
            (size.cy * 96 + dpi - 1) / dpi,
        )
    }

    pub unsafe fn resize(&self, width: i32, height: i32, suggested: Option<RECT>) {
        let mut rect = self.rect(LogRect::new(0, 0, width, height));
        let style = GetWindowLongW(self.hwnd, GWL_STYLE) as u32;
        AdjustWindowRectExForDpi(&mut rect, style, 0, WS_EX_CONTROLPARENT, self.dpi.get());
        let outer_w = rect.right - rect.left;
        let outer_h = rect.bottom - rect.top;
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let target = if let Some(rect) = suggested {
            MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST)
        };
        GetMonitorInfoW(target, &mut monitor);
        let work = monitor.rcWork;
        let (x, y) = if let Some(rect) = suggested {
            (rect.left, rect.top)
        } else {
            let mut anchor = work;
            if !self.owner.is_null() {
                GetWindowRect(self.owner, &mut anchor);
            }
            (
                (anchor.left + anchor.right - outer_w) / 2,
                (anchor.top + anchor.bottom - outer_h) / 2,
            )
        };
        SetWindowPos(
            self.hwnd,
            null_mut(),
            x.clamp(work.left, (work.right - outer_w).max(work.left)),
            y.clamp(work.top, (work.bottom - outer_h).max(work.top)),
            outer_w,
            outer_h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }

    pub unsafe fn child(
        &self,
        id: i32,
        class: *const u16,
        title: &str,
        style: u32,
        skin: Option<Skin>,
    ) -> Result<HWND, String> {
        let hwnd = CreateWindowExW(
            0,
            class,
            wide(title).as_ptr(),
            style | WS_CHILD | WS_VISIBLE,
            0,
            0,
            0,
            0,
            self.hwnd,
            id as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        SendMessageW(hwnd, WM_SETFONT, self.font.get() as usize, 0);
        if let Some(skin) = skin
            && SetWindowSubclass(
                hwnd,
                Some(control_proc),
                skin as usize,
                self as *const Self as usize,
            ) == 0
        {
            return Err("Could not apply the native control theme.".into());
        }
        Ok(hwnd)
    }

    pub unsafe fn label(&self, id: i32, title: &str) -> Result<HWND, String> {
        self.child(
            id,
            w!("Static"),
            title,
            SS_LEFTNOWORDWRAP | SS_ENDELLIPSIS,
            None,
        )
    }

    pub unsafe fn button(&self, id: i32, title: &str) -> Result<HWND, String> {
        let primary = id == self.primary;
        self.child(
            id,
            w!("Button"),
            title,
            WS_TABSTOP
                | if primary {
                    BS_DEFPUSHBUTTON
                } else {
                    BS_PUSHBUTTON
                } as u32,
            Some(if primary { Skin::Primary } else { Skin::Button }),
        )
    }

    pub unsafe fn check(&self, id: i32, title: &str, on: bool) -> Result<(), String> {
        let hwnd = self.child(
            id,
            w!("Button"),
            title,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            Some(Skin::Check),
        )?;
        SendMessageW(hwnd, BM_SETCHECK, usize::from(on), 0);
        Ok(())
    }

    pub unsafe fn edit(&self, id: i32, masked: bool) -> Result<HWND, String> {
        let hwnd = self.child(
            id,
            w!("Edit"),
            "",
            WS_TABSTOP | ES_AUTOHSCROLL as u32 | if masked { ES_PASSWORD as u32 } else { 0 },
            Some(Skin::Edit),
        )?;
        SendMessageW(hwnd, EM_SETLIMITTEXT, if masked { 4096 } else { 32767 }, 0);
        Ok(hwnd)
    }

    pub unsafe fn combo(&self, id: i32) -> Result<(), String> {
        self.child(
            id,
            w!("ComboBox"),
            "",
            WS_TABSTOP
                | WS_VSCROLL
                | CBS_DROPDOWNLIST as u32
                | CBS_OWNERDRAWFIXED as u32
                | CBS_HASSTRINGS as u32,
            Some(Skin::Combo),
        )?;
        Ok(())
    }

    pub unsafe fn tabs(&self, id: i32, labels: &[&str]) -> Result<(), String> {
        let init = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_TAB_CLASSES,
        };
        InitCommonControlsEx(&init);
        let hwnd = self.child(
            id,
            w!("SysTabControl32"),
            "",
            WS_TABSTOP | TCS_FIXEDWIDTH | TCS_BUTTONS | TCS_FOCUSONBUTTONDOWN,
            Some(Skin::Tabs),
        )?;
        for (i, label) in labels.iter().enumerate() {
            let mut text = wide(label);
            let item = TCITEMW {
                mask: TCIF_TEXT,
                pszText: text.as_mut_ptr(),
                ..Default::default()
            };
            SendMessageW(hwnd, TCM_INSERTITEMW, i, &item as *const _ as isize);
        }
        SendMessageW(hwnd, TCM_SETCURSEL, 0, 0);
        Ok(())
    }

    pub unsafe fn item(&self, id: i32) -> HWND {
        GetDlgItem(self.hwnd, id)
    }

    pub unsafe fn set(&self, id: i32, text: impl AsRef<OsStr>) {
        SetWindowTextW(self.item(id), wide(text).as_ptr());
    }

    pub unsafe fn place(&self, id: i32, r: LogRect) {
        let rect = self.rect(r);
        SetWindowPos(
            self.item(id),
            null_mut(),
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }

    pub unsafe fn place_combo(&self, id: i32, x: i32, y: i32, width: i32, height: i32) {
        let hwnd = self.item(id);
        SendMessageW(
            hwnd,
            CB_SETITEMHEIGHT,
            usize::MAX,
            self.px(height - 6) as isize,
        );
        SendMessageW(hwnd, CB_SETITEMHEIGHT, 0, self.px(25) as isize);
        self.place(id, LogRect::new(x, y, width, height + 7 * 25));
    }

    pub unsafe fn place_edit(&self, id: i32, r: LogRect) {
        self.place(id, r);
        // The subclass insets the client so the edit stays a real single-line
        // field with native caret, selection, undo and horizontal scrolling.
        SetWindowPos(
            self.item(id),
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }

    pub unsafe fn fill_combo(&self, id: i32, labels: &[&str], selected: usize) {
        let hwnd = self.item(id);
        SendMessageW(hwnd, CB_RESETCONTENT, 0, 0);
        for label in labels {
            SendMessageW(hwnd, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
        }
        SendMessageW(hwnd, CB_SETCURSEL, selected, 0);
        InvalidateRect(hwnd, null(), 0);
    }

    pub unsafe fn visible(&self, id: i32, on: bool) {
        ShowWindow(self.item(id), if on { SW_SHOWNA } else { SW_HIDE });
    }

    pub unsafe fn enabled(&self, id: i32, on: bool) {
        EnableWindow(self.item(id), on.into());
    }

    pub unsafe fn selected(&self, id: i32) -> usize {
        SendMessageW(self.item(id), CB_GETCURSEL, 0, 0).max(0) as usize
    }

    pub unsafe fn checked(&self, id: i32) -> bool {
        SendMessageW(self.item(id), BM_GETCHECK, 0, 0) == BST_CHECKED as isize
    }

    pub unsafe fn focus(&self, id: i32) {
        SetFocus(self.item(id));
    }

    pub unsafe fn heading(&self, id: i32) {
        SendMessageW(self.item(id), WM_SETFONT, self.heading.get() as usize, 1);
    }

    pub unsafe fn update_dpi(&self, dpi: u32) {
        self.dpi.set(dpi.max(96));
        self.update_fonts();
    }

    unsafe fn update_fonts(&self) {
        let make = |weight| {
            CreateFontW(
                -self.px(13),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                0,
                w!("Segoe UI"),
            )
        };
        let font = make(400);
        let heading = make(600);
        let old = self.font.replace(font);
        let old_heading = self.heading.replace(heading);
        let mut child = GetWindow(self.hwnd, GW_CHILD);
        while !child.is_null() {
            SendMessageW(child, WM_SETFONT, font as usize, 0);
            child = GetWindow(child, GW_HWNDNEXT);
        }
        DeleteObject(old);
        DeleteObject(old_heading);
    }

    unsafe fn refresh_title(&self) {
        let dark = i32::from(self.palette.get().dark);
        DwmSetWindowAttribute(
            self.hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            size_of::<i32>() as u32,
        );
    }

    pub unsafe fn finish(&self) {
        if self.restore_owner.replace(false) {
            EnableWindow(self.owner, 1);
        }
        DestroyWindow(self.hwnd);
    }

    pub unsafe fn show(&self, first_focus: i32) {
        if !self.owner.is_null() && IsWindowEnabled(self.owner) != 0 {
            self.restore_owner.set(true);
            EnableWindow(self.owner, 0);
        }
        ShowWindow(self.hwnd, SW_SHOWNORMAL);
        self.focus(first_focus);
        UpdateWindow(self.hwnd);
    }

    pub unsafe fn run(&self) {
        let mut msg = MSG::default();
        while IsWindow(self.hwnd) != 0 {
            let code = GetMessageW(&mut msg, null_mut(), 0, 0);
            if code <= 0 {
                self.finish();
                if code == 0 && !self.owner.is_null() {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            if IsDialogMessageW(self.hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    pub unsafe fn handle(&self, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let p = self.palette.get();
        match msg {
            DM_GETDEFID if self.primary != 0 => {
                Some(((DC_HASDEFID as usize) << 16 | self.primary as usize) as isize)
            }
            WM_ERASEBKGND => {
                let mut rect = RECT::default();
                GetClientRect(self.hwnd, &mut rect);
                fill(wp as HDC, &rect, p.background);
                Some(1)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let dc = wp as HDC;
                let background = if msg == WM_CTLCOLORSTATIC {
                    p.background
                } else {
                    p.control
                };
                SetTextColor(dc, color(p.text));
                SetBkColor(dc, color(background));
                SetDCBrushColor(dc, color(background));
                Some(GetStockObject(DC_BRUSH) as isize)
            }
            WM_DRAWITEM => {
                let item = &*(lp as *const DRAWITEMSTRUCT);
                if item.CtlType != ODT_COMBOBOX || item.itemID == u32::MAX {
                    return None;
                }
                let selected = item.itemState & ODS_SELECTED != 0;
                let dc = item.hDC;
                let bg = if selected { p.accent } else { p.control };
                fill(dc, &item.rcItem, bg);
                let mut rect = item.rcItem;
                rect.left += self.px(9);
                draw_text(
                    dc,
                    rect,
                    &combo_text(item.hwndItem, item.itemID as usize),
                    self.font.get(),
                    if selected { p.on_accent } else { p.text },
                    DT_LEFT,
                );
                Some(1)
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                self.palette.set(Palette::system());
                self.refresh_title();
                RedrawWindow(
                    self.hwnd,
                    null(),
                    null_mut(),
                    RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
                );
                None
            }
            _ => None,
        }
    }

    pub unsafe fn text(&self, dc: HDC, r: LogRect, label: &str, heading: bool, muted: bool) {
        let p = self.palette.get();
        draw_text(
            dc,
            self.rect(r),
            &wide(label),
            if heading {
                self.heading.get()
            } else {
                self.font.get()
            },
            if muted { p.muted } else { p.text },
            DT_LEFT,
        );
    }

    pub unsafe fn panel(&self, dc: HDC, r: LogRect) {
        let p = self.palette.get();
        rounded(dc, self.rect(r), self.px(10), p.surface, p.border);
    }

    pub unsafe fn meter(&self, dc: HDC, track: LogRect, done: u64, total: u64) {
        let p = self.palette.get();
        rounded(dc, self.rect(track), self.px(8), p.control, p.border);
        if total > 0 {
            let width = (u128::from(done.min(total)) * track.w as u128 / u128::from(total)) as i32;
            if width > 0 {
                rounded(
                    dc,
                    self.rect(LogRect { w: width, ..track }),
                    self.px(8),
                    p.accent,
                    p.accent,
                );
            }
        }
    }

    pub unsafe fn list_colors(&self, hwnd: HWND) {
        let p = self.palette.get();
        SetWindowTheme(
            hwnd,
            if p.dark {
                w!("DarkMode_Explorer")
            } else {
                w!("Explorer")
            },
            null(),
        );
        SendMessageW(hwnd, LVM_SETBKCOLOR, 0, color(p.control) as isize);
        SendMessageW(hwnd, LVM_SETTEXTBKCOLOR, 0, color(p.control) as isize);
        SendMessageW(hwnd, LVM_SETTEXTCOLOR, 0, color(p.text) as isize);
        let header = SendMessageW(hwnd, LVM_GETHEADER, 0, 0) as HWND;
        if !header.is_null() {
            SetWindowSubclass(header, Some(header_proc), 0, self as *const Self as usize);
            InvalidateRect(header, null(), 1);
        }
    }

    pub unsafe fn status(&self, dc: HDC, r: LogRect, text: &str, error: bool) {
        let p = self.palette.get();
        draw_text(
            dc,
            self.rect(r),
            &wide(text),
            self.font.get(),
            if error { p.error } else { p.muted },
            DT_LEFT,
        );
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.hwnd) != 0 {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let mut child = GetWindow(self.hwnd, GW_CHILD);
                while !child.is_null() {
                    for skin in [
                        Skin::Button,
                        Skin::Primary,
                        Skin::Check,
                        Skin::Combo,
                        Skin::Edit,
                        Skin::Multiline,
                        Skin::Tabs,
                    ] {
                        RemoveWindowSubclass(child, Some(control_proc), skin as usize);
                    }
                    let header = FindWindowExW(child, null_mut(), w!("SysHeader32"), null());
                    if !header.is_null() {
                        RemoveWindowSubclass(header, Some(header_proc), 0);
                    }
                    child = GetWindow(child, GW_HWNDNEXT);
                }
                if self.restore_owner.replace(false) {
                    EnableWindow(self.owner, 1);
                }
                DestroyWindow(self.hwnd);
            } else if self.restore_owner.replace(false) {
                EnableWindow(self.owner, 1);
            }
            DeleteObject(self.heading.get());
            DeleteObject(self.font.get());
        }
    }
}

pub unsafe fn get_text(hwnd: HWND) -> OsString {
    let mut buf = vec![0; GetWindowTextLengthW(hwnd) as usize + 1];
    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) as usize;
    OsString::from_wide(&buf[..n])
}

pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

struct PickerOwner(HWND);
impl raw_window_handle::HasDisplayHandle for PickerOwner {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}
impl raw_window_handle::HasWindowHandle for PickerOwner {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        use raw_window_handle::{HandleError, RawWindowHandle, Win32WindowHandle, WindowHandle};
        let hwnd = NonZeroIsize::new(self.0 as isize).ok_or(HandleError::Unavailable)?;
        // The picker runs synchronously while this owner is alive.
        Ok(unsafe {
            WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(hwnd)))
        })
    }
}

pub fn picker(owner: HWND, title: &str) -> rfd::FileDialog {
    rfd::FileDialog::new()
        .set_parent(&PickerOwner(owner))
        .set_title(title)
}

pub fn error(owner: HWND, text: &str) {
    unsafe {
        MessageBoxW(owner, wide(text).as_ptr(), w!("Rove"), MB_OK | MB_ICONERROR);
    }
}

fn color(rgb: u32) -> u32 {
    ((rgb & 255) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 255)
}

unsafe fn fill(dc: HDC, rect: &RECT, rgb: u32) {
    SetDCBrushColor(dc, color(rgb));
    FillRect(dc, rect, GetStockObject(DC_BRUSH));
}

unsafe fn rounded(dc: HDC, r: RECT, diameter: i32, bg: u32, border: u32) {
    let old_pen = SelectObject(dc, GetStockObject(DC_PEN));
    let old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    SetDCPenColor(dc, color(border));
    SetDCBrushColor(dc, color(bg));
    RoundRect(dc, r.left, r.top, r.right, r.bottom, diameter, diameter);
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
}

unsafe fn draw_text(dc: HDC, r: RECT, text: &[u16], font: HFONT, rgb: u32, align: u32) {
    draw_text_with_flags(dc, r, text, font, rgb, align | DT_NOPREFIX);
}

unsafe fn draw_text_with_flags(
    dc: HDC,
    mut r: RECT,
    text: &[u16],
    font: HFONT,
    rgb: u32,
    flags: u32,
) {
    let old = SelectObject(dc, font);
    SetTextColor(dc, color(rgb));
    SetBkMode(dc, TRANSPARENT as i32);
    DrawTextW(
        dc,
        text.as_ptr(),
        -1,
        &mut r,
        flags | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
    SelectObject(dc, old);
}

unsafe fn combo_text(hwnd: HWND, index: usize) -> Vec<u16> {
    let n = SendMessageW(hwnd, CB_GETLBTEXTLEN, index, 0).max(0) as usize;
    let mut buf = vec![0; n + 1];
    SendMessageW(hwnd, CB_GETLBTEXT, index, buf.as_mut_ptr() as isize);
    buf
}

unsafe extern "system" fn header_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    let ui = &*(data as *const Ui);
    if msg == WM_PAINT || msg == WM_PRINTCLIENT {
        let mut paint = PAINTSTRUCT::default();
        let dc = if msg == WM_PAINT {
            BeginPaint(hwnd, &mut paint)
        } else {
            wp as HDC
        };
        if !dc.is_null() {
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client);
            let p = ui.palette.get();
            fill(dc, &client, p.surface);
            let columns = SendMessageW(hwnd, HDM_GETITEMCOUNT, 0, 0).max(0) as usize;
            for column in 0..columns {
                let mut rect = RECT::default();
                SendMessageW(
                    hwnd,
                    HDM_GETITEMRECT,
                    column,
                    &mut rect as *mut RECT as isize,
                );
                let line = RECT {
                    left: rect.right - 1,
                    ..rect
                };
                fill(dc, &line, p.border);
                let mut label = [0u16; 96];
                let mut item = HDITEMW {
                    mask: HDI_TEXT | HDI_FORMAT,
                    pszText: label.as_mut_ptr(),
                    cchTextMax: label.len() as i32,
                    ..Default::default()
                };
                SendMessageW(
                    hwnd,
                    HDM_GETITEMW,
                    column,
                    &mut item as *mut HDITEMW as isize,
                );
                rect.left += ui.px(8);
                rect.right -= ui.px(8);
                let align = if item.fmt & HDF_RIGHT != 0 {
                    DT_RIGHT
                } else {
                    DT_LEFT
                };
                draw_text(dc, rect, &label, ui.heading.get(), p.text, align);
            }
            fill(
                dc,
                &RECT {
                    top: client.bottom - 1,
                    ..client
                },
                p.border,
            );
        }
        if msg == WM_PAINT {
            EndPaint(hwnd, &paint);
        }
        return 0;
    }
    let result = DefSubclassProc(hwnd, msg, wp, lp);
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(header_proc), 0);
    }
    result
}

unsafe extern "system" fn control_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    tag: usize,
    data: usize,
) -> LRESULT {
    let ui = &*(data as *const Ui);
    let multiline = tag == Skin::Multiline as usize;
    let edit = tag == Skin::Edit as usize || multiline;
    if edit && msg == WM_NCCALCSIZE {
        DefSubclassProc(hwnd, msg, wp, lp);
        // With or without NCCALCSIZE_PARAMS, the first RECT is the new client.
        let r = &mut *(lp as *mut RECT);
        if multiline {
            r.top += ui.px(7);
            r.bottom = (r.bottom - ui.px(7)).max(r.top);
        } else {
            let inner_height = ui.px(ui.measure("Ag", false).1 + 2);
            let top = ((r.bottom - r.top - inner_height) / 2).max(0);
            r.top += top;
            r.bottom = r.bottom.min(r.top + inner_height);
        }
        r.left += ui.px(9);
        r.right = (r.right - ui.px(9)).max(r.left);
        return 0;
    }
    if edit && msg == WM_NCPAINT {
        let dc = GetWindowDC(hwnd);
        if !dc.is_null() {
            let mut frame = RECT::default();
            GetWindowRect(hwnd, &mut frame);
            let width = frame.right - frame.left;
            let height = frame.bottom - frame.top;
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client);
            MapWindowPoints(hwnd, null_mut(), (&mut client as *mut RECT).cast(), 2);
            ExcludeClipRect(
                dc,
                client.left - frame.left,
                client.top - frame.top,
                client.right - frame.left,
                client.bottom - frame.top,
            );
            let p = ui.palette.get();
            fill(
                dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
                p.background,
            );
            rounded(
                dc,
                RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
                ui.px(10),
                p.control,
                if GetFocus() == hwnd {
                    p.focus
                } else {
                    p.border
                },
            );
            ReleaseDC(hwnd, dc);
        }
        return 0;
    }
    if edit && msg == WM_NCLBUTTONDOWN {
        SetFocus(hwnd);
        return 0;
    }
    if !edit && (msg == WM_PAINT || msg == WM_PRINTCLIENT) {
        let mut paint = PAINTSTRUCT::default();
        let dc = if msg == WM_PAINT {
            BeginPaint(hwnd, &mut paint)
        } else {
            wp as HDC
        };
        if !dc.is_null() {
            if tag == Skin::Tabs as usize {
                paint_tabs(ui, hwnd, dc);
            } else {
                paint_control(ui, hwnd, dc, tag);
            }
        }
        if msg == WM_PAINT {
            EndPaint(hwnd, &paint);
        }
        return 0;
    }
    let result = DefSubclassProc(hwnd, msg, wp, lp);
    match msg {
        WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE | BM_SETSTATE | BM_SETCHECK | CB_SETCURSEL
        | CB_SHOWDROPDOWN | TCM_SETCURSEL | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_KEYUP
        | WM_KEYDOWN | WM_UPDATEUISTATE => {
            if edit {
                RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_FRAME);
            } else {
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(hwnd, Some(control_proc), tag);
        }
        _ => {}
    }
    result
}

unsafe fn paint_tabs(ui: &Ui, hwnd: HWND, dc: HDC) {
    let mut client = RECT::default();
    GetClientRect(hwnd, &mut client);
    let p = ui.palette.get();
    fill(dc, &client, p.background);
    let selected = SendMessageW(hwnd, TCM_GETCURSEL, 0, 0);
    let count = SendMessageW(hwnd, TCM_GETITEMCOUNT, 0, 0).max(0) as usize;
    for index in 0..count {
        let mut rect = RECT::default();
        SendMessageW(
            hwnd,
            TCM_GETITEMRECT,
            index,
            &mut rect as *mut RECT as isize,
        );
        let mut text = [0u16; 32];
        let mut item = TCITEMW {
            mask: TCIF_TEXT,
            pszText: text.as_mut_ptr(),
            cchTextMax: text.len() as i32,
            ..Default::default()
        };
        SendMessageW(
            hwnd,
            TCM_GETITEMW,
            index,
            &mut item as *mut TCITEMW as isize,
        );
        let active = index as isize == selected;
        rounded(
            dc,
            rect,
            ui.px(9),
            if active { p.accent } else { p.surface },
            if active && GetFocus() == hwnd {
                p.focus
            } else if active {
                p.accent
            } else {
                p.border
            },
        );
        draw_text(
            dc,
            rect,
            &text,
            if active {
                ui.heading.get()
            } else {
                ui.font.get()
            },
            if active { p.on_accent } else { p.text },
            DT_CENTER,
        );
    }
}

unsafe fn paint_control(ui: &Ui, hwnd: HWND, dc: HDC, tag: usize) {
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    let p = ui.palette.get();
    let focus = GetFocus() == hwnd;
    let enabled = IsWindowEnabled(hwnd) != 0;
    let state = SendMessageW(hwnd, BM_GETSTATE, 0, 0) as u32;
    let pressed = state & BST_PUSHED != 0;
    let on = enabled && (tag == Skin::Primary as usize || pressed);
    let ink = if !enabled {
        p.muted
    } else if on {
        p.on_accent
    } else {
        p.text
    };
    let border = if focus {
        p.focus
    } else if on {
        p.accent
    } else {
        p.border
    };
    let mnemonics = if SendMessageW(hwnd, WM_QUERYUISTATE, 0, 0) & UISF_HIDEACCEL as isize != 0 {
        DT_HIDEPREFIX
    } else {
        0
    };
    fill(dc, &r, p.background);
    if tag == Skin::Check as usize {
        let checked = state & BST_CHECKED != 0;
        let y = (r.bottom - ui.px(16)) / 2;
        let indicator = RECT {
            left: 0,
            top: y,
            right: ui.px(16),
            bottom: y + ui.px(16),
        };
        rounded(
            dc,
            indicator,
            ui.px(8),
            if checked { p.accent } else { p.control },
            border,
        );
        if checked {
            draw_text(
                dc,
                indicator,
                &wide("✓"),
                ui.heading.get(),
                p.on_accent,
                DT_CENTER,
            );
        }
        if focus {
            fill(
                dc,
                &RECT {
                    left: ui.px(24),
                    top: r.bottom - 3,
                    right: r.right,
                    bottom: r.bottom - 2,
                },
                p.focus,
            );
        }
        r.left += ui.px(24);
        draw_text_with_flags(
            dc,
            r,
            &wide(get_text(hwnd)),
            ui.font.get(),
            if enabled { p.text } else { p.muted },
            DT_LEFT | mnemonics,
        );
    } else {
        rounded(
            dc,
            r,
            ui.px(10),
            if on { p.accent } else { p.control },
            border,
        );
        if tag == Skin::Combo as usize {
            let index = SendMessageW(hwnd, CB_GETCURSEL, 0, 0);
            if index >= 0 {
                let mut label = r;
                label.left += ui.px(9);
                label.right -= ui.px(28);
                draw_text(
                    dc,
                    label,
                    &combo_text(hwnd, index as usize),
                    ui.font.get(),
                    ink,
                    DT_LEFT,
                );
            }
            let x = r.right - ui.px(15);
            let y = r.bottom / 2;
            let old = SelectObject(dc, GetStockObject(DC_PEN));
            SetDCPenColor(dc, color(p.muted));
            MoveToEx(dc, x - ui.px(4), y - ui.px(2), null_mut());
            LineTo(dc, x, y + ui.px(2));
            LineTo(dc, x + ui.px(4), y - ui.px(2));
            SelectObject(dc, old);
        } else {
            draw_text_with_flags(
                dc,
                r,
                &wide(get_text(hwnd)),
                if tag == Skin::Primary as usize {
                    ui.heading.get()
                } else {
                    ui.font.get()
                },
                ink,
                DT_CENTER | mnemonics,
            );
        }
    }
}
