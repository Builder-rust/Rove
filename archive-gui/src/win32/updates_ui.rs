//! Optional release checks in the archive manager. No download or install path.
#![allow(unsafe_op_in_unsafe_fn)]

use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::InvalidateRect,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
    w,
};

use super::{
    native_ui::{GAP, LogRect, PAD, Ui, error, wide},
    update_check::{self, CheckResult, RELEASE_PAGE},
    update_preferences::Preferences,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(super) const TIMER: usize = 2;
const REFRESH: u32 = WM_APP + 2;
const TITLE: i32 = 710;
const STATUS: i32 = 711;
const AUTO: i32 = 712;
const SCHEDULE: i32 = 713;
const NOTICE: i32 = 714;
const RELEASES: i32 = 715;
const CHECK: i32 = IDOK;
const CLOSE: i32 = IDCANCEL;
const CHECK_TEXT: &str = "&Check now";
const RELEASES_TEXT: &str = "&View releases…";
const AUTO_TEXT: &str = "Check for updates &automatically";
const SCHEDULE_TEXT: &str = "When Rove opens, at most once every 14 days.";
const NOTICE_TEXT: &str = "Rove never downloads or installs an update.";
const INITIAL_TEXT: &str = "No update check has been run in this session.";
const PREFERENCE_ERROR: &str = "Could not save the automatic check setting.";
const AUTO_ERROR: &str = "Could not record the next automatic check.";

enum Check {
    Idle,
    Pending(Receiver<CheckResult>),
    Finished(CheckResult),
    StartError,
}

impl Check {
    fn description(&self) -> String {
        match self {
            Self::Idle => INITIAL_TEXT.into(),
            Self::Pending(_) => "Checking GitHub for releases…".into(),
            Self::Finished(CheckResult::Available { version }) => {
                format!("Rove {version} is available.")
            }
            Self::Finished(CheckResult::UpToDate) => "You’re on the latest release.".into(),
            Self::Finished(CheckResult::NoStableRelease) => {
                "No stable release is published on GitHub yet.".into()
            }
            Self::Finished(CheckResult::Unavailable) => {
                "GitHub unavailable. Check your connection and try again.".into()
            }
            Self::StartError => "Couldn’t start the update check. Try again.".into(),
        }
    }
}

pub(super) struct Updates {
    preferences: RefCell<Result<Preferences, String>>,
    preference_error: Cell<Option<&'static str>>,
    check: RefCell<Check>,
    dialog: Cell<HWND>,
}

impl Updates {
    pub(super) fn new() -> Self {
        Self {
            preferences: RefCell::new(Preferences::load()),
            preference_error: Cell::new(None),
            check: RefCell::new(Check::Idle),
            dialog: Cell::new(null_mut()),
        }
    }

    pub(super) unsafe fn check_on_launch(&self, owner: HWND) {
        if self
            .preferences
            .borrow()
            .as_ref()
            .is_ok_and(Preferences::due)
        {
            self.begin(owner, true);
        }
    }

    fn pending(&self) -> bool {
        matches!(*self.check.borrow(), Check::Pending(_))
    }

    pub(super) fn has_update(&self) -> bool {
        matches!(
            *self.check.borrow(),
            Check::Finished(CheckResult::Available { .. })
        )
    }

    unsafe fn begin(&self, owner: HWND, automatic: bool) {
        if self.pending() {
            return;
        }
        if SetTimer(owner, TIMER, 120, None) == 0 {
            self.check.replace(Check::StartError);
            return;
        }
        if automatic {
            let claim = match self.preferences.borrow_mut().as_mut() {
                Ok(preferences) => preferences.claim_due(),
                Err(_) => Ok(false),
            };
            match claim {
                Ok(true) => (),
                Ok(false) => {
                    KillTimer(owner, TIMER);
                    return;
                }
                Err(_) => {
                    KillTimer(owner, TIMER);
                    self.preference_error.set(Some(AUTO_ERROR));
                    return;
                }
            }
        }
        let (send, receive) = mpsc::channel();
        let launch = thread::Builder::new()
            .name("rove-update-check".into())
            .spawn(move || {
                let _ = send.send(update_check::check(VERSION));
            });
        if launch.is_err() {
            KillTimer(owner, TIMER);
            self.check.replace(Check::StartError);
            return;
        }
        self.check.replace(Check::Pending(receive));
        if !automatic
            && let Ok(preferences) = self.preferences.borrow_mut().as_mut()
            && preferences.enabled()
        {
            self.preference_error
                .set(preferences.record_attempt().err().map(|_| AUTO_ERROR));
        }
    }

    /// Called only while a check owns the manager's timer.
    pub(super) unsafe fn poll(&self, owner: HWND) -> bool {
        let result = match &*self.check.borrow() {
            Check::Pending(receiver) => receiver.try_recv(),
            _ => {
                KillTimer(owner, TIMER);
                return false;
            }
        };
        let result = match result {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => CheckResult::Unavailable,
        };
        KillTimer(owner, TIMER);
        self.check.replace(Check::Finished(result));
        let dialog = self.dialog.get();
        if !dialog.is_null() {
            SendMessageW(dialog, REFRESH, 0, 0);
        }
        true
    }

    pub(super) unsafe fn open(&self, owner: HWND) {
        if !self.dialog.get().is_null() {
            return;
        }
        match Dialog::new(self, owner) {
            Ok(dialog) => {
                self.dialog.set(dialog.ui.hwnd);
                dialog.ui.show(if self.pending() { CLOSE } else { CHECK });
                dialog.ui.run();
                self.dialog.set(null_mut());
            }
            Err(err) => error(owner, &err),
        }
    }
}

struct Dialog<'a> {
    ui: Ui,
    owner: HWND,
    updates: &'a Updates,
}

impl<'a> Dialog<'a> {
    unsafe fn new(updates: &'a Updates, owner: HWND) -> Result<Box<Self>, String> {
        let dialog = Box::new(Self {
            ui: Ui::new(
                owner,
                w!("RoveUpdates"),
                "Rove · Updates",
                Some(wndproc),
                CHECK,
            )?,
            owner,
            updates,
        });
        SetWindowLongPtrW(
            dialog.ui.hwnd,
            GWLP_USERDATA,
            &*dialog as *const Self as isize,
        );
        dialog.ui.label(TITLE, &format!("Rove {VERSION}"))?;
        dialog.ui.heading(TITLE);
        dialog.ui.label(STATUS, INITIAL_TEXT)?;
        dialog.ui.check(AUTO, AUTO_TEXT, false)?;
        dialog.ui.label(SCHEDULE, SCHEDULE_TEXT)?;
        dialog.ui.label(NOTICE, NOTICE_TEXT)?;
        dialog.ui.button(RELEASES, RELEASES_TEXT)?;
        dialog.ui.button(CLOSE, "Close")?;
        dialog.ui.button(CHECK, CHECK_TEXT)?;
        dialog.refresh();
        dialog.layout(None);
        Ok(dialog)
    }

    unsafe fn layout(&self, suggested: Option<RECT>) {
        let ui = &self.ui;
        let line = ui.measure("Ag", false).1.max(17);
        let width = 490;
        let inner = width - 2 * PAD;
        let button_h = (line + 12).max(32);
        let status_y = PAD + line + 10;
        let auto_y = status_y + line + 12;
        let schedule_y = auto_y + button_h + 3;
        let notice_y = schedule_y + line + 8;
        let button_y = notice_y + line + 14;

        ui.place(TITLE, LogRect::new(PAD, PAD, inner, line + 5));
        ui.place(STATUS, LogRect::new(PAD, status_y, inner, line));
        ui.place(AUTO, LogRect::new(PAD, auto_y, inner, button_h));
        ui.place(SCHEDULE, LogRect::new(PAD, schedule_y, inner, line));
        ui.place(NOTICE, LogRect::new(PAD, notice_y, inner, line));
        let releases = ui.measure(RELEASES_TEXT, false).0 + 22;
        ui.place(RELEASES, LogRect::new(PAD, button_y, releases, button_h));
        let check = (ui.measure(CHECK_TEXT, true).0 + 22).max(106);
        let close = (ui.measure("Close", false).0 + 22).max(74);
        let check_x = width - PAD - check;
        ui.place(CHECK, LogRect::new(check_x, button_y, check, button_h));
        ui.place(
            CLOSE,
            LogRect::new(check_x - GAP - close, button_y, close, button_h),
        );
        ui.resize(width, button_y + button_h + PAD, suggested);
    }

    unsafe fn refresh(&self) {
        let preferences = self.updates.preferences.borrow();
        let enabled = preferences.as_ref().is_ok_and(Preferences::enabled);
        self.ui.enabled(AUTO, preferences.is_ok());
        SendMessageW(self.ui.item(AUTO), BM_SETCHECK, usize::from(enabled), 0);
        InvalidateRect(self.ui.item(AUTO), null(), 0);
        self.ui.set(
            SCHEDULE,
            if preferences.is_err() {
                "Automatic checks are unavailable with this Windows profile."
            } else {
                SCHEDULE_TEXT
            },
        );
        self.ui.set(
            NOTICE,
            self.updates.preference_error.get().unwrap_or(NOTICE_TEXT),
        );
        self.ui
            .set(STATUS, self.updates.check.borrow().description());
        self.ui.enabled(CHECK, !self.updates.pending());
    }

    unsafe fn command(&self, id: i32, notification: u32) {
        if notification != BN_CLICKED {
            return;
        }
        match id {
            CHECK => {
                self.updates.begin(self.owner, false);
                self.refresh();
            }
            AUTO => {
                let enabled = self.ui.checked(AUTO);
                if let Ok(preferences) = self.updates.preferences.borrow_mut().as_mut() {
                    self.updates.preference_error.set(
                        preferences
                            .set_enabled(enabled)
                            .err()
                            .map(|_| PREFERENCE_ERROR),
                    );
                }
                self.refresh();
            }
            RELEASES => {
                let page = wide(RELEASE_PAGE);
                if ShellExecuteW(
                    self.ui.hwnd,
                    w!("open"),
                    page.as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                ) as isize
                    <= 32
                {
                    error(
                        self.ui.hwnd,
                        "Could not open the releases page in your browser.",
                    );
                }
            }
            CLOSE => self.ui.finish(),
            _ => {}
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(dialog) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Dialog<'_>).as_ref() {
        match msg {
            WM_COMMAND => {
                dialog.command(wp as u16 as i32, (wp >> 16) as u32);
                return 0;
            }
            REFRESH => {
                dialog.refresh();
                return 0;
            }
            WM_DPICHANGED => {
                dialog.ui.update_dpi(wp as u16 as u32);
                dialog.layout(Some(*(lp as *const RECT)));
                return 0;
            }
            WM_CLOSE => {
                dialog.ui.finish();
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

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;

    #[test]
    fn manual_update_check_remains_available_if_preferences_are_unavailable() {
        let updates = Updates {
            preferences: RefCell::new(Err("test: no preferences".into())),
            preference_error: Cell::new(None),
            check: RefCell::new(Check::Idle),
            dialog: Cell::new(null_mut()),
        };
        unsafe {
            let dialog = Dialog::new(&updates, null_mut()).unwrap();
            assert!(!dialog.ui.checked(AUTO));
            assert_eq!(IsWindowEnabled(dialog.ui.item(AUTO)), 0);
            assert_ne!(IsWindowEnabled(dialog.ui.item(CHECK)), 0);
            updates.check_on_launch(null_mut());
            assert!(matches!(*updates.check.borrow(), Check::Idle));

            let (send, receive) = mpsc::channel();
            updates.check.replace(Check::Pending(receive));
            dialog.refresh();
            assert_eq!(IsWindowEnabled(dialog.ui.item(CHECK)), 0);
            send.send(CheckResult::Available {
                version: "1.2.3".into(),
            })
            .unwrap();
            assert!(updates.poll(dialog.ui.hwnd));
            dialog.refresh();
            assert!(updates.has_update());
            assert_ne!(IsWindowEnabled(dialog.ui.item(CHECK)), 0);
            assert_eq!(
                super::super::native_ui::get_text(dialog.ui.item(STATUS)),
                "Rove 1.2.3 is available."
            );
            dialog.ui.finish();
        }
    }
}
