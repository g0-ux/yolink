// Yolink: usar el mouse y el teclado de dos compus como si fueran una sola.
// Uso:
//   yolink anfitrion   (la compu que tiene el puntero y el teclado)
//   yolink cliente     (la otra compu, la que recibe el puntero)
// Sin argumentos usa el "modo" de yolink.txt: asi se abre con doble clic,
// sin ventana negra, con un icono en la bandeja para cerrarlo.

mod actualizar;
mod bandeja;
mod cliente;
mod config;
mod diagnostico;
mod estado;
mod host;
mod interfaz;
mod keys;
mod logica;
mod portapapeles;
mod protocolo;
mod red;
mod registro;
mod sha256;

use std::env;
use std::process::ExitCode;

// Con el escalado de pantalla de Windows (125%, 150%) hay que avisar que use
// los pixeles reales; si no, el tamano de pantalla y el cursor no coinciden.
#[cfg(windows)]
fn usar_pixeles_reales() {
    #[link(name = "user32")]
    extern "system" {
        fn SetProcessDPIAware() -> i32;
    }
    unsafe {
        let _ = SetProcessDPIAware();
    }
}

#[cfg(not(windows))]
fn usar_pixeles_reales() {}

// Windows despierta los tiempos de espera cada ~15 ms salvo que se le pida
// reloj fino. Sin esto, los envios podian atrasarse hasta 15 ms.
#[cfg(windows)]
fn reloj_fino() {
    #[link(name = "winmm")]
    extern "system" {
        fn timeBeginPeriod(uPeriod: u32) -> u32;
    }
    unsafe {
        timeBeginPeriod(1);
    }
}

#[cfg(not(windows))]
fn reloj_fino() {}

// Modo segundo plano: saca la ventana negra de en medio.
// Nos despegamos de la consola del todo: si era solo nuestra (doble clic en el
// .exe), Windows cierra la ventana enseguida; si era la de cmd, cmd queda libre
// y la ventana de cmd sigue siendo del usuario.
#[cfg(windows)]
fn sacar_consola() {
    #[link(name = "kernel32")]
    extern "system" {
        fn FreeConsole() -> i32;
        fn GetConsoleWindow() -> isize;
    }
    #[link(name = "user32")]
    extern "system" {
        fn ShowWindow(hwnd: isize, mostrar: i32) -> i32;
    }
    unsafe {
        let _ = FreeConsole();
        // Por si quedo alguna ventana colgada de la consola: ocultarla.
        let hwnd = GetConsoleWindow();
        if hwnd != 0 {
            ShowWindow(hwnd, 0);
        }
    }
}

#[cfg(not(windows))]
fn sacar_consola() {}

fn ayuda() {
    crate::decir!("Yolink: usar el mouse y el teclado de dos compus como si fueran una sola.");
    crate::decir!("");
    crate::decir!("  yolink anfitrion   en la compu que tiene el teclado y el puntero");
    crate::decir!("  yolink cliente     en la otra compu");
    crate::decir!("  yolink diagnostico prueba el mouse en esta compu (para ver si algo falla)");
    crate::decir!("");
    crate::decir!("sin argumentos usa el modo de yolink.txt (anfitrion o cliente).");
    crate::decir!("Ctrl+Alt+P suelta el puntero y lo trae de vuelta.");
    crate::decir!("para cerrarlo: clic derecho en el icono de la bandeja > Salir.");
    crate::decir!("version {}", actualizar::version_actual());
}

// Si corre en segundo plano no hay consola: un error grave se muestra en un
// cartelito para que no desaparezca sin decir nada.
#[cfg(windows)]
fn mostrar_error(texto: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: isize, texto: *const u16, titulo: *const u16, tipo: u32) -> i32;
    }
    let t: Vec<u16> = texto.encode_utf16().chain(std::iter::once(0)).collect();
    let titulo: Vec<u16> = "Yolink".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = MessageBoxW(0, t.as_ptr(), titulo.as_ptr(), 0x10 | 0x40000);
    }
}

#[cfg(not(windows))]
fn mostrar_error(texto: &str) {
    crate::decir!("error: {}", texto);
}

fn correr_modo(modo: &str, cfg: config::Config) -> Result<(), String> {
    let segundo_plano = cfg.segundo_plano;
    registro::configurar(cfg.logs);
    // La IP local se saca sola para mostrarla (en los dos modos).
    let ip = red::ip_local();
    estado::iniciar(modo, ip.as_deref(), cfg.portapapeles);
    interfaz::iniciar(cfg.segundo_plano);
    bandeja::configurar_actualizacion(&cfg.actualizar_url);
    if cfg.segundo_plano {
        sacar_consola();
        bandeja::iniciar(modo, ip.as_deref());
    }
    if cfg.actualizar {
        // Buscar version nueva sin frenar el arranque.
        let url = cfg.actualizar_url.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            actualizar::revisar(&url, false);
        });
    }
    let resultado = if modo == "anfitrion" {
        host::correr(cfg)
    } else {
        cliente::correr(cfg)
    };
    if let Err(ref e) = resultado {
        if segundo_plano {
            mostrar_error(e);
        }
    }
    resultado
}

// Si esta copia todavia se llama puente.exe (viene de la 0.5.0), se renombra
// sola a yolink.exe y vuelve a arrancar ya con el nombre nuevo. Si no se puede,
// arranca igual como puente.exe con --sin-renombre para no quedar en un ciclo.
#[cfg(windows)]
fn migrar_nombre_exe() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let nombre = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if nombre != "puente.exe" {
        return false;
    }
    let Some(dir) = exe.parent() else {
        return false;
    };
    let nuevo = dir.join("yolink.exe");
    if nuevo.exists() {
        return false;
    }
    let bat = dir.join("yolink.renombrar.bat");
    let guion = "@echo off\r\ncd /d \"%~dp0\"\r\nset n=0\r\n:esperar\r\nmove /y \"puente.exe\" \"yolink.exe\" >nul 2>nul\r\nif not exist \"puente.exe\" goto abrir\r\nset /a n+=1\r\nif %n% geq 60 goto abrir\r\nping -n 2 127.0.0.1 >nul\r\ngoto esperar\r\n:abrir\r\nif exist \"yolink.exe\" (start \"\" \"yolink.exe\") else (start \"\" \"puente.exe\" --sin-renombre)\r\n(goto) 2>nul & del \"%~f0\"\r\n";
    if std::fs::write(&bat, guion).is_err() {
        return false;
    }
    use std::os::windows::process::CommandExt;
    let mut cmd = std::process::Command::new("cmd.exe");
    cmd.arg("/C").arg(&bat);
    cmd.current_dir(dir);
    cmd.creation_flags(0x08000000);
    if cmd.spawn().is_ok() {
        return true;
    }
    let _ = std::fs::remove_file(&bat);
    false
}

#[cfg(not(windows))]
fn migrar_nombre_exe() -> bool {
    false
}

fn main() -> ExitCode {
    let argumentos: Vec<String> = env::args().skip(1).collect();
    let sin_renombre = argumentos.iter().any(|a| a == "--sin-renombre");
    let arg = argumentos
        .iter()
        .find(|a| !a.starts_with("--"))
        .cloned()
        .unwrap_or_default()
        .to_lowercase();
    if !sin_renombre && arg.is_empty() && migrar_nombre_exe() {
        return ExitCode::SUCCESS;
    }
    usar_pixeles_reales();
    reloj_fino();
    actualizar::aplicar_pendiente();

    let resultado = match arg.as_str() {
        "diagnostico" | "diagnóstico" | "diag" => {
            diagnostico::correr();
            Ok(())
        }
        "anfitrion" | "anfitrión" | "host" => {
            correr_modo("anfitrion", config::Config::cargar())
        }
        "cliente" | "client" => correr_modo("cliente", config::Config::cargar()),
        "" => {
            // Doble clic: el modo sale de yolink.txt.
            let cfg = config::Config::cargar();
            match cfg.modo.as_str() {
                "anfitrion" | "anfitrión" | "host" => correr_modo("anfitrion", cfg),
                "cliente" | "client" => correr_modo("cliente", cfg),
                _ => {
                    ayuda();
                    Ok(())
                }
            }
        }
        _ => {
            ayuda();
            Ok(())
        }
    };

    match resultado {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            crate::decir!("error: {}", e);
            ExitCode::FAILURE
        }
    }
}
