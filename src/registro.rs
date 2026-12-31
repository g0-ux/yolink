// Mensajes de Yolink: salen por pantalla si hay ventana, y ademas se guardan
// en yolink.log (al lado del .exe) para poder ver que paso cuando corre oculto.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static ARCHIVO: Mutex<Option<PathBuf>> = Mutex::new(None);
// Si esta apagado (logs = no, lo normal), los mensajes solo salen por pantalla.
static ACTIVO: AtomicBool = AtomicBool::new(false);

// Tamanio a partir del cual se vacia el log al arrancar.
const MAX_BYTES: u64 = 1_000_000;

// Escribe una linea en pantalla y en el log.
// A la pantalla se escribe sin romper nada si la consola ya no esta (modo
// segundo plano cuando se abrio desde cmd: ahi se suelta la consola y escribir
// con println! haria caer el programa).
pub fn escribir(texto: String) {
    let mut salida = std::io::stdout();
    let _ = writeln!(salida, "{}", texto);
    let _ = salida.flush();
    if !ACTIVO.load(Ordering::Relaxed) {
        return;
    }
    let Ok(guardado) = ARCHIVO.lock() else {
        return;
    };
    let Some(ruta) = guardado.as_ref() else {
        return;
    };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(ruta) {
        let _ = writeln!(f, "{}", texto);
        // Si el log crecio mucho durante la ejecucion, se vacia para que no
        // crezca sin fin.
        if let Ok(meta) = f.metadata() {
            if meta.len() > MAX_BYTES * 2 {
                drop(f);
                let _ = std::fs::write(ruta, "");
            }
        }
    }
}

// Ruta del log: junto al .exe; si no esta, en la carpeta actual.
pub fn ruta() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("yolink.log");
        }
    }
    PathBuf::from("yolink.log")
}

// Prende o apaga el log segun "logs" de yolink.txt.
pub fn configurar(logs: bool) {
    ACTIVO.store(logs, Ordering::Relaxed);
    if logs {
        iniciar();
    }
}

pub fn habilitado() -> bool {
    ACTIVO.load(Ordering::Relaxed)
}

// Prepara el log: si se hizo muy grande, se vacia para que no crezca sin fin.
pub fn iniciar() {
    let ruta = ruta();
    if let Ok(meta) = std::fs::metadata(&ruta) {
        if meta.len() > MAX_BYTES {
            let _ = std::fs::write(&ruta, "");
        }
    }
    if let Ok(mut g) = ARCHIVO.lock() {
        *g = Some(ruta);
    }
}

#[macro_export]
macro_rules! decir {
    ($($arg:tt)*) => {{
        $crate::registro::escribir(format!($($arg)*));
    }};
}
