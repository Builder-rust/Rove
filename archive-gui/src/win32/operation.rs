//! Extract, test, and convert using the same job and password handling.
#![allow(unsafe_op_in_unsafe_fn)]

use archive_core::{Action, Options, Progress};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    ptr::null,
};
use windows_sys::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    w,
};

use super::{
    create_password,
    job::{self, Outcome, Request, Running, Work},
    native_ui::{GAP, LogRect, PAD, Ui, error, get_text, picker, wide},
};

const SOURCE: i32 = 660;
const DEST_LABEL: i32 = 661;
const DEST: i32 = 662;
const BROWSE: i32 = 663;
const OPEN: i32 = 664;
const FORMAT_LABEL: i32 = 665;
const FORMAT: i32 = 666;
const STATUS: i32 = 667;
const FILE: i32 = 668;
const TIMER: usize = 1;
const OUTPUT_FORMATS: &[&str] = &["zip", "7z", "rar", "tar", "tar.zst"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Extract,
    Here,
    Folder,
    Test,
    Convert,
}

impl Mode {
    fn title(self) -> &'static str {
        match self {
            Self::Extract | Self::Here | Self::Folder => "Extract files",
            Self::Test => "Test archive",
            Self::Convert => "Convert archive",
        }
    }

    fn work(self) -> Work {
        match self {
            Self::Here => Work::ExtractHere,
            Self::Test => Action::Test.into(),
            Self::Convert => Work::Convert,
            _ => Action::Extract.into(),
        }
    }

    fn configurable(self) -> bool {
        matches!(self, Self::Extract | Self::Convert)
    }
}

struct Dialog {
    ui: Ui,
    mode: Mode,
    archive: PathBuf,
    pipe: Cell<bool>,
    working: RefCell<Option<Running>>,
    progress: RefCell<Progress>,
    show_progress: Cell<bool>,
    closing: Cell<bool>,
    success: Cell<bool>,
}

impl Dialog {
    unsafe fn new(
        owner: HWND,
        archive: PathBuf,
        mode: Mode,
        pipe: bool,
    ) -> Result<Box<Self>, String> {
        let title = format!("Rove  •  {}", mode.title());
        let dialog = Box::new(Self {
            ui: Ui::new(owner, w!("RoveOperation"), &title, Some(wndproc), IDOK)?,
            mode,
            archive,
            pipe: Cell::new(pipe),
            working: RefCell::default(),
            progress: RefCell::default(),
            show_progress: Cell::default(),
            closing: Cell::default(),
            success: Cell::default(),
        });
        SetWindowLongPtrW(
            dialog.ui.hwnd,
            GWLP_USERDATA,
            &*dialog as *const Self as isize,
        );
        let ui = &dialog.ui;
        ui.label(SOURCE, "")?;
        ui.set(SOURCE, job::name(&dialog.archive));
        ui.label(DEST_LABEL, "Destination &path")?;
        ui.edit(DEST, false)?;
        ui.button(BROWSE, "&Browse…")?;
        ui.check(OPEN, "&Open folder when finished", false)?;
        ui.label(FORMAT_LABEL, "Output &format")?;
        ui.combo(FORMAT)?;
        ui.fill_combo(
            FORMAT,
            &[
                "ZIP (.zip)",
                "7-Zip (.7z)",
                "RAR (.rar)",
                "TAR (.tar)",
                "TAR + Zstandard (.tar.zst)",
            ],
            usize::from(job::extension(&dialog.archive) == Some("zip")),
        );
        ui.label(STATUS, "")?;
        ui.label(FILE, "")?;
        ui.button(
            IDOK,
            if mode == Mode::Convert {
                "&Convert"
            } else {
                "&Extract"
            },
        )?;
        ui.button(IDCANCEL, "Cancel")?;
        match mode {
            Mode::Convert => dialog.suggest(),
            Mode::Extract | Mode::Folder => ui.set(
                DEST,
                job::output_dir(&dialog.archive, mode == Mode::Folder)?,
            ),
            _ => {}
        }
        dialog.layout(!mode.configurable(), None);
        Ok(dialog)
    }

    unsafe fn suggest(&self) {
        let format = OUTPUT_FORMATS[self.ui.selected(FORMAT)];
        let name = job::name(&self.archive);
        let mut stem = name.clone();
        if let Some(suffix) = job::extension(&self.archive) {
            stem.truncate(name.len() - suffix.len() - 1);
        }
        self.ui.set(
            DEST,
            self.archive
                .with_file_name(format!("{stem} converted.{format}")),
        );
    }

    unsafe fn layout(&self, busy: bool, suggested: Option<RECT>) {
        self.show_progress.set(busy);
        let width = if busy { 420 } else { 540 };
        let height = if busy {
            230
        } else if self.mode == Mode::Convert {
            306
        } else {
            360
        };
        let inner = width - 2 * PAD;
        let ui = &self.ui;
        ui.resize(width, height, suggested);
        ui.heading(SOURCE);
        ui.place(SOURCE, LogRect::new(PAD, PAD + 22, inner, 20));
        ui.place(DEST_LABEL, LogRect::new(PAD, 84, inner, 20));
        ui.place_edit(DEST, LogRect::new(PAD, 108, inner - 94, 32));
        ui.place(BROWSE, LogRect::new(width - PAD - 86, 108, 86, 32));
        ui.place(
            OPEN,
            LogRect::new(
                PAD,
                if self.mode == Mode::Convert { 196 } else { 153 },
                inner,
                24,
            ),
        );
        ui.place(FORMAT_LABEL, LogRect::new(PAD, 148, 200, 20));
        ui.place_combo(FORMAT, PAD, 169, 238, 30);
        ui.place(
            STATUS,
            LogRect::new(PAD, if busy { 75 } else { 236 }, inner, 20),
        );
        ui.place(FILE, LogRect::new(PAD, 135, inner, 24));
        let y = height - PAD - 32;
        let primary = if busy { 0 } else { 112 };
        ui.place(
            IDCANCEL,
            LogRect::new(width - PAD - 90 - primary, y, 90, 32),
        );
        if !busy {
            ui.place(
                IDOK,
                LogRect::new(width - PAD - primary + GAP, y, primary - GAP, 32),
            );
        }
        for id in [DEST_LABEL, DEST, BROWSE, IDOK] {
            ui.visible(id, !busy);
        }
        ui.visible(OPEN, !busy && self.mode == Mode::Extract);
        ui.visible(FORMAT_LABEL, !busy && self.mode == Mode::Convert);
        ui.visible(FORMAT, !busy && self.mode == Mode::Convert);
        ui.visible(STATUS, busy);
        ui.visible(FILE, busy);
        InvalidateRect(ui.hwnd, null(), 1);
    }

    unsafe fn paint(&self) {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(self.ui.hwnd, &mut paint);
        let busy = self.show_progress.get();
        self.ui.text(
            dc,
            LogRect::new(PAD, PAD, 385, 20),
            self.mode.title(),
            true,
            false,
        );
        if busy {
            let p = self.progress.borrow();
            self.ui
                .meter(dc, LogRect::new(PAD, 105, 384, 14), p.done, p.total);
        } else if self.mode == Mode::Convert {
            self.ui.text(
                dc,
                LogRect::new(PAD, 205, 490, 20),
                "Uses temporary disk space. The source archive is kept.",
                false,
                false,
            );
            self.ui.text(
                dc,
                LogRect::new(PAD, 225, 490, 20),
                "Output is unencrypted. Some archive metadata may be lost.",
                false,
                true,
            );
        } else {
            self.ui.panel(dc, LogRect::new(PAD, 192, 504, 56));
            self.ui.text(
                dc,
                LogRect::new(PAD + 10, 200, 484, 20),
                "Extracts into a new folder",
                true,
                false,
            );
            self.ui.text(
                dc,
                LogRect::new(PAD + 10, 221, 484, 18),
                "Existing files and folders are kept.",
                false,
                true,
            );
        }
        EndPaint(self.ui.hwnd, &paint);
    }

    unsafe fn browse(&self) {
        let path = PathBuf::from(get_text(self.ui.item(DEST)));
        let parent = path.parent().unwrap_or(Path::new("."));
        let name = path.file_name().unwrap_or_default();
        let dialog = picker(self.ui.hwnd, "Choose a destination").set_directory(parent);
        if self.mode == Mode::Convert {
            let suffix = OUTPUT_FORMATS[self.ui.selected(FORMAT)];
            if let Some(out) = dialog
                .add_filter("Archive", &[suffix])
                .set_file_name(name.to_string_lossy())
                .save_file()
            {
                self.ui.set(DEST, out);
            }
        } else if let Some(folder) = dialog.pick_folder() {
            self.ui.set(DEST, folder.join(name));
        }
    }

    unsafe fn begin(&self, password: Option<String>) -> Result<(), String> {
        let output = PathBuf::from(get_text(self.ui.item(DEST)));
        if matches!(self.mode, Mode::Extract | Mode::Folder | Mode::Convert)
            && output.file_name().is_none()
        {
            return Err("Choose a new destination name.".into());
        }
        let output = if self.mode == Mode::Convert {
            let suffix = OUTPUT_FORMATS[self.ui.selected(FORMAT)];
            if job::extension(&output) == Some(suffix) {
                output
            } else {
                return Err(format!(
                    "Use the .{suffix} extension for the selected output format."
                ));
            }
        } else {
            output
        };
        if SetTimer(self.ui.hwnd, TIMER, 80, None) == 0 {
            return Err("Could not start the progress timer.".into());
        }
        let worker = Running::begin(Request {
            work: self.mode.work(),
            inputs: vec![self.archive.clone()],
            output,
            options: Options {
                password,
                ..Options::default()
            },
            verify: false,
            volume_bytes: None,
            password_stdin: self.pipe.replace(false),
        });
        match worker {
            Ok(worker) => {
                self.working.replace(Some(worker));
                self.progress.replace(Progress::default());
                self.ui.set(STATUS, "Reading archive…");
                self.ui.set(FILE, "");
                self.layout(true, None);
                self.ui.focus(IDCANCEL);
                Ok(())
            }
            Err(err) => {
                KillTimer(self.ui.hwnd, TIMER);
                Err(err)
            }
        }
    }

    unsafe fn failed(&self, message: &str) {
        error(self.ui.hwnd, message);
        if self.mode.configurable() {
            self.layout(false, None);
            self.ui.focus(DEST);
        } else {
            self.ui.finish();
        }
    }

    unsafe fn poll(&self) {
        let (outcome, current, dest, elapsed) = {
            let working = self.working.borrow();
            let Some(worker) = working.as_ref() else {
                return;
            };
            (
                worker.take(),
                worker.progress(),
                worker.dest.clone(),
                worker.start.elapsed(),
            )
        };
        if let Some(outcome) = outcome {
            KillTimer(self.ui.hwnd, TIMER);
            self.working.replace(None);
            if self.closing.get() {
                self.ui.finish();
                return;
            }
            match outcome {
                Outcome::Prompt { incorrect } => {
                    self.ui.set(STATUS, "Waiting for the archive password…");
                    if let Some(password) =
                        create_password::unlock(self.ui.hwnd, &self.archive, incorrect)
                    {
                        if let Err(err) = self.begin(Some(password)) {
                            self.failed(&err);
                        }
                    } else if self.mode.configurable() {
                        self.layout(false, None);
                        self.ui.focus(DEST);
                    } else {
                        self.ui.finish();
                    }
                }
                Outcome::Finished(Ok(report)) => {
                    self.success.set(true);
                    if self.mode == Mode::Test {
                        let result = format!(
                            "Archive passed the integrity test.\n\n{} entries · {} checked",
                            report.stats.entries,
                            job::size(report.stats.done)
                        );
                        MessageBoxW(
                            self.ui.hwnd,
                            wide(result).as_ptr(),
                            w!("Rove"),
                            MB_OK | MB_ICONINFORMATION,
                        );
                    } else if self.mode == Mode::Extract && self.ui.checked(OPEN) {
                        super::open_folder(self.ui.hwnd, &dest);
                    }
                    self.ui.finish();
                }
                Outcome::Finished(Err(err)) => self.failed(&err),
                Outcome::Estimate(_) => self.failed("Unexpected size estimate for this operation."),
            }
        } else if !self.closing.get() {
            let phase = match current.algorithm.as_str() {
                "Verifying" => "Testing output",
                "Reading source" => "Reading source",
                _ if self.mode == Mode::Convert => "Writing output",
                _ if self.mode == Mode::Test => "Testing",
                _ => "Extracting",
            };
            self.ui.set(
                STATUS,
                format!(
                    "{phase}  ·  {}  ·  {}",
                    job::size(current.done),
                    job::elapsed(elapsed.as_secs_f64())
                ),
            );
            self.ui.set(FILE, &current.name);
            self.progress.replace(current);
            InvalidateRect(self.ui.hwnd, null(), 0);
        }
    }

    unsafe fn close(&self) {
        if let Some(current) = self.working.borrow().as_ref() {
            current.cancel();
            self.closing.set(true);
            self.ui.enabled(IDCANCEL, false);
            self.ui
                .set(STATUS, "Cancelling and removing temporary data…");
        } else {
            self.ui.finish();
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(d) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Dialog).as_ref() {
        match msg {
            WM_COMMAND => {
                match (wp as u16 as i32, (wp >> 16) as u32) {
                    (IDCANCEL, BN_CLICKED) => d.close(),
                    (IDOK, BN_CLICKED) if d.working.borrow().is_none() => {
                        if let Err(err) = d.begin(None) {
                            d.failed(&err);
                        }
                    }
                    (FORMAT, CBN_SELCHANGE) => d.suggest(),
                    (BROWSE, BN_CLICKED) => d.browse(),
                    _ => {}
                }
                return 0;
            }
            WM_PAINT => {
                d.paint();
                return 0;
            }
            WM_TIMER if wp == TIMER => {
                d.poll();
                return 0;
            }
            WM_CLOSE => {
                d.close();
                return 0;
            }
            WM_DPICHANGED => {
                d.ui.update_dpi(wp as u16 as u32);
                d.layout(d.show_progress.get(), Some(*(lp as *const RECT)));
                return 0;
            }
            _ => {}
        }
        if let Some(result) = d.ui.handle(msg, wp, lp) {
            return result;
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub fn run(owner: HWND, archive: PathBuf, mode: Mode, pipe: bool) -> bool {
    unsafe {
        let result = (|| {
            let dialog = Dialog::new(owner, archive, mode, pipe)?;
            dialog
                .ui
                .show(if mode.configurable() { DEST } else { IDCANCEL });
            if !mode.configurable() {
                dialog.begin(None)?;
            }
            dialog.ui.run();
            Ok::<_, String>(dialog.success.get())
        })();
        result.unwrap_or_else(|err| {
            error(owner, &err);
            false
        })
    }
}
