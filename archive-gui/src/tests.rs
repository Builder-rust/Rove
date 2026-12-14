use super::*;

#[test]
fn recognises_full_suffix() {
    assert_eq!(extension(Path::new("資料.Tar.Zst")), Some("tar.zst"));
    assert_eq!(extension(Path::new("demo.zip.exe")), None);
    for ext in FORMATS {
        assert_eq!(extension(Path::new(&format!("test.{ext}"))), Some(*ext));
    }
}

#[test]
fn panel_layout_and_drop() {
    let ctx = Context::default();
    let mut app = Rove::new(&ctx);
    app.reset();
    for (width, height) in [(1000., 690.), (820., 555.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
        for _ in 0..2 {
            let output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    app.view(ui);
                },
            );
            let texts: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) => Some((t.galley.text(), t.visual_bounding_rect())),
                    _ => None,
                })
                .collect();
            for label in ["Add folder", "Add files", "Create archive", "Compression"] {
                let r = texts
                    .iter()
                    .find(|(s, _)| *s == label)
                    .expect("missing control")
                    .1;
                assert!(screen.contains_rect(r), "Offscreen {label}, {r:?}");
            }
        }
    }
    app.drop_paths(vec![PathBuf::from("Tést.tar.zst")]);
    assert_eq!(app.startup, Some(Action::List));
    assert_eq!(app.output, "Tést extracted");
    app.add(vec![PathBuf::from("hello")]);
    assert!(!app.opening);
    assert_eq!(app.output, "hello.zip");
}

#[test]
fn paint_at_native_and_high_dpi() {
    use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
    let ctx = Context::default();
    let mut app = Rove::new(&ctx);
    app.reset();
    let mut renderer = EguiSoftwareRender::new(ColorFieldOrder::Bgra);
    for (scale, dark) in [(1., true), (1.5, false), (2., true), (1., false)] {
        let logical = vec2(820., 555.);
        let (width, height) = ((logical.x * scale) as usize, (logical.y * scale) as usize);
        let mut pixels = vec![[0; 4]; width * height];
        app.dark = dark;
        theme(&ctx, dark);
        for _ in 0..2 {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, logical)),
                ..Default::default()
            };
            input
                .viewports
                .entry(ViewportId::ROOT)
                .or_default()
                .native_pixels_per_point = Some(scale);
            let output = ctx.run_ui(input, |ui| app.view(ui));
            assert_eq!(output.pixels_per_point, scale);
            let jobs = ctx.tessellate(output.shapes, output.pixels_per_point);
            pixels.fill([0; 4]);
            renderer.render(
                &mut BufferMutRef::new(&mut pixels, width, height),
                &jobs,
                &output.textures_delta,
                output.pixels_per_point,
            );
            // Verify actual output bytes in the Windows surface's BGR order.
            for c in [BLUE, canvas(dark), ctx.global_style().visuals.panel_fill] {
                let bgr = [c.b(), c.g(), c.r()];
                assert!(
                    pixels.iter().filter(|p| p[..3] == bgr).take(100).count() == 100,
                    "missing {c:?} at {scale}x, dark={dark}"
                );
            }
        }
    }
}
