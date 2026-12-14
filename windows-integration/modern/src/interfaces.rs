//! COM ABI declarations for the x64 Windows SDK interfaces. Keep all manual
//! vtable layout here. The separate probe uses the SDK's own declarations.
use std::ffi::c_void;
use windows_sys::core::{BOOL, GUID, HRESULT, IUnknown_Vtbl, PWSTR};

pub type Raw = *mut c_void;
pub type Out = *mut Raw;

pub const CLASS: GUID = GUID::from_u128(0x01a26da4_848a_7332_9667_1a03d674712d);
pub const FACTORY: GUID = GUID::from_u128(0x00000001_0000_0000_c000_000000000046);
pub const COMMAND: GUID = GUID::from_u128(0xa08ce4d0_fa25_44ab_b57c_c7b1c323e0b9);
pub const ENUMERATOR: GUID = GUID::from_u128(0xa88826f8_186f_4987_aade_ea0cef8fbfe8);

pub fn equal(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
}

#[repr(C)]
pub struct ClassFactory {
    pub base: IUnknown_Vtbl,
    pub create_instance: unsafe extern "system" fn(Raw, Raw, *const GUID, Out) -> HRESULT,
    pub lock_server: unsafe extern "system" fn(Raw, BOOL) -> HRESULT,
}

type StringFn = unsafe extern "system" fn(Raw, Raw, *mut PWSTR) -> HRESULT;

#[repr(C)]
pub struct ExplorerCommand {
    pub base: IUnknown_Vtbl,
    pub get_title: StringFn,
    pub get_icon: StringFn,
    pub get_tool_tip: StringFn,
    pub get_canonical_name: unsafe extern "system" fn(Raw, *mut GUID) -> HRESULT,
    pub get_state: unsafe extern "system" fn(Raw, Raw, BOOL, *mut i32) -> HRESULT,
    pub invoke: unsafe extern "system" fn(Raw, Raw, Raw) -> HRESULT,
    pub get_flags: unsafe extern "system" fn(Raw, *mut i32) -> HRESULT,
    pub enum_sub_commands: unsafe extern "system" fn(Raw, Out) -> HRESULT,
}

#[repr(C)]
pub struct EnumExplorerCommand {
    pub base: IUnknown_Vtbl,
    pub next: unsafe extern "system" fn(Raw, u32, Out, *mut u32) -> HRESULT,
    pub skip: unsafe extern "system" fn(Raw, u32) -> HRESULT,
    pub reset: unsafe extern "system" fn(Raw) -> HRESULT,
    pub clone: unsafe extern "system" fn(Raw, Out) -> HRESULT,
}

// Only the prefixes through the last called method are needed. The unused
// methods have pointer-size slots and are never cast or called.
#[repr(C)]
pub struct ShellItemArray {
    pub base: IUnknown_Vtbl,
    pub bind_property_store_property_description: [usize; 3],
    pub get_attributes: unsafe extern "system" fn(Raw, i32, u32, *mut u32) -> HRESULT,
    pub get_count: unsafe extern "system" fn(Raw, *mut u32) -> HRESULT,
    pub get_item_at: unsafe extern "system" fn(Raw, u32, Out) -> HRESULT,
}

#[repr(C)]
pub struct ShellItem {
    pub base: IUnknown_Vtbl,
    pub bind_and_parent: [usize; 2],
    pub get_display_name: unsafe extern "system" fn(Raw, i32, *mut PWSTR) -> HRESULT,
}
