//! Rove's apartment-threaded Explorer command server. The Windows surrogate
//! instantiates a root command and enumerates its subcommands on demand.
//! Never link the archive engine into the shell.
#![cfg(windows)]
#![allow(non_snake_case)]

mod interfaces;
mod selection;
use interfaces::*;
use std::{
    ffi::OsStr,
    ptr::{from_ref, null_mut},
    sync::atomic::{AtomicU32, Ordering},
};
use windows_sys::{
    Win32::{
        Foundation::{
            CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_NOINTERFACE,
            E_NOTIMPL, E_POINTER, S_FALSE, S_OK,
        },
        UI::Shell::{ECF_HASSUBCOMMANDS, ECS_ENABLED, ECS_HIDDEN},
    },
    core::{BOOL, GUID, HRESULT, IID_IUnknown, IUnknown_Vtbl, PWSTR},
};

struct Action {
    title: &'static str,
    verb: &'static str,
    archive: bool,
}

const ACTIONS: [Action; 9] = [
    Action {
        title: "Open with Rove",
        verb: "--open",
        archive: true,
    },
    Action {
        title: "Extract files...",
        verb: "--extract",
        archive: true,
    },
    Action {
        title: "Extract Here",
        verb: "--extract-here",
        archive: true,
    },
    Action {
        title: "Extract to folder",
        verb: "--extract-folder",
        archive: true,
    },
    Action {
        title: "Test archive",
        verb: "--test",
        archive: true,
    },
    Action {
        title: "Compress to ZIP",
        verb: "--create-zip",
        archive: false,
    },
    Action {
        title: "Compress to 7z",
        verb: "--create-7z",
        archive: false,
    },
    Action {
        title: "Compress to...",
        verb: "--advanced",
        archive: false,
    },
    Action {
        title: "Convert archive...",
        verb: "--convert",
        archive: true,
    },
];

static LIVE: AtomicU32 = AtomicU32::new(0);
static LOCKS: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy)]
enum Kind {
    Factory,
    Root,
    Leaf(usize),
    Iterator,
}

#[repr(C)]
struct Object {
    table: *const IUnknown_Vtbl,
    refs: AtomicU32,
    kind: Kind,
    cursor: AtomicU32,
}

// The vtable prefix is the Windows IUnknown ABI for every supported interface.
// One COM identity per allocation. Nothing borrowed from Explorer is retained.
impl Object {
    fn allocate(kind: Kind, index: u32) -> Raw {
        let table = match kind {
            Kind::Factory => from_ref(&FACTORY_TABLE).cast(),
            Kind::Iterator => from_ref(&ENUM_TABLE).cast(),
            _ => from_ref(&COMMAND_TABLE).cast(),
        };
        LIVE.fetch_add(1, Ordering::AcqRel);
        Box::into_raw(Box::new(Self {
            table,
            kind,
            refs: AtomicU32::new(1),
            cursor: AtomicU32::new(index),
        }))
        .cast()
    }
    fn iid(&self) -> GUID {
        match self.kind {
            Kind::Factory => FACTORY,
            Kind::Iterator => ENUMERATOR,
            _ => COMMAND,
        }
    }
    fn action(&self) -> Option<&'static Action> {
        if let Kind::Leaf(index) = self.kind {
            ACTIONS.get(index)
        } else {
            None
        }
    }
    // All callers are Windows COM callbacks with a live, borrowed self pointer.
    unsafe fn get<'a>(this: Raw) -> &'a Self {
        unsafe { &*this.cast::<Self>() }
    }
}

unsafe extern "system" fn query(this: Raw, iid: *const GUID, out: Out) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = null_mut() };
    if iid.is_null() {
        return E_POINTER;
    }
    let object = unsafe { Object::get(this) };
    let iid = unsafe { &*iid };
    if !equal(iid, &IID_IUnknown) && !equal(iid, &object.iid()) {
        return E_NOINTERFACE;
    }
    unsafe {
        add_ref(this);
        *out = this
    }
    S_OK
}

unsafe extern "system" fn add_ref(this: Raw) -> u32 {
    unsafe { Object::get(this) }
        .refs
        .fetch_add(1, Ordering::Relaxed)
        + 1
}

unsafe extern "system" fn release(this: Raw) -> u32 {
    let n = unsafe { Object::get(this) }
        .refs
        .fetch_sub(1, Ordering::AcqRel)
        - 1;
    if n == 0 {
        // SAFETY: the final reference regains the allocation made by allocate.
        unsafe { drop(Box::from_raw(this.cast::<Object>())) };
        LIVE.fetch_sub(1, Ordering::AcqRel);
    }
    n
}

const UNKNOWN: IUnknown_Vtbl = IUnknown_Vtbl {
    QueryInterface: query,
    AddRef: add_ref,
    Release: release,
};

unsafe fn create(kind: Kind, iid: *const GUID, out: Out) -> HRESULT {
    let obj = Object::allocate(kind, 0);
    let result = unsafe { query(obj, iid, out) };
    unsafe { release(obj) };
    result
}

unsafe extern "system" fn instance(_: Raw, outer: Raw, iid: *const GUID, out: Out) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = null_mut() };
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    unsafe { create(Kind::Root, iid, out) }
}

unsafe extern "system" fn lock(_: Raw, yes: BOOL) -> HRESULT {
    if yes != 0 {
        LOCKS.fetch_add(1, Ordering::AcqRel);
    } else if LOCKS
        .try_update(Ordering::AcqRel, Ordering::Acquire, |v| v.checked_sub(1))
        .is_err()
    {
        return E_FAIL;
    }
    S_OK
}

static FACTORY_TABLE: ClassFactory = ClassFactory {
    base: UNKNOWN,
    create_instance: instance,
    lock_server: lock,
};

unsafe extern "system" fn title(this: Raw, items: Raw, out: *mut PWSTR) -> HRESULT {
    let action = unsafe { Object::get(this) }.action();
    if action.is_some_and(|a| a.verb == "--extract-folder")
        && let Ok(path) = unsafe { selection::single(items, false) }
        && let Some(name) = selection::archive_stem(&path)
    {
        let label = selection::title(&name);
        return unsafe { selection::duplicate(OsStr::new(&label), out) };
    }
    unsafe { selection::duplicate(OsStr::new(action.map_or("Rove", |a| a.title)), out) }
}

unsafe extern "system" fn icon(this: Raw, _: Raw, out: *mut PWSTR) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = null_mut() };
    let Ok(module) = selection::module() else {
        return E_FAIL;
    };
    let mut location = module.into_os_string();
    let id = match unsafe { Object::get(this) }.kind {
        Kind::Leaf(i) => 101 + i,
        _ => 100,
    };
    location.push(format!(",-{id}"));
    unsafe { selection::duplicate(&location, out) }
}

unsafe extern "system" fn tip(_: Raw, _: Raw, out: *mut PWSTR) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = null_mut() };
    E_NOTIMPL
}

unsafe extern "system" fn canonical(this: Raw, out: *mut GUID) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let mut id = CLASS;
    if let Kind::Leaf(i) = unsafe { Object::get(this) }.kind {
        id.data4[7] += 1 + i as u8;
    }
    unsafe { *out = id }
    S_OK
}

unsafe extern "system" fn state(this: Raw, items: Raw, ok_to_be_slow: BOOL, out: *mut i32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = ECS_HIDDEN };
    if ok_to_be_slow == 0 {
        return windows_sys::Win32::Foundation::E_PENDING;
    }
    let action = unsafe { Object::get(this) }.action();
    let require_archive = action.is_some_and(|a| a.archive);
    let enabled = if action.is_some_and(|a| matches!(a.verb, "--open" | "--convert")) {
        unsafe { selection::single(items, true) }.is_ok()
    } else if require_archive {
        unsafe { selection::many(items, true) }.is_ok()
    } else {
        unsafe { selection::many(items, false) }.is_ok()
    };
    unsafe { *out = if enabled { ECS_ENABLED } else { ECS_HIDDEN } }
    S_OK
}

unsafe extern "system" fn invoke(this: Raw, items: Raw, _: Raw) -> HRESULT {
    let Some(action) = unsafe { Object::get(this) }.action() else {
        return E_NOTIMPL;
    };
    let Ok(paths) = (unsafe { selection::many(items, action.archive) }) else {
        return E_INVALIDARG;
    };
    if matches!(action.verb, "--open" | "--convert") && paths.len() != 1 {
        return E_INVALIDARG;
    }
    let verb = if action.verb == "--extract" && paths.len() > 1 {
        "--extract-separate"
    } else if action.verb == "--extract-folder" && paths.len() > 1 {
        "--extract-separate"
    } else if action.verb == "--test" && paths.len() > 1 {
        "--test-selected"
    } else {
        action.verb
    };
    selection::launch_many(verb, &paths).map_or_else(|err| err, |_| S_OK)
}

unsafe extern "system" fn flags(this: Raw, out: *mut i32) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let root = matches!(unsafe { Object::get(this) }.kind, Kind::Root);
    unsafe { *out = if root { ECF_HASSUBCOMMANDS } else { 0 } }
    S_OK
}

unsafe extern "system" fn children(this: Raw, out: Out) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = null_mut() };
    if !matches!(unsafe { Object::get(this) }.kind, Kind::Root) {
        return E_NOTIMPL;
    }
    unsafe { *out = Object::allocate(Kind::Iterator, 0) };
    S_OK
}

static COMMAND_TABLE: ExplorerCommand = ExplorerCommand {
    base: UNKNOWN,
    get_title: title,
    get_icon: icon,
    get_tool_tip: tip,
    get_canonical_name: canonical,
    get_state: state,
    invoke,
    get_flags: flags,
    enum_sub_commands: children,
};

fn range(object: &Object, want: u32) -> std::ops::Range<u32> {
    let end = |p: u32| p.saturating_add(want).min(ACTIONS.len() as u32);
    let start = object
        .cursor
        .try_update(Ordering::AcqRel, Ordering::Acquire, |p| Some(end(p)))
        .unwrap_or_default();
    start..end(start)
}

unsafe extern "system" fn next(this: Raw, want: u32, out: Out, fetched: *mut u32) -> HRESULT {
    if !fetched.is_null() {
        unsafe { *fetched = 0 }
    }
    if out.is_null() || (want != 1 && fetched.is_null()) {
        return E_POINTER;
    }
    let slice = range(unsafe { Object::get(this) }, want);
    let count = slice.len() as u32;
    for (slot, index) in slice.enumerate() {
        // The COM client guarantees capacity for want elements. Each result
        // has exactly one owned reference, transferred to that client.
        unsafe { *out.add(slot) = Object::allocate(Kind::Leaf(index as usize), 0) };
    }
    if !fetched.is_null() {
        unsafe { *fetched = count }
    }
    if count == want { S_OK } else { S_FALSE }
}

unsafe extern "system" fn skip(this: Raw, count: u32) -> HRESULT {
    if range(unsafe { Object::get(this) }, count).len() == count as usize {
        S_OK
    } else {
        S_FALSE
    }
}

unsafe extern "system" fn reset(this: Raw) -> HRESULT {
    unsafe { Object::get(this) }
        .cursor
        .store(0, Ordering::Release);
    S_OK
}

unsafe extern "system" fn clone_enum(this: Raw, out: Out) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    let i = unsafe { Object::get(this) }.cursor.load(Ordering::Acquire);
    unsafe { *out = Object::allocate(Kind::Iterator, i) };
    S_OK
}

static ENUM_TABLE: EnumExplorerCommand = EnumExplorerCommand {
    base: UNKNOWN,
    next,
    skip,
    reset,
    clone: clone_enum,
};

/// COM activation entry point. No self-registration and no background work.
///
/// # Safety
/// The host must pass valid GUIDs and a writable COM interface out pointer.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    iid: *const GUID,
    out: Out,
) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = null_mut() };
    if clsid.is_null() || iid.is_null() {
        return E_POINTER;
    }
    if !equal(unsafe { &*clsid }, &CLASS) {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    unsafe { create(Kind::Factory, iid, out) }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LIVE.load(Ordering::Acquire) == 0 && LOCKS.load(Ordering::Acquire) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}
