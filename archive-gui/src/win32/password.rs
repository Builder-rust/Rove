//! Password dialog for Rove.
//!
//! Compact (~420 x 280 logical pixels) dialog shown when an archive requires
//! a password. Follows the same owner-drawn, measured-layout pattern as the
//! extraction dialog.

use crate::win32::draw::{colorref, draw_button, draw_checkbox, draw_radio, DrawCtx};
use crate::win32::layout::{
    measure_text_size, scale, unscale, LogRect, BUTTON_HEIGHT, CONTROL_SPACE, INDICATOR,
    INPUT_HEIGHT, OPTION_ROW, OUTER_PAD, RELATED_SPACE, SECTION_SPACE,
};
use crate::win32::raw::*;
use std::ptr::{null, null_mut};

const PWD_ARCHIVE_HEADING: usize = 300;
const PWD_SUBTITLE: usize = 301;
const PWD_ARCHIVE_NAME: usize = 302;
const PWD_ENC_NAME: usize = 303;
const PWD_PASSWORD_LABEL: usize = 304;
const PWD_PASSWORD_EDIT: usize = 305;
const PWD_SHOW_CHECK: usize = 306;
const PWD_ALL_CHECK: usize = 307;
const PWD_HINT: usize = 308;
const PWD_CANCEL: usize = 309;
const PWD_OK: usize = 310;

//-----------------------------------------------------------------------------
// Password dialog
//-----------------------------------------------------------------------------

pub struct PasswordDialog {
    hwnd: HWND,
    dpi: i32,
    archive_name: String,
    encrypted_name: Option<String>,
    password: String,
    show_password: bool,
    use_for_all: bool,
    hint: String,
    bg_brush: HBRUSH,
}

impl PasswordDialog {
    pub fn new(
        archive_name: &str,
        encrypted_name: Option<&str>,
    ) -> Result<Box<Self>, String> {
        unsafe {
            let module = GetModuleHandleW(null::<u16>());
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: module,
                hCursor: LoadCursorW(NULL_HINSTANCE, IDC_ARROW),
                lpszClassName: crate::w!("RovePasswordDialog"),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }

            let dpi = unsafe { GetDpiForSystem() }.max(96) as i32;
            let lw = 420;
            let lh = 280;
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
                crate::w!("RovePasswordDialog"),
                crate::w!("Rove  •  Enter password"),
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
                encrypted_name: encrypted_name.map(|s| s.to_owned()),
                password: String::new(),
                show_password: false,
                use_for_all: false,
                hint: String::new(),
                bg_brush,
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

        let heading_font = make_font(20, 600);
        let body_font = make_font(13, 400);
        let control_font = make_font(13, 500);

        let create_button = |text: &str, id: usize| -> HWND {
            CreateWindowExW(
                0, crate::w!("BUTTON"), wide(text).as_ptr(),
                BS_OWNERDRAW | WS_TABSTOP | WS_CHILD | WS_VISIBLE,
                0, 0, 0, 0, parent, id as HMENU, GetModuleHandleW(null_mut()), null_mut(),
            )
        };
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

        // Owner-drawn interactive controls.
        let _cancel = create_button("Cancel", PWD_CANCEL);
        let _ok = create_button("OK", PWD_OK);
        let _show = create_button("Show password", PWD_SHOW_CHECK);
        let _all = create_button("Use for all encrypted files", PWD_ALL_CHECK);

        // Native static text and edit.
        let _heading = create_static("Enter password", PWD_ARCHIVE_HEADING);
        let _subtitle = create_static("Type the archive password to continue.", PWD_SUBTITLE);
        let _archive = create_static("", PWD_ARCHIVE_NAME);
        let _enc = create_static("", PWD_ENC_NAME);
        let _pwd_label = create_static("Password", PWD_PASSWORD_LABEL);
        let _pwd_edit = create_edit(PWD_PASSWORD_EDIT);

        // Password edit: password mode by default.
        SendMessageW(
            get_dlg_item(parent, PWD_PASSWORD_EDIT).expect("password edit"),
            EM_SETCUEBANNER, 0, wide("Password").as_ptr() as LPARAM,
        );
        SendMessageW(
            get_dlg_item(parent, PWD_PASSWORD_EDIT).expect("password edit"),
            EM_SETLIMITTEXT, 4096, 0,
        );

        // Initial check states.
        let set_check = |id, checked| {
            let h = get_dlg_item(parent, id).expect("control exists");
            SendMessageW(
                h, BM_SETCHECK,
                if checked { BST_CHECKED } else { BST_UNCHECKED } as WPARAM,
                0,
            )
        };
        set_check(PWD_SHOW_CHECK, false);
        set_check(PWD_ALL_CHECK, false);

        // Apply fonts.
        let font_for = |id: usize| -> HFONT {
            if id == PWD_ARCHIVE_HEADING { heading_font }
            else if id == PWD_ARCHIVE_NAME || id == PWD_ENC_NAME || id == PWD_PASSWORD_LABEL {
                body_font
            } else { control_font }
        };
        for id in [
            PWD_ARCHIVE_HEADING, PWD_SUBTITLE, PWD_ARCHIVE_NAME, PWD_ENC_NAME,
            PWD_PASSWORD_LABEL, PWD_PASSWORD_EDIT, PWD_SHOW_CHECK, PWD_ALL_CHECK,
            PWD_HINT, PWD_CANCEL, PWD_OK,
        ] {
            if let Some(h) = get_dlg_item(parent, id) {
                SendMessageW(h, WM_SETFONT, font_for(id) as usize, 0);
            }
        }

        // Archive name text.
        SendMessageW(
            get_dlg_item(parent, PWD_ARCHIVE_NAME).expect("archive name"),
            WM_SETTEXT, 0, wide(&self.archive_name).as_ptr() as LPARAM,
        );

        // Encrypted filename text.
        if let Some(ref enc) = self.encrypted_name {
            SendMessageW(
                get_dlg_item(parent, PWD_ENC_NAME).expect("encrypted name"),
                WM_SETTEXT, 0, wide(enc).as_ptr() as LPARAM,
            );
        }

        // Delete temporary fonts.
        for f in [heading_font, body_font, control_font] {
            if !f.is_null() { DeleteObject(f); }
        }
    }

    fn layout_controls(&mut self) {
        let parent = self.hwnd;
        let dpi = self.dpi;
        let client_w = 420;
        let pad = OUTER_PAD;
        let mut y = pad;

        // Heading.
        let (hw, hh) = measure_text_size(parent, "Enter password", 20, 600);
        self.set_rect(PWD_ARCHIVE_HEADING, LogRect::new(pad, y, hw.max(200), hh.max(20)));
        y += hh.max(20) + 8;

        // Subtitle.
        let sub = "Type the archive password to continue.";
        let (sw, sh) = measure_text_size(parent, sub, 13, 400);
        self.set_rect(PWD_SUBTITLE, LogRect::new(pad, y, sw, sh.max(17)));
        y += sh.max(17) + 16;

        // Archive name.
        let (_aw, ah) = measure_text_size(parent, &self.archive_name, 13, 400);
        self.set_rect(
            PWD_ARCHIVE_NAME,
            LogRect::new(pad, y, client_w - 2 * pad, ah.max(17)),
        );
        y += ah.max(17) + 6;

        // Encrypted filename (if any).
        if let Some(ref enc) = self.encrypted_name {
            let (_ew, eh) = measure_text_size(parent, enc, 13, 400);
            self.set_rect(
                PWD_ENC_NAME,
                LogRect::new(pad, y, client_w - 2 * pad, eh.max(17)),
            );
            y += eh.max(17) + 10;
        }

        // Password label.
        let (lw, lh_) = measure_text_size(parent, "Password", 13, 400);
        self.set_rect(
            PWD_PASSWORD_LABEL,
            LogRect::new(pad, y, lw, lh_.max(17)),
        );
        y += lh_.max(17) + 6;

        // Password edit (full width).
        self.set_rect(
            PWD_PASSWORD_EDIT,
            LogRect::new(pad, y, client_w - 2 * pad, INPUT_HEIGHT),
        );
        y += INPUT_HEIGHT + CONTROL_SPACE;

        // Show password checkbox.
        let (_cw, ch) = measure_text_size(parent, "Show password", 13, 500);
        let cw = INDICATOR + CONTROL_SPACE + _cw;
        self.set_rect(
            PWD_SHOW_CHECK,
            LogRect::new(pad, y, cw, ch.max(OPTION_ROW)),
        );
        y += ch.max(OPTION_ROW) + CONTROL_SPACE;

        // Use for all encrypted files checkbox.
        let (_aw2, ah2) = measure_text_size(parent, "Use for all encrypted files", 13, 500);
        let aw2 = INDICATOR + CONTROL_SPACE + _aw2;
        self.set_rect(
            PWD_ALL_CHECK,
            LogRect::new(pad, y, aw2, ah2.max(OPTION_ROW)),
        );
        y += ah2.max(OPTION_ROW) + SECTION_SPACE;

        // Hint text (error messages).
        self.set_rect(
            PWD_HINT,
            LogRect::new(pad, y, client_w - 2 * pad, 20),
        );
        y += 20 + SECTION_SPACE;

        // Footer buttons: Cancel + OK, bottom right.
        let (_cw2, _) = measure_text_size(parent, "Cancel", 13, 500);
        let cancel_w = (_cw2 + 32).max(100);
        let (_ow2, _) = measure_text_size(parent, "OK", 13, 500);
        let ok_w = (_ow2 + 32).max(100);
        let button_y = 280 - OUTER_PAD - BUTTON_HEIGHT;
        let ok_x = client_w - OUTER_PAD - ok_w;
        let cancel_x = ok_x - CONTROL_SPACE - cancel_w;
        self.set_rect(
            PWD_CANCEL,
            LogRect::new(cancel_x, button_y, cancel_w, BUTTON_HEIGHT),
        );
        self.set_rect(
            PWD_OK,
            LogRect::new(ok_x, button_y, ok_w, BUTTON_HEIGHT),
        );

        // Disable OK until password entered.
        self.update_ok_enabled();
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

    fn update_ok_enabled(&self) {
        let ready = !self.password.trim().is_empty();
        if let Some(h) = get_dlg_item(self.hwnd, PWD_OK) {
            unsafe { EnableWindow(h, ready as i32); }
        }
    }

    fn set_hint(&mut self, text: &str) {
        self.hint = text.to_owned();
        if let Some(h) = get_dlg_item(self.hwnd, PWD_HINT) {
            unsafe {
                SendMessageW(h, WM_SETTEXT, 0, wide(text).as_ptr() as LPARAM);
            }
        }
        unsafe { InvalidateRect(self.hwnd, null(), 1); }
    }

    fn hwnd(&self) -> HWND { self.hwnd }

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
                let notify = (wparam >> 16) as u32;
                self.command(id, notify);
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
                mmi.ptMinTrackSize.x = px(dpi, 380);
                mmi.ptMinTrackSize.y = px(dpi, 240);
                mmi.ptMaxTrackSize.x = px(dpi, 700);
                mmi.ptMaxTrackSize.y = px(dpi, 450);
                Some(0)
            }
            WM_CLOSE => {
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
            EndPaint(self.hwnd, &paint);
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
            PWD_CANCEL | PWD_OK => {
                let label = self.control_text(id);
                draw_button(&dc, r, &label, item.itemState, id == PWD_OK);
            }
            PWD_SHOW_CHECK | PWD_ALL_CHECK => {
                let label = self.control_text(id);
                let state = if item.itemState & ODS_CHECKED != 0 {
                    item.itemState | ODS_CHECKED
                } else {
                    item.itemState & !ODS_CHECKED
                };
                draw_checkbox(&dc, r, &label, state);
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

    fn command(&mut self, id: usize, notify: u32) {
        match id {
            PWD_CANCEL => {
                unsafe { DestroyWindow(self.hwnd); }
            }
            PWD_OK => {
                if self.password.trim().is_empty() { return; }
                self.do_ok();
            }
            PWD_SHOW_CHECK => {
                self.toggle_show();
                self.refresh_controls();
            }
            PWD_ALL_CHECK => {
                self.toggle_all();
                self.refresh_controls();
            }
            PWD_PASSWORD_EDIT if notify == EN_CHANGE as u32 => {
                self.password = self.edit_text(PWD_PASSWORD_EDIT);
                self.update_ok_enabled();
            }
            _ => {}
        }
    }

    fn toggle_show(&mut self) {
        let h = match get_dlg_item(self.hwnd, PWD_SHOW_CHECK) {
            Some(h) => h, None => return,
        };
        let state = unsafe { SendMessageW(h, BM_GETCHECK, 0, 0) };
        let checked = state as u32 != BST_CHECKED;
        unsafe {
            SendMessageW(h, BM_SETCHECK, if checked { BST_CHECKED } else { BST_UNCHECKED } as WPARAM, 0);
        }
        self.show_password = checked;
        // Toggle ES_PASSWORD style.
        let edit = get_dlg_item(self.hwnd, PWD_PASSWORD_EDIT).expect("password edit");
        unsafe {
            let mut new_style = GetWindowLongPtrW(edit, GWL_STYLE) as u32;
            if checked {
                new_style &= !ES_PASSWORD;
            } else {
                new_style |= ES_PASSWORD;
            }
            SetWindowLongPtrW(edit, GWL_STYLE, new_style as _);
            SendMessageW(edit, EM_SETCUEBANNER, 0,
                if checked { wide("Password").as_ptr() as LPARAM } else { wide("").as_ptr() as LPARAM });
        }
    }

    fn toggle_all(&mut self) {
        let h = match get_dlg_item(self.hwnd, PWD_ALL_CHECK) {
            Some(h) => h, None => return,
        };
        let state = unsafe { SendMessageW(h, BM_GETCHECK, 0, 0) };
        let checked = state as u32 != BST_CHECKED;
        unsafe {
            SendMessageW(h, BM_SETCHECK, if checked { BST_CHECKED } else { BST_UNCHECKED } as WPARAM, 0);
        }
        self.use_for_all = checked;
    }

    fn refresh_controls(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null(), 1);
            for id in [PWD_SHOW_CHECK, PWD_ALL_CHECK] {
                if let Some(h) = get_dlg_item(self.hwnd, id) {
                    InvalidateRect(h, null(), 1);
                }
            }
            UpdateWindow(self.hwnd);
        }
    }

    fn edit_text(&self, id: usize) -> String {
        unsafe {
            let h = GetDlgItem(self.hwnd, id as i32);
            if h.is_null() { return String::new(); }
            let n = GetWindowTextLengthW(h).max(0) + 1;
            let mut buf = vec![0u16; n as usize];
            let count = GetWindowTextW(h, buf.as_mut_ptr(), n);
            String::from_utf16_lossy(&buf[..count.max(0) as usize])
        }
    }

    fn do_ok(&self) {
        // Wiring to the compression engine is added once this dialog is
        // visually validated.
        unsafe { DestroyWindow(self.hwnd); }
    }
}

impl Drop for PasswordDialog {
    fn drop(&mut self) {
        if !self.bg_brush.is_null() {
            unsafe { DeleteObject(self.bg_brush); }
        }
    }
}

//-----------------------------------------------------------------------------
// Window procedure shared across dialog instances
//-----------------------------------------------------------------------------

unsafe extern "system" fn wndproc(
    hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCREATE => 1,
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PasswordDialog;
            if !ptr.is_null() {
                unsafe { let _ = Box::from_raw(ptr); }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            0
        }
        _ => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PasswordDialog;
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
    let encrypted_name = args.get(2).map(|s| s.as_str());

    unsafe {
        let dialog = match PasswordDialog::new(archive_name, encrypted_name) {
            Ok(d) => d,
            Err(e) => {
                let _ = MessageBoxW(
                    NULL_HWND,
                    wide(&format!("Could not create password dialog: {e}")).as_ptr(),
                    crate::w!("Rove"),
                    MB_OK | MB_ICONERROR,
                );
                return false;
            }
        };

        let hwnd = dialog.hwnd();
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(dialog) as *mut PasswordDialog as isize);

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
