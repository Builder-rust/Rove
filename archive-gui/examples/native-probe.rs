//! Minimal Win32 reference window for the renderer measurements.
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
fn main() {
    use std::ptr::{null, null_mut};
    use windows_sys::{
        Win32::{
            Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::*,
        },
        core::w,
    };
    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // SAFETY: system callback for the live window only.
        unsafe {
            match msg {
                WM_DESTROY => {
                    PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            }
        }
    }
    // SAFETY: class registration, window creation and pump share this thread.
    unsafe {
        let inst = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: w!("RoveNativeProbe"),
            hbrBackground: (COLOR_WINDOW + 1) as HBRUSH,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
        let hwnd = CreateWindowExW(
            0,
            class.lpszClassName,
            w!("Rove  •  Native Win32 benchmark"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1016,
            729,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        assert!(!hwnd.is_null());
        for (class_name, title, x, y, width, height, style) in [
            (
                w!("STATIC"),
                w!("Rove • Win32 control benchmark"),
                28,
                18,
                600,
                28,
                0,
            ),
            (
                w!("LISTBOX"),
                w!(""),
                28,
                74,
                620,
                578,
                WS_VSCROLL | WS_BORDER,
            ),
            (w!("BUTTON"), w!("Choose files"), 680, 74, 268, 36, 0),
            (
                w!("COMBOBOX"),
                w!(""),
                680,
                130,
                268,
                180,
                CBS_DROPDOWNLIST as u32,
            ),
            (w!("EDIT"), w!("Archive.zip"), 680, 200, 268, 30, WS_BORDER),
            (
                w!("BUTTON"),
                w!("Close to end the sample"),
                680,
                616,
                268,
                36,
                0,
            ),
        ] {
            let control = CreateWindowExW(
                0,
                class_name,
                title,
                WS_CHILD | WS_DISABLED | WS_VISIBLE | style,
                x,
                y,
                width,
                height,
                hwnd,
                null_mut(),
                inst,
                null(),
            );
            assert!(!control.is_null());
            SendMessageW(
                control,
                WM_SETFONT,
                GetStockObject(DEFAULT_GUI_FONT) as usize,
                0,
            );
        }
        ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
