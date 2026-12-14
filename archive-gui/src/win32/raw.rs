//! Direct declarations of the Win32 API used by Rove.
//!
//! Declared via `#[link]` against the system DLLs so the build does not depend
//! on `windows-sys` feature gating (which is unreliable in this toolchain).
//! All types are raw pointer/integer aliases matching the Win32 ABI.

#![allow(non_camel_case_types, non_snake_case, dead_code)]

/// Reproduces the windows `w!` macro: a null-terminated UTF-16 string literal
/// with a 'static lifetime (leaked, acceptable for UI string literals).
#[macro_export]
macro_rules! w {
    ($literal:literal) => {{
        Box::leak(($literal).encode_utf16().chain([0]).collect::<Vec<u16>>().into_boxed_slice()).as_ptr()
    }};
}

use std::ffi::c_void;

pub type HANDLE = *mut c_void;
pub type HWND = *mut c_void;
pub type HDC = *mut c_void;
pub type HFONT = *mut c_void;
pub type HBRUSH = *mut c_void;
pub type HICON = *mut c_void;
pub type HCURSOR = *mut c_void;
pub type HMENU = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HMODULE = *mut c_void;
pub type HDROP = *mut c_void;
pub type HGDIOBJ = *mut c_void;
pub type COLORREF = u32;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type UINT = u32;
pub type BOOL = i32;
pub type ATOM = u16;
pub type DWORD = u32;
pub type WORD = u16;
pub type BYTE = u8;
pub type WCHAR = u16;

pub const NULL_HWND: HWND = 0 as _;
pub const NULL_HDC: HDC = 0 as _;
pub const NULL_HMENU: HMENU = 0 as _;
pub const NULL_HINSTANCE: HINSTANCE = 0 as _;

// Font creation constants
pub const DEFAULT_CHARSET: u32 = 1;
pub const OUT_DEFAULT_PRECIS: u32 = 0;
pub const CLIP_DEFAULT_PRECIS: u32 = 0;
pub const CLEARTYPE_QUALITY: u32 = 5;

// Window styles
pub const WS_OVERLAPPED: u32 = 0x00000000;
pub const WS_CAPTION: u32 = 0x00C00000;
pub const WS_SYSMENU: u32 = 0x00040000;
pub const WS_MINIMIZEBOX: u32 = 0x00020000;
pub const WS_MAXIMIZEBOX: u32 = 0x00010000;
pub const WS_THICKFRAME: u32 = 0x00040000;
pub const WS_CHILD: u32 = 0x40000000;
pub const WS_VISIBLE: u32 = 0x10000000;
pub const WS_DISABLED: u32 = 0x08000000;
pub const WS_HSCROLL: u32 = 0x00100000;
pub const WS_CLIPCHILDREN: u32 = 0x02000000;
pub const WS_EX_APPWINDOW: u32 = 0x00040000;
pub const WS_EX_WINDOWEDGE: u32 = 0x00010000;
pub const WS_EX_CLIENTEDGE: u32 = 0x00000200;

// Button styles
pub const BS_PUSHBUTTON: u32 = 0x00000000;
pub const BS_DEFPUSHBUTTON: u32 = 0x00000001;
pub const BS_CHECKBOX: u32 = 0x00000002;
pub const BS_AUTOCHECKBOX: u32 = 0x00000003;
pub const BS_RADIOBUTTON: u32 = 0x00000004;
pub const BS_AUTORADIOBUTTON: u32 = 0x00000009;
pub const BS_GROUPBOX: u32 = 0x0000000B;
pub const BS_OWNERDRAW: u32 = 0x0000000B;
pub const BS_LEFTTEXT: u32 = 0x00000020;
pub const WS_TABSTOP: u32 = 0x00010000;
pub const WS_GROUP: u32 = 0x00020000;

// Edit styles
pub const ES_AUTOHSCROLL: u32 = 0x00000080;
pub const ES_PASSWORD: u32 = 0x00000020;
pub const ES_MULTILINE: u32 = 0x00000004;
pub const ES_READONLY: u32 = 0x00000800;
pub const ES_AUTOVSCROLL: u32 = 0x00000040;

// Window messages
pub const WM_NULL: u32 = 0x0000;
pub const WM_CREATE: u32 = 0x0001;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_MOVE: u32 = 0x0003;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_ENABLE: u32 = 0x000A;
pub const WM_SETREDRAW: u32 = 0x000B;
pub const WM_SETTEXT: u32 = 0x000C;
pub const WM_GETTEXT: u32 = 0x000D;
pub const WM_GETTEXTLENGTH: u32 = 0x000E;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_QUERYENDSESSION: u32 = 0x0011;
pub const WM_QUIT: u32 = 0x0012;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_CTLCOLORMSGBOX: u32 = 0x0132;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_CTLCOLORLISTBOX: u32 = 0x0134;
pub const WM_CTLCOLORBTN: u32 = 0x0135;
pub const WM_CTLCOLORDLG: u32 = 0x0136;
pub const WM_CTLCOLORSCROLLBAR: u32 = 0x0137;
pub const WM_CTLCOLORSTATIC: u32 = 0x0138;
pub const WM_DRAWITEM: u32 = 0x002B;
pub const WM_MEASUREITEM: u32 = 0x002C;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_SYSCOMMAND: u32 = 0x0112;
pub const WM_DROPFILES: u32 = 0x0233;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_NCCREATE: u32 = 0x0081;
pub const WM_NCDESTROY: u32 = 0x0082;
pub const WM_SETFONT: u32 = 0x0030;
pub const WM_GETFONT: u32 = 0x0031;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_USER: u32 = 0x0400;
pub const WM_APP: u32 = 0x8000;

// Button notifications
pub const BN_CLICKED: u16 = 0;
pub const BN_DBLCLK: u16 = 1;
pub const BM_SETCHECK: u32 = 0x00F1;
pub const BM_GETCHECK: u32 = 0x00F0;
pub const BST_CHECKED: u32 = 1;
pub const BST_UNCHECKED: u32 = 0;
pub const BST_INDETERMINATE: u32 = 2;

// Edit notifications
pub const EN_CHANGE: u16 = 0x0300;
pub const EM_SETLIMITTEXT: u32 = 0x00D5;
pub const EM_SETCUEBANNER: u32 = 0x1501;
pub const EM_SETSEL: u32 = 0x00B1;
pub const EM_EMPTYUNDOBUFFER: u32 = 0x014D;

// Combo box
pub const CBS_DROPDOWNLIST: u32 = 0x0003;
pub const CBS_OWNERDRAWFIXED: u32 = 0x0010;
pub const CBS_HASSTRINGS: u32 = 0x0002;
pub const CB_ADDSTRING: u32 = 0x0143;
pub const CB_SETCURSEL: u32 = 0x014E;
pub const CB_GETCURSEL: u32 = 0x0147;
pub const CB_GETLBTEXTLEN: u32 = 0x0149;
pub const CB_GETLBTEXT: u32 = 0x0148;
pub const CB_SETITEMHEIGHT: u32 = 0x0153;

// List box
pub const LBS_NOTIFY: u32 = 0x0001;
pub const LBS_SORT: u32 = 0x0002;
pub const LBS_OWNERDRAWFIXED: u32 = 0x0010;
pub const LBS_NODATA: u32 = 0x0040;
pub const LBS_NOINTEGRALHEIGHT: u32 = 0x0100;
pub const WS_VSCROLL: u32 = 0x00200000;
pub const LB_ADDSTRING: u32 = 0x0180;
pub const LB_SETCOUNT: u32 = 0x018B;
pub const LB_GETCURSEL: u32 = 0x0188;
pub const LB_SETCURSEL: u32 = 0x0186;
pub const LBN_SELCHANGE: u16 = 1;
pub const LBN_DBLCLK: u16 = 2;

// Draw item state
pub const ODS_SELECTED: u32 = 0x0002;
pub const ODS_CHECKED: u32 = 0x0001;
pub const ODS_DISABLED: u32 = 0x0004;
pub const ODS_FOCUS: u32 = 0x0010;
pub const ODS_HOTLIGHT: u32 = 0x0080;
pub const ODS_NOFOCUSRECT: u32 = 0x0008;
pub const ODS_INACTIVE: u32 = 0x0080;
pub const ODS_GRAYED: u32 = 0x0002;
pub const ODS_COMBOBOXEDIT: u32 = 0x1000;

// Draw text
pub const DT_CENTER: u32 = 0x00000001;
pub const DT_RIGHT: u32 = 0x00000002;
pub const DT_VCENTER: u32 = 0x00000004;
pub const DT_SINGLELINE: u32 = 0x00000020;
pub const DT_END_ELLIPSIS: u32 = 0x00008000;
pub const DT_NOPREFIX: u32 = 0x00000800;
pub const DT_LEFT: u32 = 0x00000000;

// GDI stock objects
pub const DC_BRUSH: i32 = 19;
pub const DC_PEN: i32 = 18;
pub const TRANSPARENT: i32 = 1;
pub const OPAQUE: i32 = 2;
pub const DEFAULT_GUI_FONT: i32 = 17;

// Show window commands
pub const SW_HIDE: i32 = 0;
pub const SW_SHOW: i32 = 5;
pub const SW_SHOWDEFAULT: i32 = 10;

// SetWindowPos flags
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const HWND_TOP: HWND = 0 as _;

// SystemParametersInfo
pub const SPI_GETWORKAREA: u32 = 0x002F;

// MessageBox
pub const MB_OK: u32 = 0x00000000;
pub const MB_OKCANCEL: u32 = 0x00000001;
pub const MB_ICONERROR: u32 = 0x00000010;
pub const MB_ICONQUESTION: u32 = 0x00000020;
pub const MB_ICONWARNING: u32 = 0x00000030;
pub const MB_ICONINFORMATION: u32 = 0x00000040;

// Standard cursors / icons (as atom pointers)
pub const IDC_ARROW: *const u16 = 32512 as *const u16;
pub const IDI_APPLICATION: *const u16 = 32512 as *const u16;

// Window long offsets
pub const GWLP_USERDATA: i32 = -21;
pub const GWL_STYLE: i32 = -16;

// SIZE_MINIMIZED
pub const SIZE_MINIMIZED: u32 = 1;

// Virtual keys
pub const VK_RETURN: u16 = 0x0D;
pub const VK_ESCAPE: u16 = 0x1B;
pub const VK_TAB: u16 = 0x09;
pub const VK_DELETE: u16 = 0x2E;
pub const VK_CONTROL: u16 = 0x11;
pub const VK_SHIFT: u16 = 0x10;

// Mouse
pub const MK_LBUTTON: u32 = 0x0001;

// Standard handles / file types
pub const STD_INPUT_HANDLE: u32 = 0xFFFFFFF6;
pub const FILE_TYPE_PIPE: u32 = 0x0003;

// System metrics
pub const SM_CXSCREEN: i32 = 0;
pub const SM_CYSCREEN: i32 = 1;

// Minimize/maximize tracking
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct FILETIME {
    pub dwLowDateTime: DWORD,
    pub dwHighDateTime: DWORD,
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct MINMAXINFO {
    pub ptReserved: POINT,
    pub ptMaxSize: POINT,
    pub ptMaxPosition: POINT,
    pub ptMinTrackSize: POINT,
    pub ptMaxTrackSize: POINT,
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: BOOL,
    pub rcPaint: RECT,
    pub fRestore: BOOL,
    pub fIncUpdate: BOOL,
    pub rgbReserved: [BYTE; 32],
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct CREATESTRUCTW {
    pub lpCreateParams: *mut c_void,
    pub hInstance: HINSTANCE,
    pub hMenu: HMENU,
    pub hwndParent: HWND,
    pub cy: i32,
    pub cx: i32,
    pub y: i32,
    pub x: i32,
    pub style: u32,
    pub lpszName: *const u16,
    pub lpszClass: *const u16,
    pub dwExStyle: u32,
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct DRAWITEMSTRUCT {
    pub CtlType: u32,
    pub CtlID: u32,
    pub itemID: usize,
    pub itemAction: u32,
    pub itemState: u32,
    pub hwndItem: HWND,
    pub hDC: HDC,
    pub rcItem: RECT,
    pub itemData: usize,
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct MEASUREITEMSTRUCT {
    pub CtlType: u32,
    pub CtlID: u32,
    pub itemID: usize,
    pub itemWidth: u32,
    pub itemHeight: u32,
    pub itemData: usize,
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct WNDCLASSW {
    pub style: u32,
    pub lpfnWndProc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct PROCESS_MEMORY_COUNTERS {
    pub cb: DWORD,
    pub PageFaultCount: DWORD,
    pub PeakWorkingSetSize: usize,
    pub WorkingSetSize: usize,
    pub QuotaPeakPagedPoolUsage: usize,
    pub QuotaPagedPoolUsage: usize,
    pub QuotaPeakNonPagedPoolUsage: usize,
    pub QuotaNonPagedPoolUsage: usize,
    pub PagefileUsage: usize,
    pub PeakPagefileUsage: usize,
    pub PrivateUsage: usize,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct TEXTMETRICW {
    pub tmHeight: i32,
    pub tmAscent: i32,
    pub tmDescent: i32,
    pub tmInternalLeading: i32,
    pub tmExternalLeading: i32,
    pub tmAvgCharWidth: i32,
    pub tmMaxCharWidth: i32,
    pub tmWeight: i32,
    pub tmOverhang: i32,
    pub tmDigitizedAspectX: i32,
    pub tmDigitizedAspectY: i32,
    pub tmFirstChar: WCHAR,
    pub tmLastChar: WCHAR,
    pub tmDefaultChar: WCHAR,
    pub tmBreakChar: WCHAR,
    pub tmItalic: BYTE,
    pub tmUnderlined: BYTE,
    pub tmStruckOut: BYTE,
    pub tmPitchAndFamily: BYTE,
    pub tmCharSet: BYTE,
}

pub type WNDPROC = Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>;

//-----------------------------------------------------------------------------
// kernel32
//-----------------------------------------------------------------------------
#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn GetProcessTimes(
        hProcess: HANDLE,
        lpCreationTime: *mut FILETIME,
        lpExitTime: *mut FILETIME,
        lpKernelTime: *mut FILETIME,
        lpUserTime: *mut FILETIME,
    ) -> BOOL;
    pub fn GetStdHandle(nStdHandle: u32) -> HANDLE;
    pub fn GetFileType(hObject: HANDLE) -> DWORD;
    pub fn GetModuleHandleW(lpModuleName: *const u16) -> HMODULE;
}

//-----------------------------------------------------------------------------
// psapi
//-----------------------------------------------------------------------------
#[link(name = "psapi")]
unsafe extern "system" {
    pub fn K32GetProcessMemoryInfo(
        hProcess: HANDLE,
        ppsmemCounters: *mut PROCESS_MEMORY_COUNTERS,
        cb: DWORD,
    ) -> BOOL;
}

//-----------------------------------------------------------------------------
// user32
//-----------------------------------------------------------------------------
#[link(name = "user32")]
unsafe extern "system" {
    pub fn DefWindowProcW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn RegisterClassW(lpwndclass: *const WNDCLASSW) -> ATOM;
    pub fn CreateWindowExW(
        dwExStyle: u32,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: u32,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    pub fn ShowWindow(hwnd: HWND, nCmdShow: i32) -> BOOL;
    pub fn UpdateWindow(hwnd: HWND) -> BOOL;
    pub fn GetMessageW(lpMsg: *mut MSG, hwnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32) -> BOOL;
    pub fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    pub fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    pub fn SetWindowLongPtrW(hwnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
    pub fn GetWindowLongPtrW(hwnd: HWND, nIndex: i32) -> isize;
    pub fn GetDlgItem(hwnd: HWND, nIDDlgItem: i32) -> HWND;
    pub fn GetWindowTextLengthW(hwnd: HWND) -> i32;
    pub fn GetWindowTextW(hwnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
    pub fn SetWindowPos(
        hwnd: HWND,
        hWndInsertAfter: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        uFlags: u32,
    ) -> BOOL;
    pub fn SendMessageW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    pub fn EnableWindow(hwnd: HWND, bEnable: BOOL) -> BOOL;
    pub fn DestroyWindow(hwnd: HWND) -> BOOL;
    pub fn PostQuitMessage(nExitCode: i32);
    pub fn SetFocus(hwnd: HWND) -> HWND;
    pub fn GetKeyState(nVirtKey: i32) -> i16;
    pub fn GetFocus() -> HWND;
    pub fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: *const u16) -> HCURSOR;
    pub fn LoadIconW(hInstance: HINSTANCE, lpIconName: *const u16) -> HICON;
    pub fn MessageBoxW(hwnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: u32) -> i32;
    pub fn DrawFocusRect(hdc: HDC, lprc: *const RECT) -> BOOL;
    pub fn SystemParametersInfoW(
        uiAction: u32,
        uiParam: u32,
        pvParam: *mut c_void,
        fWinIni: u32,
    ) -> BOOL;
    pub fn GetNextDlgTabItem(hwnd: HWND, hCtl: HWND, bPrevious: BOOL) -> HWND;
}

//-----------------------------------------------------------------------------
// comctl32 (common controls)
//-----------------------------------------------------------------------------
#[link(name = "comctl32")]
unsafe extern "system" {
    pub fn InitCommonControlsEx(icc: *const INITCOMMONCONTROLSEX) -> BOOL;
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct INITCOMMONCONTROLSEX {
    pub dwSize: DWORD,
    pub dwICC: DWORD,
}

pub const ICC_LISTVIEW_CLASSES: DWORD = 0x00000001;
pub const ICC_WIN95_CLASSES: DWORD = 0x000000FF;

// List view messages
pub const LVM_FIRST: u32 = 0x1000;
pub const LVM_GETHEADER: u32 = LVM_FIRST + 31;
pub const LVM_SETCOLUMNW: u32 = LVM_FIRST + 96;
pub const LVM_GETCOLUMNW: u32 = LVM_FIRST + 95;
pub const LVM_INSERTITEMW: u32 = LVM_FIRST + 50;
pub const LVM_SETITEMSTATE: u32 = LVM_FIRST + 43;
pub const LVM_GETITEMSTATE: u32 = LVM_FIRST + 44;
pub const LVM_GETITEMW: u32 = LVM_FIRST + 53;
pub const LVM_SETITEMW: u32 = LVM_FIRST + 52;
pub const LVM_GETITEMCOUNT: u32 = LVM_FIRST + 40;
pub const LVM_DELETEALLITEMS: u32 = LVM_FIRST + 41;
pub const LVM_GETSELECTEDCOUNT: u32 = LVM_FIRST + 50;
pub const LVM_GETNEXTITEM: u32 = LVM_FIRST + 52;
pub const LVM_SETITEMTEXT: u32 = LVM_FIRST + 115;
pub const LVM_SETBKCOLOR: u32 = LVM_FIRST + 7;
pub const LVM_SETTEXTCOLOR: u32 = LVM_FIRST + 71;
pub const LVM_SETTEXTBKCOLOR: u32 = LVM_FIRST + 72;
pub const LVM_GETTOPINDEX: u32 = LVM_FIRST + 39;
pub const LVM_GETCOUNTPERPAGE: u32 = LVM_FIRST + 40;
pub const LVM_GETITEMRECT: u32 = LVM_FIRST + 42;
pub const LVM_ENSUREVISIBLE: u32 = LVM_FIRST + 38;
pub const LVM_SCROLL: u32 = LVM_FIRST + 92;

// List view styles
pub const LVS_REPORT: u32 = 0x0001;
pub const LVS_SINGLESEL: u32 = 0x0004;
pub const LVS_SHOWSELALWAYS: u32 = 0x0008;
pub const LVS_NOSORTHEADER: u32 = 0x8000;
pub const LVS_OWNERDRAWFIXED: u32 = 0x0008;
pub const LVS_NOCOLUMNHEADER: u32 = 0x4000;
pub const LVS_NOLABELWRAP: u32 = 0x00010000;
pub const LVS_EX_FULLROWSELECT: DWORD = 0x00000020;
pub const LVS_EX_GRIDLINES: DWORD = 0x00000001;
pub const LVS_EX_DOUBLEBUFFER: DWORD = 0x00010000;
pub const LVM_SETEXTENDEDLISTVIEWSTYLE: u32 = LVM_FIRST + 54;
pub const LVM_GETEXTENDEDLISTVIEWSTYLE: u32 = LVM_FIRST + 55;

// List view item flags
pub const LVIF_TEXT: u32 = 0x0001;
pub const LVIF_IMAGE: u32 = 0x0002;
pub const LVIF_STATE: u32 = 0x0008;
pub const LVIS_FOCUSED: u32 = 0x0001;
pub const LVIS_SELECTED: u32 = 0x0002;
pub const LVIS_CUT: u32 = 0x0004;
pub const LVIS_DROPHILITED: u32 = 0x0008;
pub const LVIS_OVERLAYMASK: u32 = 0x0F00;
pub const LVIS_STATEIMAGEMASK: u32 = 0xF000;

// Column flags
pub const LVCF_FMT: u32 = 0x0001;
pub const LVCF_WIDTH: u32 = 0x0002;
pub const LVCF_TEXT: u32 = 0x0004;
pub const LVCF_SUBITEM: u32 = 0x0003;
pub const LVCFMT_LEFT: u32 = 0x0000;
pub const LVCFMT_RIGHT: u32 = 0x0001;
pub const LVCFMT_CENTER: u32 = 0x0002;

// List view item
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct LVITEMW {
    pub mask: u32,
    pub iItem: i32,
    pub iSubItem: i32,
    pub state: u32,
    pub stateMask: u32,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iImage: i32,
    pub lParam: usize,
}

// List view column
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct LVCOLUMNW {
    pub mask: u32,
    pub fmt: i32,
    pub cx: i32,
    pub pszText: *mut u16,
    pub cchTextMax: i32,
    pub iSubItem: i32,
    pub iImage: i32,
    pub iOrder: i32,
}

// List view rect
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct LVHITTESTINFO {
    pub pt: POINT,
    pub flags: u32,
    pub iItem: i32,
    pub iSubItem: i32,
    pub iGroup: i32,
}

// Notification header
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct NMHDR {
    pub hwndFrom: HWND,
    pub idFrom: usize,
    pub code: i32,
}

// List view notify
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct NMLISTVIEW {
    pub hdr: NMHDR,
    pub iItem: i32,
    pub iSubItem: i32,
    pub uNewState: u32,
    pub uOldState: u32,
    pub uChanged: u32,
    pub ptAction: POINT,
    pub lParam: usize,
}

// Window styles for list view
pub const LVS_ALIGNLEFT: u32 = 0x0800;
pub const LVS_ALIGNTOP: u32 = 0x0000;
pub const LVS_AUTOARRANGE: u32 = 0x0010;
pub const LVS_EDITLABELS: u32 = 0x0004;
pub const LVS_ICON: u32 = 0x0000;
pub const LVS_LIST: u32 = 0x0003;
pub const LVS_SMALLICON: u32 = 0x0001;
pub const LVS_TYPEMASK: u32 = 0x0003;
pub const LVS_TYPESTYLEMASK: u32 = 0xFC00;

// Common control class names
pub fn wc_listvieww() -> *const u16 {
    crate::w!("SysListView32")
}
pub fn wc_statusbar32() -> *const u16 {
    crate::w!("msctls_statusbar32")
}

// Status bar messages
pub const SB_SETTEXTW: u32 = 0x0403;
pub const SB_GETTEXTW: u32 = 0x040D;
pub const SB_GETTEXTLENGTHW: u32 = 0x040F;
pub const SB_SIMPLE: u32 = 0x0009;
pub const SB_SETICON: u32 = 0x0405;
pub const SBT_OWNERDRAW: u32 = 0x1000;
pub const SBT_NOBORDERS: u32 = 0x0100;
pub const SBT_POPOUT: u32 = 0x0200;
pub const SBT_RTLREADING: u32 = 0x0400;
pub const WS_CLIPSIBLINGS: u32 = 0x04000000;

// Toolbar messages
pub const TB_BUTTONSTRUCTSIZE: u32 = 0x041E;
pub const TB_SETBUTTONSIZE: u32 = 0x041F;
pub const TB_SETBITMAPSIZE: u32 = 0x0421;
pub const TB_ADDBUTTONSW: u32 = 0x0446;
pub const TB_INSERTBUTTONW: u32 = 0x044D;
pub const TB_DELETEBUTTON: u32 = 0x0416;
pub const TB_GETBUTTON: u32 = 0x0417;
pub const TB_BUTTONCOUNT: u32 = 0x0418;
pub const TB_CHECKBUTTON: u32 = 0x0406;
pub const TB_ENABLEBUTTON: u32 = 0x0404;
pub const TB_PRESSBUTTON: u32 = 0x040A;
pub const TB_HIDEBUTTON: u32 = 0x0408;
pub const TB_GETITEMRECT: u32 = 0x041D;
pub const TB_GETBUTTONSIZE: u32 = 0x0422;
pub const TB_GETBITMAPSIZE: u32 = 0x0424;
pub const TB_GETTEXTW: u32 = 0x047C;
pub const TB_GETBUTTONINFOA: u32 = 0x044D;
pub const TB_GETBUTTONINFOW: u32 = 0x047C;
pub const TB_SETBUTTONINFOA: u32 = 0x0445;
pub const TB_SETBUTTONINFOW: u32 = 0x0477;
pub const TB_AUTOSIZE: u32 = 0x0433;
pub const TB_GETTOOLTIPS: u32 = 0x0429;
pub const TB_SETTOOLTIPS: u32 = 0x042A;
pub const TB_SETHOTIMAGELIST: u32 = 0x0433;

// Toolbar styles
pub const TBSTYLE_BUTTON: u32 = 0x0000;
pub const TBSTYLE_SEP: u32 = 0x0001;
pub const TBSTYLE_CHECK: u32 = 0x0002;
pub const TBSTYLE_GROUP: u32 = 0x0004;
pub const TBSTYLE_CHECKGROUP: u32 = 0x0006;
pub const TBSTYLE_TOOLTIPS: u32 = 0x0100;
pub const TBSTYLE_FLAT: u32 = 0x0080;
pub const TBSTYLE_LIST: u32 = 0x0100;
pub const TBSTYLE_CUSTOMERASE: u32 = 0x0200;
pub const TBSTYLE_REGISTERDROP: u32 = 0x0400;
pub const TBSTYLE_TRANSPARENT: u32 = 0x0800;
pub const CCS_TOP: u32 = 0x00000001;
pub const CCS_NOMOVEY: u32 = 0x00000002;
pub const CCS_BOTTOM: u32 = 0x00000003;
pub const CCS_NORESIZE: u32 = 0x00000004;
pub const CCS_NOPARENTALIGN: u32 = 0x00000008;
pub const CCS_ADJUSTABLE: u32 = 0x00000020;
pub const CCS_NODIVIDER: u32 = 0x00000040;
pub const CCS_VERT: u32 = 0x00000080;

// Toolbar button states
pub const TBSTATE_CHECKED: u32 = 0x01;
pub const TBSTATE_PRESSED: u32 = 0x02;
pub const TBSTATE_ENABLED: u32 = 0x04;
pub const TBSTATE_HIDDEN: u32 = 0x08;
pub const TBSTATE_INDETERMINATE: u32 = 0x10;
pub const TBSTATE_WRAP: u32 = 0x20;

// Toolbar button
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct TBBUTTON {
    pub iBitmap: i32,
    pub idCommand: usize,
    pub fsState: u8,
    pub fsStyle: u8,
    pub bReserved: [u8; 2],
    pub dwData: usize,
    pub iString: usize,
}

// Toolbar button info
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct TBBUTTONINFOW {
    pub cbSize: u32,
    pub dwMask: u32,
    pub idCommand: usize,
    pub iImage: i32,
    pub fsState: u8,
    pub fsStyle: u8,
    pub cx: u16,
    pub lParam: usize,
    pub pszText: *mut u16,
    pub cchText: i32,
}

pub const TBIF_TEXT: u32 = 0x0001;
pub const TBIF_IMAGE: u32 = 0x0002;
pub const TBIF_STATE: u32 = 0x0004;
pub const TBIF_STYLE: u32 = 0x0008;
pub const TBIF_LPARAM: u32 = 0x0010;
pub const TBIF_COMMAND: u32 = 0x0020;
pub const TBIF_SIZE: u32 = 0x0040;

//-----------------------------------------------------------------------------
// gdi32
//-----------------------------------------------------------------------------
#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateFontW(
        h: i32, w: i32, e: i32, o: i32, weight: i32, italic: u32, underline: u32,
        strikeout: u32, charset: u32, out: u32, clip: u32, quality: u32, pitch: u32,
        face: *const u16,
    ) -> HFONT;
    pub fn DeleteObject(h: HGDIOBJ) -> BOOL;
    pub fn GetDC(hwnd: HWND) -> HDC;
    pub fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
    pub fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    pub fn FillRect(hdc: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    pub fn GetStockObject(which: i32) -> HGDIOBJ;
    pub fn SetDCBrushColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn SetDCPenColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn SetTextColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn SetBkColor(hdc: HDC, color: COLORREF) -> COLORREF;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn DrawTextW(hdc: HDC, text: *const u16, count: i32, rect: *mut RECT, format: u32) -> i32;
    pub fn GetTextExtentPoint32W(hdc: HDC, text: *const u16, len: i32, size: *mut SIZE) -> BOOL;
    pub fn GetTextMetricsW(hdc: HDC, tm: *mut TEXTMETRICW) -> BOOL;
    pub fn RoundRect(hdc: HDC, x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> BOOL;
    pub fn Ellipse(hdc: HDC, x1: i32, y1: i32, x2: i32, y2: i32) -> BOOL;
    pub fn Polygon(hdc: HDC, pts: *const POINT, count: i32) -> BOOL;
    pub fn CreateSolidBrush(color: COLORREF) -> HBRUSH;
    pub fn BeginPaint(hwnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hwnd: HWND, lpPaint: *const PAINTSTRUCT) -> BOOL;
    pub fn GetClientRect(hwnd: HWND, rect: *mut RECT) -> BOOL;
    pub fn InvalidateRect(hwnd: HWND, rect: *const RECT, erase: BOOL) -> BOOL;
}

//-----------------------------------------------------------------------------
// shcore
//-----------------------------------------------------------------------------
#[link(name = "shcore")]
unsafe extern "system" {
    pub fn GetDpiForWindow(hwnd: HWND) -> u32;
    pub fn GetDpiForSystem() -> u32;
    pub fn SetThreadDpiAwarenessContext(value: *const c_void) -> *const c_void;
}

//-----------------------------------------------------------------------------
// shell32
//-----------------------------------------------------------------------------
#[link(name = "shell32")]
unsafe extern "system" {
    pub fn SHBrowseForFolder(lpbi: *mut BROWSEINFOW) -> *mut ITEMIDLIST;
    pub fn SHGetPathFromIDListW(pidl: *mut ITEMIDLIST, pszPath: *mut u16) -> BOOL;
}

//-----------------------------------------------------------------------------
// ole32
//-----------------------------------------------------------------------------
#[link(name = "ole32")]
unsafe extern "system" {
    pub fn CoTaskMemFree(pv: *mut c_void);
}

// Shell browse types
pub type ITEMIDLIST = c_void;
pub type LPITEMIDLIST = *mut c_void;

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct BROWSEINFOW {
    pub hwndOwner: HWND,
    pub pidlRoot: *mut ITEMIDLIST,
    pub pszDisplayName: *mut u16,
    pub lpszTitle: *const u16,
    pub ulFlags: u32,
    pub lpfn: *mut c_void,
    pub lParam: usize,
    pub iImage: i32,
}

pub const BIF_RETURNONLYFSDIRS: u32 = 0x00000001;
pub const BIF_STATUSTEXT: u32 = 0x00000001;

// DPI awareness context
pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: *const c_void = -4i64 as *const c_void;

// Shared UI helpers used by all dialog modules.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn px(dpi: i32, n: i32) -> i32 {
    (n as i64 * dpi as i64 / 96).clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

pub fn get_dlg_item(parent: HWND, id: usize) -> Option<HWND> {
    unsafe {
        let h = GetDlgItem(parent, id as i32);
        if h.is_null() { None } else { Some(h) }
    }
}