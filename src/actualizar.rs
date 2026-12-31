// Actualizacion automatica: mira un version.txt en una direccion fija de
// GitHub, y si hay una version nueva baja el .exe, lo verifica (sha256) y lo
// deja listo para reemplazar al actual la proxima vez que se abra Yolink.
//
// version.txt (en la raiz del repo):
//   version=0.6.0
//   url=https://github.com/<usuario>/<repo>/releases/download/v0.6.0/yolink.exe
//   sha256=<64 hex>

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

pub fn version_actual() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn dir_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.parent().map(|p| p.to_path_buf())
}

struct Info {
    version: String,
    url: String,
    sha256: String,
}

fn parsear(texto: &str) -> Option<Info> {
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let mut version = String::new();
    let mut url = String::new();
    let mut sha256 = String::new();
    for linea in texto.lines() {
        let linea = linea.trim();
        let Some((clave, valor)) = linea.split_once('=') else {
            continue;
        };
        let valor = valor.trim();
        match clave.trim().to_lowercase().as_str() {
            "version" => version = valor.to_string(),
            "url" => url = valor.to_string(),
            "sha256" => sha256 = valor.to_lowercase(),
            _ => {}
        }
    }
    if version.is_empty() || url.is_empty() || sha256.is_empty() {
        return None;
    }
    // La version son numeros separados por puntos (se acepta una v adelante).
    let v = version.trim_start_matches('v');
    if v.is_empty()
        || v.len() > 32
        || !v.chars().all(|c| c.is_ascii_digit() || c == '.')
        || v.split('.').any(|p| p.is_empty())
    {
        return None;
    }
    if !crate::config::url_segura(&url) {
        return None;
    }
    // El sha256 tiene que ser exactamente 64 caracteres hexadecimales.
    if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some(Info {
        version,
        url,
        sha256,
    })
}

// true si "nueva" es mas nueva que "actual". Compara numeros separados por punto.
pub fn es_mas_nueva(nueva: &str, actual: &str) -> bool {
    let a: Vec<u64> = nueva
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect();
    let b: Vec<u64> = actual
        .trim_start_matches('v')
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect();
    for i in 0..a.len().max(b.len()) {
        let x = *a.get(i).unwrap_or(&0);
        let y = *b.get(i).unwrap_or(&0);
        if x != y {
            return x > y;
        }
    }
    false
}

#[cfg(windows)]
fn ocultar(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
}

#[cfg(not(windows))]
fn ocultar(_cmd: &mut Command) {}

// Trae el contenido de una direccion con el curl.exe que ya trae Windows.
fn bajar_a_texto(url: &str) -> Result<String, String> {
    if !crate::config::url_segura(url) {
        return Err("direccion no permitida".to_string());
    }
    let mut cmd = Command::new("curl.exe");
    cmd.args(["-fsSL", "--max-time", "15", "--connect-timeout", "10", "--max-filesize", "1048576", url]);
    ocultar(&mut cmd);
    let salida = cmd.output().map_err(|e| format!("no se pudo ejecutar curl: {}", e))?;
    if !salida.status.success() {
        return Err(format!("respuesta con error ({})", salida.status.code().unwrap_or(-1)));
    }
    Ok(String::from_utf8_lossy(&salida.stdout).to_string())
}

fn bajar_a_archivo(url: &str, destino: &std::path::Path) -> Result<(), String> {
    if !crate::config::url_segura(url) {
        return Err("direccion no permitida".to_string());
    }
    let mut cmd = Command::new("curl.exe");
    cmd.args(["-fsSL", "--max-time", "900", "--connect-timeout", "15", "--max-filesize", "104857600", "-o"]);
    cmd.arg(destino);
    cmd.arg(url);
    ocultar(&mut cmd);
    let salida = cmd.output().map_err(|e| format!("no se pudo ejecutar curl: {}", e))?;
    if !salida.status.success() {
        return Err(format!("respuesta con error ({})", salida.status.code().unwrap_or(-1)));
    }
    Ok(())
}

// Si por algun motivo quedo un yolink.new.exe sin instalar (se corto el
// reinicio), se pone en lugar del .exe actual y se usa en la proxima apertura.
pub fn aplicar_pendiente() {
    let Some(dir) = dir_exe() else {
        return;
    };
    let viejo = dir.join("yolink.viejo.exe");
    let _ = std::fs::remove_file(&viejo);
    let nuevo = dir.join("yolink.new.exe");
    if !nuevo.exists() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if std::fs::rename(&exe, &viejo).is_err() {
        return;
    }
    if std::fs::rename(&nuevo, &exe).is_err() {
        let _ = std::fs::rename(&viejo, &exe);
        return;
    }
    // `viejo` queda en uso hasta que este proceso termine; se borra en la
    // proxima apertura.
    crate::decir!("version nueva instalada; se usa la proxima vez que abras Yolink");
}

// Lanza un cmd oculto que espera a que este proceso termine, borra el exe
// viejo y el log, pone el nuevo en su lugar y vuelve a abrir Yolink.
// yolink.txt no se toca nunca: los ajustes quedan como estaban.
#[cfg(windows)]
fn lanzar_cambiador(dir: &std::path::Path, nombre: &str) -> Result<(), String> {
    let bat = dir.join("yolink.actualizar.bat");
    let guion = format!(
        "@echo off\r\ncd /d \"%~dp0\"\r\nset n=0\r\n:borrar\r\ndel /f /q \"{nombre}\" >nul 2>nul\r\nif not exist \"{nombre}\" goto listo\r\nset /a n+=1\r\nif %n% geq 40 goto listo\r\nping -n 2 127.0.0.1 >nul\r\ngoto borrar\r\n:listo\r\nmove /y \"yolink.new.exe\" \"{nombre}\" >nul 2>nul\r\ndel /f /q \"yolink.log\" >nul 2>nul\r\ndel /f /q \"yolink.new.exe.tmp\" >nul 2>nul\r\ndel /f /q \"yolink.viejo.exe\" >nul 2>nul\r\ndel /f /q \"puente.new.exe\" >nul 2>nul\r\ndel /f /q \"puente.new.exe.tmp\" >nul 2>nul\r\ndel /f /q \"puente.viejo.exe\" >nul 2>nul\r\nstart \"\" \"{nombre}\"\r\n(goto) 2>nul & del \"%~f0\"\r\n"
    );
    std::fs::write(&bat, guion).map_err(|e| format!("no se pudo escribir el guion: {}", e))?;
    let mut cmd = Command::new("cmd.exe");
    cmd.arg("/C").arg(&bat);
    cmd.current_dir(dir);
    ocultar(&mut cmd);
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("no se pudo lanzar el reinicio: {}", e))
}

#[cfg(not(windows))]
fn lanzar_cambiador(_dir: &std::path::Path, _nombre: &str) -> Result<(), String> {
    Err("solo en Windows".to_string())
}

// Prepara el cambio de version: el que esta corriendo se cierra y otro cmd
// borra lo viejo, pone el nuevo y lo vuelve a abrir.
fn instalar_y_reiniciar() -> Result<(), String> {
    let Some(dir) = dir_exe() else {
        return Err("no se encontro la carpeta de Yolink".to_string());
    };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let nombre = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "no se encontro el nombre del .exe".to_string())?;
    lanzar_cambiador(&dir, &nombre)
}

// Evita que el chequeo automatico y el boton "Buscar actualizacion" corran a
// la vez (dos descargas al mismo archivo y dos reinicios).
static REVISANDO: AtomicBool = AtomicBool::new(false);

struct GuardiaRevision;

impl Drop for GuardiaRevision {
    fn drop(&mut self) {
        REVISANDO.store(false, Ordering::Relaxed);
        crate::estado::marcar_revisando(false);
    }
}

// Mira si hay version nueva y la baja. Si `manual` es true, avisa el resultado
// siempre; si es el chequeo automatico del arranque, solo avisa si encontro algo.
pub fn revisar(url_version: &str, manual: bool) {
    if REVISANDO
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let _guardia = GuardiaRevision;
    crate::estado::marcar_revisando(true);
    crate::estado::poner_aviso_actualizacion("");
    if let Some(dir) = dir_exe() {
        let _ = std::fs::remove_file(dir.join("yolink.new.exe.tmp"));
    }
    if !crate::config::url_segura(url_version) {
        crate::decir!("la direccion de actualizacion no es valida");
        crate::estado::poner_aviso_actualizacion("La direccion de actualizacion no es valida.");
        if manual {
            crate::bandeja::avisar("Yolink", "La direccion de actualizacion no es valida.");
        }
        return;
    }
    let texto = match bajar_a_texto(url_version) {
        Ok(t) => t,
        Err(e) => {
            crate::decir!("no se pudo comprobar la actualizacion: {}", e);
            crate::estado::poner_aviso_actualizacion("No se pudo comprobar si hay version nueva.");
            if manual {
                crate::bandeja::avisar("Yolink", "No se pudo comprobar si hay version nueva.");
            }
            return;
        }
    };
    let Some(info) = parsear(&texto) else {
        crate::decir!("el archivo de version no tiene el formato esperado");
        crate::estado::poner_aviso_actualizacion("El archivo de version no se entiende.");
        if manual {
            crate::bandeja::avisar("Yolink", "El archivo de version no se entiende.");
        }
        return;
    };
    let actual = version_actual();
    if !es_mas_nueva(&info.version, actual) {
        crate::decir!("Yolink esta al dia (version {})", actual);
        crate::estado::poner_aviso_actualizacion(&format!("Ya tenes la ultima version ({}).", actual));
        if manual {
            crate::bandeja::avisar("Yolink", &format!("Ya tenes la ultima version ({}).", actual));
        }
        return;
    }

    let Some(dir) = dir_exe() else {
        return;
    };
    let tmp = dir.join("yolink.new.exe.tmp");
    let destino = dir.join("yolink.new.exe");
    crate::decir!("hay version nueva {} (tenes {}), bajando...", info.version, actual);
    crate::estado::poner_aviso_actualizacion(&format!("Bajando la version {}...", info.version));
    if manual {
        crate::bandeja::avisar("Yolink", &format!("Bajando la version {}...", info.version));
    }
    if let Err(e) = bajar_a_archivo(&info.url, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        crate::decir!("no se pudo bajar la version nueva: {}", e);
        crate::estado::poner_aviso_actualizacion("No se pudo bajar la version nueva.");
        if manual {
            crate::bandeja::avisar("Yolink", "No se pudo bajar la version nueva.");
        }
        return;
    }
    let Ok(bytes) = std::fs::read(&tmp) else {
        let _ = std::fs::remove_file(&tmp);
        crate::decir!("no se pudo leer la version bajada");
        crate::estado::poner_aviso_actualizacion("No se pudo leer la version bajada.");
        if manual {
            crate::bandeja::avisar("Yolink", "No se pudo leer la version bajada.");
        }
        return;
    };
    let calculado = crate::sha256::hex(&crate::sha256::hash(&bytes));
    if calculado != info.sha256 {
        let _ = std::fs::remove_file(&tmp);
        crate::decir!("la version bajada no coincide con la esperada; se descarta");
        crate::estado::poner_aviso_actualizacion("La actualizacion vino danada y se descarto.");
        if manual {
            crate::bandeja::avisar("Yolink", "La actualizacion vino danada y se descarto.");
        }
        return;
    }
    // En Windows rename falla si el destino ya existe (por ejemplo un
    // yolink.new.exe de un intento anterior): se borra primero.
    let _ = std::fs::remove_file(&destino);
    if std::fs::rename(&tmp, &destino).is_err() {
        let _ = std::fs::remove_file(&tmp);
        crate::decir!("no se pudo guardar la version nueva en la carpeta");
        crate::estado::poner_aviso_actualizacion("No se pudo guardar la version nueva.");
        if manual {
            crate::bandeja::avisar("Yolink", "No se pudo guardar la version nueva.");
        }
        return;
    }
    crate::decir!("version {} lista: instalando y reiniciando", info.version);
    crate::estado::poner_aviso_actualizacion(&format!("Instalando la version {}...", info.version));
    crate::bandeja::avisar(
        "Yolink",
        &format!("Actualizando a la version {}. Yolink se reinicia solo.", info.version),
    );
    match instalar_y_reiniciar() {
        Ok(()) => {
            // Dejar que se vea el aviso y cerrar este proceso.
            std::thread::sleep(std::time::Duration::from_millis(1200));
            crate::bandeja::salir();
            std::process::exit(0);
        }
        Err(e) => {
            crate::decir!("no se pudo reiniciar solo: {}; la nueva se instala al volver a abrir", e);
            crate::bandeja::avisar(
                "Yolink",
                &format!("Version {} lista. Se instala al volver a abrir Yolink.", info.version),
            );
        }
    }
}
