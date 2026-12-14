//! Extraction progress dialog for Rove.
//!
//! Compact (~480 x 260 logical pixels) window shown during extraction.
//! Displays archive filename, current file, progress bar, percentage,
//! speed, elapsed time, estimated remaining time, and a Cancel button.

use crate::win32::draw::{colorref, draw_button, DrawCtx};
use crate::win32::layout::{
    measure_text_size, scale, unscale, LogRect, BUTTON_HEIGHT, CONTROL_SPACE, OUTER_PAD,
    SECTION_SPACE,
};
use crate::win32::raw::*;
use std::ptr::{null, null_mut};
use std::time::Instant;

//-----------------------------------------------------------------------------
// Control identifiers
//-----------------------------------------------------------------------------

const PROG_ARCHIVE_NAME: usize = 400;
const PROG_CURRENT_FILE: usize = 401;
const PROG_PROGRESS_BAR: usize = 402;
const PROG_PERCENTAGE: usize = 403;
const PROG_SPEED: usize = 404;
const PROG_ELAPSED: usize = 405;
const PROG_REMAINING: usize = 406;
const PROG_CANCEL: usize = 407;

//-----------------------------------------------------------------------------
// Progress dialog
//-----------------------------------------------------------------------------

pub struct ProgressDialog {
    hwnd: HWND,
    dpi: i32,
    archive_name: String,
    current_file: String,
    percentage: f32,
    speed: String,
    elapsed: String,
    remaining: Option<String>,
    cancel_requested: bool,
    bg_brush: HBRUSH,
    created: Instant,
}

impl ProgressDialog {
    pub fn new(archive_name: &str) -> Result<Box<Self>, String> {
        unsafe {
            let module = GetModuleHandleW(null::<u16>());
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: module,
                hCursor: LoadCursorW(NULL_HINSTANCE, IDC_ARROW),
                lpszClassName: crate::w!("RoveProgressDialog"),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }

            let dpi = unsafe { GetDpiForSystem() }.max(96) as i32;
            let lw = 480;
            let lh = 260;
            let w = px(dpi, lw);
            let h = px(dpi, lh);

            let mut work = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
            let x = work.left + (work.right - work.left - w).clamp(0, work.right - work.left) / 2;
            let y = work.top + (work.bottom - work.top - h).clamp(0, work.bottom - work.top) / 2;

            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
            let ex_style = WS_EX_APPWINDOW | WS_EX_WINDOWEDGE;

            let hwnd = CreateWindowExW(
                ex_style,
                crate::w!("RoveProgressDialog"),
                crate::w!("Rove  •  Extracting"),
                style,
                x,
                y,
                w,
                h,
                NULL_HWND,
                NULL_HMENU,
                module,
                null_mut(),
            );
            if hwnd.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }

            let bg_brush = CreateSolidBrush(0x1F1818);

            let mut dlg = Self {
                hwnd,
                dpi,
                archive_name: archive_name.to_owned(),
                current_file: String::new(),
                percentage: 0.0,
                speed: String::new(),
                elapsed: String::new(),
                remaining: None,
                cancel_requested: false,
                bg_brush,
                created: Instant::now(),
            };

            dlg.create_controls();
            dlg.layout_controls();

            Ok(Box::new(dlg))
        }
    }

    unsafe fn create_controls(&mut self) {
        let parent = self.hwnd;
        let dpi = self.dpi;

        let make_font = |size: i32, weight: i32| -> HFONT {
            let h = -(size * dpi / 96);
            CreateFontW(
                h, 0, 0, 0, weight, 0, 0, 0,
                DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY, 0, crate::w!("Segoe UI"),
            )
        };

        let body_font = make_font(13, 400);
        let control_font = make_font(13, 500);

        let create_static = |text: &str, id: usize| -> HWND {
            CreateWindowExW(
                0, crate::w!("STATIC"), wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE, 0, 0, 0, 0, parent, id as HMENU,
                GetModuleHandleW(null_mut()), null_mut(),
            )
        };
        let create_edit = |id: usize| -> HWND {
            CreateWindowExW(
                WS_EX_CLIENTEDGE, crate::w!("EDIT"), null_mut(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
                0, 0, 0, 0, parent, id as HMENU, GetModuleHandleW(null_mut()), null_mut(),
            )
        };
        let create_button = |text: &str, id: usize| -> HWND {
            CreateWindowExW(
                0, crate::w!("BUTTON"), wide(text).as_ptr(),
                BS_OWNERDRAW | WS_TABSTOP | WS_CHILD | WS_VISIBLE,
                0, 0, 0, 0, parent, id as HMENU, GetModuleHandleW(null_mut()), null_mut(),
            )
        };

        let _archive = create_static(&self.archive_name, PROG_ARCHIVE_NAME);
        let _current = create_static("", PROG_CURRENT_FILE);
        let _bar = create_static("", PROG_PROGRESS_BAR);
        let _pct = create_static("0%", PROG_PERCENTAGE);
        let _speed = create_static("", PROG_SPEED);
        let _elapsed = create_static("", PROG_ELAPSED);
        let _remaining = create_static("", PROG_REMAINING);
        let _cancel = create_button("Cancel", PROG_CANCEL);

        // Fonts
        let font_for = |id: usize| -> HFONT {
            if id == PROG_ARCHIVE_NAME || id == PROG_CURRENT_FILE { body_font }
            else { control_font }
        };
        for id in [
            PROG_ARCHIVE_NAME, PROG_CURRENT_FILE, PROG_PROGRESS_BAR, PROG_PERCENTAGE,
            PROG_SPEED, PROG_ELAPSED, PROG_REMAINING, PROG_CANCEL,
        ] {
            if let Some(h) = get_dlg_item(parent, id) {
                SendMessageW(h, WM_SETFONT, font_for(id) as usize, 0);
            }
        }

        for f in [body_font, control_font] {
            if !f.is_null() { DeleteObject(f); }
        }
    }

    fn layout_controls(&mut self) {
        let parent = self.hwnd;
        let dpi = self.dpi;
        let client_w = 480;
        let pad = OUTER_PAD;
        let mut y = pad;

        // Archive name
        let (_aw, ah) = measure_text_size(parent, &self.archive_name, 13, 400);
        self.set_rect(
            PROG_ARCHIVE_NAME,
            LogRect::new(pad, y, client_w - 2 * pad, ah.max(17)),
        );
        y += ah.max(17) + SECTION_SPACE;

        // Current file
        let (_cw, ch) = measure_text_size(parent, &self.current_file, 13, 400);
        self.set_rect(
            PROG_CURRENT_FILE,
            LogRect::new(pad, y, client_w - 2 * pad, ch.max(17)),
        );
        y += ch.max(17) + SECTION_SPACE;

        // Progress bar area
        self.set_rect(
            PROG_PROGRESS_BAR,
            LogRect::new(pad, y, client_w - 2 * pad, 22),
        );
        y += 22 + CONTROL_SPACE;

        // Percentage
        let (_pw, ph) = measure_text_size(parent, "0%", 13, 500);
        self.set_rect(
            PROG_PERCENTAGE,
            LogRect::new(pad, y, _pw, ph.max(17)),
        );
        y += ph.max(17) + SECTION_SPACE;

        // Stats row: speed, elapsed, remaining
        let (_sw, _) = measure_text_size(parent, "Speed", 13, 400);
        let (_ew, _) = measure_text_size(parent, "Elapsed", 13, 400);
        let (_rw, _) = measure_text_size(parent, "Remaining", 13, 400);

        self.set_rect(
            PROG_SPEED,
            LogRect::new(pad, y, client_w - 2 * pad, 17),
        );
        y += 17 + CONTROL_SPACE;

        self.set_rect(
            PROG_ELAPSED,
            LogRect::new(pad, y, client_w - 2 * pad, 17),
        );
        y += 17 + CONTROL_SPACE;

        self.set_rect(
            PROG_REMAINING,
            LogRect::new(pad, y, client_w - 2 * pad, 17),
        );
        y += 17 + SECTION_SPACE;

        // Cancel button bottom right
        let (_cw, _) = measure_text_size(parent, "Cancel", 13, 500);
        let cancel_w = (_cw + 32).max(100);
        let button_y = 260 - OUTER_PAD - BUTTON_HEIGHT;
        let cancel_x = client_w - OUTER_PAD - cancel_w;
        self.set_rect(
            PROG_CANCEL,
            LogRect::new(cancel_x, button_y, cancel_w, BUTTON_HEIGHT),
        );

        self.update_texts();
    }

    fn set_rect(&self, id: usize, rect: LogRect) {
        let Some(hwnd) = get_dlg_item(self.hwnd, id) else { return };
        let dpi = self.dpi;
        unsafe {
            let _ = SetWindowPos(
                hwnd, NULL_HWND,
                px(dpi, rect.x), px(dpi, rect.y),
                px(dpi, rect.w), px(dpi, rect.h),
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    fn update_texts(&self) {
        unsafe {
            SendMessageW(
                get_dlg_item(self.hwnd, PROG_CURRENT_FILE).expect("current file"),
                WM_SETTEXT, 0, wide(&self.current_file).as_ptr() as LPARAM,
            );
            SendMessageW(
                get_dlg_item(self.hwnd, PROG_PERCENTAGE).expect("percentage"),
                WM_SETTEXT, 0, wide(&format!("{:.1}%", self.percentage)).as_ptr() as LPARAM,
            );
            SendMessageW(
                get_dlg_item(self.hwnd, PROG_SPEED).expect("speed"),
                WM_SETTEXT, 0, wide(&self.speed).as_ptr() as LPARAM,
            );
            SendMessageW(
                get_dlg_item(self.hwnd, PROG_ELAPSED).expect("elapsed"),
                WM_SETTEXT, 0, wide(&self.elapsed).as_ptr() as LPARAM,
            );
            if let Some(ref rem) = self.remaining {
                SendMessageW(
                    get_dlg_item(self.hwnd, PROG_REMAINING).expect("remaining"),
                    WM_SETTEXT, 0, wide(rem).as_ptr() as LPARAM,
                );
            }
        }
    }

    pub fn update_progress(&mut self, current_file: &str, done: u64, total: u64, speed: String, elapsed: String, remaining: Option<String>) {
        self.current_file = current_file.to_owned();
        self.speed = speed;
        self.elapsed = elapsed;
        self.remaining = remaining;
        self.percentage = if total > 0 { done as f32 / total as f32 * 100.0 } else { 0.0 };
        self.update_texts();
        unsafe {
            InvalidateRect(self.hwnd, null_mut(), 1);
        }
    }

    pub fn cancel_requested(&self) -> bool { self.cancel_requested }

    pub fn hwnd(&self) -> HWND { self.hwnd }

    fn wndproc(
        &mut self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_DRAWITEM => {
                if lparam != 0 {
                    unsafe { self.draw_control(&*(lparam as *const DRAWITEMSTRUCT)); }
                }
                Some(1)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                Some(unsafe { self.control_colors(wparam as HDC, lparam as HWND) })
            }
            WM_ERASEBKGND => {
                unsafe { self.paint_background(wparam as HDC); }
                Some(1)
            }
            WM_PAINT => {
                unsafe { self.paint(); }
                Some(0)
            }
            WM_COMMAND => {
                let id = (wparam & 0xFFFF) as usize;
                if id == PROG_CANCEL {
                    self.cancel_requested = true;
                    unsafe { SendMessageW(get_dlg_item(self.hwnd, PROG_CANCEL).expect("cancel"), BM_SETCHECK, BST_CHECKED as WPARAM, 0); }
                }
                Some(0)
            }
            WM_DPICHANGED => {
                let rect = unsafe { &*(lparam as *const RECT) };
                let new_dpi = (wparam & 0xFFFF) as i32;
                self.dpi = new_dpi.max(96);
                unsafe {
                    SetWindowPos(hwnd, NULL_HWND, rect.left, rect.top,
                        rect.right - rect.left, rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE);
                }
                self.layout_controls();
                Some(0)
            }
            WM_GETMINMAXINFO => {
                let mmi = unsafe { &mut *(lparam as *mut MINMAXINFO) };
                let dpi = self.dpi;
                mmi.ptMinTrackSize.x = px(dpi, 420);
                mmi.ptMinTrackSize.y = px(dpi, 220);
                Some(0)
            }
            WM_CLOSE => {
                self.cancel_requested = true;
                unsafe { DestroyWindow(hwnd); }
                Some(0)
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0); }
                Some(0)
            }
            _ => None,
        }
    }

    unsafe fn paint_background(&self, dc: HDC) {
        let mut rect = RECT::default();
        GetClientRect(self.hwnd, &mut rect);
        FillRect(dc, &rect, self.bg_brush);
    }

    unsafe fn paint(&self) {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(self.hwnd, &mut paint);
        if !dc.is_null() {
            self.paint_background(dc);
            self.draw_progress_bar(dc);
            EndPaint(self.hwnd, &paint);
        }
    }

    unsafe fn draw_progress_bar(&self, dc: HDC) {
        if let Some(h) = get_dlg_item(self.hwnd, PROG_PROGRESS_BAR) {
            let mut rect = RECT::default();
            GetClientRect(h, &mut rect);
            // Background
            FillRect(dc, &rect, GetStockObject(DC_BRUSH) as HBRUSH);
            // Filled portion
            if self.percentage > 0.0 {
                let fill_w = ((rect.right - rect.left) as f32 * (self.percentage / 100.0).min(1.0)) as i32;
                if fill_w > 0 {
                    let fill = RECT { left: rect.left, top: rect.top, right: rect.left + fill_w, bottom: rect.bottom };
                    SetDCBrushColor(dc, colorref(0x7C3AED));
                    FillRect(dc, &fill, GetStockObject(DC_BRUSH) as HBRUSH);
                }
            }
        }
    }

    unsafe fn control_colors(&self, dc: HDC, _hwnd: HWND) -> LRESULT {
        SetTextColor(dc, colorref(0xF4F4F5));
        SetBkColor(dc, colorref(0x22222C));
        SetDCBrushColor(dc, colorref(0x22222C));
        self.bg_brush as LRESULT
    }

    unsafe fn draw_control(&self, item: &DRAWITEMSTRUCT) {
        let id = item.CtlID as usize;
        let r = LogRect {
            x: unscale(self.dpi, item.rcItem.left),
            y: unscale(self.dpi, item.rcItem.top),
            w: unscale(self.dpi, item.rcItem.right - item.rcItem.left),
            h: unscale(self.dpi, item.rcItem.bottom - item.rcItem.top),
        };
        let dc = DrawCtx::new(self.hwnd, item.hDC).expect("draw context");
        match id {
            PROG_CANCEL => {
                let label = self.control_text(id);
                draw_button(&dc, r, &label, item.itemState, false);
            }
            _ => {}
        }
    }

    fn control_text(&self, id: usize) -> String {
        unsafe {
            let h = GetDlgItem(self.hwnd, id as i32);
            if h.is_null() { return String::new(); }
            let n = GetWindowTextLengthW(h).max(0) + 1;
            let mut buf = vec![0u16; n as usize];
            let count = GetWindowTextW(h, buf.as_mut_ptr(), n);
            String::from_utf16_lossy(&buf[..count.max(0) as usize])
        }
    }
}

impl Drop for ProgressDialog {
    fn drop(&mut self) {
        if !self.bg_brush.is_null() {
            unsafe { DeleteObject(self.bg_brush); }
        }
    }
}

//-----------------------------------------------------------------------------
// Window procedure
//-----------------------------------------------------------------------------

unsafe extern "system" fn wndproc(
    hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCREATE => 1,
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ProgressDialog;
            if !ptr.is_null() {
                unsafe { let _ = Box::from_raw(ptr); }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            0
        }
        _ => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ProgressDialog;
            if ptr.is_null() {
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            }
            let dialog = &mut *ptr;
            if let Some(result) = dialog.wndproc(hwnd, msg, wparam, lparam) {
                return result;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

//-----------------------------------------------------------------------------
// Entry point (standalone test)
//-----------------------------------------------------------------------------

pub fn run() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let archive_name = args.get(1).map(|s| s.as_str()).unwrap_or("test.zip");

    unsafe {
        let dialog = match ProgressDialog::new(archive_name) {
            Ok(d) => d,
            Err(e) => {
                let _ = MessageBoxW(
                    NULL_HWND,
                    wide(&format!("Could not create progress dialog: {e}")).as_ptr(),
                    crate::w!("Rove"),
                    MB_OK | MB_ICONERROR,
                );
                return false;
            }
        };

        let hwnd = dialog.hwnd();
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(dialog) as *mut ProgressDialog as isize);

        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);

        let mut msg = MSG::default();
        loop {
            let result = GetMessageW(&mut msg, NULL_HWND, 0, 0);
            if result <= 0 { break; }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        true
    }
}
