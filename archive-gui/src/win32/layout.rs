//! Authoritative layout engine for Rove dialogs.
//!
//! All coordinates are expressed in *logical pixels* at a 96 DPI base and are
//! scaled to physical pixels only when a child window is actually created or
//! painted. Text is measured with GetTextExtentPoint32W so no label is ever
//! truncated and no control is placed by guesswork.

use crate::win32::raw::*;
use std::ptr::{null, null_mut};
/// Convert logical pixels (96 DPI base) to physical pixels for the given dpi.
#[inline]
pub fn scale(dpi: i32, logical: i32) -> i32 {
    (logical as i64 * dpi as i64 / 96).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// Convert physical pixels back to logical pixels.
#[inline]
pub fn unscale(dpi: i32, physical: i32) -> i32 {
    (physical as i64 * 96 / dpi as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

/// A measured rectangle in logical pixels.
#[derive(Clone, Copy, Debug, Default)]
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
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub fn right(self) -> i32 {
        self.x + self.w
    }
}

/// Kind of control being placed, used to pick sensible default sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    /// Standard push button (auto-width from label + padding).
    Button,
    /// Default button (slightly emphasized).
    DefaultButton,
    /// Check box.
    Checkbox,
    /// Radio button.
    Radio,
    /// Single-line edit field (auto-height from font, full width by default).
    Edit,
    /// Static text label (auto-size from measured text).
    Static,
    /// Group box frame.
    Group,
}

/// Measured result for a piece of text.
#[derive(Clone, Copy, Debug)]
pub struct TextSize {
    pub w: i32,
    pub h: i32,
}

/// The standard Rove font scale, in logical pixels at 96 DPI.
#[derive(Clone, Copy, Debug)]
pub struct Fonts {
    /// Window/dialog title (20 px, semibold).
    pub heading: i32,
    /// Section headings (14 px, semibold).
    pub section: i32,
    /// Body text (13 px).
    pub body: i32,
    /// Secondary / muted text (12 px).
    pub small: i32,
    /// Button / control text (13 px).
    pub control: i32,
}

impl Default for Fonts {
    fn default() -> Self {
        Self {
            heading: 20,
            section: 14,
            body: 13,
            small: 12,
            control: 13,
        }
    }
}

/// Spacing constants (logical pixels).
pub const OUTER_PAD: i32 = 24;   // outer padding
pub const SECTION_SPACE: i32 = 16; // space between sections
pub const RELATED_SPACE: i32 = 10; // space between related controls
pub const CONTROL_SPACE: i32 = 8;  // space between tightly related controls
pub const INPUT_HEIGHT: i32 = 34;  // edit field height
pub const BUTTON_HEIGHT: i32 = 34; // button height
pub const INDICATOR: i32 = 16;     // checkbox/radio indicator size
pub const OPTION_ROW: i32 = 28;    // minimum option row height

/// A created GDI font handle with automatic cleanup.
pub struct Font {
    handle: HFONT,
}
impl Font {
    pub fn new(hwnd: HWND, size_px: i32, weight: i32, italic: bool) -> Option<Self> {
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
        // Negative height = character height in logical pixels, scaled to DPI.
        let height = -(size_px * dpi / 96);
        let handle = unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                weight,
                if italic { 1 } else { 0 },
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                crate::w!("Segoe UI"),
            )
        };
        if handle.is_null() {
            None
        } else {
            Some(Self { handle })
        }
    }
    pub fn handle(&self) -> HFONT {
        self.handle
    }
}
impl Drop for Font {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                DeleteObject(self.handle);
            }
        }
    }
}

/// Measure text dimensions with a given font, returning logical pixels.
pub fn measure_text(hwnd: HWND, font: HFONT, text: &str) -> TextSize {
    unsafe {
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return TextSize { w: 0, h: 0 };
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let old = SelectObject(dc, font);
        let mut size = SIZE { cx: 0, cy: 0 };
        let _ = GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut size);
        let _ = SelectObject(dc, old);
        ReleaseDC(hwnd, dc);
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        TextSize {
            w: unscale(dpi, size.cx),
            h: unscale(dpi, size.cy),
        }
    }
}

/// Measure text using the dialog's body font.
pub fn measure_body(hwnd: HWND, fonts: &Fonts, text: &str) -> TextSize {
    if let Some(f) = Font::new(hwnd, fonts.body, 400, false) {
        measure_text(hwnd, f.handle(), text)
    } else {
        TextSize { w: 0, h: fonts.body }
    }
}

/// Measure text using the dialog's control font.
pub fn measure_control(hwnd: HWND, fonts: &Fonts, text: &str) -> TextSize {
    if let Some(f) = Font::new(hwnd, fonts.control, 500, false) {
        measure_text(hwnd, f.handle(), text)
    } else {
        TextSize { w: 0, h: fonts.control }
    }
}

/// Height of a line of text for the given font size (logical pixels).
pub fn line_height(hwnd: HWND, size_px: i32) -> i32 {
    unsafe {
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return size_px;
        }
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let height = -(size_px * dpi / 96);
        let handle = CreateFontW(
            height, 0, 0, 0, 400, 0, 0, 0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            crate::w!("Segoe UI"),
        );
        let mut tm = TEXTMETRICW::default();
        let result = if !handle.is_null() {
            let old = SelectObject(dc, handle);
            let got = GetTextMetricsW(dc, &mut tm);
            let _ = SelectObject(dc, old);
            DeleteObject(handle);
            if got != 0 {
                unscale(dpi, tm.tmHeight as i32)
            } else {
                size_px
            }
        } else {
            size_px
        };
        ReleaseDC(hwnd, dc);
        result.max(size_px)
    }
}

/// Measure a piece of text at an explicit size/weight, returning
/// (width, height) in logical pixels.
pub fn measure_text_size(hwnd: HWND, text: &str, size_px: i32, weight: i32) -> (i32, i32) {
    unsafe {
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return (0, size_px);
        }
        let dpi = GetDpiForWindow(hwnd).max(96) as i32;
        let h = -(size_px * dpi / 96);
        let handle = CreateFontW(
            h, 0, 0, 0, weight, 0, 0, 0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            crate::w!("Segoe UI"),
        );
        let (w, height) = if !handle.is_null() {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let old = SelectObject(dc, handle);
            let mut size = SIZE { cx: 0, cy: 0 };
            let _ = GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut size);
            let _ = SelectObject(dc, old);
            DeleteObject(handle);
            (unscale(dpi, size.cx), unscale(dpi, size.cy).max(size_px))
        } else {
            (0, size_px)
        };
        ReleaseDC(hwnd, dc);
        (w, height)
    }
}

/// A cursor-based vertical layout builder.
///
/// Coordinates accumulate in logical pixels. Call `place(kind, id, ...)` to
/// reserve a control rectangle, then create the native window at those
/// coordinates scaled by `scale(dpi, n)`.
pub struct Layout {
    dpi: i32,
    /// Left edge of the current column (logical px).
    x: i32,
    /// Current cursor Y (logical px).
    y: i32,
    /// Starting X of the section (for returning to column start).
    col_x: i32,
    /// Available column width (logical px).
    width: i32,
    /// Placed controls.
    pub placed: Vec<PlacedControl>,
}

#[derive(Clone, Debug)]
pub struct PlacedControl {
    pub id: usize,
    pub rect: LogRect,
    pub kind: ControlKind,
    /// For labels: the text that was measured.
    pub text: Option<String>,
}

impl Layout {
    pub fn new(dpi: i32, x: i32, y: i32, width: i32) -> Self {
        Self {
            dpi,
            x,
            y,
            col_x: x,
            width,
            placed: Vec::new(),
        }
    }

    /// Physical scale factor for this layout's DPI.
    #[inline]
    pub fn scale(&self, n: i32) -> i32 {
        scale(self.dpi, n)
    }

    /// Current cursor position.
    pub fn pos(&self) -> (i32, i32) {
        (self.x, self.y)
    }

    /// Move the cursor to a position (logical px).
    pub fn move_to(&mut self, x: i32, y: i32) {
        self.x = x;
        self.y = y;
        self.col_x = x;
    }

    /// Advance the cursor vertically by `dy` logical pixels.
    pub fn advance(&mut self, dy: i32) {
        self.y += dy;
    }

    /// Return X to the column start and advance Y.
    pub fn newline(&mut self, dy: i32) {
        self.x = self.col_x;
        self.y += dy;
    }

    /// Reserve a control rectangle with an explicit size.
    pub fn place(&mut self, id: usize, kind: ControlKind, w: i32, h: i32) -> LogRect {
        let rect = LogRect::new(self.x, self.y, w, h);
        self.placed.push(PlacedControl {
            id,
            rect,
            kind,
            text: None,
        });
        self.x += w;
        rect
    }

    /// Place a control below the previous one, returning to the column start X.
    pub fn place_below(&mut self, id: usize, kind: ControlKind, w: i32, h: i32, gap: i32) -> LogRect {
        self.x = self.col_x;
        self.y += gap;
        self.place(id, kind, w, h)
    }

    /// Place a label whose width is measured from text.
    pub fn place_label(&mut self, hwnd: HWND, fonts: &Fonts, id: usize, text: &str) -> LogRect {
        let size = measure_control(hwnd, fonts, text);
        let h = size.h.max(fonts.body as i32);
        let rect = LogRect::new(self.x, self.y, size.w, h);
        self.placed.push(PlacedControl {
            id,
            rect,
            kind: ControlKind::Static,
            text: Some(text.to_owned()),
        });
        self.x += size.w;
        rect
    }

    /// Place a button whose width is measured from its label.
    pub fn place_button(
        &mut self,
        hwnd: HWND,
        fonts: &Fonts,
        id: usize,
        label: &str,
        default: bool,
    ) -> LogRect {
        let size = measure_control(hwnd, fonts, label);
        let pad_x = 32;
        let w = (size.w + pad_x).max(110);
        let h = BUTTON_HEIGHT;
        let rect = LogRect::new(self.x, self.y, w, h);
        self.placed.push(PlacedControl {
            id,
            rect,
            kind: if default {
                ControlKind::DefaultButton
            } else {
                ControlKind::Button
            },
            text: Some(label.to_owned()),
        });
        self.x += w;
        rect
    }

    /// Place an edit field. Width defaults to remaining column width.
    pub fn place_edit(&mut self, id: usize, w: i32, h: i32) -> LogRect {
        let rect = LogRect::new(self.x, self.y, w, h);
        self.placed.push(PlacedControl {
            id,
            rect,
            kind: ControlKind::Edit,
            text: None,
        });
        self.x += w;
        rect
    }

    /// Place a check box with a measured label.
    pub fn place_checkbox(
        &mut self,
        hwnd: HWND,
        fonts: &Fonts,
        id: usize,
        label: &str,
    ) -> LogRect {
        let size = measure_control(hwnd, fonts, label);
        let w = INDICATOR + CONTROL_SPACE + size.w;
        let h = size.h.max(OPTION_ROW);
        let rect = LogRect::new(self.x, self.y, w, h);
        self.placed.push(PlacedControl {
            id,
            rect,
            kind: ControlKind::Checkbox,
            text: Some(label.to_owned()),
        });
        self.x += w;
        rect
    }

    /// Place a radio button with a measured label.
    pub fn place_radio(
        &mut self,
        hwnd: HWND,
        fonts: &Fonts,
        id: usize,
        label: &str,
    ) -> LogRect {
        let size = measure_control(hwnd, fonts, label);
        let w = INDICATOR + CONTROL_SPACE + size.w;
        let h = size.h.max(OPTION_ROW);
        let rect = LogRect::new(self.x, self.y, w, h);
        self.placed.push(PlacedControl {
            id,
            rect,
            kind: ControlKind::Radio,
            text: Some(label.to_owned()),
        });
        self.x += w;
        rect
    }

    /// The bottom-most Y reached so far (logical px).
    pub fn bottom(&self) -> i32 {
        self.placed
            .iter()
            .map(|p| p.rect.bottom())
            .max()
            .unwrap_or(self.y)
    }

    /// The right-most X reached so far (logical px).
    pub fn right(&self) -> i32 {
        self.placed
            .iter()
            .map(|p| p.rect.right())
            .max()
            .unwrap_or(self.x)
    }
}
