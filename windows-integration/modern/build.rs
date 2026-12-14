//! Build-time only. Draw original small line icons at 16px and 32px into
//! Win32 resources. Explorer can display them without running Rove.
use std::{env, fs, path::PathBuf, process::Command};

type Stroke = (u8, u8, u8, u8);
const DRAWINGS: [&[Stroke]; 9] = [
    // Open
    &[
        (2, 4, 14, 4),
        (3, 4, 3, 13),
        (3, 13, 13, 13),
        (13, 13, 13, 4),
        (6, 8, 10, 8),
    ],
    // Extract to…
    &[
        (1, 12, 1, 4),
        (1, 4, 6, 4),
        (6, 4, 8, 6),
        (8, 6, 14, 6),
        (14, 6, 14, 8),
        (1, 12, 6, 12),
        (8, 11, 14, 11),
        (11, 8, 14, 11),
        (14, 11, 11, 14),
    ],
    // Here
    &[
        (2, 8, 2, 13),
        (2, 13, 14, 13),
        (14, 13, 14, 8),
        (8, 2, 8, 10),
        (5, 7, 8, 10),
        (8, 10, 11, 7),
    ],
    // Named folder
    &[
        (1, 13, 1, 4),
        (1, 4, 6, 4),
        (6, 4, 8, 6),
        (8, 6, 14, 6),
        (14, 6, 14, 8),
        (1, 13, 6, 13),
        (8, 12, 14, 12),
        (11, 9, 11, 15),
    ],
    // Verify
    &[
        (8, 1, 2, 4),
        (2, 4, 3, 11),
        (3, 11, 8, 15),
        (8, 15, 13, 11),
        (13, 11, 14, 4),
        (14, 4, 8, 1),
        (5, 8, 7, 10),
        (7, 10, 11, 6),
    ],
    // ZIP
    &[
        (2, 2, 14, 2),
        (14, 2, 14, 14),
        (14, 14, 2, 14),
        (2, 14, 2, 2),
        (7, 4, 8, 4),
        (8, 6, 9, 6),
        (7, 8, 8, 8),
        (7, 10, 9, 10),
        (7, 12, 9, 12),
        (7, 10, 7, 12),
        (9, 10, 9, 12),
    ],
    // 7z
    &[
        (3, 3, 13, 3),
        (13, 3, 6, 14),
        (9, 10, 14, 10),
        (14, 10, 10, 14),
        (10, 14, 14, 14),
    ],
    // Advanced
    &[
        (2, 3, 14, 3),
        (2, 8, 14, 8),
        (2, 13, 14, 13),
        (5, 1, 5, 5),
        (11, 6, 11, 10),
        (7, 11, 7, 15),
    ],
    // Convert
    &[
        (2, 5, 14, 5),
        (11, 2, 14, 5),
        (14, 5, 11, 8),
        (2, 11, 14, 11),
        (5, 8, 2, 11),
        (2, 11, 5, 14),
    ],
];

fn ink(strokes: &[Stroke], x: f32, y: f32) -> bool {
    strokes.iter().any(|&(a, b, c, d)| {
        let (x, y) = (x - f32::from(a), y - f32::from(b));
        let (dx, dy) = (f32::from(c) - f32::from(a), f32::from(d) - f32::from(b));
        let t = ((x * dx + y * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
        (x - dx * t).powi(2) + (y - dy * t).powi(2) < 0.73 * 0.73
    })
}

fn icon(strokes: &[Stroke]) -> Vec<u8> {
    let mut file = vec![0, 0, 1, 0, 2, 0];
    let mut body = vec![];
    for side in [16u32, 32] {
        let bytes = 40 + side * side * 4 + side * 4;
        file.extend([side as u8, side as u8, 0, 0, 1, 0, 32, 0]);
        file.extend(bytes.to_le_bytes());
        file.extend((38 + body.len() as u32).to_le_bytes());
        for n in [40, side, 2 * side, 0x0020_0001, 0, 0, 0, 0, 0, 0] {
            body.extend(n.to_le_bytes());
        }
        let scale = 16. / (side as f32 * 4.);
        let mut mask = vec![];
        for y in (0..side).rev() {
            let mut row = [0u8; 4];
            for x in 0..side {
                let mut samples = 0;
                for yy in y * 4..y * 4 + 4 {
                    for xx in x * 4..x * 4 + 4 {
                        samples += u32::from(ink(
                            strokes,
                            (xx as f32 + 0.5) * scale,
                            (yy as f32 + 0.5) * scale,
                        ));
                    }
                }
                if samples == 0 {
                    row[(x / 8) as usize] |= 128 >> (x % 8);
                }
                body.extend([245, 132, 163, ((255 * samples + 8) / 16) as u8]);
            }
            mask.extend(row);
        }
        body.extend(mask);
    }
    file.extend(body);
    file
}

fn rc() -> PathBuf {
    if let Some(path) = env::var_os("ROVE_RC") {
        return path.into();
    }
    let folder = PathBuf::from(env::var_os("ProgramFiles(x86)").expect("Windows SDK"))
        .join(r"Windows Kits\10\bin");
    let mut sdks = fs::read_dir(folder)
        .expect("Windows SDK bin")
        .flatten()
        .map(|d| d.path().join(r"x64\rc.exe"))
        .filter(|p| p.is_file())
        .collect::<Vec<_>>();
    sdks.sort();
    sdks.pop().expect("Windows SDK x64 resource compiler")
}

fn main() {
    println!("cargo:rerun-if-env-changed=ROVE_RC");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=exports.def");
    println!("cargo:rerun-if-changed=../../assets/Rove.ico");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // These two functions are loaded by COM dynamically. Keep them out of
    // the import library so clients cannot accidentally statically link them.
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    println!(
        "cargo:rustc-link-arg-cdylib=/DEF:{}",
        manifest.join("exports.def").display()
    );
    fs::copy("../../assets/Rove.ico", out.join("root.ico")).unwrap();
    let mut res = "100 ICON \"root.ico\"\n".to_owned();
    for (i, strokes) in DRAWINGS.iter().enumerate() {
        let id = 101 + i;
        fs::write(out.join(format!("{id}.ico")), icon(strokes)).unwrap();
        res.push_str(&format!("{id} ICON \"{id}.ico\"\n"));
    }
    res.push_str(
        r#"
1 VERSIONINFO
 FILEVERSION 0,1,0,0
 PRODUCTVERSION 0,1,0,0
 FILEOS 0x40004
 FILETYPE 2
 BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "Rove Explorer commands\0"
   VALUE "ProductName", "Rove\0"
   VALUE "CompanyName", "Rove Contributors\0"
   VALUE "OriginalFilename", "RoveShell.dll\0"
   VALUE "FileVersion", "0.1.0\0"
   VALUE "ProductVersion", "0.1.0\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
 END
"#,
    );
    fs::write(out.join("shell.rc"), res).unwrap();
    assert!(
        Command::new(rc())
            .current_dir(&out)
            .args(["/nologo", "/fo", "shell.res", "shell.rc"])
            .status()
            .unwrap()
            .success(),
        "Resource compilation failed"
    );
    println!(
        "cargo:rustc-link-arg-cdylib={}",
        out.join("shell.res").display()
    );
}
