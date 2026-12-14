use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn resource_compiler() -> PathBuf {
    if let Some(path) = env::var_os("RC") {
        return path.into();
    }
    let mut roots = vec![];
    if let Some(sdk) = env::var_os("WindowsSdkDir") {
        roots.push(PathBuf::from(sdk));
    }
    if let Some(base) = env::var_os("ProgramFiles(x86)") {
        roots.push(Path::new(&base).join("Windows Kits/10"));
    }
    for root in roots {
        if let Ok(dirs) = fs::read_dir(root.join("bin")) {
            let available = dirs
                .flatten()
                .map(|entry| entry.path().join("x64/rc.exe"))
                .filter(|file| file.is_file());
            if let Some(path) = available.max() {
                return path;
            }
        }
    }
    "rc.exe".into()
}

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    println!("cargo:rerun-if-env-changed=RC");
    for path in ["rove.rc", "rove.manifest", "../assets/Rove.ico"] {
        println!("cargo:rerun-if-changed={path}");
    }
    if env::var_os("CARGO_FEATURE_OFFLINE").is_some() {
        println!("cargo:rerun-if-changed=../dist/runtime/Rove-Runtime-x64.zip");
    }
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let res = out_dir.join("rove-setup.res");
    let status = Command::new(resource_compiler())
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg("rove.rc")
        .status()
        .expect("Failed to run rc.exe");
    assert!(status.success(), "rc.exe failed");
    println!("cargo:rustc-link-arg={}", res.display());
}
