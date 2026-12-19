//! Native archive browser. The ListView requests visible cells on demand.
#![allow(unsafe_op_in_unsafe_fn)]

use archive_core::{Action, Entry};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Controls::*, WindowsAndMessaging::*},
    },
    w,
};

use super::{
    create,
    job::{Outcome, Request, Running, name, size},
    native_ui::{GAP, LogRect, PAD, Ui, error, get_text, picker, wide},
    operation::{self, Mode},
    updates_ui::{self, Updates},
};

const OPEN: i32 = 680;
const ADD: i32 = 681;
const EXTRACT: i32 = 682;
const TEST: i32 = 683;
const CONVERT: i32 = 684;
const UP: i32 = 685;
const LOCATION: i32 = 686;
const SEARCH_LABEL: i32 = 687;
const SEARCH: i32 = 688;
const LIST: i32 = 689;
const STATUS: i32 = 690;
const UPDATES: i32 = 691;
const TIMER: usize = 1;
const UPDATES_LABEL: &str = "Update&s…";
const UPDATE_AVAILABLE_LABEL: &str = "Update &available…";

const ACTIONS: &[(i32, &str)] = &[
    (OPEN, "&Open…"),
    (ADD, "&Add…"),
    (EXTRACT, "&Extract…"),
    (TEST, "&Test"),
    (CONVERT, "&Convert…"),
];
const COLUMNS: &[&str] = &["Name", "Original size", "Type"];

struct Row {
    name: String,
    size: u64,
    directory: bool,
}

impl Row {
    fn kind(&self) -> &str {
        if self.directory {
            "Folder"
        } else {
            Path::new(&self.name)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("File")
        }
    }
}

#[derive(Default)]
struct Contents {
    archive: Option<PathBuf>,
    entries: Vec<Entry>,
    folder: String,
    rows: Vec<Row>,
    sort: usize,
    descending: bool,
}

struct Manager {
    ui: Ui,
    view: RefCell<Contents>,
    load: RefCell<Option<(Running, PathBuf)>>,
    closing: Cell<bool>,
    updates: Updates,
}

impl Manager {
    unsafe fn new() -> Result<Box<Self>, String> {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES,
        };
        InitCommonControlsEx(&icc);
        let manager = Box::new(Self {
            ui: Ui::new(
                null_mut(),
                w!("RoveArchiveManager"),
                "Rove  •  Archive manager",
                Some(wndproc),
                0,
            )?,
            view: RefCell::default(),
            load: RefCell::default(),
            closing: Cell::default(),
            updates: Updates::new(),
        });
        let ui = &manager.ui;
        SetWindowLongPtrW(ui.hwnd, GWLP_USERDATA, &*manager as *const Self as isize);
        SetWindowLongW(
            ui.hwnd,
            GWL_STYLE,
            GetWindowLongW(ui.hwnd, GWL_STYLE)
                | (WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX) as i32,
        );
        for &(id, label) in ACTIONS {
            ui.button(id, label)?;
        }
        ui.button(UPDATES, UPDATES_LABEL)?;
        ui.button(UP, "&Up")?;
        ui.label(LOCATION, "No archive open")?;
        ui.label(SEARCH_LABEL, "&Search")?;
        ui.edit(SEARCH, false)?;
        let list = ui.child(
            LIST,
            w!("SysListView32"),
            "",
            WS_TABSTOP | LVS_REPORT | LVS_OWNERDATA | LVS_SHOWSELALWAYS,
            None,
        )?;
        SendMessageW(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as isize,
        );
        for (i, label) in COLUMNS.iter().enumerate() {
            let mut text = wide(label);
            let column = LVCOLUMNW {
                mask: LVCF_TEXT | LVCF_FMT,
                fmt: if i == 1 { LVCFMT_RIGHT } else { LVCFMT_LEFT },
                pszText: text.as_mut_ptr(),
                ..Default::default()
            };
            SendMessageW(list, LVM_INSERTCOLUMNW, i, &column as *const _ as isize);
        }
        ui.list_colors(list);
        ui.label(
            STATUS,
            "Open an archive to browse its contents, or choose Add to create one.",
        )?;
        manager.refresh_actions();
        ui.resize(900, 580, None);
        manager.layout();
        Ok(manager)
    }

    unsafe fn layout(&self) {
        let ui = &self.ui;
        if ui.item(STATUS).is_null() {
            return;
        }
        let mut r = RECT::default();
        GetClientRect(ui.hwnd, &mut r);
        let width = (r.right * 96 + 48) / ui.px(96);
        let height = (r.bottom * 96 + 48) / ui.px(96);
        let line = ui.measure("Ag", false).1.max(17);
        let inner = width - 2 * PAD;
        let mut x = PAD;
        for &(id, label) in ACTIONS {
            let w = (ui.measure(label, false).0 + 22).max(74);
            ui.place(id, LogRect::new(x, PAD, w, 32));
            x += w + GAP;
        }
        let updates_w = ui.measure(UPDATE_AVAILABLE_LABEL, false).0 + 22;
        ui.place(
            UPDATES,
            LogRect::new((width - PAD - updates_w).max(x), PAD, updates_w, 32),
        );
        let y = PAD + 44;
        ui.place(UP, LogRect::new(PAD, y, 50, 32));
        let search_w = 168;
        let search_x = width - PAD - search_w;
        let label_w = ui.measure("Search", false).0 + GAP;
        ui.place(
            SEARCH_LABEL,
            LogRect::new(search_x - label_w, y + (32 - line) / 2, label_w, line),
        );
        ui.place_edit(SEARCH, LogRect::new(search_x, y, search_w, 32));
        ui.place(
            LOCATION,
            LogRect::new(
                PAD + 58,
                y + (32 - line) / 2,
                search_x - label_w - PAD - 66,
                line,
            ),
        );
        ui.place(
            LIST,
            LogRect::new(PAD, y + 40, inner, height - y - 40 - PAD - line - GAP),
        );
        ui.place(STATUS, LogRect::new(PAD, height - PAD - line, inner, line));
        let list = ui.item(LIST);
        let mut list_area = RECT::default();
        GetClientRect(list, &mut list_area);
        let size = ui.px(120);
        let kind = ui.px(134);
        for (i, w) in [
            (list_area.right - size - kind - ui.px(18)).max(0),
            size,
            kind,
        ]
        .into_iter()
        .enumerate()
        {
            SendMessageW(list, LVM_SETCOLUMNWIDTH, i, w as isize);
        }
    }

    unsafe fn refresh_actions(&self) {
        let have_archive = self.view.borrow().archive.is_some();
        let nested = !self.view.borrow().folder.is_empty();
        let idle = self.load.borrow().is_none();
        self.ui.enabled(OPEN, idle);
        self.ui.enabled(ADD, idle);
        self.ui.enabled(UP, nested);
        for id in [EXTRACT, TEST, CONVERT, SEARCH] {
            self.ui.enabled(id, have_archive && idle);
        }
    }

    unsafe fn load(&self, archive: PathBuf) {
        self.load_with_password(archive, None);
    }

    unsafe fn load_with_password(&self, archive: PathBuf, password: Option<String>) {
        if self.load.borrow().is_some() {
            return;
        }
        if SetTimer(self.ui.hwnd, TIMER, 60, None) == 0 {
            error(self.ui.hwnd, "Could not start the archive browser.");
            return;
        }
        let result = Running::begin(Request {
            work: Action::List.into(),
            inputs: vec![archive.clone()],
            output: PathBuf::new(),
            options: archive_core::Options {
                password,
                ..Default::default()
            },
            verify: false,
            volume_bytes: None,
            password_stdin: false,
        });
        match result {
            Ok(worker) => {
                self.load.replace(Some((worker, archive)));
                self.ui.set(STATUS, "Reading archive entries…");
                self.refresh_actions();
            }
            Err(err) => {
                KillTimer(self.ui.hwnd, TIMER);
                error(self.ui.hwnd, &err);
            }
        }
    }

    unsafe fn poll(&self) {
        let result = self
            .load
            .borrow()
            .as_ref()
            .and_then(|(worker, _)| worker.take());
        let Some(result) = result else { return };
        KillTimer(self.ui.hwnd, TIMER);
        let (_, archive) = self.load.take().unwrap();
        if self.closing.get() {
            self.ui.finish();
            return;
        }
        match result {
            Outcome::Finished(Ok(report)) => {
                self.view.replace(Contents {
                    archive: Some(archive),
                    entries: report.entries,
                    ..Contents::default()
                });
                self.ui.set(SEARCH, "");
            }
            Outcome::Finished(Err(err)) => error(self.ui.hwnd, &err),
            Outcome::Prompt { incorrect } => {
                if let Some(password) =
                    super::create_password::unlock(self.ui.hwnd, &archive, incorrect)
                {
                    self.load_with_password(archive, Some(password));
                    return;
                }
            }
            Outcome::Estimate(_) => error(
                self.ui.hwnd,
                "Unexpected size estimate while listing the archive.",
            ),
        }
        self.rebuild();
        self.refresh_actions();
    }

    unsafe fn rebuild(&self) {
        let query = get_text(self.ui.item(SEARCH))
            .to_string_lossy()
            .to_lowercase();
        let (count, path, total) = {
            let mut view = self.view.borrow_mut();
            let mut unique = BTreeMap::new();
            for entry in &view.entries {
                let Some(path) = entry.name.strip_prefix(&view.folder) else {
                    continue;
                };
                let path = path.trim_end_matches('/');
                if path.is_empty() {
                    continue;
                }
                let (name, nested) = path
                    .split_once('/')
                    .map_or((path, false), |(name, _)| (name, true));
                if !query.is_empty() && !name.to_lowercase().contains(&query) {
                    continue;
                }
                let directory = entry.directory || nested;
                unique.entry(name).or_insert_with(|| Row {
                    name: name.to_owned(),
                    directory,
                    size: if directory { 0 } else { entry.size },
                });
            }
            let mut rows: Vec<Row> = unique.into_values().collect();
            rows.sort_by(|a, b| {
                b.directory.cmp(&a.directory).then_with(|| {
                    let ordering = match view.sort {
                        1 => a.size.cmp(&b.size),
                        2 => a.kind().cmp(b.kind()),
                        _ => a.name.cmp(&b.name),
                    }
                    .then_with(|| a.name.cmp(&b.name));
                    if view.descending {
                        ordering.reverse()
                    } else {
                        ordering
                    }
                })
            });
            view.rows = rows;
            let path = view.archive.as_ref().map_or_else(
                || "No archive open".into(),
                |p| {
                    if view.folder.is_empty() {
                        name(p)
                    } else {
                        format!("{}  /  {}", name(p), view.folder.trim_end_matches('/'))
                    }
                },
            );
            (view.rows.len(), path, view.entries.len())
        };
        self.ui.set(LOCATION, path);
        self.ui
            .set(STATUS, format!("{count} shown  ·  {total} archive entries"));
        let list = self.ui.item(LIST);
        SendMessageW(list, LVM_SETITEMCOUNT, count, 0);
        InvalidateRect(list, null(), 1);
    }

    unsafe fn navigate(&self, index: Option<usize>) {
        {
            let mut view = self.view.borrow_mut();
            if let Some(index) = index {
                let Some(row) = view.rows.get(index).filter(|row| row.directory) else {
                    return;
                };
                view.folder = format!("{}{}/", view.folder, row.name);
            } else {
                view.folder = view
                    .folder
                    .trim_end_matches('/')
                    .rsplit_once('/')
                    .map_or_else(String::new, |(prefix, _)| format!("{prefix}/"));
            }
        }
        self.ui.set(SEARCH, "");
        self.rebuild();
        self.refresh_actions();
    }

    unsafe fn notify(&self, notice: *mut NMHDR) {
        match (*notice).code {
            LVN_GETDISPINFOW => {
                let info = &mut *notice.cast::<NMLVDISPINFOW>();
                let item = &mut info.item;
                let view = self.view.borrow();
                if item.mask & LVIF_TEXT == 0 || item.pszText.is_null() || item.cchTextMax <= 0 {
                    return;
                }
                let Some(row) = view.rows.get(item.iItem as usize) else {
                    return;
                };
                let cell = match item.iSubItem {
                    0 => wide(&row.name),
                    1 if !row.directory => wide(size(row.size)),
                    2 => wide(row.kind()),
                    _ => vec![0],
                };
                let n = (cell.len() - 1).min(item.cchTextMax as usize - 1);
                std::ptr::copy_nonoverlapping(cell.as_ptr(), item.pszText, n);
                *item.pszText.add(n) = 0;
            }
            LVN_COLUMNCLICK => {
                let col = (*notice.cast::<NMLISTVIEW>()).iSubItem as usize;
                {
                    let mut view = self.view.borrow_mut();
                    view.descending = view.sort == col && !view.descending;
                    view.sort = col;
                }
                self.rebuild();
            }
            NM_DBLCLK | NM_RETURN => {
                let selected = SendMessageW(
                    self.ui.item(LIST),
                    LVM_GETNEXTITEM,
                    usize::MAX,
                    LVNI_SELECTED as isize,
                );
                if selected >= 0 {
                    self.navigate(Some(selected as usize));
                }
            }
            _ => {}
        }
    }

    unsafe fn command(&self, id: i32, notify: u32) {
        if id == SEARCH && notify == EN_CHANGE {
            self.rebuild();
        } else if notify == BN_CLICKED {
            match id {
                OPEN => {
                    if let Some(path) = picker(self.ui.hwnd, "Open archive").pick_file() {
                        self.load(path);
                    }
                }
                ADD => {
                    create::run(self.ui.hwnd, Vec::new(), "7z");
                }
                UPDATES => self.updates.open(self.ui.hwnd),
                UP => self.navigate(None),
                EXTRACT | TEST | CONVERT => {
                    let archive = self.view.borrow().archive.clone();
                    if let Some(archive) = archive {
                        let mode = match id {
                            TEST => Mode::Test,
                            CONVERT => Mode::Convert,
                            _ => Mode::Extract,
                        };
                        operation::run(self.ui.hwnd, archive, mode, false);
                    }
                }
                _ => {}
            }
        }
    }

    unsafe fn close(&self) {
        if let Some((worker, _)) = self.load.borrow().as_ref() {
            worker.cancel();
            self.closing.set(true);
        } else {
            self.ui.finish();
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(m) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Manager).as_ref() {
        match msg {
            WM_COMMAND => {
                m.command(wp as u16 as i32, (wp >> 16) as u32);
                return 0;
            }
            WM_NOTIFY if wp == LIST as usize && lp != 0 => {
                m.notify(lp as *mut NMHDR);
                return 0;
            }
            WM_TIMER if wp == TIMER => {
                m.poll();
                return 0;
            }
            WM_TIMER if wp == updates_ui::TIMER => {
                if m.updates.poll(hwnd) {
                    let label = if m.updates.has_update() {
                        UPDATE_AVAILABLE_LABEL
                    } else {
                        UPDATES_LABEL
                    };
                    m.ui.set(UPDATES, label);
                }
                return 0;
            }
            WM_CLOSE => {
                m.close();
                return 0;
            }
            WM_SIZE if wp != SIZE_MINIMIZED as usize => {
                m.layout();
                return 0;
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lp as *mut MINMAXINFO);
                let toolbar = ACTIONS
                    .iter()
                    .map(|(_, label)| (m.ui.measure(label, false).0 + 22).max(74) + GAP)
                    .sum::<i32>();
                let updates = m.ui.measure(UPDATE_AVAILABLE_LABEL, false).0 + 22;
                info.ptMinTrackSize.x = m.ui.px((toolbar + updates + 2 * PAD + 24).max(575));
                info.ptMinTrackSize.y = m.ui.px(340);
                return 0;
            }
            WM_DPICHANGED => {
                m.ui.update_dpi(wp as u16 as u32);
                let r = &*(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                m.layout();
                return 0;
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                m.ui.handle(msg, wp, lp);
                m.ui.list_colors(m.ui.item(LIST));
                return 0;
            }
            _ => {}
        }
        if let Some(result) = m.ui.handle(msg, wp, lp) {
            return result;
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub fn run(archive: Option<PathBuf>) -> bool {
    unsafe {
        match Manager::new() {
            Ok(manager) => {
                manager.ui.show(OPEN);
                manager.updates.check_on_launch(manager.ui.hwnd);
                if let Some(path) = archive {
                    manager.load(path);
                }
                manager.ui.run();
                true
            }
            Err(err) => {
                error(null_mut(), &err);
                false
            }
        }
    }
}
