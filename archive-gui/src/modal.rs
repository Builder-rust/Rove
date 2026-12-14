use super::*;

fn popup(ctx: &Context, id: &str, content: impl FnOnce(&mut Ui)) -> bool {
    Modal::new(Id::new(id))
        .frame(
            Frame::new()
                .fill(ctx.global_style().visuals.panel_fill)
                .corner_radius(16)
                .inner_margin(24),
        )
        .show(ctx, |ui| {
            ui.set_width(435.);
            ui.spacing_mut().item_spacing.y = 10.;
            content(ui);
        })
        .should_close()
}

impl Rove {
    pub fn modal(&mut self, ctx: &Context) {
        if let Some(running) = &self.worker {
            let action = running.action;
            let p = running.progress();
            let elapsed = running.start.elapsed().as_secs_f64();
            popup(ctx, "running", |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.heading(match action {
                        Action::List => "Reading archive",
                        Action::Extract => "Extracting files",
                        Action::Create => "Creating archive",
                        Action::Test => "Testing integrity",
                    });
                });
                ui.add(
                    Label::new(if p.name.is_empty() {
                        "Preparing…"
                    } else {
                        &p.name
                    })
                    .truncate(),
                )
                .on_hover_text(&p.name);
                if action == Action::Create && p.total > 0 && p.done > 0 {
                    ui.add(ProgressBar::new(p.done as f32 / p.total as f32).show_percentage());
                    if elapsed > 0.4 && p.done < p.total {
                        ui.weak(format!(
                            "About {} left",
                            clock(elapsed * (p.total - p.done) as f64 / p.done as f64)
                        ));
                    }
                }
                stats(ui, &p, elapsed, false);
                ui.horizontal(|ui| {
                    if let Some(m) = self.usage.memory {
                        ui.weak(format!("RAM  {}", bytes(m as u64)));
                    }
                    if let Some(cpu) = self.usage.cpu {
                        ui.weak(format!("CPU  {cpu:.1}%"));
                    }
                });
                if running.cancelling() {
                    ui.weak("Cancelling and cleaning up…");
                } else if ui.button("Cancel   Esc").clicked()
                    || ctx.input(|i| i.key_pressed(Key::Escape))
                {
                    running.cancel();
                }
            });
        } else if let Some(action) = self.prompt {
            let mut submit = false;
            let mut close = false;
            let outside = popup(ctx, "password", |ui| {
                ui.heading(if action == Action::Create {
                    "Encrypt ZIP files"
                } else {
                    "Unlock ZIP files"
                });
                if action == Action::Create {
                    ui.weak("AES-256 protects file data. Names stay visible.");
                }
                ui.add(
                    TextEdit::singleline(&mut self.password_input)
                        .password(true)
                        .desired_width(f32::INFINITY)
                        .hint_text("Password"),
                );
                if action == Action::Create {
                    ui.add(
                        TextEdit::singleline(&mut self.password_confirmation)
                            .password(true)
                            .desired_width(f32::INFINITY)
                            .hint_text("Repeat password"),
                    );
                }
                let valid = !self.password_input.is_empty()
                    && (action != Action::Create
                        || self.password_input == self.password_confirmation);
                if !valid && !self.password_confirmation.is_empty() {
                    ui.weak("Passwords must match.");
                }
                ui.horizontal(|ui| {
                    submit = ui
                        .add_enabled_ui(valid, |ui| primary(ui, "Continue", 130.).clicked())
                        .inner;
                    close = ui.button("Cancel").clicked();
                });
            });
            if close || submit || outside {
                self.prompt = None;
                let secret = std::mem::take(&mut self.password_input);
                self.password_confirmation.clear();
                if submit {
                    self.launch(ctx, action, Some(secret));
                }
            }
        } else if let Some(e) = &self.error {
            let mut close = false;
            let outside = popup(ctx, "error", |ui| {
                ui.heading(if e == "Cancelled" {
                    "Cancelled"
                } else {
                    "Could not finish"
                });
                ScrollArea::vertical().max_height(220.).show(ui, |ui| {
                    ui.label(e);
                });
                ui.horizontal(|ui| {
                    close = primary(ui, "Close", 100.).clicked();
                    if ui.button("Copy details").clicked() {
                        ctx.copy_text(e.clone());
                    }
                });
            });
            if close || outside {
                self.error = None;
            }
        } else if let Some(done) = &self.finished {
            let mut close = false;
            let mut inspect = false;
            let outside = popup(ctx, "done", |ui| {
                ui.heading(match done.action {
                    Action::Test => "Archive test passed",
                    Action::Create => "Archive created",
                    Action::Extract => "Extraction complete",
                    Action::List => "Archive opened",
                });
                if done.action != Action::Test {
                    ui.add(Label::new(&self.output).truncate())
                        .on_hover_text(&self.output);
                }
                stats(ui, &done.stats, done.elapsed, true);
                ui.horizontal(|ui| {
                    close = primary(ui, "Done", 110.).clicked();
                    if done.action == Action::Create {
                        inspect = ui.button("View archive").clicked();
                    }
                });
            });
            if close || outside || inspect {
                self.finished = None;
            }
            if inspect {
                self.inspect(PathBuf::from(&self.output));
                ctx.request_repaint();
            }
        }
    }
}

fn stats(ui: &mut Ui, p: &Progress, elapsed: f64, complete: bool) {
    let rate = (p.done as f64 / elapsed.max(0.000001)) as u64;
    ui.separator();
    Grid::new("stats")
        .num_columns(2)
        .min_col_width(156.)
        .spacing([14., 8.])
        .show(ui, |ui| {
            let mut row = |name: &str, value: String| {
                ui.weak(name);
                ui.add(Label::new(RichText::new(&value).strong()).truncate())
                    .on_hover_text(&value);
                ui.end_row();
            };
            row("Entries", p.entries.to_string());
            row(
                if complete {
                    "Original size"
                } else {
                    "Processed"
                },
                bytes(p.done),
            );
            if complete || p.archive_bytes > 0 {
                row("Archive size", bytes(p.archive_bytes));
            }
            if complete && p.done > 0 {
                row(
                    "Archive / original",
                    format!("{:.1}%", p.archive_bytes as f64 * 100. / p.done as f64),
                );
                if p.done >= p.archive_bytes {
                    row("Saved", bytes(p.done - p.archive_bytes));
                } else {
                    row("Added", bytes(p.archive_bytes - p.done));
                }
            }
            row("Elapsed", clock(elapsed));
            if p.done > 0 {
                row("Throughput", format!("{}/s", bytes(rate)));
            }
            if !p.algorithm.is_empty() {
                row(
                    if complete { "Last method" } else { "Method" },
                    p.algorithm.clone(),
                );
            }
            if p.workers > 0 {
                row("Workers", p.workers.to_string());
            }
        });
    ui.separator();
}
