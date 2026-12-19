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
use archive_core::{
    Action, Capability as Format, Options, SIZE_UNITS, WRITABLE as FORMATS, parse_size,
};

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
const FORMAT_SEARCH: i32 = 618;
const VOLUME_LABEL: i32 = 619;
const VOLUME_SIZE: i32 = 620;
const VOLUME_UNIT: i32 = 621;
const VOLUME_PREVIEW: i32 = 622;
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
const DICTIONARY_LABEL: i32 = 637;
const DICTIONARY: i32 = 638;
const PROGRESS_TIMER: usize = 1;

const EDITABLE: &[i32] = &[
    OUTPUT,
    BROWSE,
    FILES,
    FOLDER,
    FORMAT,
    FORMAT_SEARCH,
    PROFILE,
    METHOD,
    LEVEL,
    VERIFY,
    OPEN_FOLDER,
    SOLID,
    PASSWORD,
    ENCRYPT_NAMES,
    VOLUME_SIZE,
    VOLUME_UNIT,
    TABS,
    MEMORY,
    DICTIONARY,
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
    "Fastest",
    "Fast",
    "Normal",
    "Maximum",
    "Ultra",
    "Eco",
    "Custom",
];

struct Dialog {
    ui: Ui,
    size: Cell<(i32, i32)>,
    section_y: Cell<i32>,
    panel_y: Cell<i32>,
    column_x: Cell<i32>,
    format: Cell<usize>,
    format_matches: RefCell<Vec<usize>>,
    inputs: RefCell<Vec<PathBuf>>,
    destination: RefCell<Option<PathBuf>>,
    password: RefCell<Option<String>>,
    decimal: String,
    running: RefCell<Option<Running>>,
    status: RefCell<(String, bool)>,
    close_after_cancel: Cell<bool>,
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
            format: Cell::new(FORMATS.iter().position(|f| f.suffix == format).unwrap_or(0)),
            format_matches: RefCell::default(),
            inputs: RefCell::new(paths),
            destination: RefCell::default(),
            password: RefCell::default(),
            decimal: decimal_separator(),
            size: Cell::default(),
            section_y: Cell::default(),
            panel_y: Cell::default(),
            column_x: Cell::default(),
            running: RefCell::default(),
            status: RefCell::default(),
            close_after_cancel: Cell::default(),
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
        let search = ui.edit(FORMAT_SEARCH, false)?;
        SendMessageW(search, EM_SETCUEBANNER, 0, w!("Search formats") as isize);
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
        ui.label(VOLUME_LABEL, "Split into &volumes, size")?;
        ui.edit(VOLUME_SIZE, false)?;
        ui.combo(VOLUME_UNIT)?;
        ui.label(VOLUME_PREVIEW, "")?;
        let units: Vec<_> = SIZE_UNITS.iter().map(|&(label, _)| label).collect();
        ui.fill_combo(VOLUME_UNIT, &units, 2);
        ui.label(MEMORY_LABEL, "Planning &budget (MiB)")?;
        ui.edit(MEMORY, false)?;
        ui.set(MEMORY, "256");
        ui.label(WORKERS_LABEL, "Maximum worker count (0 = Auto)")?;
        ui.edit(WORKERS, false)?;
        ui.set(WORKERS, "0");
        ui.label(DICTIONARY_LABEL, "Dictionary size (MiB; 0 = Auto)")?;
        ui.edit(DICTIONARY, false)?;
        ui.set(DICTIONARY, "0");
        ui.label(TARGET_LABEL, "Desired &total ZIP size")?;
        let target = ui.edit(TARGET, false)?;
        SendMessageW(target, EM_SETLIMITTEXT, 64, 0);
        ui.combo(TARGET_UNIT)?;
        ui.fill_combo(TARGET_UNIT, &units, 6);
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
        self.filter_formats();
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
        let section_y = sources_y + input_h + 8;
        let first_row = section_y + line + 6;
        let volume_label_y = first_row + row_h * 3 + 2;
        let panel_y = volume_label_y + row_h + line + 4;
        let panel_h = 2 * line + 12;
        let buttons_y = panel_y + panel_h + 8;
        let height = buttons_y + input_h + PAD - 4;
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
            let combo_width = if combo == FORMAT {
                left_width + right_width + column_gap - 150 - GAP
            } else {
                left_width
            };
            ui.place_combo(combo, PAD, y + line + 2, combo_width, input_h);
        }
        ui.place_edit(
            FORMAT_SEARCH,
            LogRect::new(width - PAD - 150, first_row + line + 2, 150, input_h),
        );
        let right_width = width - PAD - x2;
        let check_h = line.max(24);
        for (row, id) in [VERIFY, OPEN_FOLDER, SOLID].into_iter().enumerate() {
            ui.place(
                id,
                LogRect::new(
                    x2,
                    first_row + row_h + row as i32 * (check_h + 4),
                    right_width,
                    check_h,
                ),
            );
        }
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

        let units = (inner - GAP) / 4;
        let size_w = inner - GAP - units;
        let units_x = PAD + size_w + GAP;
        let volume_y = volume_label_y + line + 2;
        ui.place_edit(VOLUME_SIZE, LogRect::new(PAD, volume_y, size_w, input_h));
        ui.place_combo(VOLUME_UNIT, units_x, volume_y, units, input_h);
        ui.place(VOLUME_LABEL, LogRect::new(PAD, volume_label_y, inner, line));
        ui.place(
            VOLUME_PREVIEW,
            LogRect::new(PAD, volume_y + input_h + 4, inner, line),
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
        ui.place(DICTIONARY_LABEL, LogRect::new(PAD, target_y, inner, line));
        ui.place_edit(
            DICTIONARY,
            LogRect::new(PAD, target_y + line + 4, 136, input_h),
        );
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
        let page = self.page();
        if matches!(page, Page::General | Page::Security) {
            let password_w = (ui.measure("Change password…", false).0 + 26).min(inner);
            let password_y = if page == Page::General {
                buttons_y
            } else {
                first_row + 76
            };
            ui.place(PASSWORD, LogRect::new(PAD, password_y, password_w, input_h));
        }
        if page == Page::Security {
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
                        "Set a volume size on General to cap individual ZIP parts.",
                        false,
                        true,
                    );
                } else {
                    self.ui.text(
                        dc,
                        area(155),
                        "The budget guides codec planning. Actual memory use can differ.",
                        false,
                        true,
                    );
                    self.ui.text(
                        dc,
                        area(176),
                        "Eco limits planning to 128 MiB and one worker.",
                        false,
                        true,
                    );
                    if !self.format().format.threads() {
                        self.ui
                            .text(dc, area(197), "This encoder uses one worker.", false, true);
                    }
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
                        "Select ZIP, RAR or 7z on General to set a password.",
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
        let status_y = if self.page() == Page::General {
            panel_y + (line + 12) / 2
        } else {
            let opts = Options::default();
            let eco = job::MODES[self.ui.selected(PROFILE)] == "eco";
            let requested = self.number(MEMORY, 64, 8192).unwrap_or(opts.memory_mb);
            let budget = if eco { requested.min(128) } else { requested };
            let workers = self.number(WORKERS, 0, 32).unwrap_or(0);
            let threads = if eco
                || !self.format().format.threads()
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
            panel_y + line + 6
        };
        let status = self.status.borrow();
        self.ui.status(
            dc,
            LogRect::new(PAD + 10, status_y, width - 2 * (PAD + 10), line),
            &status.0,
            status.1,
        );
        EndPaint(self.ui.hwnd, &paint);
    }

    fn format(&self) -> Format {
        FORMATS[self.format.get()]
    }

    fn password_supported(&self) -> bool {
        self.format().format.encryption()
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
            FORMAT_SEARCH,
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
            self.password_supported() && (general || page == Page::Security),
        );
        ui.visible(ENCRYPT_NAMES, (seven || rar) && page == Page::Security);
        ui.enabled(
            ENCRYPT_NAMES,
            (seven || rar) && self.password.borrow().is_some(),
        );
        self.refresh_volumes();
        for (id, visible) in [
            (MEMORY_LABEL, advanced),
            (MEMORY, advanced),
            (WORKERS_LABEL, advanced),
            (WORKERS, advanced),
            (
                DICTIONARY_LABEL,
                advanced && self.format().format.dictionary(),
            ),
            (DICTIONARY, advanced && self.format().format.dictionary()),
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
        ui.enabled(
            WORKERS,
            self.format().format.threads() && !(zip && self.password.borrow().is_some()),
        );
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
        if let Some(first) = paths.first() {
            let suggested = suggested_name(first, paths.len(), self.format());
            if self.destination.borrow().is_none() {
                // Use the previous path construction even for roots/relative folders.
                let original = first.with_file_name(&suggested);
                self.destination
                    .replace(original.parent().map(Path::to_owned));
            }
            if get_text(self.ui.item(OUTPUT)).is_empty() {
                self.ui.set(OUTPUT, suggested);
            }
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
        let levels: Vec<String> = (self.min_level()..=format.max_level)
            .map(|n| n.to_string())
            .collect();
        let labels: Vec<&str> = levels.iter().map(String::as_str).collect();
        self.ui.fill_combo(
            LEVEL,
            &labels,
            (if format.max_level == 19 || format.suffix == "rar" {
                3
            } else {
                6
            } - self.min_level())
            .min(format.max_level.saturating_sub(1)),
        );
        self.ui.enabled(METHOD, format.suffix == "zip");
        self.refresh_profile();
    }

    unsafe fn adjustable(&self) -> bool {
        self.format().max_level > 0
            && !(self.format().suffix == "zip" && self.ui.selected(METHOD) == 2)
    }

    fn min_level(&self) -> usize {
        usize::from(!matches!(self.format().suffix, "rar" | "gz" | "tar.gz"))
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

    unsafe fn filter_formats(&self) {
        let query = get_text(self.ui.item(FORMAT_SEARCH))
            .to_string_lossy()
            .to_ascii_lowercase();
        let mut matches = self.format_matches.borrow_mut();
        matches.clear();
        let mut labels = Vec::new();
        let mut selection = None;
        for (i, format) in FORMATS.iter().enumerate() {
            let label = format!("{} · {}", format.label, format.category);
            if label.to_ascii_lowercase().contains(query.trim())
                || format.suffix.contains(query.trim())
            {
                if i == self.format.get() {
                    selection = Some(labels.len());
                }
                matches.push(i);
                labels.push(label);
            }
        }
        let selected = selection.unwrap_or_else(|| {
            matches.insert(0, self.format.get());
            let current = self.format();
            labels.insert(0, format!("{} · current selection", current.label));
            0
        });
        self.ui.fill_combo(
            FORMAT,
            &labels.iter().map(String::as_str).collect::<Vec<_>>(),
            selected,
        );
    }

    unsafe fn change_format(&self, index: usize) {
        self.format.set(index);
        let current = get_text(self.ui.item(OUTPUT));
        if let Some(name) = archive_basename(&current) {
            self.ui
                .set(OUTPUT, output_with_suffix(name, self.format().suffix));
        }
        self.refresh_format();
    }

    unsafe fn refresh_volumes(&self) {
        let supported = self.format().format.volume_min().is_some();
        for id in [VOLUME_LABEL, VOLUME_SIZE, VOLUME_UNIT, VOLUME_PREVIEW] {
            self.ui.visible(id, self.page() == Page::General);
        }
        for id in [VOLUME_SIZE, VOLUME_UNIT] {
            self.ui
                .enabled(id, supported && self.running.borrow().is_none());
        }
        let message = if supported {
            match self.volume_size() {
                Ok(Some(size)) => {
                    let unit = SIZE_UNITS[self.ui.selected(VOLUME_UNIT)].0;
                    let input = get_text(self.ui.item(VOLUME_SIZE));
                    let bytes = size.to_string();
                    let mut grouped = String::new();
                    for (i, digit) in bytes.chars().enumerate() {
                        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
                            grouped.push(',');
                        }
                        grouped.push(digit);
                    }
                    format!(
                        "Maximum volume size: {} {unit} · {grouped} bytes",
                        input.to_string_lossy().trim()
                    )
                }
                Ok(None) => {
                    "Leave empty for a single archive. GB is decimal; GiB is binary.".into()
                }
                Err(err) => err.to_string(),
            }
        } else {
            "Volume splitting is available for ZIP, RAR and 7z.".into()
        };
        self.ui.set(VOLUME_PREVIEW, message);
    }

    unsafe fn volume_size(&self) -> Result<Option<NonZeroU64>, String> {
        if self.format().format.volume_min().is_none() {
            return Ok(None);
        }
        let input = get_text(self.ui.item(VOLUME_SIZE));
        let unit = self.ui.selected(VOLUME_UNIT);
        let size = parse_size(&input.to_string_lossy(), &self.decimal, SIZE_UNITS[unit].1)
            .map_err(|err| err.to_string())?;
        if let Some(bytes) = size {
            self.format()
                .format
                .validate_volume(bytes)
                .map_err(|err| err.to_string())?;
        }
        Ok(size)
    }

    unsafe fn set_ready_status(&self) {
        let message = if self.format().stream {
            "Single-file stream. Use a TAR-based format for multiple files or folders."
        } else if matches!(self.volume_size(), Ok(Some(_))) {
            match self.format().suffix {
                "zip" => "Keep the .z01, .z02, … parts together and open the final .zip.",
                "rar" => "RAR volumes start at .part1.rar. Keep all parts together.",
                _ => "7z volumes start at .7z.001. Keep all parts together.",
            }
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
        let current = get_text(self.ui.item(OUTPUT));
        let suffix = self.format().suffix;
        let mut dialog =
            picker(self.ui.hwnd, "Save archive as").add_filter(self.format().label, &[suffix]);
        if let Some(name) = archive_basename(&current) {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
        if let Some(parent) = self.destination.borrow().as_deref().filter(|p| p.is_dir()) {
            dialog = dialog.set_directory(parent);
        }
        if let Some(path) = dialog.save_file() {
            self.set_output(&output_with_suffix(&path, suffix));
            self.set_ready_status();
        }
    }

    /// The name edit never contains the selected destination folder.
    unsafe fn set_output(&self, path: &Path) {
        if let Some(name) = path.file_name() {
            self.destination.replace(path.parent().map(Path::to_owned));
            self.ui.set(OUTPUT, name);
        }
    }

    unsafe fn output_path(&self) -> Result<PathBuf, &'static str> {
        let raw = get_text(self.ui.item(OUTPUT));
        let name =
            archive_basename(&raw).ok_or("Enter a filename. Use Browse to choose a folder.")?;
        let path = self
            .destination
            .borrow()
            .as_ref()
            .map_or_else(|| name.to_owned(), |parent| parent.join(name));
        Ok(output_with_suffix(&path, self.format().suffix))
    }

    unsafe fn begin(&self) {
        if self.running.borrow().is_some() {
            return;
        }
        let format = self.format();
        let volume_bytes = match self.volume_size() {
            Ok(volume_bytes) => volume_bytes,
            Err(error) => {
                self.show_page(Page::General);
                self.status(error.to_string(), true);
                self.ui.focus(VOLUME_SIZE);
                return;
            }
        };
        let inputs = self.inputs.borrow().clone();
        if inputs.is_empty() {
            self.status("Choose files or a folder first.", true);
            self.ui.focus(FILES);
            return;
        }
        if format.stream && !(inputs.len() == 1 && inputs[0].is_file()) {
            self.status(
                "Choose one file, or select a TAR-based format for multiple inputs.",
                true,
            );
            self.ui.focus(FORMAT);
            return;
        }
        let output = match self.output_path() {
            Ok(path) => path,
            Err(message) => {
                self.status(message, true);
                self.ui.focus(OUTPUT);
                return;
            }
        };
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
        self.set_output(&output);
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
        let threads = if self.format().format.threads() {
            self.number(WORKERS, 0, 32)
        } else {
            Some(0)
        };
        let Some(threads) = threads else {
            self.show_page(Page::Advanced);
            self.ui.focus(WORKERS);
            self.status("Enter 0 for Auto or a worker count from 1 to 32.", true);
            return;
        };
        let mut dictionary_mib = None;
        if format.format.dictionary() {
            match self.number(DICTIONARY, 0, 256) {
                Some(0) => {}
                Some(value) if value.is_power_of_two() => dictionary_mib = Some(value as u32),
                _ => {
                    self.show_page(Page::Advanced);
                    self.ui.focus(DICTIONARY);
                    self.status("Use 0 for Auto or a power of two from 1 to 256 MiB.", true);
                    return;
                }
            }
        }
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
                .then(|| (self.ui.selected(LEVEL) + self.min_level()) as u32),
            dictionary_mib,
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
        let multiplier = SIZE_UNITS[self.ui.selected(TARGET_UNIT)].1;
        let Ok(Some(bytes)) = parse_size(&raw.to_string_lossy(), &self.decimal, multiplier) else {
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
        let output = match self.output_path() {
            Ok(path) => path,
            Err(message) => {
                self.show_page(Page::General);
                self.status(message, true);
                self.ui.focus(OUTPUT);
                return;
            }
        };
        let request = Request {
            work: Work::EstimateZip(bytes),
            inputs,
            output,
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
            self.show_page(self.page());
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
                    let index = self
                        .format_matches
                        .borrow()
                        .get(self.ui.selected(FORMAT))
                        .copied();
                    if let Some(index) = index {
                        self.change_format(index);
                    }
                }
                METHOD | PROFILE => self.refresh_profile(),
                VOLUME_UNIT => {
                    self.refresh_volumes();
                    self.set_ready_status();
                }
                INPUT_LIST => {
                    self.ui.enabled(
                        REMOVE_INPUT,
                        SendMessageW(self.ui.item(INPUT_LIST), LB_GETCURSEL, 0, 0) >= 0,
                    );
                }
                _ => {}
            }
        } else if id == FORMAT_SEARCH && notification == EN_CHANGE {
            self.filter_formats();
        } else if id == VOLUME_SIZE && notification == EN_CHANGE {
            self.refresh_volumes();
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
                TARGET_ESTIMATE => self.estimate(),
                PASSWORD if self.password_supported() => {
                    let existing = self.password.borrow().is_some();
                    if let Some(password) =
                        create_password::run(self.ui.hwnd, existing, self.format().format.solid())
                    {
                        let enabled = password.is_some();
                        self.password.replace(password);
                        self.ui
                            .enabled(ENCRYPT_NAMES, enabled && self.format().format.solid());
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

fn archive_basename(text: &OsStr) -> Option<&Path> {
    let path = Path::new(text);
    (path.file_name() == Some(text) && !text.to_string_lossy().trim().is_empty()).then_some(path)
}

fn suggested_name(first: &Path, count: usize, format: Format) -> std::ffi::OsString {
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
    name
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

pub fn run(owner: HWND, paths: Vec<PathBuf>, format: &str) -> bool {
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
            dialog.ui.run();
            Ok::<bool, String>(true)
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
    fn explorer_presets_keep_name_editable_and_password_optional() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;

        // A hidden dialog is enough to inspect control state. No source file,
        // archive, or password is needed to open or cancel the dialog.
        let input = PathBuf::from(r"C:\Rove UI test\sample.txt");
        for format in ["zip", "7z"] {
            unsafe {
                let dialog = Dialog::new(null_mut(), vec![input.clone()], format).unwrap();
                assert!(dialog.page() == Page::General);
                assert_eq!(dialog.format().suffix, format);
                let output = dialog.ui.item(OUTPUT);
                assert_eq!(get_text(output), format!("sample.txt.{format}").as_str());
                assert_eq!(
                    dialog.output_path().unwrap(),
                    input.with_file_name(format!("sample.txt.{format}"))
                );
                assert_eq!(GetWindowLongW(output, GWL_STYLE) & ES_READONLY, 0);
                let password_button = dialog.ui.item(PASSWORD);
                assert_ne!(
                    GetWindowLongW(password_button, GWL_STYLE) as u32 & WS_VISIBLE,
                    0
                );
                assert_ne!(IsWindowEnabled(password_button), 0);
                dialog.ui.set(OUTPUT, "my backup");
                assert_eq!(
                    dialog.output_path().unwrap(),
                    input.with_file_name(format!("my backup.{format}"))
                );
                let picked =
                    Path::new(r"C:\Rove UI test\Another folder").join(format!("résumé.{format}"));
                dialog.set_output(&picked);
                assert_eq!(dialog.output_path().unwrap(), picked);
                assert_eq!(get_text(output), format!("résumé.{format}").as_str());
                dialog.show_page(Page::Security);
                assert_ne!(
                    GetWindowLongW(password_button, GWL_STYLE) as u32 & WS_VISIBLE,
                    0
                );
                let other = if format == "zip" { "7z" } else { "zip" };
                dialog.change_format(FORMATS.iter().position(|f| f.suffix == other).unwrap());
                assert_eq!(get_text(output), format!("résumé.{other}").as_str());
                assert_eq!(dialog.output_path().unwrap(), picked.with_extension(other));
                dialog.ui.set(OUTPUT, r"..\other folder\rejected.zip");
                assert!(dialog.output_path().is_err());
                assert!(dialog.password.borrow().is_none());
                assert!(dialog.running.borrow().is_none());
                dialog.close();
                assert_eq!(IsWindow(dialog.ui.hwnd), 0);
            }
        }
    }

    #[test]
    fn name_entered_before_input_uses_the_first_input_folder() {
        unsafe {
            let dialog = Dialog::new(null_mut(), Vec::new(), "zip").unwrap();
            dialog.ui.set(OUTPUT, "my selected name");
            let input = PathBuf::from(r"C:\Rove UI test\Selected\source.txt");
            dialog.inputs.borrow_mut().push(input.clone());
            dialog.refresh_sources();
            assert_eq!(
                dialog.output_path().unwrap(),
                input.with_file_name("my selected name.zip")
            );
            assert_eq!(get_text(dialog.ui.item(OUTPUT)), "my selected name");
            dialog.close();
        }
    }

    #[test]
    fn locale_volume_sizes_are_exact_and_checked() {
        assert_eq!(
            parse_size("3,9", ",", 1_000_000_000)
                .unwrap()
                .unwrap()
                .get(),
            3_900_000_000
        );
        assert_eq!(
            parse_size("3.9", ",", 1_000_000_000)
                .unwrap()
                .unwrap()
                .get(),
            3_900_000_000
        );
        assert_eq!(
            parse_size("0.0009765625", ".", 1024)
                .unwrap()
                .unwrap()
                .get(),
            1
        );
        assert_eq!(
            parse_size("4095", ".", 1 << 20).unwrap().unwrap().get(),
            (1 << 32) - (1 << 20)
        );
        assert!(parse_size("18446744073709551616", ".", 1).is_err());
        assert!(parse_size("18446744073709551615", ".", 1024).is_err());
        assert!(parse_size("3,900.0", ",", 1024).is_err());
        assert!(parse_size("0.9", ".", 1).is_err());
        assert_eq!(
            parse_size("28.65", ".", 1_000_000_000)
                .unwrap()
                .unwrap()
                .get(),
            28_650_000_000
        );
        assert_eq!(
            parse_size("1.5", ".", 1_000_000_000_000)
                .unwrap()
                .unwrap()
                .get(),
            1_500_000_000_000
        );
        assert_eq!(
            parse_size("10", ".", 1_000_000_000_000)
                .unwrap()
                .unwrap()
                .get(),
            10_000_000_000_000
        );
        assert!(parse_size("", ".", 1).unwrap().is_none());
    }

    #[test]
    fn native_child_bounds_after_dpi_changes() {
        unsafe {
            let dialog = Dialog::new(null_mut(), Vec::new(), "7z").unwrap();
            SendMessageW(
                dialog.ui.item(PROFILE),
                CB_SETCURSEL,
                PROFILE_LABELS.len() - 1,
                0,
            );
            dialog.ui.set(VOLUME_SIZE, "3.9");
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
