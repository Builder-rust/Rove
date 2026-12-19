//! Native Win32 frontend for Rove.
//!
//! Native controls and worker-backed archive operations.

pub mod create;
mod create_password;
mod job;
pub mod manager;
pub(crate) mod native_ui;
pub mod operation;
mod updates_ui;
mod update_preferences;
mod update_check;
pub fn open_folder(owner: windows_sys::Win32::Foundation::HWND, path: &std::path::Path) {
    use windows_sys::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        w,
    };
    unsafe {
        ShellExecuteW(
            owner,
            w!("open"),
            native_ui::wide(path).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}
