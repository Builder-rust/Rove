//! Password confirmation for archive creation. Credentials only travel in memory.
#![allow(unsafe_op_in_unsafe_fn)]

use std::{
    cell::{Cell, RefCell},
    ptr::null,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{Controls::*, WindowsAndMessaging::*},
    },
    w,
};

use super::native_ui::{GAP, LogRect, PAD, Ui, error, get_text};

const PASSWORD_LABEL: i32 = 640;
const PASSWORD: i32 = 641;
const CONFIRM_LABEL: i32 = 642;
const CONFIRM: i32 = 643;
const SHOW: i32 = 644;
const REMOVE: i32 = 645;

struct Dialog {
    ui: Ui,
    can_remove: bool,
    confirm: bool,
    hint: String,
    width: Cell<i32>,
    warning_y: Cell<i32>,
    mismatch: Cell<bool>,
    result: RefCell<Option<Option<String>>>,
}

impl Dialog {
    unsafe fn populate(&self) -> Result<(), String> {
        self.ui.label(PASSWORD_LABEL, "&Password")?;
        self.ui.edit(PASSWORD, true)?;
        if self.confirm {
            self.ui.label(CONFIRM_LABEL, "&Confirm password")?;
            self.ui.edit(CONFIRM, true)?;
        }
        self.ui.check(SHOW, "&Show password", false)?;
        if self.can_remove {
            self.ui.button(REMOVE, "&Remove password")?;
        }
        self.ui.button(IDCANCEL, "Cancel")?;
        self.ui.button(
            IDOK,
            if self.confirm {
                "Use password"
            } else {
                "Unlock"
            },
        )?;
        self.ui.enabled(IDOK, false);
        Ok(())
    }

    unsafe fn layout(&self, suggested: Option<RECT>) {
        let line = self.ui.measure("Ag", false).1.max(17);
        let button = (line + 12).max(32);
        let width = (self.ui.measure(&self.hint, false).0 + PAD * 2).clamp(380, 540);
        let inner = width - PAD * 2;
        let first = PAD + line + 10;
        self.ui
            .place(PASSWORD_LABEL, LogRect::new(PAD, first, inner, line));
        self.ui
            .place_edit(PASSWORD, LogRect::new(PAD, first + line + 3, inner, button));
        let second = first + line + button + 11;
        if self.confirm {
            self.ui
                .place(CONFIRM_LABEL, LogRect::new(PAD, second, inner, line));
            self.ui
                .place_edit(CONFIRM, LogRect::new(PAD, second + line + 3, inner, button));
        }
        let show = if self.confirm {
            second + line + button + 9
        } else {
            second
        };
        self.ui.place(SHOW, LogRect::new(PAD, show, 140, 24));
        let buttons = show + 24 + line + 6;
        let use_width = self.ui.measure("Use password", true).0 + 24;
        let cancel_width = self.ui.measure("Cancel", false).0 + 24;
        if self.can_remove {
            let remove_width = self.ui.measure("Remove password", false).0 + 24;
            self.ui
                .place(REMOVE, LogRect::new(PAD, buttons, remove_width, button));
        }
        self.ui.place(
            IDOK,
            LogRect::new(width - PAD - use_width, buttons, use_width, button),
        );
        self.ui.place(
            IDCANCEL,
            LogRect::new(
                width - PAD - use_width - GAP - cancel_width,
                buttons,
                cancel_width,
                button,
            ),
        );
        self.width.set(width);
        self.warning_y.set(show + 24);
        self.ui.resize(width, buttons + button + PAD, suggested);
    }

    unsafe fn paint(&self) {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(self.ui.hwnd, &mut paint);
        let width = self.width.get() - 2 * PAD;
        self.ui.text(
            dc,
            LogRect::new(PAD, PAD, width, 18),
            &self.hint,
            false,
            true,
        );
        if self.mismatch.get() {
            self.ui.status(
                dc,
                LogRect::new(PAD, self.warning_y.get(), width, 18),
                "The passwords do not match.",
                true,
            );
        }
        EndPaint(self.ui.hwnd, &paint);
    }

    unsafe fn command(&self, id: i32, notify: u32) {
        match (id, notify) {
            (IDCANCEL, BN_CLICKED) => self.ui.finish(),
            (REMOVE, BN_CLICKED) if self.can_remove => {
                self.result.replace(Some(None));
                self.ui.finish();
            }
            (SHOW, BN_CLICKED) => {
                let mask = if self.ui.checked(SHOW) {
                    0
                } else {
                    '•' as usize
                };
                for edit in [PASSWORD, CONFIRM] {
                    let hwnd = self.ui.item(edit);
                    if !hwnd.is_null() {
                        SendMessageW(hwnd, EM_SETPASSWORDCHAR, mask, 0);
                        InvalidateRect(hwnd, null(), 1);
                    }
                }
            }
            (PASSWORD | CONFIRM, EN_CHANGE) => {
                let ready = GetWindowTextLengthW(self.ui.item(PASSWORD)) > 0
                    && (!self.confirm || GetWindowTextLengthW(self.ui.item(CONFIRM)) > 0);
                self.ui.enabled(IDOK, ready);
                if self.mismatch.replace(false) {
                    InvalidateRect(self.ui.hwnd, null(), 1);
                }
            }
            (IDOK, BN_CLICKED) => {
                let Ok(password) = get_text(self.ui.item(PASSWORD)).into_string() else {
                    return;
                };
                if password.is_empty() {
                    return;
                }
                if self.confirm && get_text(self.ui.item(CONFIRM)) != password.as_str() {
                    self.mismatch.set(true);
                    self.ui.focus(CONFIRM);
                    InvalidateRect(self.ui.hwnd, null(), 1);
                    return;
                }
                self.ui.set(PASSWORD, "");
                if self.confirm {
                    self.ui.set(CONFIRM, "");
                }
                self.result.replace(Some(Some(password)));
                self.ui.finish();
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(dialog) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Dialog).as_ref() {
        match msg {
            WM_COMMAND => {
                dialog.command(wp as u16 as i32, (wp >> 16) as u32);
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

pub fn run(owner: HWND, can_remove: bool, seven: bool) -> Option<Option<String>> {
    prompt(
        owner,
        true,
        can_remove,
        if seven {
            "7z uses AES-256. Filename encryption is optional on Security."
        } else {
            "AES-256 protects ZIP file contents. Names stay visible."
        }
        .into(),
    )
}

pub fn unlock(owner: HWND, archive: &std::path::Path, incorrect: bool) -> Option<String> {
    let name = super::job::name(archive);
    let hint = if incorrect {
        format!("Could not unlock {name}. Try another password.")
    } else {
        format!("Unlock {name}")
    };
    prompt(owner, false, false, hint).flatten()
}

fn prompt(owner: HWND, confirm: bool, can_remove: bool, hint: String) -> Option<Option<String>> {
    unsafe {
        let result = (|| {
            let dialog = Box::new(Dialog {
                ui: Ui::new(
                    owner,
                    w!("RoveCreatePassword"),
                    if confirm {
                        "Rove  •  Set archive password"
                    } else {
                        "Rove  •  Archive password"
                    },
                    Some(wndproc),
                    IDOK,
                )?,
                can_remove,
                confirm,
                hint,
                width: Cell::default(),
                warning_y: Cell::default(),
                mismatch: Cell::default(),
                result: RefCell::default(),
            });
            SetWindowLongPtrW(
                dialog.ui.hwnd,
                GWLP_USERDATA,
                &*dialog as *const Dialog as isize,
            );
            dialog.populate()?;
            dialog.layout(None);
            dialog.ui.show(PASSWORD);
            dialog.ui.run();
            Ok::<_, String>(dialog.result.take())
        })();
        result.unwrap_or_else(|err| {
            error(owner, &err);
            None
        })
    }
}
