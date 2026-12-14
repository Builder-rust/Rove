//! Create archive dialog. All writing and optional verification run off-thread.
#![allow(unsafe_op_in_unsafe_fn)]

use std::{
    cell::{Cell, RefCell},
    ffi::OsStr,
    num::NonZeroU64,
    path::{Path, PathBuf},
    ptr::null,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Globalization::{GetLocaleInfoEx, LOCALE_SDECIMAL},
        Graphics::Gdi::*,
        UI::{Controls::*, WindowsAndMessaging::*},
    },
    w,
};

use super::{
    create_password,
    job::{self, Outcome, Request, Running, Work},
    native_ui::{GAP, LogRect, PAD, Skin, Ui, error, get_text, picker, wide},
};
use archive_core::{Action, Options};

const COMPRESS: i32 = IDOK;
const CANCEL: i32 = IDCANCEL;
const OUTPUT_LABEL: i32 = 600;
const OUTPUT: i32 = 601;
const BROWSE: i32 = 602;
const SOURCES: i32 = 603;
const FILES: i32 = 604;
const FOLDER: i32 = 605;
const FORMAT_LABEL: i32 = 606;
const FORMAT: i32 = 607;
const PROFILE_LABEL: i32 = 608;
const PROFILE: i32 = 609;
const METHOD_LABEL: i32 = 610;
const METHOD: i32 = 611;
const LEVEL_LABEL: i32 = 612;
const LEVEL: i32 = 613;
const VERIFY: i32 = 614;
const OPEN_FOLDER: i32 = 615;
const SOLID: i32 = 616;
const PASSWORD: i32 = 617;
const SPLIT: i32 = 618;
const VOLUME_LABEL: i32 = 619;
const VOLUME_SIZE: i32 = 620;
const VOLUME_UNIT: i32 = 621;
const VOLUME_PRESET: i32 = 622;
const TABS: i32 = 623;
const MEMORY_LABEL: i32 = 624;
const MEMORY: i32 = 625;
const WORKERS_LABEL: i32 = 626;
const WORKERS: i32 = 627;
const INPUT_LIST: i32 = 628;
const REMOVE_INPUT: i32 = 629;
const COMMENT_LABEL: i32 = 630;
const COMMENT: i32 = 631;
const TARGET_LABEL: i32 = 632;
const TARGET: i32 = 633;
const TARGET_UNIT: i32 = 634;
const TARGET_ESTIMATE: i32 = 635;
const ENCRYPT_NAMES: i32 = 636;
const PROGRESS_TIMER: usize = 1;

const EDITABLE: &[i32] = &[
    OUTPUT,
    BROWSE,
    FILES,
    FOLDER,
    FORMAT,
    PROFILE,
    METHOD,
    LEVEL,
    VERIFY,
    OPEN_FOLDER,
    SOLID,
    PASSWORD,
    ENCRYPT_NAMES,
    SPLIT,
    VOLUME_SIZE,
    VOLUME_UNIT,
    VOLUME_PRESET,
    TABS,
    MEMORY,
    WORKERS,
    INPUT_LIST,
    REMOVE_INPUT,
    COMMENT,
    TARGET,
    TARGET_UNIT,
    TARGET_ESTIMATE,
    COMPRESS,
];
const TAB_NAMES: &[&str] = &[
    "General", "Advanced", "Options", "Files", "Security", "Comment",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Advanced,
    Options,
    Files,
    Security,
    Comment,
}
const PAGES: &[Page] = &[
    Page::General,
    Page::Advanced,
    Page::Options,
    Page::Files,
    Page::Security,
    Page::Comment,
];
const PROFILE_LABELS: &[&str] = &[
    "Smart (recommended)",
    "Turbo",
    "Balanced",
    "Maximum",
    "Eco",
    "Custom",
];
const VOLUME_UNITS: &[&str] = &["Bytes", "KB", "MB", "GB", "KiB", "MiB", "GiB"];
const VOLUME_MULTIPLIERS: &[u64] = &[
    1,
    1_000,
    1_000_000,
    1_000_000_000,
    1 << 10,
    1 << 20,
    1 << 30,
];
const PRESETS: &[(&str, &str, usize)] = &[
    ("100 MB", "100", 2),
    ("500 MB", "500", 2),
    ("700 MB", "700", 2),
    ("1 GB", "1", 3),
    ("2 GB", "2", 3),
    ("3.9 GB", "3.9", 3),
    ("4 GB", "4", 3),
    ("4.7 GB", "4.7", 3),
    ("10 GB", "10", 3),
    ("FAT32 safe (4095 MiB)", "4095", 5),
];

#[derive(Clone, Copy)]
struct Format {
    suffix: &'static str,
    label: &'static str,
    method: &'static str,
    codec: &'static str,
    max_level: usize,
    stream: bool,
}

const FORMATS: &[Format] = &[
    Format {
        suffix: "zip",
        label: "ZIP (.zip)",
        method: "deflate",
        codec: "Deflate",
        max_level: 9,
        stream: false,
    },
    Format {
        suffix: "7z",
        label: "7-Zip (.7z)",
        method: "lzma2",
        codec: "LZMA2",
        max_level: 9,
        stream: false,
    },
    Format {
        suffix: "rar",
        label: "RAR (.rar)",
        method: "rar",
        codec: "RAR",
        max_level: 5,
        stream: false,
    },
    Format {
        suffix: "tar",
        label: "TAR (.tar)",
        method: "store",
        codec: "Store (no compression)",
        max_level: 0,
        stream: false,
    },
    Format {
        suffix: "tar.zst",
        label: "TAR + Zstandard (.tar.zst)",
        method: "zstd",
        codec: "Zstandard",
        max_level: 19,
        stream: false,
    },
    Format {
        suffix: "gz",
        label: "Gzip (.gz) · Single file",
        method: "deflate",
        codec: "Deflate",
        max_level: 9,
        stream: true,
    },
    Format {
        suffix: "xz",
        label: "XZ (.xz) · Single file",
        method: "xz",
        codec: "LZMA2",
        max_level: 9,
        stream: true,
    },
    Format {
        suffix: "lz4",
        label: "LZ4 (.lz4) · Single file",
        method: "lz4",
        codec: "LZ4",
        max_level: 0,
        stream: true,
    },
];

struct Dialog {
    ui: Ui,
    size: Cell<(i32, i32)>,
    section_y: Cell<i32>,
    panel_y: Cell<i32>,
    column_x: Cell<i32>,
    format: Cell<usize>,
    inputs: RefCell<Vec<PathBuf>>,
    password: RefCell<Option<String>>,
    decimal: String,
    running: RefCell<Option<Running>>,
    status: RefCell<(String, bool)>,
    close_after_cancel: Cell<bool>,
    succeeded: Cell<bool>,
}

impl Dialog {
    unsafe fn new(owner: HWND, paths: Vec<PathBuf>, format: &str) -> Result<Box<Self>, String> {
        let dialog = Box::new(Self {
            ui: Ui::new(
                owner,
                w!("RoveCreate"),
                "Rove  •  Create archive",
                Some(wndproc),
                COMPRESS,
            )?,
            format: Cell::new(FORMATS.iter().position(|f| f.suffix == format).unwrap_or(1)),
            inputs: RefCell::new(paths),
            password: RefCell::default(),
            decimal: decimal_separator(),
            size: Cell::default(),
            section_y: Cell::default(),
            panel_y: Cell::default(),
            column_x: Cell::default(),
            running: RefCell::default(),
            status: RefCell::default(),
            close_after_cancel: Cell::default(),
            succeeded: Cell::default(),
        });
        SetWindowLongPtrW(
            dialog.ui.hwnd,
            GWLP_USERDATA,
            &*dialog as *const Self as isize,
        );
        dialog.populate()?;
        dialog.layout(None);
        Ok(dialog)
    }

    unsafe fn populate(&self) -> Result<(), String> {
        let ui = &self.ui;
        ui.tabs(TABS, TAB_NAMES)?;
        ui.label(OUTPUT_LABEL, "&Archive name")?;
        ui.edit(OUTPUT, false)?;
        ui.button(BROWSE, "&Browse…")?;
        ui.label(SOURCES, "")?;
        ui.button(FILES, "Choose &files…")?;
        ui.button(FOLDER, "Add f&older…")?;
        ui.label(FORMAT_LABEL, "Archive fo&rmat")?;
        ui.combo(FORMAT)?;
        ui.label(PROFILE_LABEL, "Compression &profile")?;
        ui.combo(PROFILE)?;
        ui.label(METHOD_LABEL, "Compression &method")?;
        ui.combo(METHOD)?;
        ui.label(LEVEL_LABEL, "&Level")?;
        ui.combo(LEVEL)?;
        ui.check(VERIFY, "&Test archive after creation", true)?;
        ui.check(OPEN_FOLDER, "Op&en folder when finished", false)?;
        ui.check(SOLID, "Create &solid archive", false)?;
        ui.button(PASSWORD, "Set pass&word…")?;
        ui.check(ENCRYPT_NAMES, "Encrypt file&names", false)?;
        ui.check(SPLIT, "Split &into volumes", false)?;
        ui.label(VOLUME_LABEL, "&Volume size")?;
        let size = ui.edit(VOLUME_SIZE, false)?;
        SendMessageW(size, EM_SETLIMITTEXT, 64, 0);
        ui.set(VOLUME_SIZE, "100");
        ui.combo(VOLUME_UNIT)?;
        ui.combo(VOLUME_PRESET)?;
        ui.fill_combo(VOLUME_UNIT, VOLUME_UNITS, 2);
        let presets: Vec<&str> = std::iter::once("Presets")
            .chain(PRESETS.iter().map(|p| p.0))
            .collect();
        ui.fill_combo(VOLUME_PRESET, &presets, 0);
        ui.label(MEMORY_LABEL, "Planning &budget (MiB)")?;
        ui.edit(MEMORY, false)?;
        ui.set(MEMORY, "256");
        ui.label(WORKERS_LABEL, "Maximum worker count (0 = Auto)")?;
        ui.edit(WORKERS, false)?;
        ui.set(WORKERS, "0");
        ui.label(TARGET_LABEL, "Desired &total ZIP size")?;
        let target = ui.edit(TARGET, false)?;
        SendMessageW(target, EM_SETLIMITTEXT, 64, 0);
        ui.combo(TARGET_UNIT)?;
        ui.fill_combo(TARGET_UNIT, VOLUME_UNITS, 5);
        ui.button(TARGET_ESTIMATE, "Estimate and select profile")?;
        ui.child(
            INPUT_LIST,
            w!("ListBox"),
            "",
            WS_TABSTOP | WS_VSCROLL | WS_HSCROLL | LBS_NOTIFY as u32,
            None,
        )?;
        ui.button(REMOVE_INPUT, "Remove selected")?;
        ui.label(COMMENT_LABEL, "ZIP archive comment")?;
        let comment = ui.child(
            COMMENT,
            w!("Edit"),
            "",
            WS_TABSTOP | WS_VSCROLL | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
            Some(Skin::Multiline),
        )?;
        SendMessageW(comment, EM_SETLIMITTEXT, u16::MAX as usize, 0);
        ui.button(CANCEL, "Cancel")?;
        ui.button(COMPRESS, "&Compress")?;
        ui.fill_combo(
            FORMAT,
            &FORMATS.iter().map(|f| f.label).collect::<Vec<_>>(),
            self.format.get(),
        );
        ui.fill_combo(PROFILE, PROFILE_LABELS, 0);
        self.refresh_sources();
        self.refresh_format();
        Ok(())
    }

    unsafe fn layout(&self, suggested: Option<RECT>) {
        let ui = &self.ui;
        let line = ui.measure("Ag", false).1.max(17);
        let input_h = (line + 12).max(32);
        let row_h = line + 2 + input_h + 4;
        let column_gap = 20;
        let left_width = FORMATS
            .iter()
            .map(|f| ui.measure(f.label, false).0 + 40)
            .max()
            .unwrap_or(0)
            .max(234);
        let right_width = (ui.measure("Test archive after creation", false).0 + 26).max(216);
        let width = (2 * PAD + left_width + column_gap + right_width).max(540);
        let inner = width - 2 * PAD;
        let x2 = PAD + left_width + column_gap;
        let tab_y = PAD - 6;
        let label_y = tab_y + 30 + 6;
        let output_y = label_y + line + 3;
        let sources_y = output_y + input_h + 6;
        let section_y = sources_y + input_h + 12;
        let first_row = section_y + line + 6;
        let panel_y = first_row + row_h * 3 + 6;
        let panel_h = 2 * line + 12;
        let buttons_y = panel_y + panel_h + 10;
        let height = buttons_y + input_h + PAD;
        self.size.set((width, height));
        self.section_y.set(section_y);
        self.column_x.set(x2);
        self.panel_y.set(panel_y);
        ui.resize(width, height, suggested);

        let tabs = ui.item(TABS);
        let tab_width = ui.px((inner - 24) / TAB_NAMES.len() as i32);
        SendMessageW(
            tabs,
            TCM_SETITEMSIZE,
            0,
            (ui.px(24) << 16 | tab_width) as isize,
        );
        ui.place(TABS, LogRect::new(PAD, tab_y, inner, 30));
        let browse = (ui.measure("Browse…", false).0 + 26).max(88);
        ui.place(OUTPUT_LABEL, LogRect::new(PAD, label_y, inner, line));
        ui.place_edit(
            OUTPUT,
            LogRect::new(PAD, output_y, inner - browse - GAP, input_h),
        );
        ui.place(
            BROWSE,
            LogRect::new(width - PAD - browse, output_y, browse, input_h),
        );
        let folder = ui.measure("Add folder…", false).0 + 26;
        let files = ui.measure("Choose files…", false).0 + 26;
        let files_x = width - PAD - folder - GAP - files;
        ui.place(
            SOURCES,
            LogRect::new(
                PAD,
                sources_y + (input_h - line) / 2,
                files_x - PAD - GAP,
                line,
            ),
        );
        ui.place(FILES, LogRect::new(files_x, sources_y, files, input_h));
        ui.place(
            FOLDER,
            LogRect::new(width - PAD - folder, sources_y, folder, input_h),
        );

        for (i, (label, combo)) in [(FORMAT_LABEL, FORMAT), (PROFILE_LABEL, PROFILE)]
            .into_iter()
            .enumerate()
        {
            let y = first_row + i as i32 * row_h;
            ui.place(label, LogRect::new(PAD, y, left_width, line));
            ui.place_combo(combo, PAD, y + line + 2, left_width, input_h);
        }
        let right_width = width - PAD - x2;
        let check_h = line.max(24);
        for (row, id) in [VERIFY, OPEN_FOLDER, SOLID].into_iter().enumerate() {
            ui.place(
                id,
                LogRect::new(
                    x2,
                    first_row + row as i32 * (check_h + 4),
                    right_width,
                    check_h,
                ),
            );
        }
        ui.place(
            SPLIT,
            LogRect::new(x2, first_row + 3 * (check_h + 4), right_width, check_h),
        );
        let last_y = first_row + 2 * row_h;
        let level_w = ui.measure("Level", false).0.max(26) + 34;
        let method_w = if self.custom_level() {
            left_width - level_w - GAP
        } else {
            left_width
        };
        let level_x = PAD + left_width - level_w;
        ui.place(METHOD_LABEL, LogRect::new(PAD, last_y, method_w, line));
        ui.place_combo(METHOD, PAD, last_y + line + 2, method_w, input_h);
        ui.place(LEVEL_LABEL, LogRect::new(level_x, last_y, level_w, line));
        ui.place_combo(LEVEL, level_x, last_y + line + 2, level_w, input_h);

        let units = (ui.measure("Bytes", false).0 + 36).max(65);
        let presets = ui.measure("Presets", false).0 + 44;
        let size_w = right_width - units - presets - 2 * GAP;
        let units_x = x2 + size_w + GAP;
        let volume_y = last_y + line + 2;
        ui.place_edit(VOLUME_SIZE, LogRect::new(x2, volume_y, size_w, input_h));
        ui.place_combo(VOLUME_UNIT, units_x, volume_y, units, input_h);
        ui.place_combo(
            VOLUME_PRESET,
            units_x + units + GAP,
            volume_y,
            presets,
            input_h,
        );
        SendMessageW(
            ui.item(VOLUME_PRESET),
            CB_SETDROPPEDWIDTH,
            ui.px(ui.measure("FAT32 safe (4095 MiB)", false).0 + 40) as usize,
            0,
        );
        ui.place(
            VOLUME_LABEL,
            LogRect::new(x2, volume_y - line, right_width, line),
        );
        ui.place(MEMORY_LABEL, LogRect::new(PAD, first_row, left_width, line));
        ui.place_edit(
            MEMORY,
            LogRect::new(PAD, first_row + line + 4, 136, input_h),
        );
        ui.place(
            WORKERS_LABEL,
            LogRect::new(x2, first_row, right_width, line),
        );
        ui.place_edit(
            WORKERS,
            LogRect::new(x2, first_row + line + 4, 136, input_h),
        );
        let target_y = first_row + row_h + 8;
        ui.place(TARGET_LABEL, LogRect::new(PAD, target_y, left_width, line));
        ui.place_edit(TARGET, LogRect::new(PAD, target_y + line + 4, 100, input_h));
        ui.place_combo(
            TARGET_UNIT,
            PAD + 100 + GAP,
            target_y + line + 4,
            76,
            input_h,
        );
        ui.place(
            TARGET_ESTIMATE,
            LogRect::new(
                PAD + 176 + 2 * GAP,
                target_y + line + 4,
                ui.measure("Estimate and select profile", false).0 + 24,
                input_h,
            ),
        );
        ui.place(
            INPUT_LIST,
            LogRect::new(PAD, first_row, inner, panel_y - first_row - 48),
        );
        ui.place(REMOVE_INPUT, LogRect::new(PAD, panel_y - 38, 130, input_h));
        ui.place(COMMENT_LABEL, LogRect::new(PAD, first_row, inner, line));
        ui.place_edit(
            COMMENT,
            LogRect::new(
                PAD,
                first_row + line + 5,
                inner,
                panel_y - first_row - line - 17,
            ),
        );
        if self.page() == Page::Options {
            for (row, id) in [VERIFY, OPEN_FOLDER, SOLID].into_iter().enumerate() {
                ui.place(
                    id,
                    LogRect::new(PAD, first_row + row as i32 * (check_h + 6), inner, check_h),
                );
            }
        }
        if self.page() == Page::Security {
            let password_w = (ui.measure("Change password…", false).0 + 26).min(inner);
            ui.place(
                PASSWORD,
                LogRect::new(PAD, first_row + 76, password_w, input_h),
            );
            ui.place(
                ENCRYPT_NAMES,
                LogRect::new(PAD, first_row + 76 + input_h + 8, inner, check_h),
            );
        }
        let compress_w = (ui.measure("Compress", true).0 + 32).max(110);
        let cancel_w = (ui.measure("Cancel", false).0 + 32).max(86);
        ui.place(
            COMPRESS,
            LogRect::new(width - PAD - compress_w, buttons_y, compress_w, input_h),
        );
        ui.place(
            CANCEL,
            LogRect::new(
                width - PAD - compress_w - GAP - cancel_w,
                buttons_y,
                cancel_w,
                input_h,
            ),
        );
    }

    unsafe fn paint(&self) {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(self.ui.hwnd, &mut paint);
        let (width, _) = self.size.get();
        let (y, x) = (self.section_y.get(), self.column_x.get());
        let area = |offset| LogRect::new(PAD, y + offset, width - 2 * PAD, 18);
        match self.page() {
            Page::General => {
                self.ui.text(
                    dc,
                    LogRect::new(PAD, y, x - PAD, 18),
                    "Compression",
                    true,
                    false,
                );
                self.ui.text(
                    dc,
                    LogRect::new(x, y, width - x - PAD, 18),
                    "Archiving options",
                    true,
                    false,
                );
            }
            Page::Advanced => {
                self.ui.text(dc, area(0), "Codec resources", true, false);
                if self.format().suffix == "zip" {
                    self.ui.text(
                        dc,
                        area(149),
                        "Target size estimates the whole ZIP. Lossless results can differ.",
                        false,
                        true,
                    );
                    self.ui.text(
                        dc,
                        area(170),
                        "Use 7z volumes when each part must stay under a fixed limit.",
                        false,
                        true,
                    );
                } else {
                    self.ui.text(
                        dc,
                        area(90),
                        "The budget guides codec planning. Actual memory use can differ.",
                        false,
                        true,
                    );
                    self.ui.text(
                        dc,
                        area(111),
                        "Eco limits planning to 128 MiB and one worker.",
                        false,
                        true,
                    );
                }
            }
            Page::Options => {
                self.ui.text(dc, area(0), "Archiving options", true, false);
                self.ui.text(
                    dc,
                    area(127),
                    "Testing reads the staged archive before Rove publishes it.",
                    false,
                    true,
                );
                self.ui.text(
                    dc,
                    area(149),
                    "Rove creates new archives and keeps the original files.",
                    false,
                    true,
                );
            }
            Page::Files => self
                .ui
                .text(dc, area(0), "Selected files and folders", true, false),
            Page::Security => {
                self.ui.text(dc, area(0), "Archive encryption", true, false);
                if self.password_supported() {
                    let format = self.format().suffix;
                    self.ui.text(
                        dc,
                        area(29),
                        match format {
                            "7z" => "7z uses AES-256 to encrypt file contents.",
                            "rar" => "RAR5 uses AES-256 to encrypt file contents.",
                            _ => "ZIP uses AES-256 to encrypt file contents.",
                        },
                        false,
                        false,
                    );
                    self.ui.text(
                        dc,
                        area(52),
                        if matches!(format, "7z" | "rar") {
                            "Encrypt filenames to require a password before listing."
                        } else {
                            "Filenames stay visible. ZIP header encryption is unavailable."
                        },
                        false,
                        true,
                    );
                    self.ui.text(
                        dc,
                        area(75),
                        if self.password.borrow().is_some() {
                            "An archive password is set."
                        } else {
                            "No password is set."
                        },
                        false,
                        true,
                    );
                } else {
                    self.ui.text(
                        dc,
                        area(29),
                        "Select ZIP or 7z on General to set a password.",
                        false,
                        true,
                    );
                }
            }
            Page::Comment => {
                self.ui.text(dc, area(0), "Archive comment", true, false);
                if self.format().suffix != "zip" {
                    self.ui.text(
                        dc,
                        area(29),
                        "Select ZIP on General to add an archive comment.",
                        false,
                        true,
                    );
                }
            }
        }
        let panel_y = self.panel_y.get();
        let line = self.ui.measure("Ag", false).1.max(17);
        self.ui.panel(
            dc,
            LogRect::new(PAD, panel_y, width - 2 * PAD, 2 * line + 12),
        );
        let opts = Options::default();
        let eco = job::MODES[self.ui.selected(PROFILE)] == "eco";
        let requested = self.number(MEMORY, 64, 8192).unwrap_or(opts.memory_mb);
        let budget = if eco { requested.min(128) } else { requested };
        let workers = self.number(WORKERS, 0, 32).unwrap_or(0);
        let threads = if eco
            || self.format().stream
            || self.format().method == "store"
            || (self.format().suffix == "zip" && self.password.borrow().is_some())
        {
            "1 worker".into()
        } else if workers == 0 {
            "Automatic workers".into()
        } else {
            format!("Up to {workers} workers")
        };
        self.ui.text(
            dc,
            LogRect::new(PAD + 10, panel_y + 5, width - 2 * (PAD + 10), line),
            &format!("Resources   ·   {budget} MiB planning budget   ·   {threads}"),
            true,
            false,
        );
        let status = self.status.borrow();
        self.ui.status(
            dc,
            LogRect::new(PAD + 10, panel_y + line + 6, width - 2 * (PAD + 10), line),
            &status.0,
            status.1,
        );
        EndPaint(self.ui.hwnd, &paint);
    }

    fn format(&self) -> Format {
        FORMATS[self.format.get()]
    }

    fn password_supported(&self) -> bool {
        matches!(self.format().suffix, "zip" | "7z" | "rar")
    }

    unsafe fn page(&self) -> Page {
        PAGES[SendMessageW(self.ui.item(TABS), TCM_GETCURSEL, 0, 0).max(0) as usize]
    }

    unsafe fn number(&self, id: i32, min: u64, max: u64) -> Option<u64> {
        let text = get_text(self.ui.item(id));
        let value = text.to_str()?.trim().parse::<u64>().ok()?;
        (min..=max).contains(&value).then_some(value)
    }

    unsafe fn show_page(&self, page: Page) {
        if self.page() != page {
            let index = PAGES.iter().position(|&p| p == page).unwrap();
            SendMessageW(self.ui.item(TABS), TCM_SETCURSEL, index, 0);
        }
        let ui = &self.ui;
        let general = page == Page::General;
        let options = page == Page::Options;
        let advanced = page == Page::Advanced;
        let files = page == Page::Files;
        let zip = self.format().suffix == "zip";
        let seven = self.format().suffix == "7z";
        let rar = self.format().suffix == "rar";
        for id in [
            FORMAT_LABEL,
            FORMAT,
            PROFILE_LABEL,
            PROFILE,
            METHOD_LABEL,
            METHOD,
        ] {
            ui.visible(id, general);
        }
        ui.visible(LEVEL, general && self.custom_level());
        ui.visible(LEVEL_LABEL, general && self.custom_level());
        ui.visible(VERIFY, general || options);
        ui.visible(OPEN_FOLDER, general || options);
        ui.visible(SOLID, (seven || rar) && (general || options));
        ui.visible(
            PASSWORD,
            self.password_supported() && page == Page::Security,
        );
        ui.visible(ENCRYPT_NAMES, (seven || rar) && page == Page::Security);
        ui.enabled(
            ENCRYPT_NAMES,
            (seven || rar) && self.password.borrow().is_some(),
        );
        ui.visible(SPLIT, general && (seven || zip));
        self.refresh_volumes();
        for (id, visible) in [
            (MEMORY_LABEL, advanced),
            (MEMORY, advanced),
            (WORKERS_LABEL, advanced),
            (WORKERS, advanced),
            (INPUT_LIST, files),
            (REMOVE_INPUT, files),
            (COMMENT_LABEL, zip && page == Page::Comment),
            (COMMENT, zip && page == Page::Comment),
            (TARGET_LABEL, zip && advanced),
            (TARGET, zip && advanced),
            (TARGET_UNIT, zip && advanced),
            (TARGET_ESTIMATE, zip && advanced),
        ] {
            ui.visible(id, visible);
        }
        if self.size.get().0 != 0 {
            let mut position = RECT::default();
            GetWindowRect(ui.hwnd, &mut position);
            self.layout(Some(position));
        }
        InvalidateRect(ui.hwnd, null(), 1);
    }

    unsafe fn refresh_sources(&self) {
        let paths = self.inputs.borrow();
        let label = match paths.as_slice() {
            [] => "No inputs selected".to_owned(),
            [path] => format!("1 input: {}", job::name(path)),
            _ => format!("{} inputs selected", paths.len()),
        };
        self.ui.set(SOURCES, label);
        let list = self.ui.item(INPUT_LIST);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        let mut extent = 0;
        for path in paths.iter() {
            let text = path.to_string_lossy();
            SendMessageW(list, LB_ADDSTRING, 0, wide(text.as_ref()).as_ptr() as isize);
            extent = extent.max(self.ui.measure(&text, false).0);
        }
        SendMessageW(
            list,
            LB_SETHORIZONTALEXTENT,
            self.ui.px(extent + 16) as usize,
            0,
        );
        self.ui.enabled(REMOVE_INPUT, false);
        if get_text(self.ui.item(OUTPUT)).is_empty()
            && let Some(first) = paths.first()
        {
            let format = self.format();
            let output = suggested_output(first, paths.len(), format);
            self.ui.set(OUTPUT, output);
        }
        self.ui.enabled(
            COMPRESS,
            !paths.is_empty() && self.running.borrow().is_none(),
        );
    }

    unsafe fn refresh_format(&self) {
        let format = self.format();
        match format.suffix {
            "zip" => self
                .ui
                .fill_combo(METHOD, &["Auto (adaptive)", "Deflate", "Store"], 0),
            _ => self.ui.fill_combo(METHOD, &[format.codec], 0),
        }
        let levels: Vec<String> = (1..=format.max_level).map(|n| n.to_string()).collect();
        let labels: Vec<&str> = levels.iter().map(String::as_str).collect();
        self.ui.fill_combo(
            LEVEL,
            &labels,
            (if format.suffix == "tar.zst" { 3 } else { 6 } - 1)
                .min(format.max_level.saturating_sub(1)),
        );
        self.ui.enabled(METHOD, format.suffix == "zip");
        self.refresh_profile();
    }

    unsafe fn adjustable(&self) -> bool {
        self.format().max_level > 0
            && !(self.format().suffix == "zip" && self.ui.selected(METHOD) == 2)
    }

    unsafe fn custom_level(&self) -> bool {
        self.adjustable() && self.ui.selected(PROFILE) == PROFILE_LABELS.len() - 1
    }

    unsafe fn refresh_profile(&self) {
        self.ui.enabled(PROFILE, self.adjustable());
        self.show_page(self.page());
        self.set_ready_status();
        InvalidateRect(self.ui.hwnd, null(), 1);
    }

    unsafe fn splitting(&self) -> bool {
        matches!(self.format().suffix, "7z" | "zip") && self.ui.checked(SPLIT)
    }

    unsafe fn refresh_volumes(&self) {
        for id in [VOLUME_LABEL, VOLUME_SIZE, VOLUME_UNIT, VOLUME_PRESET] {
            self.ui
                .visible(id, self.page() == Page::General && self.splitting());
        }
    }

    unsafe fn volume_size(&self) -> Option<NonZeroU64> {
        let input = get_text(self.ui.item(VOLUME_SIZE));
        let unit = self.ui.selected(VOLUME_UNIT);
        parse_size(
            &input.to_string_lossy(),
            &self.decimal,
            VOLUME_MULTIPLIERS[unit],
        )
    }

    unsafe fn set_ready_status(&self) {
        if self.splitting() {
            if self.volume_size().is_some() {
                let message = if self.format().suffix == "zip" {
                    "ZIP parts use .zip.001, .zip.002 and so on."
                } else {
                    "7z volumes start at .7z.001. Keep all parts together."
                };
                self.status(message, false);
            } else {
                self.status("Enter a volume size of at least one byte.", true);
            }
            return;
        }
        let message = if self.format().stream {
            "Single-file stream. Use an archive format for files and folders."
        } else {
            "Creates a new archive. Existing archives are never overwritten."
        };
        self.status(message, false);
    }

    unsafe fn status(&self, message: impl Into<String>, failed: bool) {
        self.status.replace((message.into(), failed));
        InvalidateRect(self.ui.hwnd, null(), 1);
    }

    unsafe fn choose_sources(&self, folder: bool) {
        let title = if folder {
            "Add a folder"
        } else {
            "Choose files to compress"
        };
        let dialog = picker(self.ui.hwnd, title);
        if folder {
            let Some(path) = dialog.pick_folder() else {
                return;
            };
            let mut inputs = self.inputs.borrow_mut();
            if !inputs.contains(&path) {
                inputs.push(path);
            }
        } else if let Some(paths) = dialog.pick_files() {
            self.inputs.replace(paths);
        } else {
            return;
        }
        self.refresh_sources();
        self.set_ready_status();
    }

    unsafe fn browse(&self) {
        let current = PathBuf::from(get_text(self.ui.item(OUTPUT)));
        let suffix = self.format().suffix;
        let mut dialog =
            picker(self.ui.hwnd, "Save archive as").add_filter(self.format().label, &[suffix]);
        if let Some(name) = current.file_name() {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        if let Some(parent) = current.parent().filter(|p| p.is_dir()) {
            dialog = dialog.set_directory(parent);
        }
        if let Some(path) = dialog.save_file() {
            self.ui.set(OUTPUT, output_with_suffix(&path, suffix));
            self.set_ready_status();
        }
    }

    unsafe fn begin(&self) {
        if self.running.borrow().is_some() {
            return;
        }
        let format = self.format();
        let volume_bytes = if self.splitting() {
            let Some(size) = self.volume_size() else {
                self.status("Enter a valid volume size that fits in bytes.", true);
                self.ui.focus(VOLUME_SIZE);
                return;
            };
            Some(size)
        } else {
            None
        };
        let inputs = self.inputs.borrow().clone();
        if inputs.is_empty() {
            self.status("Choose files or a folder first.", true);
            self.ui.focus(FILES);
            return;
        }
        if format.stream && !(inputs.len() == 1 && inputs[0].is_file()) {
            self.status(
                "Choose one file, or select ZIP, 7z, TAR or TAR + Zstandard.",
                true,
            );
            self.ui.focus(FORMAT);
            return;
        }
        let raw = get_text(self.ui.item(OUTPUT));
        let entered = Path::new(&raw);
        if entered.file_name().is_none() || raw.to_string_lossy().trim().is_empty() {
            self.status("Enter an archive filename.", true);
            self.ui.focus(OUTPUT);
            return;
        }
        let output = output_with_suffix(entered, format.suffix);
        let output = match std::path::absolute(output) {
            Ok(path) => path,
            Err(err) => {
                self.status(format!("Invalid output path: {err}"), true);
                return;
            }
        };
        if output.exists() {
            self.status("That archive already exists. Choose another name.", true);
            self.ui.focus(OUTPUT);
            return;
        }
        self.ui.set(OUTPUT, &output);
        let method = if format.suffix == "zip" {
            ["auto", "deflate", "store"][self.ui.selected(METHOD)]
        } else {
            format.method
        };
        let profile = self.ui.selected(PROFILE);
        let Some(memory_mb) = self.number(MEMORY, 64, 8192) else {
            self.show_page(Page::Advanced);
            self.ui.focus(MEMORY);
            self.status("Enter a budget from 64 to 8192 MiB.", true);
            return;
        };
        let Some(threads) = self.number(WORKERS, 0, 32) else {
            self.show_page(Page::Advanced);
            self.ui.focus(WORKERS);
            self.status("Enter 0 for Auto or a worker count from 1 to 32.", true);
            return;
        };
        let comment = if format.suffix == "zip" {
            let text = get_text(self.ui.item(COMMENT))
                .to_string_lossy()
                .into_owned();
            if text.len() > u16::MAX as usize {
                self.show_page(Page::Comment);
                self.ui.focus(COMMENT);
                self.status("The ZIP comment exceeds 65,535 UTF-8 bytes.", true);
                return;
            }
            (!text.is_empty()).then_some(text)
        } else {
            None
        };
        let options = Options {
            mode: job::MODES[profile].into(),
            level: (profile == PROFILE_LABELS.len() - 1
                && method != "store"
                && format.max_level > 0)
                .then(|| self.ui.selected(LEVEL) as u32 + 1),
            method: method.into(),
            solid: matches!(format.suffix, "7z" | "rar") && self.ui.checked(SOLID),
            password: if self.password_supported() {
                self.password.borrow().clone()
            } else {
                None
            },
            encrypt_names: matches!(format.suffix, "7z" | "rar")
                && self.password.borrow().is_some()
                && self.ui.checked(ENCRYPT_NAMES),
            comment,
            memory_mb,
            threads: threads as usize,
            ..Options::default()
        };
        let request = Request {
            work: Action::Create.into(),
            inputs,
            output,
            options,
            verify: self.ui.checked(VERIFY),
            volume_bytes,
            password_stdin: false,
        };
        self.start(request, "Preparing files…");
    }

    unsafe fn estimate(&self) {
        let raw = get_text(self.ui.item(TARGET));
        let multiplier = VOLUME_MULTIPLIERS[self.ui.selected(TARGET_UNIT)];
        let Some(bytes) = parse_size(&raw.to_string_lossy(), &self.decimal, multiplier) else {
            self.status("Enter a valid desired ZIP size.", true);
            self.ui.focus(TARGET);
            return;
        };
        let inputs = self.inputs.borrow().clone();
        if inputs.is_empty() {
            self.status("Choose inputs before estimating the ZIP size.", true);
            self.ui.focus(FILES);
            return;
        }
        let output = PathBuf::from(get_text(self.ui.item(OUTPUT)));
        let request = Request {
            work: Work::EstimateZip(bytes),
            inputs,
            output: output_with_suffix(&output, "zip"),
            options: Options {
                password: self.password.borrow().clone(),
                ..Options::default()
            },
            verify: false,
            volume_bytes: None,
            password_stdin: false,
        };
        self.start(request, "Sampling selected files…");
    }

    unsafe fn start(&self, request: Request, message: &str) {
        if SetTimer(self.ui.hwnd, PROGRESS_TIMER, 80, None) == 0 {
            self.status("Could not start the progress timer.", true);
            return;
        }
        match Running::begin(request) {
            Ok(worker) => {
                self.running.replace(Some(worker));
                for &id in EDITABLE {
                    self.ui.enabled(id, false);
                }
                self.ui.focus(CANCEL);
                self.status(message, false);
            }
            Err(err) => {
                KillTimer(self.ui.hwnd, PROGRESS_TIMER);
                self.status(err, true);
            }
        }
    }

    unsafe fn poll(&self) {
        let (outcome, dest, cancelled, progress) = {
            let worker = self.running.borrow();
            let Some(worker) = worker.as_ref() else {
                return;
            };
            (
                worker.take(),
                worker.dest.clone(),
                worker.cancelling(),
                worker.progress(),
            )
        };
        if let Some(outcome) = outcome {
            KillTimer(self.ui.hwnd, PROGRESS_TIMER);
            self.running.replace(None);
            if self.close_after_cancel.get() {
                self.ui.finish();
                return;
            }
            for &id in EDITABLE {
                self.ui.enabled(id, true);
            }
            self.ui.enabled(
                REMOVE_INPUT,
                SendMessageW(self.ui.item(INPUT_LIST), LB_GETCURSEL, 0, 0) >= 0,
            );
            match outcome {
                Outcome::Finished(Ok(_)) => {
                    self.succeeded.set(true);
                    if self.ui.checked(OPEN_FOLDER)
                        && !cancelled
                        && let Some(parent) = dest.parent()
                    {
                        super::open_folder(self.ui.hwnd, parent);
                    }
                    self.ui.finish();
                    return;
                }
                Outcome::Finished(Err(err)) => {
                    self.status("Could not create the archive.", true);
                    error(self.ui.hwnd, &err);
                }
                Outcome::Prompt { .. } => {
                    self.status("Unexpected password request during creation.", true)
                }
                Outcome::Estimate(Ok(estimate)) => {
                    let profile = job::MODES
                        .iter()
                        .position(|&label| label == estimate.profile)
                        .unwrap_or(0);
                    SendMessageW(self.ui.item(PROFILE), CB_SETCURSEL, profile, 0);
                    SendMessageW(self.ui.item(METHOD), CB_SETCURSEL, 1, 0);
                    self.refresh_profile();
                    let comparison = if estimate.predicted_bytes <= estimate.target_bytes {
                        "within"
                    } else {
                        "above"
                    };
                    self.status(
                        format!(
                            "{} · about {} ({comparison} target) · {} samples",
                            PROFILE_LABELS[profile],
                            job::size(estimate.predicted_bytes),
                            estimate.samples
                        ),
                        false,
                    );
                    self.ui.focus(TARGET_ESTIMATE);
                    return;
                }
                Outcome::Estimate(Err(err)) => {
                    self.status("Could not estimate the ZIP size.", true);
                    error(self.ui.hwnd, &err);
                    self.ui.focus(TARGET);
                    return;
                }
            }
            self.ui.enabled(METHOD, self.format().suffix == "zip");
            self.ui.enabled(PROFILE, self.adjustable());
            self.ui.enabled(CANCEL, true);
            self.ui.focus(OUTPUT);
        } else if !cancelled && progress.total != 0 {
            let verb = match progress.algorithm.as_str() {
                "Verifying" => "Testing archive",
                "Estimating" => "Sampling",
                _ => "Compressing",
            };
            self.status(
                format!(
                    "{verb}   ·   {} of {}",
                    job::size(progress.done),
                    job::size(progress.total)
                ),
                false,
            );
        }
    }

    unsafe fn close(&self) {
        if let Some(worker) = self.running.borrow().as_ref() {
            self.close_after_cancel.set(true);
            worker.cancel();
            self.ui.enabled(CANCEL, false);
            self.status("Cancelling and removing temporary data…", false);
        } else {
            self.ui.finish();
        }
    }

    unsafe fn command(&self, id: i32, notification: u32) {
        if self.running.borrow().is_some() && id != CANCEL {
            return;
        }
        if notification == CBN_SELCHANGE {
            match id {
                FORMAT => {
                    self.format.set(self.ui.selected(FORMAT));
                    let current = PathBuf::from(get_text(self.ui.item(OUTPUT)));
                    if current.file_name().is_some() {
                        self.ui
                            .set(OUTPUT, output_with_suffix(&current, self.format().suffix));
                    }
                    self.refresh_format();
                }
                METHOD | PROFILE => self.refresh_profile(),
                VOLUME_UNIT => self.set_ready_status(),
                VOLUME_PRESET => {
                    let index = self.ui.selected(VOLUME_PRESET);
                    if let Some((_, size, unit)) = index.checked_sub(1).and_then(|i| PRESETS.get(i))
                    {
                        self.ui.set(VOLUME_SIZE, size.replace('.', &self.decimal));
                        SendMessageW(self.ui.item(VOLUME_UNIT), CB_SETCURSEL, *unit, 0);
                        SendMessageW(self.ui.item(VOLUME_PRESET), CB_SETCURSEL, 0, 0);
                        self.set_ready_status();
                    }
                }
                INPUT_LIST => {
                    self.ui.enabled(
                        REMOVE_INPUT,
                        SendMessageW(self.ui.item(INPUT_LIST), LB_GETCURSEL, 0, 0) >= 0,
                    );
                }
                _ => {}
            }
        } else if id == VOLUME_SIZE && notification == EN_CHANGE && self.splitting() {
            self.set_ready_status();
        } else if matches!(id, MEMORY | WORKERS) && notification == EN_CHANGE {
            InvalidateRect(self.ui.hwnd, null(), 1);
        } else if notification == BN_CLICKED {
            match id {
                CANCEL => self.close(),
                COMPRESS => self.begin(),
                BROWSE => self.browse(),
                FILES => self.choose_sources(false),
                FOLDER => self.choose_sources(true),
                REMOVE_INPUT => {
                    let index = SendMessageW(self.ui.item(INPUT_LIST), LB_GETCURSEL, 0, 0);
                    if index >= 0 && (index as usize) < self.inputs.borrow().len() {
                        self.inputs.borrow_mut().remove(index as usize);
                        self.refresh_sources();
                    }
                }
                SPLIT => {
                    self.refresh_volumes();
                    self.set_ready_status();
                }
                TARGET_ESTIMATE => self.estimate(),
                PASSWORD => {
                    let existing = self.password.borrow().is_some();
                    if let Some(password) =
                        create_password::run(self.ui.hwnd, existing, self.format().suffix == "7z")
                    {
                        let enabled = password.is_some();
                        self.password.replace(password);
                        self.ui
                            .enabled(ENCRYPT_NAMES, enabled && self.format().suffix == "7z");
                        self.ui.set(
                            PASSWORD,
                            if enabled {
                                "Change pass&word…"
                            } else {
                                "Set pass&word…"
                            },
                        );
                        InvalidateRect(self.ui.hwnd, null(), 1);
                    }
                }
                _ => {}
            }
        }
    }
}

fn decimal_separator() -> String {
    let mut buffer = [0; 8];
    let n = unsafe {
        GetLocaleInfoEx(
            null(),
            LOCALE_SDECIMAL,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    if n > 1 {
        String::from_utf16_lossy(&buffer[..n as usize - 1])
    } else {
        ".".into()
    }
}

fn parse_size(input: &str, decimal: &str, multiplier: u64) -> Option<NonZeroU64> {
    let input = input.trim();
    let (whole, fraction) = input
        .split_once(decimal)
        .or_else(|| input.split_once('.'))
        .unwrap_or((input, ""));
    if (whole.is_empty() && fraction.is_empty())
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let whole: u64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    // Work from the least significant digit; truncation rounds down to a
    // whole byte without ever using floating point or exceeding the limit.
    let fractional_bytes = fraction.bytes().rev().fold(0u128, |carry, digit| {
        (carry + u128::from(digit - b'0') * u128::from(multiplier)) / 10
    }) as u64;
    NonZeroU64::new(
        whole
            .checked_mul(multiplier)?
            .checked_add(fractional_bytes)?,
    )
}

fn output_with_suffix(path: &Path, wanted: &str) -> PathBuf {
    let Some(file) = path.file_name() else {
        return path.to_owned();
    };
    let mut name = file.to_os_string();
    let current = job::extension(path);
    if current == Some(wanted) {
        return path.to_owned();
    }
    if let Some(suffix) = current {
        let file = file.to_string_lossy();
        let stem = &file[..file.len() - suffix.len() - 1];
        if !stem.is_empty() {
            name = OsStr::new(stem).to_owned();
        }
    }
    name.push(".");
    name.push(wanted);
    path.with_file_name(name)
}

fn suggested_output(first: &Path, count: usize, format: Format) -> PathBuf {
    let mut name = if count == 1 {
        // Keep the original file extension, especially for single-file streams.
        first
            .file_name()
            .unwrap_or(OsStr::new("Archive"))
            .to_owned()
    } else {
        OsStr::new("Archive").to_owned()
    };
    name.push(".");
    name.push(format.suffix);
    first.with_file_name(name)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Dialog;
    if let Some(dialog) = state.as_ref() {
        match msg {
            WM_COMMAND => {
                dialog.command(wp as u16 as i32, (wp >> 16) as u32);
                return 0;
            }
            WM_NOTIFY if wp == TABS as usize && lp != 0 => {
                if (*(lp as *const NMHDR)).code == TCN_SELCHANGE {
                    dialog.show_page(dialog.page());
                }
                return 0;
            }
            WM_PAINT => {
                dialog.paint();
                return 0;
            }
            WM_DPICHANGED => {
                dialog.ui.update_dpi(wp as u16 as u32);
                dialog.layout(Some(*(lp as *const RECT)));
                InvalidateRect(hwnd, null(), 1);
                return 0;
            }
            WM_TIMER if wp == PROGRESS_TIMER => {
                dialog.poll();
                return 0;
            }
            WM_CLOSE => {
                dialog.close();
                return 0;
            }
            _ => {}
        }
        if let Some(result) = dialog.ui.handle(msg, wp, lp) {
            return result;
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub fn run(owner: HWND, paths: Vec<PathBuf>, format: &str, quick: bool) -> bool {
    unsafe {
        let result = (|| {
            let dialog = Dialog::new(owner, paths, format)?;
            let first = if dialog.inputs.borrow().is_empty() {
                FILES
            } else {
                OUTPUT
            };
            dialog.ui.show(first);
            if first == OUTPUT {
                let output = dialog.ui.item(OUTPUT);
                let end = GetWindowTextLengthW(output);
                SendMessageW(output, EM_SETSEL, end as usize, end as isize);
                SendMessageW(output, EM_SCROLLCARET, 0, 0);
            }
            if quick {
                // Shell quick actions use the suggested destination and Smart profile.
                PostMessageW(dialog.ui.hwnd, WM_COMMAND, COMPRESS as usize, 0);
            }
            dialog.ui.run();
            Ok::<bool, String>(!quick || dialog.succeeded.get())
        })();
        result.unwrap_or_else(|err| {
            error(owner, &err);
            false
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    #[test]
    fn locale_volume_sizes_are_exact_and_checked() {
        assert_eq!(
            parse_size("3,9", ",", 1_000_000_000).unwrap().get(),
            3_900_000_000
        );
        assert_eq!(
            parse_size("3.9", ",", 1_000_000_000).unwrap().get(),
            3_900_000_000
        );
        assert_eq!(parse_size("0.0009765625", ".", 1024).unwrap().get(), 1);
        assert_eq!(
            parse_size("4095", ".", 1 << 20).unwrap().get(),
            (1 << 32) - (1 << 20)
        );
        assert!(parse_size("18446744073709551616", ".", 1).is_none());
        assert!(parse_size("18446744073709551615", ".", 1024).is_none());
        assert!(parse_size("3,900.0", ",", 1024).is_none());
        assert!(parse_size("0.9", ".", 1).is_none());
    }

    #[test]
    fn native_child_bounds_after_dpi_changes() {
        unsafe {
            let dialog = Dialog::new(null_mut(), Vec::new(), "7z").unwrap();
            SendMessageW(dialog.ui.item(PROFILE), CB_SETCURSEL, 5, 0);
            SendMessageW(dialog.ui.item(SPLIT), BM_SETCHECK, BST_CHECKED as usize, 0);
            dialog.refresh_profile();
            dialog.refresh_volumes();
            dialog.ui.show(OUTPUT);
            let hwnd = dialog.ui.hwnd;
            for dpi in [96, 120, 144, 168, 192] {
                let suggested = RECT {
                    left: 0,
                    top: 0,
                    right: 540,
                    bottom: 450,
                };
                SendMessageW(
                    hwnd,
                    WM_DPICHANGED,
                    dpi | dpi << 16,
                    &suggested as *const RECT as isize,
                );
                let mut client = RECT::default();
                GetClientRect(hwnd, &mut client);
                let (width, height) = dialog.size.get();
                assert!(
                    client.right >= dialog.ui.px(width).saturating_sub(dialog.ui.px(2))
                        && client.bottom >= dialog.ui.px(height).saturating_sub(dialog.ui.px(2)),
                    "{dpi} DPI: client is {}×{}",
                    client.right,
                    client.bottom
                );
                let mut bounds: Vec<(i32, RECT)> = Vec::new();
                let mut child = GetWindow(hwnd, GW_CHILD);
                while !child.is_null() {
                    if IsWindowVisible(child) != 0 {
                        let mut rect = RECT::default();
                        GetWindowRect(child, &mut rect);
                        MapWindowPoints(null_mut(), hwnd, (&mut rect as *mut RECT).cast(), 2);
                        let id = GetDlgCtrlID(child);
                        assert!(
                            rect.left >= 0
                                && rect.top >= 0
                                && rect.right <= client.right
                                && rect.bottom <= client.bottom,
                            "{dpi} DPI: control {id} outside client"
                        );
                        for (other_id, other) in &bounds {
                            assert!(
                                rect.right <= other.left
                                    || other.right <= rect.left
                                    || rect.bottom <= other.top
                                    || other.bottom <= rect.top,
                                "{dpi} DPI: controls {id} and {other_id} overlap"
                            );
                        }
                        bounds.push((id, rect));
                    }
                    child = GetWindow(child, GW_HWNDNEXT);
                }
                assert!(bounds.iter().any(|(id, _)| *id == LEVEL));
                assert!(bounds.iter().any(|(id, _)| *id == VOLUME_SIZE));
            }
            dialog.ui.finish();
        }
    }
}
