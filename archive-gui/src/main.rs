#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod art;
mod desktop;
mod modal;
mod task;
#[cfg(test)]
mod tests;
mod view;
use archive_core::{Action, Entry, Options, Progress};
use art::*;
use egui::*;
use rfd::FileDialog;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use task::*;

const FORMATS: &[&str] = &["zip", "7z", "rar", "tar", "tar.zst", "gz", "xz", "lz4"];
const MODES: &[(&str, &str)] = &[
    ("Smart", "Choose settings from the input and hardware."),
    ("Turbo", "Favor shorter compression times."),
    ("Balanced", "Use a fixed middle compression level."),
    ("Maximum", "Prioritize smaller archives."),
    ("Eco", "Reduce CPU and memory use."),
    ("Custom", "Set the compression level yourself."),
];

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn extension(path: &Path) -> Option<&'static str> {
    let n = name(path).to_lowercase();
    FORMATS
        .iter()
        .copied()
        .find(|x| n.ends_with(&format!(".{x}")))
}
fn bytes(v: u64) -> String {
    let mut n = v as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB"] {
        if n < 1024. {
            return if unit == "B" {
                format!("{v} B")
            } else {
                format!("{n:.1} {unit}")
            };
        }
        n /= 1024.;
    }
    format!("{n:.1} PiB")
}
fn clock(s: f64) -> String {
    if s < 60. {
        format!("{s:.2} s")
    } else {
        format!("{}m {:02}s", s as u64 / 60, s as u64 % 60)
    }
}
struct Completion {
    action: Action,
    stats: Progress,
    elapsed: f64,
}

struct Rove {
    dark: bool,
    opening: bool,
    inputs: Vec<PathBuf>,
    entries: Vec<Entry>,
    search: String,
    filtered: Vec<usize>,
    output: String,
    format: &'static str,
    mode: usize,
    level: u32,
    options: Options,
    password: bool,
    password_input: String,
    password_confirmation: String,
    prompt: Option<Action>,
    worker: Option<Running>,
    finished: Option<Completion>,
    error: Option<String>,
    usage: Usage,
    closing: bool,
    startup: Option<Action>,
}

impl Rove {
    fn new(ctx: &Context) -> Self {
        let dark = ctx.global_style().visuals.dark_mode;
        theme(ctx, dark);
        let mut app = Self {
            dark,
            opening: false,
            inputs: vec![],
            entries: vec![],
            search: String::new(),
            filtered: vec![],
            output: String::new(),
            format: "zip",
            mode: 0,
            level: 6,
            options: Default::default(),
            password: false,
            password_input: String::new(),
            password_confirmation: String::new(),
            prompt: None,
            worker: None,
            finished: None,
            error: None,
            usage: Usage::default(),
            closing: false,
            startup: None,
        };
        let mut args = std::env::args_os().skip(1);
        if let Some(first) = args.next() {
            let verb = first.to_string_lossy();
            let file = if verb.starts_with("--") {
                args.next().map(PathBuf::from)
            } else {
                Some(PathBuf::from(&first))
            };
            if let Some(path) = file {
                match verb.as_ref() {
                    "--create-zip" | "--create-7z" => {
                        if verb == "--create-7z" {
                            app.format = "7z";
                        }
                        app.add(vec![path]);
                    }
                    "--extract" | "--extract-folder" | "--extract-here" | "--test" => {
                        app.inspect(path);
                        if verb == "--extract-here" {
                            app.output = path
                                .parent()
                                .unwrap_or_else(|| Path::new("."))
                                .display()
                                .to_string();
                            app.startup = Some(Action::Extract);
                        } else if verb == "--extract-folder" {
                            let stem = app.inputs.first()
                                .and_then(|p| extension(p).map(|ext| name(p).trim_end_matches(&format!(".{ext}")).trim_end_matches(&format!(".{}", ext.to_uppercase())).to_string()))
                                .unwrap_or_else(|| "Extracted".into());
                            app.output = path.with_file_name(stem).display().to_string();
                            app.startup = Some(Action::Extract);
                        }
                        if verb == "--test" {
                            app.startup = Some(Action::Test);
                        }
                    }
                    _ => app.drop_paths(vec![path]),
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(550));
        app
    }
    fn reset(&mut self) {
        self.inputs.clear();
        self.entries.clear();
        self.filtered.clear();
        self.search.clear();
        self.output.clear();
        self.opening = false;
        self.password = false;
        self.startup = None;
    }
    fn add(&mut self, paths: Vec<PathBuf>) {
        if self.opening {
            self.reset();
        }
        for p in paths {
            if !self.inputs.contains(&p) {
                self.inputs.push(p);
            }
        }
        if self.output.is_empty() {
            self.suggest();
        }
    }
    fn inspect(&mut self, path: PathBuf) {
        self.reset();
        self.opening = true;
        self.inputs.push(path);
        self.suggest();
        self.startup = Some(Action::List);
    }
    fn drop_paths(&mut self, paths: Vec<PathBuf>) {
        if paths.len() == 1
            && (self.inputs.is_empty() || self.opening)
            && extension(&paths[0]).is_some()
            && !paths[0].is_dir()
        {
            self.inspect(paths[0].clone());
        } else {
            self.add(paths);
        }
    }
    fn suggest(&mut self) {
        let Some(first) = self.inputs.first() else {
            self.output.clear();
            return;
        };
        let new = if self.opening {
            let n = name(first);
            let stem = extension(first).map_or(&n[..], |ext| &n[..n.len() - ext.len() - 1]);
            format!("{stem} extracted")
        } else {
            format!("{}.{}", name(first), self.format)
        };
        self.output = first.with_file_name(new).display().to_string();
    }
    fn pick_files(&mut self) {
        if let Some(paths) = FileDialog::new().pick_files() {
            self.add(paths);
        }
    }
    fn pick_folder(&mut self) {
        if let Some(path) = FileDialog::new().pick_folder() {
            self.add(vec![path]);
        }
    }
    fn pick_archive(&mut self) {
        if let Some(path) = FileDialog::new()
            .add_filter("Archives", &["zip", "7z", "tar", "zst", "gz", "xz", "lz4"])
            .pick_file()
        {
            self.inspect(path);
        }
    }
    fn browse(&mut self) {
        let output = PathBuf::from(&self.output);
        let mut dlg = FileDialog::new();
        if let Some(p) = output.parent() {
            dlg = dlg.set_directory(p);
        }
        if self.opening {
            if let Some(p) = dlg
                .set_title("Choose the parent for the new extraction folder")
                .pick_folder()
            {
                self.output = p
                    .join(
                        output
                            .file_name()
                            .unwrap_or_else(|| std::ffi::OsStr::new("Extracted")),
                    )
                    .display()
                    .to_string();
            }
        } else if let Some(p) = dlg.set_file_name(name(&output)).save_file() {
            self.output = p.display().to_string();
            if extension(&p).is_none() {
                self.output.push_str(&format!(".{}", self.format));
            }
        }
    }
    fn request(&mut self, ctx: &Context, action: Action) {
        if self.inputs.is_empty() || self.worker.is_some() {
            return;
        }
        if action == Action::Create && extension(Path::new(&self.output)) != Some(self.format) {
            self.error = Some(format!(
                "Use a file name ending in .{} for this format.",
                self.format
            ));
            return;
        }
        if self.password && action != Action::List {
            self.prompt = Some(action);
        } else {
            self.launch(ctx, action, None);
        }
    }
    fn launch(&mut self, ctx: &Context, action: Action, password: Option<String>) {
        let mut opt = self.options.clone();
        opt.password = password;
        opt.mode = if action != Action::Create || matches!(self.format, "tar" | "lz4") {
            "smart".into()
        } else {
            MODES[self.mode].0.to_lowercase()
        };
        opt.level = (action == Action::Create && opt.mode == "custom").then_some(self.level);
        opt.solid = action == Action::Create && self.format == "7z" && opt.solid;
        if action != Action::Create
            || !matches!(self.format, "zip" | "7z" | "tar.zst")
            || opt.mode == "eco"
        {
            opt.threads = 0;
        }
        let dest =
            matches!(action, Action::Create | Action::Extract).then(|| PathBuf::from(&self.output));
        match Running::begin(ctx, action, self.inputs.clone(), dest, opt) {
            Ok(worker) => self.worker = Some(worker),
            Err(e) => self.error = Some(e),
        }
    }
    fn poll(&mut self, ctx: &Context) {
        if let Some(worker) = &self.worker {
            if let Some(result) = worker.take() {
                let action = worker.action;
                let elapsed = worker.start.elapsed().as_secs_f64();
                self.worker = None;
                match result {
                    Err(e) => self.error = Some(e),
                    Ok(report) => {
                        if action != Action::Create {
                            self.entries = report.entries;
                            self.search.clear();
                            self.filtered.clear();
                        }
                        if action != Action::List {
                            self.finished = Some(Completion {
                                action,
                                stats: report.stats,
                                elapsed,
                            });
                        }
                    }
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }
    }
    fn shortcut(&mut self, ctx: &Context) {
        if self.prompt.is_some()
            || self.error.is_some()
            || self.finished.is_some()
            || self.worker.is_some()
        {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O)) {
            self.pick_archive();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) {
            self.reset();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter)) {
            self.request(
                ctx,
                if self.opening {
                    Action::Extract
                } else {
                    Action::Create
                },
            );
        }
        let paths = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|d| d.path.clone())
                .collect::<Vec<_>>()
        });
        if !paths.is_empty() {
            self.drop_paths(paths);
        }
    }
}

impl Rove {
    fn update(&mut self, ui: &mut Ui) {
        let ctx = &ui.ctx().clone();
        self.usage.sample();
        self.poll(ctx);
        self.shortcut(ctx);
        if let Some(action) = self.startup.take() {
            self.request(ctx, action);
        }
        self.view(ui);
        self.modal(ctx);
        if self.startup.is_some() {
            ctx.request_repaint();
        }
    }
}

fn icon() -> IconData {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0i32..64 {
        for x in 0i32..64 {
            let color = if (x - 32).abs() + 2 * (y - 26).abs() < 22 {
                Color32::WHITE
            } else if (x - 32).abs() + 2 * (y - 38).abs() < 22 {
                MINT
            } else if (x - 32).abs().saturating_sub(20).max(0).pow(2)
                + (y - 32).abs().saturating_sub(20).max(0).pow(2)
                > 144
            {
                Color32::TRANSPARENT
            } else {
                BLUE
            };
            rgba.extend(color.to_array());
        }
    }
    IconData {
        rgba,
        width: 64,
        height: 64,
    }
}

fn main() {
    if let Err(error) = desktop::run() {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Rove")
            .set_description(format!("Could not display the archive manager.\n{error}"))
            .show();
    }
}
