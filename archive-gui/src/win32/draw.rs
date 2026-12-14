//! Theme colors, fonts and owner-draw rendering for Rove controls.
//!
//! All interactive controls (push buttons, check boxes, radio buttons) are
//! owner-drawn so the Rove dark theme renders reliably on every Windows
//! version. Native controls (edit, static) are used for text entry and
//! read-only labels, with WM_CTLCOLOR* used to tint them.

use crate::win32::layout::scale;
use crate::win32::raw::*;
use crate::win32::layout::LogRect;

// Rove dark theme palette (0xRRGGBB; colorref() converts to GDI 0xBBGGRR).
#[derive(Clone, Copy)]
pub struct Palette {
    pub background: u32,   // #18181F
    pub surface: u32,      // #22222C
    pub border: u32,       // #34343F
    pub accent: u32,       // #7C3AED
    pub accent_secondary: u32, // #A78BFA
    pub text: u32,         // #F4F4F5
    pub text_secondary: u32,   // #A1A1AA
    pub accent_dark: u32,
    pub disabled: u32,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            background: 0x18181F,
            surface: 0x22222C,
            border: 0x34343F,
            accent: 0x7C3AED,
            accent_secondary: 0xA78BFA,
            text: 0xF4F4F5,
            text_secondary: 0xA1A1AA,
            accent_dark: 0x5B2D9C,
            disabled: 0x3E3842,
        }
    }
}

/// Convert a 0xRRGGBB value to the COLORREF 0xBBGGRR expected by GDI.
#[inline]
pub fn colorref(rgb: u32) -> u32 {
    ((rgb & 0xFF) << 16) | (rgb & 0x00FF00) | ((rgb >> 16) & 0xFF)
}

#[derive(Clone, Copy)]
pub struct DrawCtx<'a> {
    pub dc: HDC,
    pub dpi: i32,
    pub body_font: HFONT,
    pub control_font: HFONT,
    pub section_font: HFONT,
    pub _phantom: std::marker::PhantomData<&'a ()>,
}

impl<'a> DrawCtx<'a> {
    pub fn new(hwnd: HWND, dc: HDC) -> Option<Self> {
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as i32;
        let make = |size: i32, weight: i32| {
            let h = -(size * dpi / 96);
            unsafe {
                CreateFontW(
                    h, 0, 0, 0, weight, 0, 0, 0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    0,
                    crate::w!("Segoe UI"),
                )
            }
        };
        let body_font = make(13, 400);
        let control_font = make(13, 500);
        let section_font = make(14, 600);
        if body_font.is_null() || control_font.is_null() || section_font.is_null() {
            return None;
        }
        Some(Self {
            dc,
            dpi,
            body_font,
            control_font,
            section_font,
            _phantom: std::marker::PhantomData,
        })
    }

    pub fn scale(&self, n: i32) -> i32 {
        scale(self.dpi, n)
    }

    pub fn set_text_color(&self, ink: u32) {
        unsafe { SetTextColor(self.dc, colorref(ink)); }
    }

    pub fn set_bk_mode_transparent(&self) {
        unsafe { SetBkMode(self.dc, TRANSPARENT); }
    }

    pub fn fill_rect(&self, rect: &RECT, ink: u32) {
        unsafe {
            SetDCBrushColor(self.dc, colorref(ink));
            FillRect(self.dc, rect, GetStockObject(DC_BRUSH) as HBRUSH);
        }
    }

    pub fn fill_rect_logical(&self, r: LogRect, ink: u32) {
        let rect = RECT {
            left: self.scale(r.x),
            top: self.scale(r.y),
            right: self.scale(r.x + r.w),
            bottom: self.scale(r.y + r.h),
        };
        self.fill_rect(&rect, ink);
    }

    pub fn draw_text(&self, r: LogRect, text: &str, font: HFONT, ink: u32, align: u32) {
        if r.w < 1 || r.h < 1 {
            return;
        }
        let mut rect = RECT {
            left: self.scale(r.x),
            top: self.scale(r.y),
            right: self.scale(r.x + r.w),
            bottom: self.scale(r.y + r.h),
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.dc, font);
            self.set_text_color(ink);
            self.set_bk_mode_transparent();
            DrawTextW(
                self.dc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut rect,
                DT_NOPREFIX | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | align,
            );
            let _ = SelectObject(self.dc, old);
        }
    }

    pub fn draw_text_left(&self, r: LogRect, text: &str, font: HFONT, ink: u32) {
        self.draw_text(r, text, font, ink, DT_LEFT);
    }
    pub fn draw_text_center(&self, r: LogRect, text: &str, font: HFONT, ink: u32) {
        self.draw_text(r, text, font, ink, DT_CENTER);
    }

    pub fn round_rect(&self, r: LogRect, radius: i32, bg: u32, line: u32) {
        let d = self.scale(radius * 2);
        let rect = RECT {
            left: self.scale(r.x),
            top: self.scale(r.y),
            right: self.scale(r.x + r.w),
            bottom: self.scale(r.y + r.h),
        };
        unsafe {
            SetDCPenColor(self.dc, colorref(line));
            SetDCBrushColor(self.dc, colorref(bg));
            RoundRect(self.dc, rect.left, rect.top, rect.right, rect.bottom, d, d);
        }
    }

    pub fn fill_round_rect(&self, r: LogRect, radius: i32, ink: u32) {
        self.round_rect(r, radius, ink, ink);
    }

    pub fn measure(&self, text: &str) -> i32 {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE { cx: 0, cy: 0 };
        unsafe {
            let old = SelectObject(self.dc, self.control_font);
            let _ = GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut size);
            let _ = SelectObject(self.dc, old);
        }
        unscale_dpi(self.dpi, size.cx)
    }

    pub fn measure_section(&self, text: &str) -> i32 {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE { cx: 0, cy: 0 };
        unsafe {
            let old = SelectObject(self.dc, self.section_font);
            let _ = GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut size);
            let _ = SelectObject(self.dc, old);
        }
        unscale_dpi(self.dpi, size.cx)
    }
}

#[inline]
fn unscale_dpi(dpi: i32, physical: i32) -> i32 {
    (physical as i64 * 96 / dpi as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

//-----------------------------------------------------------------------------
// Owner-drawn push button
//-----------------------------------------------------------------------------

pub fn draw_button(ctx: &DrawCtx, r: LogRect, label: &str, state: u32, default: bool) {
    let p = Palette::dark();
    let pressed = state & ODS_SELECTED != 0;
    let disabled = state & ODS_DISABLED != 0;
    let hot = state & ODS_HOTLIGHT != 0;

    let (bg, fg, border) = if disabled {
        (p.disabled, p.text_secondary, p.border)
    } else if default {
        if pressed {
            (p.accent_dark, p.text, p.accent_dark)
        } else if hot {
            (p.accent, p.text, p.accent)
        } else {
            (p.accent, p.text, p.accent)
        }
    } else {
        if pressed {
            (p.border, p.text, p.border)
        } else if hot {
            (p.surface, p.text, p.accent)
        } else {
            (p.surface, p.text, p.border)
        }
    };

    ctx.fill_round_rect(r, 7, bg);
    unsafe {
        SetDCPenColor(ctx.dc, colorref(border));
        SetDCBrushColor(ctx.dc, colorref(bg));
        RoundRect(
            ctx.dc,
            ctx.scale(r.x),
            ctx.scale(r.y),
            ctx.scale(r.x + r.w),
            ctx.scale(r.y + r.h),
            ctx.scale(14),
            ctx.scale(14),
        );
    }

    let align = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
    ctx.draw_text(r, label, ctx.control_font, fg, align);

    if state & ODS_FOCUS != 0 && state & ODS_NOFOCUSRECT == 0 {
        unsafe {
            let frect = RECT {
                left: ctx.scale(r.x + 4),
                top: ctx.scale(r.y + 4),
                right: ctx.scale(r.x + r.w - 4),
                bottom: ctx.scale(r.y + r.h - 4),
            };
            DrawFocusRect(ctx.dc, &frect);
        }
    }
}

//-----------------------------------------------------------------------------
// Owner-drawn check box
//-----------------------------------------------------------------------------

pub fn draw_checkbox(ctx: &DrawCtx, r: LogRect, label: &str, state: u32) {
    let p = Palette::dark();
    let checked = state & ODS_CHECKED != 0;
    let disabled = state & ODS_DISABLED != 0;
    let hot = state & ODS_HOTLIGHT != 0;
    let pressed = state & ODS_SELECTED != 0;

    // Fill the entire control background so owner-draw never shows window
    // contents underneath the button.
    ctx.fill_rect_logical(r, if disabled { p.disabled } else { p.surface });

    let ir = RECT {
        left: ctx.scale(r.x + 2),
        top: ctx.scale(r.y + (r.h - 16) / 2),
        right: ctx.scale(r.x + 2 + 16),
        bottom: ctx.scale(r.y + (r.h - 16) / 2 + 16),
    };
    let (ir_top, ir_bottom, ir_left, ir_right) = (ir.top, ir.bottom, ir.left, ir.right);

    let (ink_bg, ink_line) = if disabled {
        (p.disabled, p.border)
    } else if checked {
        (p.accent, p.accent)
    } else if hot || pressed {
        (p.surface, p.accent)
    } else {
        (p.surface, p.border)
    };
    unsafe {
        SetDCBrushColor(ctx.dc, colorref(ink_bg));
        SetDCPenColor(ctx.dc, colorref(ink_line));
        RoundRect(ctx.dc, ir_left, ir_top, ir_right, ir_bottom, ctx.scale(4), ctx.scale(4));
    }

    if checked && !disabled {
        unsafe {
            SetDCBrushColor(ctx.dc, colorref(p.text));
            SetDCPenColor(ctx.dc, colorref(p.text));
            let cx = ir_left + ctx.scale(7);
            let cy = ir_top + ctx.scale(9);
            let pts: [POINT; 3] = [
                POINT { x: cx - ctx.scale(3), y: cy },
                POINT { x: cx, y: cy + ctx.scale(3) },
                POINT { x: cx + ctx.scale(5), y: cy - ctx.scale(3) },
            ];
            Polygon(ctx.dc, pts.as_ptr(), 3);
        }
    }

    let label_r = LogRect {
        x: r.x + 24,
        y: r.y,
        w: r.w.saturating_sub(24),
        h: r.h,
    };
    let fg = if disabled { p.text_secondary } else { p.text };
    ctx.draw_text_left(label_r, label, ctx.control_font, fg);

    if state & ODS_FOCUS != 0 && state & ODS_NOFOCUSRECT == 0 {
        unsafe {
            let frect = RECT {
                left: ctx.scale(r.x + 4),
                top: ctx.scale(r.y + 4),
                right: ctx.scale(r.x + r.w - 4),
                bottom: ctx.scale(r.y + r.h - 4),
            };
            DrawFocusRect(ctx.dc, &frect);
        }
    }
}

//-----------------------------------------------------------------------------
// Owner-drawn radio button
//-----------------------------------------------------------------------------

pub fn draw_radio(ctx: &DrawCtx, r: LogRect, label: &str, state: u32) {
    let p = Palette::dark();
    let checked = state & ODS_CHECKED != 0;
    let disabled = state & ODS_DISABLED != 0;
    let hot = state & ODS_HOTLIGHT != 0;

    let center_x = ctx.scale(r.x + 2 + 8);
    let center_y = ctx.scale(r.y + (r.h - 16) / 2 + 8);
    let radius = ctx.scale(7);

    // Fill the entire control background so owner-draw never shows window
    // contents underneath the button.
    ctx.fill_rect_logical(r, if disabled { p.disabled } else { p.surface });

    let (ring_bg, ring_line) = if disabled {
        (p.disabled, p.border)
    } else if checked {
        (p.accent, p.accent)
    } else if hot {
        (p.surface, p.accent)
    } else {
        (p.surface, p.border)
    };
    unsafe {
        SetDCBrushColor(ctx.dc, colorref(ring_bg));
        SetDCPenColor(ctx.dc, colorref(ring_line));
        Ellipse(
            ctx.dc,
            center_x - radius,
            center_y - radius,
            center_x + radius,
            center_y + radius,
        );
    }

    if checked && !disabled {
        let dot_r = ctx.scale(5);
        unsafe {
            SetDCBrushColor(ctx.dc, colorref(p.text));
            SetDCPenColor(ctx.dc, colorref(p.text));
            Ellipse(
                ctx.dc,
                center_x - dot_r,
                center_y - dot_r,
                center_x + dot_r,
                center_y + dot_r,
            );
        }
    }

    let label_r = LogRect {
        x: r.x + 24,
        y: r.y,
        w: r.w.saturating_sub(24),
        h: r.h,
    };
    let fg = if disabled { p.text_secondary } else { p.text };
    ctx.draw_text_left(label_r, label, ctx.control_font, fg);

    if state & ODS_FOCUS != 0 && state & ODS_NOFOCUSRECT == 0 {
        unsafe {
            let frect = RECT {
                left: ctx.scale(r.x + 4),
                top: ctx.scale(r.y + 4),
                right: ctx.scale(r.x + r.w - 4),
                bottom: ctx.scale(r.y + r.h - 4),
            };
            DrawFocusRect(ctx.dc, &frect);
        }
    }
}
