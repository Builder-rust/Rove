//! Main archive manager window for Rove.
//!
//! Traditional file-manager layout (~1000 x 650 logical pixels):
//!   Toolbar (Open, Add, Extract, Test, Settings)
//!   Archive contents table (list view)
//!   Bottom status bar
//!
//! Uses the same measured layout and owner-drawn rendering system as the
//! dialogs.

use crate::win32::draw::{colorref, draw_button, DrawCtx, Palette};
use crate::win32::layout::{measure_text_size, scale, unscale, LogRect, OUTER_PAD, SECTION_SPACE, CONTROL_SPACE};
use crate::win32::raw::*;
use std::ptr::{null, null_mut};

//-----------------------------------------------------------------------------
// Control identifiers
//-----------------------------------------------------------------------------

const MAIN_TOOLBAR: usize = 500;
const MAIN_LISTVIEW: usize = 501;
const MAIN_STATUSBAR: usize = 502;
const MAIN_BTN_OPEN: usize = 510;
const MAIN_BTN_ADD: usize = 511;
const MAIN_BTN_EXTRACT: usize = 512;
const MAIN_BTN_TEST: usize = 513;
const MAIN_BTN_SETTINGS: usize = 514;

const TOOLBAR_BUTTONS: [(usize, &str, bool); 5] = [
    (MAIN_BTN_OPEN, "Open", false),
    (MAIN_BTN_ADD, "Add", false),
    (MAIN_BTN_EXTRACT, "Extract", false),
    (MAIN_BTN_TEST, "Test", false),
    (MAIN_BTN_SETTINGS, "Settings", false),
];

//-----------------------------------------------------------------------------
// Main window
//-----------------------------------------------------------------------------

pub struct MainWindow {
    hwnd: HWND,
    dpi: i32,
    bg_brush: HBRUSH,
    listview_hwnd: HWND,
    statusbar_hwnd: HWND,
    toolbar_height: i32,
    status_height: i32,
    hover: Option<usize>,
    focused: Option<usize>,
}

impl MainWindow {
    pub fn new() -> Result<Box<Self>, String> {
        unsafe {
            let module = GetModuleHandleW(null::<u16>());
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: module,
                hCursor: LoadCursorW(NULL_HINSTANCE, IDC_ARROW),
                lpszClassName: crate::w!("RoveMainWindow"),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }

            // Initialize common controls for list view.
            let icc = INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as DWORD,
                dwICC: ICC_LISTVIEW_CLASSES | ICC_WIN95_CLASSES,
            };
            InitCommonControlsEx(&icc);

            let dpi = unsafe { GetDpiForSystem().max(96) as i32 };
            let lw = 1000;
            let lh = 650;
            let w = px(dpi, lw);
            let h = px(dpi, lh);

            let mut work = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
            let x = work.left + (work.right - work.left - w).clamp(0, work.right - work.left) / 2;
            let y = work.top + (work.bottom - work.top - h).clamp(0, work.bottom - work.top) / 2;

            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX
                | WS_MAXIMIZEBOX | WS_THICKFRAME | WS_CLIPCHILDREN;
            let ex_style = WS_EX_APPWINDOW | WS_EX_WINDOWEDGE;

            let hwnd = CreateWindowExW(
                ex_style,
                crate::w!("RoveMainWindow"),
                crate::w!("Rove  •  Archive manager"),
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

            let mut win = Self {
                hwnd,
                dpi,
                bg_brush,
                listview_hwnd: NULL_HWND,
                statusbar_hwnd: NULL_HWND,
                toolbar_height: 0,
                status_height: 0,
                hover: None,
                focused: None,
            };

            win.create_controls();
            win.layout_controls();

            Ok(Box::new(win))
        }
    }

    unsafe fn create_controls(&mut self) {
        let parent = self.hwnd;
        let dpi = self.dpi;

        // Toolbar - owner-drawn region (no child window; drawn manually in WM_PAINT).
        let (tb_w, tb_h) = self.compute_toolbar_size();
        self.toolbar_height = tb_h;
        let add = CreateWindowExW(
            0, crate::w!("BUTTON"), crate::w!("Add"), WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW,
            0, 0, 0, 0, parent, MAIN_BTN_ADD as HMENU, GetModuleHandleW(null()), null_mut(),
        );
        SendMessageW(add, WM_SETFONT, GetStockObject(DEFAULT_GUI_FONT) as WPARAM, 0);

        // List view for archive contents.
        let lv_style = WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_HSCROLL
            | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER
            | LVS_NOLABELWRAP;
        self.listview_hwnd = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            wc_listvieww(),
            null_mut(),
            lv_style,
            0, 0, 0, 0,
            parent, MAIN_LISTVIEW as HMENU,
            GetModuleHandleW(null_mut()), null_mut(),
        );

        // Add columns.
        let columns: &[(&str, i32, u32)] = &[
            ("Name", 260, LVCFMT_LEFT),
            ("Original size", 110, LVCFMT_RIGHT),
            ("Compressed size", 110, LVCFMT_RIGHT),
            ("Type", 80, LVCFMT_LEFT),
            ("Modified", 120, LVCFMT_LEFT),
            ("Encrypted", 80, LVCFMT_CENTER),
        ];
        for (i, (title, width, fmt)) in columns.iter().enumerate() {
            let mut col = LVCOLUMNW {
                mask: LVCF_FMT | LVCF_WIDTH | LVCF_TEXT,
                fmt: *fmt as i32,
                cx: *width,
                pszText: wide(title).as_mut_ptr(),
                cchTextMax: title.len() as i32,
                iSubItem: i as i32,
                ..Default::default()
            };
            SendMessageW(
                self.listview_hwnd,
                LVM_SETCOLUMNW,
                i as WPARAM,
                &col as *const LVCOLUMNW as LPARAM,
            );
        }
        // Extended styles: full row select + grid lines + double buffer.
        let ex_style = SendMessageW(
            self.listview_hwnd,
            LVM_GETEXTENDEDLISTVIEWSTYLE,
            0,
            0,
        ) as DWORD;
        SendMessageW(
            self.listview_hwnd,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (ex_style | LVS_EX_FULLROWSELECT | LVS_EX_GRIDLINES | LVS_EX_DOUBLEBUFFER) as LPARAM,
        );

        // Status bar.
        self.statusbar_hwnd = CreateWindowExW(
            0,
            wc_statusbar32(),
            null_mut(),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0, 0, 0, 0,
            parent, MAIN_STATUSBAR as HMENU,
            GetModuleHandleW(null_mut()), null_mut(),
        );
        SendMessageW(
            self.statusbar_hwnd,
            SB_SETTEXTW,
            0,
            crate::w!("Ready") as LPARAM,
        );
        self.status_height = 28; // will be adjusted on size
    }

    fn compute_toolbar_size(&self) -> (i32, i32) {
        let dpi = self.dpi;
        let mut max_w = 0;
        for (_id, label, _) in TOOLBAR_BUTTONS {
            let (w, _) = measure_text_size(self.hwnd, label, 13, 500);
            let bw = (w + 32).max(90);
            max_w = max_w.max(bw);
        }
        let gaps = TOOLBAR_BUTTONS.len() - 1;
        let total_w = max_w * TOOLBAR_BUTTONS.len() as i32 + CONTROL_SPACE * gaps as i32 + OUTER_PAD * 2;
        let h = measure_text_size(self.hwnd, "Open", 13, 500).1 + 16;
        (total_w.max(400), h.max(34))
    }

    fn layout_controls(&mut self) {
        let parent = self.hwnd;
        let dpi = self.dpi;
        let mut client = RECT::default();
        unsafe { GetClientRect(parent, &mut client); }
        let cw = client.right - client.left;
        let ch = client.bottom - client.top;

        let lw = unscale(dpi, cw);
        let lh = unscale(dpi, ch);

        // Toolbar at top.
        let (tb_w, tb_h) = self.compute_toolbar_size();
        self.toolbar_height = tb_h;
        let open_width = (measure_text_size(self.hwnd, "Open", 13, 500).0 + 32).max(90);
        let add_width = (measure_text_size(self.hwnd, "Add", 13, 500).0 + 32).max(90);
        unsafe {
            SetWindowPos(GetDlgItem(parent, MAIN_BTN_ADD as i32), NULL_HWND,
                px(dpi, OUTER_PAD + open_width + CONTROL_SPACE), px(dpi, OUTER_PAD),
                px(dpi, add_width), px(dpi, tb_h), SWP_NOZORDER | SWP_NOACTIVATE);
        }

        // List view below toolbar.
        let lv_top = OUTER_PAD + tb_h + SECTION_SPACE;
        let lv_bottom = lh - OUTER_PAD - self.status_height - SECTION_SPACE;
        let lv_h = (lv_bottom - lv_top).max(100);
        unsafe {
            SetWindowPos(
                self.listview_hwnd, NULL_HWND,
                px(dpi, OUTER_PAD), px(dpi, lv_top),
                px(dpi, lw - 2 * OUTER_PAD), px(dpi, lv_h),
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }

        // Status bar at bottom.
        unsafe {
            SendMessageW(self.statusbar_hwnd, WM_SIZE, 0, 0);
            SendMessageW(
                self.statusbar_hwnd,
                SB_SETTEXTW,
                0,
                crate::w!("Ready") as LPARAM,
            );
        }
    }

    fn set_status(&self, text: &str) {
        unsafe {
            SendMessageW(
                self.statusbar_hwnd,
                SB_SETTEXTW,
                0,
                wide(text).as_ptr() as LPARAM,
            );
        }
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
                self.command(id);
                Some(0)
            }
            WM_SIZE => {
                if wparam != SIZE_MINIMIZED as usize {
                    self.layout_controls();
                }
                Some(0)
            }
            WM_NOTIFY => {
                if lparam != 0 {
                    let nmhdr = unsafe { &*(lparam as *const NMHDR) };
                    match nmhdr.code {
                        // Handle list view notifications if needed.
                        _ => {}
                    }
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
                mmi.ptMinTrackSize.x = px(dpi, 700);
                mmi.ptMinTrackSize.y = px(dpi, 500);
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

    fn command(&mut self, id: usize) {
        match id {
            MAIN_BTN_OPEN => {
                self.set_status("Open archive...");
                // TODO: open file picker and load archive.
            }
            MAIN_BTN_EXTRACT => {
                self.set_status("Extract...");
            }
            MAIN_BTN_TEST => {
                self.set_status("Test archive...");
            }
            MAIN_BTN_SETTINGS => {
                self.set_status("Settings...");
            }
            _ => {}
        }
        unsafe { InvalidateRect(self.hwnd, null_mut(), 1); }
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
            self.draw_toolbar(dc);
            EndPaint(self.hwnd, &paint);
        }
    }

    unsafe fn draw_toolbar(&self, dc: HDC) {
        let p = Palette::dark();
        // Toolbar background.
        let tb_w = self.compute_toolbar_size().0;
        let rect = RECT {
            left: px(self.dpi, OUTER_PAD),
            top: px(self.dpi, OUTER_PAD),
            right: px(self.dpi, OUTER_PAD + tb_w),
            bottom: px(self.dpi, OUTER_PAD + self.toolbar_height),
        };
        SetDCBrushColor(dc, colorref(0x22222C));
        FillRect(dc, &rect, GetStockObject(DC_BRUSH) as HBRUSH);

        // Draw toolbar buttons.
        let mut x = OUTER_PAD;
        let btn_h = self.toolbar_height;
        for (id, label, _) in TOOLBAR_BUTTONS {
            let (w, _) = measure_text_size(self.hwnd, label, 13, 500);
            let bw = (w + 32).max(90);
            let r = LogRect::new(x, OUTER_PAD, bw, btn_h);
            let state = if self.focused == Some(id) { ODS_SELECTED } else { 0 };
            if id != MAIN_BTN_ADD {
                draw_button(&DrawCtx::new(self.hwnd, dc).expect("dc"), r, label, state, false);
            }
            x += bw + CONTROL_SPACE;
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
            MAIN_BTN_OPEN | MAIN_BTN_ADD | MAIN_BTN_EXTRACT | MAIN_BTN_TEST | MAIN_BTN_SETTINGS => {
                let label = self.control_text(id);
                let is_default = matches!(id, MAIN_BTN_EXTRACT);
                draw_button(&dc, r, &label, item.itemState, is_default);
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

impl Drop for MainWindow {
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
        WM_COMMAND if wparam as u16 as usize == MAIN_BTN_ADD => {
            // The owned Create dialog pumps messages to the manager. Do not
            // borrow manager state across its modal loop.
            super::create::run(hwnd, Vec::new(), "7z", false);
            0
        }
        WM_NCCREATE => 1,
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MainWindow;
            if !ptr.is_null() {
                unsafe { let _ = Box::from_raw(ptr); }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            0
        }
        _ => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MainWindow;
            if ptr.is_null() {
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            }
            let win = &mut *ptr;
            if let Some(result) = win.wndproc(hwnd, msg, wparam, lparam) {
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
    unsafe {
        let mut win = match MainWindow::new() {
            Ok(d) => d,
            Err(e) => {
                let _ = MessageBoxW(
                    NULL_HWND,
                    wide(&format!("Could not create main window: {e}")).as_ptr(),
                    crate::w!("Rove"),
                    MB_OK | MB_ICONERROR,
                );
                return false;
            }
        };

        let hwnd = win.hwnd();
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(win) as *mut MainWindow as isize);

        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);

        use windows_sys::Win32::UI::WindowsAndMessaging as sdk;
        let mut msg = sdk::MSG::default();
        loop {
            let result = sdk::GetMessageW(&mut msg, NULL_HWND, 0, 0);
            if result <= 0 { break; }
            if sdk::IsDialogMessageW(hwnd, &msg) == 0 {
                sdk::TranslateMessage(&msg);
                sdk::DispatchMessageW(&msg);
            }
        }
        true
    }
}

// Shared helpers are in raw.rs (px, wide, get_dlg_item).
