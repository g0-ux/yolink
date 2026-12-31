// Mete el icono y los datos de Yolink dentro del .exe de Windows.
// En Linux/macOS cruzado usa llvm-windres o mingw-windres; en Windows con
// MSVC prueba windres y si no rc.exe (el que viene con Visual Studio).

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=recursos/icono.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let raiz = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let ico = raiz.join("recursos").join("icono.ico");
    let ico_rc = ico.to_string_lossy().replace('\\', "\\\\");

    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let partes: Vec<u32> = version
        .split('.')
        .map(|p| p.parse::<u32>().unwrap_or(0))
        .collect();
    let v = [
        *partes.first().unwrap_or(&0),
        *partes.get(1).unwrap_or(&0),
        *partes.get(2).unwrap_or(&0),
        0,
    ];
    let ver = format!("{}.{}.{}", v[0], v[1], v[2]);

    let rc = format!(
        "1 ICON \"{}\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {},{},{},{}\n\
         PRODUCTVERSION {},{},{},{}\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         BEGIN\n\
         BLOCK \"StringFileInfo\"\n\
         BEGIN\n\
         BLOCK \"040904B0\"\n\
         BEGIN\n\
         VALUE \"FileDescription\", \"Yolink\"\n\
         VALUE \"ProductName\", \"Yolink\"\n\
         VALUE \"FileVersion\", \"{}\"\n\
         VALUE \"ProductVersion\", \"{}\"\n\
         VALUE \"OriginalFilename\", \"yolink.exe\"\n\
         END\n\
         END\n\
         BLOCK \"VarFileInfo\"\n\
         BEGIN\n\
         VALUE \"Translation\", 0x409, 1200\n\
         END\n\
         END\n",
        ico_rc, v[0], v[1], v[2], v[3], v[0], v[1], v[2], v[3], ver, ver
    );
    let rc_path = out.join("yolink.rc");
    if fs::write(&rc_path, rc).is_err() {
        println!("cargo:warning=no se pudo escribir el recurso de Yolink");
        return;
    }

    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let prefijo = if arch == "x86_64" {
        "x86_64-w64-mingw32-windres"
    } else {
        "i686-w64-mingw32-windres"
    };
    let mut candidatos: Vec<String> = Vec::new();
    if let Ok(w) = env::var("WINDRES") {
        if !w.trim().is_empty() {
            candidatos.push(w);
        }
    }
    candidatos.push(prefijo.to_string());
    candidatos.push("llvm-windres".to_string());
    candidatos.push("windres".to_string());

    let obj = out.join("yolink_res.o");
    for w in &candidatos {
        let _ = fs::remove_file(&obj);
        let ok = Command::new(w)
            .arg(&rc_path)
            .arg("-O")
            .arg("coff")
            .arg("-o")
            .arg(&obj)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok && obj.exists() {
            println!("cargo:rustc-link-arg={}", obj.display());
            return;
        }
    }

    // Windows con MSVC: rc.exe deja un .res que link.exe acepta tal cual.
    let res = out.join("yolink_res.res");
    let _ = fs::remove_file(&res);
    let ok = Command::new("rc.exe")
        .arg("/nologo")
        .arg("/fo")
        .arg(&res)
        .arg(&rc_path)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok && res.exists() {
        println!("cargo:rustc-link-arg={}", res.display());
        return;
    }
    println!("cargo:warning=no se encontro windres ni rc.exe; el .exe queda sin icono");
}
