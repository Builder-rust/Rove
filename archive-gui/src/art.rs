use egui::*;

pub const INK: Color32 = Color32::from_rgb(23, 37, 65);
pub const BLUE: Color32 = Color32::from_rgb(43, 90, 218);
pub const MINT: Color32 = Color32::from_rgb(44, 202, 173);

pub fn accent(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(137, 176, 255)
    } else {
        BLUE
    }
}
pub fn soft(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(32, 46, 71)
    } else {
        Color32::from_rgb(237, 243, 255)
    }
}
pub fn line(ui: &Ui) -> Stroke {
    Stroke::new(
        1_f32,
        if ui.visuals().dark_mode {
            Color32::from_rgb(51, 65, 86)
        } else {
            Color32::from_rgb(221, 228, 240)
        },
    )
}
pub fn canvas(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(17, 24, 38)
    } else {
        Color32::from_rgb(245, 248, 253)
    }
}
pub fn theme(ctx: &Context, dark: bool) {
    let mut style = (*ctx.global_style()).clone();
    style.visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let v = &mut style.visuals;
    v.panel_fill = if dark {
        Color32::from_rgb(24, 34, 51)
    } else {
        Color32::WHITE
    };
    v.window_fill = v.panel_fill;
    v.extreme_bg_color = canvas(dark);
    v.widgets.noninteractive.fg_stroke.color = if dark {
        Color32::from_rgb(232, 239, 255)
    } else {
        INK
    };
    v.widgets.inactive.fg_stroke.color = v.widgets.noninteractive.fg_stroke.color;
    v.widgets.inactive.weak_bg_fill = if dark {
        Color32::from_rgb(39, 53, 75)
    } else {
        Color32::from_rgb(234, 240, 250)
    };
    v.selection.bg_fill = BLUE;
    v.selection.stroke.color = Color32::WHITE;
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = 8.into();
    }
    style.spacing.button_padding = vec2(12., 8.);
    style.spacing.item_spacing = vec2(8., 8.);
    style.spacing.interact_size.y = 30.;
    for kind in [TextStyle::Body, TextStyle::Button] {
        style.text_styles.insert(kind, FontId::proportional(14.));
    }
    ctx.set_global_style(style);
}

pub fn logo(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(36., 36.), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 10, BLUE);
    for (y, c) in [(6., MINT), (0., Color32::WHITE)] {
        let center = r.center() + vec2(0., y - 3.);
        let pts = [vec2(-12., 0.), vec2(0., -6.), vec2(12., 0.), vec2(0., 6.)];
        p.add(Shape::convex_polygon(
            pts.map(|pt| center + pt).to_vec(),
            c,
            Stroke::NONE,
        ));
    }
}

// Vector artwork stays sharp when moved between monitors of different DPI.
pub fn folder(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(180., 105.), Sense::hover());
    let p = ui.painter();
    let c = r.center();
    let rect = |x, y, w, h| Rect::from_min_size(c + vec2(x, y), vec2(w, h));
    p.circle_filled(c, 51., soft(ui));
    for (x, y, color) in [
        (-66., -18., MINT),
        (63., 23., accent(ui)),
        (58., -28., MINT),
    ] {
        let z = c + vec2(x, y);
        p.line_segment([z - vec2(4., 0.), z + vec2(4., 0.)], (2., color));
        p.line_segment([z - vec2(0., 4.), z + vec2(0., 4.)], (2., color));
    }
    p.rect_filled(rect(-42., -27., 36., 25.), 6, BLUE);
    p.rect_filled(rect(-42., -19., 84., 54.), 6, BLUE);
    p.rect_filled(
        rect(-29., -34., 58., 58.),
        5,
        Color32::from_rgb(183, 209, 255),
    );
    p.rect_filled(rect(-23., -39., 49., 49.), 5, Color32::WHITE);
    p.rect_filled(rect(-16., -31., 20., 3.), 2, MINT);
    p.rect_filled(
        rect(-16., -23., 34., 3.),
        2,
        Color32::from_rgb(187, 205, 236),
    );
    p.rect_filled(
        rect(-16., -15., 28., 3.),
        2,
        Color32::from_rgb(187, 205, 236),
    );
    p.rect_filled(
        rect(-42., -5., 84., 40.),
        6,
        Color32::from_rgb(73, 121, 252),
    );
    p.rect_filled(rect(-11., 12., 22., 4.), 2, Color32::WHITE);
}
pub fn primary(ui: &mut Ui, text: &str, w: f32) -> Response {
    ui.add_sized(
        [w, 38.],
        egui::Button::new(RichText::new(text).color(Color32::WHITE).strong())
            .fill(BLUE)
            .corner_radius(9),
    )
}
pub fn caption(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).size(12.).strong().weak());
}
