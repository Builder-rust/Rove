//! Password entry for archive creation and opening. Credentials only travel in memory.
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
const SHOW: i32 = 644;
const REMOVE: i32 = 645;

struct Dialog {
    ui: Ui,
    can_remove: bool,
    creating: bool,
    hint: String,
    width: Cell<i32>,
    result: RefCell<Option<Option<String>>>,
}

impl Dialog {
    unsafe fn new(
        owner: HWND,
        creating: bool,
        can_remove: bool,
        hint: String,
    ) -> Result<Box<Self>, String> {
        let dialog = Box::new(Self {
            ui: Ui::new(
                owner,
                w!("RoveCreatePassword"),
                if creating {
                    "Rove  •  Set archive password"
                } else {
                    "Rove  •  Archive password"
                },
                Some(wndproc),
                IDOK,
            )?,
            can_remove,
            creating,
            hint,
            width: Cell::default(),
            result: RefCell::default(),
        });
        SetWindowLongPtrW(
            dialog.ui.hwnd,
            GWLP_USERDATA,
            &*dialog as *const Dialog as isize,
        );
        dialog.populate()?;
        dialog.layout(None);
        Ok(dialog)
    }

    unsafe fn populate(&self) -> Result<(), String> {
        self.ui.label(PASSWORD_LABEL, "&Password")?;
        self.ui.edit(PASSWORD, true)?;
        self.ui.check(SHOW, "&Show password", false)?;
        if self.can_remove {
            self.ui.button(REMOVE, "&Remove password")?;
        }
        self.ui.button(IDCANCEL, "Cancel")?;
        self.ui.button(
            IDOK,
            if self.creating {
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
        let show = first + line + button + 11;
        self.ui.place(SHOW, LogRect::new(PAD, show, 140, 24));
        let buttons = show + 24 + if self.creating { 12 } else { line + 6 };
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
                let hwnd = self.ui.item(PASSWORD);
                SendMessageW(hwnd, EM_SETPASSWORDCHAR, mask, 0);
                InvalidateRect(hwnd, null(), 1);
            }
            (PASSWORD, EN_CHANGE) => {
                let ready = GetWindowTextLengthW(self.ui.item(PASSWORD)) > 0;
                self.ui.enabled(IDOK, ready);
            }
            (IDOK, BN_CLICKED) => {
                let Ok(password) = get_text(self.ui.item(PASSWORD)).into_string() else {
                    return;
                };
                if password.is_empty() {
                    return;
                }
                self.ui.set(PASSWORD, "");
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

fn prompt(owner: HWND, creating: bool, can_remove: bool, hint: String) -> Option<Option<String>> {
    unsafe {
        let result = (|| {
            let dialog = Dialog::new(owner, creating, can_remove, hint)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;

    #[test]
    fn create_password_one_masked_field_can_be_revealed_and_submitted() {
        unsafe {
            let dialog =
                Dialog::new(std::ptr::null_mut(), true, false, "Password test".into()).unwrap();
            let edit = dialog.ui.item(PASSWORD);
            assert_eq!(IsWindowEnabled(dialog.ui.item(IDOK)), 0);
            assert_ne!(SendMessageW(edit, EM_GETPASSWORDCHAR, 0, 0), 0);
            let mut edits = 0;
            let mut child = GetWindow(dialog.ui.hwnd, GW_CHILD);
            while !child.is_null() {
                let mut class = [0; 40];
                let count = GetClassNameW(child, class.as_mut_ptr(), class.len() as i32);
                if count > 0 && String::from_utf16_lossy(&class[..count as usize]) == "Edit" {
                    edits += 1;
                }
                child = GetWindow(child, GW_HWNDNEXT);
            }
            assert_eq!(edits, 1);

            dialog.ui.set(PASSWORD, "synthetic test password");
            dialog.command(PASSWORD, EN_CHANGE);
            assert_ne!(IsWindowEnabled(dialog.ui.item(IDOK)), 0);
            let show = dialog.ui.item(SHOW);
            SendMessageW(show, BM_SETCHECK, 1, 0);
            dialog.command(SHOW, BN_CLICKED);
            assert_eq!(SendMessageW(edit, EM_GETPASSWORDCHAR, 0, 0), 0);
            SendMessageW(show, BM_SETCHECK, 0, 0);
            dialog.command(SHOW, BN_CLICKED);
            assert_ne!(SendMessageW(edit, EM_GETPASSWORDCHAR, 0, 0), 0);
            dialog.command(IDOK, BN_CLICKED);
            assert_eq!(
                dialog.result.take(),
                Some(Some("synthetic test password".into()))
            );
            assert_eq!(IsWindow(dialog.ui.hwnd), 0);
        }
    }
}
