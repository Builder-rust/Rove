use super::*;

impl Rove {
    pub fn view(&mut self, ui: &mut Ui) {
        let ctx = &ui.ctx().clone();
        let panel = |x, y| {
            Frame::new()
                .fill(ctx.global_style().visuals.panel_fill)
                .inner_margin(Margin::symmetric(x, y))
        };
        Panel::top("app")
            .frame(panel(24, 14))
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    logo(ui);
                    ui.label(RichText::new("Rove").size(25.).strong());
                    ui.add_space(12.);
                    ui.separator();
                    ui.add_space(10.);
                    if ui
                        .selectable_label(!self.opening, "New archive")
                        .on_hover_text("Clear selection    Ctrl+N")
                        .clicked()
                    {
                        self.reset();
                    }
                    if ui
                        .selectable_label(self.opening, "Open archive")
                        .on_hover_text("Browse for an archive    Ctrl+O")
                        .clicked()
                    {
                        self.pick_archive();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button(if self.dark {
                                "Light theme"
                            } else {
                                "Dark theme"
                            })
                            .clicked()
                        {
                            self.dark = !self.dark;
                            theme(ctx, self.dark);
                        }
                    });
                });
            });
        Panel::bottom("resources")
            .frame(panel(24, 8))
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(9., 9.), Sense::hover());
                    ui.painter().circle_filled(
                        r.center(),
                        4.,
                        if self.worker.is_some() {
                            accent(ui)
                        } else {
                            MINT
                        },
                    );
                    ui.label(if self.worker.is_some() {
                        "Working"
                    } else {
                        "Ready"
                    });
                    ui.separator();
                    ui.weak("Local processing");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(m) = self.usage.memory {
                            ui.weak(format!("RAM  {}", bytes(m as u64)))
                                .on_hover_text("Process working set at the latest sample");
                        }
                        if let Some(cpu) = self.usage.cpu {
                            ui.weak(format!("CPU  {cpu:.1}%   ")).on_hover_text(
                                "Average process usage between samples, across logical cores",
                            );
                        }
                    });
                });
            });
        Panel::right("settings")
            .resizable(false)
            .exact_size(330.)
            .frame(panel(22, 22))
            .show_inside(ui, |ui| {
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    let w = ui.available_width();
                    let can_run = !self.inputs.is_empty() && !self.output.trim().is_empty();
                    ui.add_enabled_ui(can_run, |ui| {
                        if primary(
                            ui,
                            if self.opening {
                                "Extract archive"
                            } else {
                                "Create archive"
                            },
                            w,
                        )
                        .on_hover_text("Ctrl+Enter")
                        .clicked()
                        {
                            self.request(
                                ctx,
                                if self.opening {
                                    Action::Extract
                                } else {
                                    Action::Create
                                },
                            );
                        }
                    });
                    ui.add_space(5.);
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ScrollArea::vertical()
                            .id_salt("setup")
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(if self.opening {
                                        "Extraction"
                                    } else {
                                        "Compression"
                                    })
                                    .size(21.)
                                    .strong(),
                                );
                                ui.add_space(7.);
                                if self.opening {
                                    if ui
                                        .add_sized(
                                            [ui.available_width(), 34.],
                                            Button::new("Test archive integrity"),
                                        )
                                        .clicked()
                                    {
                                        self.request(ctx, Action::Test);
                                    }
                                    ui.weak("Test reads the archive without saving files.");
                                    ui.add_space(5.);
                                } else {
                                    self.compression(ui);
                                }
                                caption(
                                    ui,
                                    if self.opening {
                                        "NEW OUTPUT FOLDER"
                                    } else {
                                        "SAVE ARCHIVE AS"
                                    },
                                );
                                ui.horizontal(|ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut self.output)
                                            .desired_width((ui.available_width() - 90.).max(140.))
                                            .hint_text("Select files first"),
                                    )
                                    .on_hover_text(&self.output);
                                    if ui
                                        .add_enabled(!self.inputs.is_empty(), Button::new("Browse"))
                                        .clicked()
                                    {
                                        self.browse();
                                    }
                                });
                                ui.weak(if self.opening {
                                    "Choose a parent and name a new folder."
                                } else {
                                    "Existing files are never replaced."
                                });
                                let zip = if self.opening {
                                    self.inputs.first().and_then(|p| extension(p)) == Some("zip")
                                } else {
                                    self.format == "zip"
                                };
                                if zip {
                                    ui.checkbox(
                                        &mut self.password,
                                        if self.opening {
                                            "Ask for ZIP password"
                                        } else {
                                            "Encrypt files with AES-256"
                                        },
                                    )
                                    .on_hover_text("ZIP file names stay visible.");
                                }
                                ui.separator();
                                ui.collapsing("Resource settings", |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label("Memory budget");
                                        ComboBox::from_id_salt("mem")
                                            .selected_text(format!(
                                                "{} MiB",
                                                self.options.memory_mb
                                            ))
                                            .show_ui(ui, |ui| {
                                                for n in [128, 256, 512, 1024] {
                                                    ui.selectable_value(
                                                        &mut self.options.memory_mb,
                                                        n,
                                                        format!("{n} MiB"),
                                                    );
                                                }
                                            });
                                    });
                                    if self.opening {
                                        ui.horizontal(|ui| {
                                            let mut limit = self.options.limit >> 20;
                                            ui.label("Output limit");
                                            if ui
                                                .add(
                                                    DragValue::new(&mut limit)
                                                        .suffix(" MiB")
                                                        .range(1..=1_048_576u64),
                                                )
                                                .changed()
                                            {
                                                self.options.limit = limit << 20;
                                            }
                                        });
                                    } else if matches!(self.format, "zip" | "tar.zst" | "7z")
                                        && MODES[self.mode].0 != "Eco"
                                    {
                                        ui.horizontal(|ui| {
                                            ui.label("Threads");
                                            ui.add(
                                                DragValue::new(&mut self.options.threads).range(
                                                    0..=std::thread::available_parallelism()
                                                        .map_or(1, usize::from),
                                                ),
                                            );
                                            ui.weak("0 = automatic");
                                        });
                                    }
                                });
                            });
                    });
                });
            });
        CentralPanel::default().frame(Frame::new().fill(canvas(self.dark)).inner_margin(24)).show_inside(ui,|ui|{
            ui.horizontal(|ui|{
                ui.label(RichText::new(if self.opening{"Archive contents"}else{"Files & folders"}).size(22.).strong());
                let n=if self.opening{self.entries.len()}else{self.inputs.len()};
                ui.weak(format!("  {n}"));
                if !self.opening && n>0{
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        if ui.button("+ Folder").clicked(){self.pick_folder();}
                        if ui.button("+ Files").clicked(){self.pick_files();}
                    });
                }
            });
            ui.add_space(9.);
            if self.opening{
                ui.add(Label::new(RichText::new(name(&self.inputs[0])).strong().color(accent(ui))).truncate()).on_hover_text(self.inputs[0].display().to_string());
                if ui.add(TextEdit::singleline(&mut self.search).hint_text("Filter by path").desired_width(f32::INFINITY)).changed(){
                    let needle=self.search.to_lowercase();
                    self.filtered=self.entries.iter().enumerate().filter_map(|(i,e)|e.name.to_lowercase().contains(&needle).then_some(i)).collect();
                }
            }
            let active=ctx.input(|i|!i.raw.hovered_files.is_empty());
            let stroke=if active{Stroke::new(2_f32,accent(ui))}else{line(ui)};
            Frame::new().fill(ui.visuals().panel_fill).corner_radius(16).stroke(stroke).inner_margin(14).show(ui,|ui|{
                ui.set_min_size(ui.available_size());
                if self.inputs.is_empty(){
                    ui.vertical_centered(|ui|{
                        ui.add_space(((ui.available_height()-270.)/2.).max(0.));
                        folder(ui);
                        ui.label(RichText::new(if active{"Release to add files"}else{"Drop files or folders here"}).size(21.).strong());
                        ui.weak("Drop a single archive to view its contents.");
                        ui.add_space(10.);
                        let w=ui.available_width();
                        ui.horizontal(|ui|{
                            ui.add_space(((w-243.)/2.).max(0.));
                            if primary(ui,"Add files",108.).clicked(){self.pick_files();}
                            if ui.add_sized([116.,38.],Button::new("Add folder")).clicked(){self.pick_folder();}
                        });
                        ui.add_space(14.);
                        caption(ui,"ZIP   /   7Z   /   TAR   /   TAR.ZST   /   GZIP   /   XZ   /   LZ4");
                    });
                }else{self.rows(ui);}
            });
        });
    }

    fn compression(&mut self, ui: &mut Ui) {
        caption(ui, "ARCHIVE FORMAT");
        let old = self.format;
        ComboBox::from_id_salt("format")
            .width(ui.available_width())
            .selected_text(format_label(self.format))
            .show_ui(ui, |ui| {
                for &f in FORMATS {
                    ui.selectable_value(&mut self.format, f, format_label(f));
                }
            });
        if old != self.format {
            self.password = false;
            self.level = self
                .level
                .clamp(if self.format == "tar.zst" { 1 } else { 0 }, 9);
            if !self.output.is_empty() {
                let new = self
                    .output
                    .strip_suffix(&format!(".{old}"))
                    .unwrap_or(&self.output);
                self.output = format!("{new}.{}", self.format);
            }
        }
        if self.format == "7z" {
            ui.checkbox(&mut self.options.solid, "Solid compression");
        }
        if self.format == "lz4" {
            ui.weak("Fast fixed-level compression for one file.");
        } else if self.format != "tar" {
            caption(ui, "COMPRESSION MODE");
            ComboBox::from_id_salt("mode")
                .width(ui.available_width())
                .selected_text(MODES[self.mode].0)
                .show_ui(ui, |ui| {
                    for (i, (label, _)) in MODES.iter().enumerate() {
                        ui.selectable_value(&mut self.mode, i, *label);
                    }
                });
            ui.weak(MODES[self.mode].1);
            if MODES[self.mode].0 == "Custom" {
                let range = if self.format == "tar.zst" {
                    1..=19
                } else {
                    0..=9
                };
                ui.add(Slider::new(&mut self.level, range).text("Level"));
                if self.format == "zip" {
                    ui.weak("0 stores without compression.");
                }
            }
        } else {
            ui.weak("Bundle files without compression.");
        }
        ui.add_space(5.);
    }

    fn rows(&mut self, ui: &mut Ui) {
        let count = if self.opening {
            if self.search.is_empty() {
                self.entries.len()
            } else {
                self.filtered.len()
            }
        } else {
            self.inputs.len()
        };
        if count == 0 {
            ui.weak(if self.worker.is_some() {
                "Reading archive…"
            } else if self.search.is_empty() {
                "No entries to show"
            } else {
                "No paths match your search"
            });
            return;
        }
        let mut remove = None;
        ScrollArea::vertical()
            .id_salt("entries")
            .show_rows(ui, 32., count, |ui, range| {
                for i in range {
                    ui.push_id(i, |ui| {
                        ui.horizontal(|ui| {
                            ui.set_height(32.);
                            if self.opening {
                                let e = &self.entries[if self.search.is_empty() {
                                    i
                                } else {
                                    self.filtered[i]
                                }];
                                ui.add_sized(
                                    [ui.available_width() - 102., 30.],
                                    Label::new(&e.name).truncate(),
                                )
                                .on_hover_text(&e.name);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.weak(if e.directory {
                                        "Folder".into()
                                    } else {
                                        bytes(e.size)
                                    });
                                });
                            } else {
                                let path = &self.inputs[i];
                                ui.add_sized(
                                    [ui.available_width() - 95., 30.],
                                    Label::new(name(path)).truncate(),
                                )
                                .on_hover_text(path.display().to_string());
                                if ui.button("Remove").clicked() {
                                    remove = Some(i);
                                }
                            }
                        });
                    });
                }
            });
        if let Some(i) = remove {
            self.inputs.remove(i);
            if i == 0 {
                self.suggest();
            }
        }
    }
}

fn format_label(s: &str) -> &'static str {
    match s {
        "zip" => "ZIP    ·    Universal compatibility",
        "7z" => "7z    ·    LZMA2",
        "tar" => "TAR    ·    Store only",
        "tar.zst" => "TAR.ZST    ·    Zstandard",
        "xz" => "XZ    ·    Single file",
        "lz4" => "LZ4    ·    Single file",
        "gz" => "GZIP    ·    Single file",
        _ => unreachable!(),
    }
}
