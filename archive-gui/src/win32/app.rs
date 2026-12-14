//! Rove native Win32 application — extraction dialog.
//!
//! A clean, lightweight presentation layer built on standard Win32 controls.
//! All interactive controls (push buttons, check boxes, radio buttons) are
//! owner-drawn so the Rove dark theme renders reliably. Text is measured
//! before layout so nothing is truncated or overlapping.

use crate::win32::draw::{colorref, draw_button, draw_checkbox, draw_radio, DrawCtx};
use crate::win32::layout::{
    measure_text_size, scale, unscale, LogRect, BUTTON_HEIGHT, CONTROL_SPACE, INDICATOR,
    INPUT_HEIGHT, OPTION_ROW, OUTER_PAD, RELATED_SPACE, SECTION_SPACE,
};
use crate::win32::raw::*;
use std::ptr::{null, null_mut};

//-----------------------------------------------------------------------------
// Control identifiers
//-----------------------------------------------------------------------------

const IDC_ARCHIVE_HEADING: usize = 200;
const IDC_SUBTITLE: usize = 201;
const IDC_ARCHIVE_NAME: usize = 202;
const IDC_DEST_LABEL: usize = 203;
const IDC_DEST_EDIT: usize = 204;
const IDC_BROWSE: usize = 205;
const IDC_OVERWRITE_HEADING: usize = 206;
const IDC_RADIO_ASK: usize = 207;
const IDC_RADIO_REPLACE: usize = 208;
const IDC_RADIO_SKIP: usize = 209;
const IDC_RADIO_RENAME: usize = 210;
const IDC_OPTIONS_HEADING: usize = 211;
const IDC_CHECK_PRESERVE: usize = 212;
const IDC_CHECK_OPEN: usize = 213;
const IDC_CHECK_KEEP: usize = 214;
const IDC_CANCEL: usize = 215;
const IDC_EXTRACT: usize = 216;

const RADIO_GROUP: [usize; 4] = [
    IDC_RADIO_ASK,
    IDC_RADIO_REPLACE,
    IDC_RADIO_SKIP,
    IDC_RADIO_RENAME,
];

//-----------------------------------------------------------------------------
// Helpers
//-----------------------------------------------------------------------------

fn center_on_monitor(hwnd: HWND, w: i32, h: i32) {
    unsafe {
        let mut work = RECT::default();
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            (&mut work as *mut RECT).cast(),
            0,
        );
        let monitor_w = work.right - work.left;
        let monitor_h = work.bottom - work.top;
        let x = work.left + (monitor_w - w).clamp(0, monitor_w) / 2;
        let y = work.top + (monitor_h - h).clamp(0, monitor_h) / 2;
        SetWindowPos(
            hwnd,
            NULL_HWND,
            x,
            y,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

//-----------------------------------------------------------------------------
// Window procedure. The dialog instance is stored as a thin *mut ExtractionDialog
// in GWLP_USERDATA (a thin pointer fits in an isize).
//-----------------------------------------------------------------------------

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCREATE => 1,
        WM_NCDESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ExtractionDialog;
            if !ptr.is_null() {
                unsafe { let _ = Box::from_raw(ptr); }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            0
        }
        _ => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ExtractionDialog;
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
// Extraction dialog
//-----------------------------------------------------------------------------

pub struct ExtractionDialog {
    hwnd: HWND,
    dpi: i32,
    archive_path: String,
    archive_name: String,
    destination: String,
    /// 0=ask, 1=replace, 2=skip, 3=rename
    overwrite: i32,
    preserve_structure: bool,
    open_folder: bool,
    keep_incomplete: bool,
    bg_brush: HBRUSH,
}

impl ExtractionDialog {
    pub fn new(archive_path: &str) -> Result<Box<Self>, String> {
        unsafe {
            let module = GetModuleHandleW(null::<u16>());
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: module,
                hCursor: LoadCursorW(NULL_HINSTANCE, IDC_ARROW),
                lpszClassName: crate::w!("RoveExtractionDialog"),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }

            let dpi = unsafe { GetDpiForSystem() } as i32;
            let dpi = dpi.max(96);
            let lw = 600;
            let lh = 420;
            let w = px(dpi, lw);
            let h = px(dpi, lh);

            let mut work = RECT::default();
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                (&mut work as *mut RECT).cast(),
                0,
            );
            let x = work.left + (work.right - work.left - w).clamp(0, work.right - work.left) / 2;
            let y = work.top + (work.bottom - work.top - h).clamp(0, work.bottom - work.top) / 2;

            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
            let ex_style = WS_EX_APPWINDOW | WS_EX_WINDOWEDGE;

            let hwnd = CreateWindowExW(
                ex_style,
                crate::w!("RoveExtractionDialog"),
                crate::w!("Rove  •  Extract archive"),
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

            let archive_name = std::path::Path::new(archive_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(archive_path)
                .to_owned();

            // #18181F as a COLORREF (0xBBGGRR).
            let bg_brush = CreateSolidBrush(0x1F1818);

            let mut dlg = Self {
                hwnd,
                dpi,
                archive_path: archive_path.to_owned(),
                archive_name,
                destination: String::new(),
                overwrite: 0,
                preserve_structure: true,
                open_folder: false,
                keep_incomplete: false,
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
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                crate::w!("Segoe UI"),
            )
        };

        let heading_font = make_font(20, 600);
        let section_font = make_font(14, 600);
        let body_font = make_font(13, 400);
        let control_font = make_font(13, 500);

        let create_button = |text: &str, id: usize| -> HWND {
            CreateWindowExW(
                0,
                crate::w!("BUTTON"),
                wide(text).as_ptr(),
                BS_OWNERDRAW | WS_TABSTOP | WS_CHILD | WS_VISIBLE,
                0, 0, 0, 0,
                parent,
                id as HMENU,
                GetModuleHandleW(null_mut()),
                null_mut(),
            )
        };
        let create_static = |text: &str, id: usize| -> HWND {
            CreateWindowExW(
                0,
                crate::w!("STATIC"),
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE,
                0, 0, 0, 0,
                parent,
                id as HMENU,
                GetModuleHandleW(null_mut()),
                null_mut(),
            )
        };
        let create_edit = |id: usize| -> HWND {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                crate::w!("EDIT"),
                null_mut(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL,
                0, 0, 0, 0,
                parent,
                id as HMENU,
                GetModuleHandleW(null_mut()),
                null_mut(),
            )
        };

        // Owner-drawn interactive controls (text set at creation).
        let _browse = create_button("Browse", IDC_BROWSE);
        let _cancel = create_button("Cancel", IDC_CANCEL);
        let _extract = create_button("Extract", IDC_EXTRACT);
        let _radio_ask = create_button("Ask before replacing", IDC_RADIO_ASK);
        let _radio_replace = create_button("Replace existing files", IDC_RADIO_REPLACE);
        let _radio_skip = create_button("Skip existing files", IDC_RADIO_SKIP);
        let _radio_rename = create_button("Rename automatically", IDC_RADIO_RENAME);
        let _check_preserve = create_button("Preserve folder structure", IDC_CHECK_PRESERVE);
        let _check_open = create_button("Open folder when finished", IDC_CHECK_OPEN);
        let _check_keep = create_button("Keep incomplete files", IDC_CHECK_KEEP);

        // Native static text and edit.
        let _heading = create_static("Extract archive", IDC_ARCHIVE_HEADING);
        let _subtitle = create_static("Choose where to extract your files.", IDC_SUBTITLE);
        let _name = create_static("", IDC_ARCHIVE_NAME);
        let _dest_label = create_static("Destination folder", IDC_DEST_LABEL);
        let _dest_edit = create_edit(IDC_DEST_EDIT);

        // Initial check states.
        let set_check = |id, checked| {
            let h = get_dlg_item(parent, id).expect("control exists");
            SendMessageW(
                h,
                BM_SETCHECK,
                if checked {
                    BST_CHECKED as WPARAM
                } else {
                    BST_UNCHECKED as WPARAM
                },
                0,
            )
        };
        set_check(IDC_RADIO_ASK, true);
        for &id in &[IDC_RADIO_REPLACE, IDC_RADIO_SKIP, IDC_RADIO_RENAME] {
            set_check(id, false);
        }
        set_check(IDC_CHECK_PRESERVE, true);
        set_check(IDC_CHECK_OPEN, false);
        set_check(IDC_CHECK_KEEP, false);

        // Apply fonts to every control.
        let font_for = |id: usize| -> HFONT {
            if id == IDC_ARCHIVE_HEADING {
                heading_font
            } else if id == IDC_OVERWRITE_HEADING || id == IDC_OPTIONS_HEADING {
                section_font
            } else if id == IDC_ARCHIVE_NAME || id == IDC_DEST_LABEL {
                body_font
            } else {
                control_font
            }
        };
        for id in [
            IDC_ARCHIVE_HEADING, IDC_SUBTITLE,
            IDC_ARCHIVE_NAME, IDC_DEST_LABEL,
            IDC_DEST_EDIT, IDC_BROWSE, IDC_CANCEL, IDC_EXTRACT,
            IDC_RADIO_ASK, IDC_RADIO_REPLACE, IDC_RADIO_SKIP, IDC_RADIO_RENAME,
            IDC_CHECK_PRESERVE, IDC_CHECK_OPEN, IDC_CHECK_KEEP,
            IDC_OVERWRITE_HEADING, IDC_OPTIONS_HEADING,
        ] {
            if let Some(h) = get_dlg_item(parent, id) {
                SendMessageW(h, WM_SETFONT, font_for(id) as usize, 0);
            }
        }

        // Cue banner on destination edit.
        SendMessageW(
            get_dlg_item(parent, IDC_DEST_EDIT).expect("dest edit exists"),
            EM_SETCUEBANNER,
            0,
            wide("Choose a destination folder").as_ptr() as LPARAM,
        );

        // Archive name text.
        SendMessageW(
            get_dlg_item(parent, IDC_ARCHIVE_NAME).expect("name exists"),
            WM_SETTEXT,
            0,
            wide(&self.archive_name).as_ptr() as LPARAM,
        );

        // Delete the temporary GDI fonts (controls have copied the handles).
        for f in [heading_font, section_font, body_font, control_font] {
            if !f.is_null() {
                DeleteObject(f);
            }
        }
    }

    fn layout_controls(&mut self) {
        let parent = self.hwnd;
        let dpi = self.dpi;
        let client_w = 600;
        let pad = OUTER_PAD;
        let mut y = pad;

        // Heading.
        let (heading_w, heading_h) = measure_text_size(parent, "Extract archive", 20, 600);
        self.set_rect(
            IDC_ARCHIVE_HEADING,
            LogRect::new(pad, y, heading_w.max(200), heading_h.max(20)),
        );
        y += heading_h.max(20) + 8;

        // Subtitle.
        let sub = "Choose where to extract your files.";
        let (sub_w, sub_h) = measure_text_size(parent, sub, 13, 400);
        self.set_rect(
            IDC_SUBTITLE,
            LogRect::new(pad, y, sub_w, sub_h.max(17)),
        );
        y += sub_h.max(17) + 16;

        // Archive name line.
        let (_name_w, name_h) = measure_text_size(parent, &self.archive_name, 13, 400);
        self.set_rect(
            IDC_ARCHIVE_NAME,
            LogRect::new(pad, y, client_w - 2 * pad, name_h.max(17)),
        );
        y += name_h.max(17) + 8;

        // Destination section label.
        let dest_label = "Destination folder";
        let (dl_w, dl_h) = measure_text_size(parent, dest_label, 13, 400);
        self.set_rect(
            IDC_DEST_LABEL,
            LogRect::new(pad, y, dl_w, dl_h.max(17)),
        );
        y += dl_h.max(17) + 8;

        // Destination row: full-width edit + Browse button.
        let (browse_w_text, _browse_h) = measure_text_size(parent, "Browse", 13, 500);
        let browse_w = (browse_w_text + 32).max(110);
        let edit_w = client_w - 2 * pad - CONTROL_SPACE - browse_w;
        self.set_rect(IDC_DEST_EDIT, LogRect::new(pad, y, edit_w, INPUT_HEIGHT));
        self.set_rect(
            IDC_BROWSE,
            LogRect::new(pad + edit_w + CONTROL_SPACE, y, browse_w, BUTTON_HEIGHT),
        );
        y += INPUT_HEIGHT + SECTION_SPACE;

        // Overwrite mode section.
        let ow_label = "Overwrite mode";
        let (ow_w, ow_h) = measure_text_size(parent, ow_label, 13, 400);
        self.set_rect(
            IDC_OVERWRITE_HEADING,
            LogRect::new(pad, y, ow_w, ow_h.max(17)),
        );
        y += ow_h.max(17) + RELATED_SPACE;

        let radio_labels = [
            "Ask before replacing",
            "Replace existing files",
            "Skip existing files",
            "Rename automatically",
        ];
        let mut radio_rects = [LogRect::default(); 4];
        let mut radio_max_w = 0;
        for (i, label) in radio_labels.iter().enumerate() {
            let (rw, rh) = measure_text_size(parent, label, 13, 500);
            let w = INDICATOR + CONTROL_SPACE + rw;
            let h = rh.max(OPTION_ROW);
            radio_rects[i] = LogRect::new(pad, y, w, h);
            radio_max_w = radio_max_w.max(w);
            y += h + CONTROL_SPACE;
        }
        for (i, r) in radio_rects.iter_mut().enumerate() {
            r.w = radio_max_w;
            self.set_rect(RADIO_GROUP[i], *r);
        }
        y += SECTION_SPACE;

        // Extraction options section.
        let op_label = "Extraction options";
        let (op_w, op_h) = measure_text_size(parent, op_label, 13, 400);
        self.set_rect(
            IDC_OPTIONS_HEADING,
            LogRect::new(pad, y, op_w, op_h.max(17)),
        );
        y += op_h.max(17) + RELATED_SPACE;

        let check_labels = [
            (IDC_CHECK_PRESERVE, "Preserve folder structure"),
            (IDC_CHECK_OPEN, "Open folder when finished"),
            (IDC_CHECK_KEEP, "Keep incomplete files"),
        ];
        for (id, label) in check_labels {
            let (cw, ch) = measure_text_size(parent, label, 13, 500);
            let w = INDICATOR + CONTROL_SPACE + cw;
            let h = ch.max(OPTION_ROW);
            self.set_rect(id, LogRect::new(pad, y, w, h));
            y += h + CONTROL_SPACE;
        }
        y += SECTION_SPACE;

        // Footer buttons: Cancel + Extract, aligned bottom right.
        let (cancel_w_text, _) = measure_text_size(parent, "Cancel", 13, 500);
        let cancel_w = (cancel_w_text + 32).max(100);
        let (extract_w_text, _) = measure_text_size(parent, "Extract", 13, 500);
        let extract_w = (extract_w_text + 32).max(100);
        let button_y = 420 - OUTER_PAD - BUTTON_HEIGHT; // logical bottom
        let extract_x = client_w - OUTER_PAD - extract_w;
        let cancel_x = extract_x - CONTROL_SPACE - cancel_w;
        self.set_rect(
            IDC_CANCEL,
            LogRect::new(cancel_x, button_y, cancel_w, BUTTON_HEIGHT),
        );
        self.set_rect(
            IDC_EXTRACT,
            LogRect::new(extract_x, button_y, extract_w, BUTTON_HEIGHT),
        );

        self.update_extract_enabled();
    }

    fn set_rect(&self, id: usize, rect: LogRect) {
        let Some(hwnd) = get_dlg_item(self.hwnd, id) else { return };
        let dpi = self.dpi;
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                NULL_HWND,
                px(dpi, rect.x),
                px(dpi, rect.y),
                px(dpi, rect.w),
                px(dpi, rect.h),
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    fn update_extract_enabled(&self) {
        let ready = !self.destination.trim().is_empty();
        if let Some(h) = get_dlg_item(self.hwnd, IDC_EXTRACT) {
            unsafe {
                EnableWindow(h, ready as i32);
            }
        }
    }

    //-----------------------------------------------------------------------------
    // Dialog message handler
    //-----------------------------------------------------------------------------

    fn hwnd(&self) -> HWND {
        self.hwnd
    }

    fn wndproc(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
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
                    SetWindowPos(
                        hwnd,
                        NULL_HWND,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                self.layout_controls();
                Some(0)
            }
            WM_GETMINMAXINFO => {
                let mmi = unsafe { &mut *(lparam as *mut MINMAXINFO) };
                let dpi = self.dpi;
                mmi.ptMinTrackSize.x = px(dpi, 560);
                mmi.ptMinTrackSize.y = px(dpi, 380);
                mmi.ptMaxTrackSize.x = px(dpi, 900);
                mmi.ptMaxTrackSize.y = px(dpi, 700);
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
        SetTextColor(dc, colorref(0xF4F4F5)); // #F4F4F5
        SetBkColor(dc, colorref(0x22222C));   // #22222C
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
            IDC_BROWSE | IDC_CANCEL | IDC_EXTRACT => {
                let label = self.control_text(id);
                draw_button(&dc, r, &label, item.itemState, id == IDC_EXTRACT);
            }
            IDC_RADIO_ASK | IDC_RADIO_REPLACE | IDC_RADIO_SKIP | IDC_RADIO_RENAME => {
                let label = self.control_text(id);
                let state = if item.itemState & ODS_CHECKED != 0 {
                    item.itemState | ODS_CHECKED
                } else {
                    item.itemState & !ODS_CHECKED
                };
                draw_radio(&dc, r, &label, state);
            }
            IDC_CHECK_PRESERVE | IDC_CHECK_OPEN | IDC_CHECK_KEEP => {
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
            if h.is_null() {
                return String::new();
            }
            let n = GetWindowTextLengthW(h).max(0) + 1;
            let mut buf = vec![0u16; n as usize];
            let count = GetWindowTextW(h, buf.as_mut_ptr(), n);
            String::from_utf16_lossy(&buf[..count.max(0) as usize])
        }
    }

    fn command(&mut self, id: usize, notify: u32) {
        match id {
            IDC_CANCEL => {
                unsafe { DestroyWindow(self.hwnd); }
            }
            IDC_EXTRACT => {
                if self.destination.trim().is_empty() {
                    return;
                }
                self.do_extract();
            }
            IDC_BROWSE => self.browse_destination(),
            IDC_RADIO_ASK | IDC_RADIO_REPLACE | IDC_RADIO_SKIP | IDC_RADIO_RENAME => {
                self.set_overwrite(id);
            }
            IDC_CHECK_PRESERVE | IDC_CHECK_OPEN | IDC_CHECK_KEEP => {
                self.toggle_check(id);
            }
            IDC_DEST_EDIT if notify == EN_CHANGE as u32 => {
                self.destination = self.edit_text(IDC_DEST_EDIT);
                self.update_extract_enabled();
            }
            _ => {}
        }
    }

    fn set_overwrite(&mut self, id: usize) {
        for &radio in &RADIO_GROUP {
            if let Some(h) = get_dlg_item(self.hwnd, radio) {
                unsafe {
                    SendMessageW(
                        h,
                        BM_SETCHECK,
                        if radio == id {
                            BST_CHECKED as WPARAM
                        } else {
                            BST_UNCHECKED as WPARAM
                        },
                        0,
                    );
                }
            }
        }
        self.overwrite = match id {
            IDC_RADIO_ASK => 0,
            IDC_RADIO_REPLACE => 1,
            IDC_RADIO_SKIP => 2,
            IDC_RADIO_RENAME => 3,
            _ => 0,
        };
        self.refresh_controls();
    }

    fn toggle_check(&mut self, id: usize) {
        let h = match get_dlg_item(self.hwnd, id) {
            Some(h) => h,
            None => return,
        };
        let state = unsafe { SendMessageW(h, BM_GETCHECK, 0, 0) };
        let checked = state as u32 != BST_CHECKED;
        unsafe {
            SendMessageW(
                h,
                BM_SETCHECK,
                if checked {
                    BST_CHECKED as WPARAM
                } else {
                    BST_UNCHECKED as WPARAM
                },
                0,
            );
        }
        match id {
            IDC_CHECK_PRESERVE => self.preserve_structure = checked,
            IDC_CHECK_OPEN => self.open_folder = checked,
            IDC_CHECK_KEEP => self.keep_incomplete = checked,
            _ => {}
        }
        self.refresh_controls();
    }

    fn refresh_controls(&self) {
        unsafe {
            InvalidateRect(self.hwnd, null_mut(), 1);
            for id in RADIO_GROUP {
                if let Some(h) = get_dlg_item(self.hwnd, id) {
                    InvalidateRect(h, null_mut(), 1);
                }
            }
            for id in [IDC_CHECK_PRESERVE, IDC_CHECK_OPEN, IDC_CHECK_KEEP] {
                if let Some(h) = get_dlg_item(self.hwnd, id) {
                    InvalidateRect(h, null_mut(), 1);
                }
            }
            UpdateWindow(self.hwnd);
        }
    }

    fn edit_text(&self, id: usize) -> String {
        unsafe {
            let h = GetDlgItem(self.hwnd, id as i32);
            if h.is_null() {
                return String::new();
            }
            let n = GetWindowTextLengthW(h).max(0) + 1;
            let mut buf = vec![0u16; n as usize];
            let count = GetWindowTextW(h, buf.as_mut_ptr(), n);
            String::from_utf16_lossy(&buf[..count.max(0) as usize])
        }
    }

    fn browse_destination(&mut self) {
        unsafe {
            let title = wide("Choose a destination folder");
            let mut bi = BROWSEINFOW {
                hwndOwner: self.hwnd,
                pidlRoot: null_mut(),
                pszDisplayName: null_mut(),
                lpszTitle: title.as_ptr(),
                ulFlags: 0x00000040 | 0x00000001, // BIF_RETURNONLYFSDIRS | BIF_STATUSTEXT
                lpfn: null_mut(),
                lParam: 0,
                iImage: 0,
            };
            let pidl = SHBrowseForFolder(&mut bi);
            if !pidl.is_null() {
                let mut path = [0u16; 260];
                if SHGetPathFromIDListW(pidl, path.as_mut_ptr()) != 0 {
                    let s = String::from_utf16_lossy(&path);
                    let trimmed = s.trim_end_matches('\0').to_owned();
                    self.destination = trimmed.clone();
                    if let Some(edit) = get_dlg_item(self.hwnd, IDC_DEST_EDIT) {
                        SendMessageW(
                            edit,
                            WM_SETTEXT,
                            0,
                            wide(&trimmed).as_ptr() as LPARAM,
                        );
                    }
                    self.update_extract_enabled();
                }
                CoTaskMemFree(pidl as _);
            }
        }
    }

    fn do_extract(&self) {
        // Wiring to the compression engine is added once this dialog is
        // visually validated. For now it closes the dialog.
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

impl Drop for ExtractionDialog {
    fn drop(&mut self) {
        if !self.bg_brush.is_null() {
            unsafe {
                DeleteObject(self.bg_brush);
            }
        }
    }
}

//-----------------------------------------------------------------------------
// Entry point
//-----------------------------------------------------------------------------

pub fn run() -> bool {
    let args: Vec<String> = std::env::args().collect();
    let Some(archive_path) = args.get(1).map(String::as_str) else {
        return true;
    };

    unsafe {
        let mut dialog = match ExtractionDialog::new(archive_path) {
            Ok(d) => d,
            Err(e) => {
                let _ = MessageBoxW(
                    NULL_HWND,
                    wide(&format!("Could not create extraction dialog: {e}")).as_ptr(),
                    crate::w!("Rove"),
                    MB_OK | MB_ICONERROR,
                );
                return false;
            }
        };

        let hwnd = dialog.hwnd();
        // Transfer ownership to GWLP_USERDATA as a thin pointer; WM_NCDESTROY frees it.
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(dialog) as *mut ExtractionDialog as isize);

        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);

        let mut msg = MSG::default();
        loop {
            let result = GetMessageW(&mut msg, NULL_HWND, 0, 0);
            if result <= 0 {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        true
    }
}
