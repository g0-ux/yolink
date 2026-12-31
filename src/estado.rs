// Estado compartido entre el motor de Yolink y la ventana.
// La ventana solo lee de aca; el motor (anfitrion o cliente) lo va actualizando.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Instant;

static CONECTADO: AtomicBool = AtomicBool::new(false);
static PING_MS: AtomicU32 = AtomicU32::new(0);
static PORTAPAPELES: AtomicBool = AtomicBool::new(true);
static TRAY: AtomicBool = AtomicBool::new(false);
static REVISANDO_VISTA: AtomicBool = AtomicBool::new(false);

// Cuando salio el ultimo ping de esta compu, para medir cuanto tarda la vuelta.
static PING_ENVIADO: Mutex<Option<Instant>> = Mutex::new(None);

// Texto para mostrar en la ventana.
static MODO: Mutex<String> = Mutex::new(String::new());
static LOCAL: Mutex<String> = Mutex::new(String::new());
static REMOTO: Mutex<String> = Mutex::new(String::new());
static AVISO: Mutex<String> = Mutex::new(String::new());

pub fn iniciar(modo: &str, ip_local: Option<&str>, portapapeles: bool) {
    if let Ok(mut m) = MODO.lock() {
        *m = modo.to_string();
    }
    if let Ok(mut l) = LOCAL.lock() {
        *l = ip_local.unwrap_or("").to_string();
    }
    PORTAPAPELES.store(portapapeles, Ordering::Relaxed);
}

pub fn modo() -> String {
    MODO.lock().map(|m| m.clone()).unwrap_or_default()
}

pub fn ip_local() -> String {
    LOCAL.lock().map(|l| l.clone()).unwrap_or_default()
}

pub fn conectado(remoto: &str) {
    if let Ok(mut r) = REMOTO.lock() {
        *r = remoto.to_string();
    }
    PING_MS.store(0, Ordering::Relaxed);
    CONECTADO.store(true, Ordering::Relaxed);
}

pub fn desconectado() {
    CONECTADO.store(false, Ordering::Relaxed);
    PING_MS.store(0, Ordering::Relaxed);
    if let Ok(mut r) = REMOTO.lock() {
        r.clear();
    }
    if let Ok(mut p) = PING_ENVIADO.lock() {
        *p = None;
    }
}

pub fn esta_conectado() -> bool {
    CONECTADO.load(Ordering::Relaxed)
}

pub fn remoto() -> String {
    REMOTO.lock().map(|r| r.clone()).unwrap_or_default()
}

pub fn ping_actual() -> u32 {
    PING_MS.load(Ordering::Relaxed)
}

// Se llama justo despues de mandar un PING.
pub fn ping_enviado() {
    if let Ok(mut p) = PING_ENVIADO.lock() {
        *p = Some(Instant::now());
    }
}

// Se llama al recibir el PONG que contesta a ese PING.
pub fn ping_recibido() {
    let Ok(mut p) = PING_ENVIADO.lock() else {
        return;
    };
    if let Some(inicio) = p.take() {
        let ms = inicio.elapsed().as_millis().min(u32::MAX as u128) as u32;
        PING_MS.store(ms.max(1), Ordering::Relaxed);
    }
}

pub fn portapapeles() -> bool {
    PORTAPAPELES.load(Ordering::Relaxed)
}

pub fn configurar_portapapeles(activo: bool) {
    PORTAPAPELES.store(activo, Ordering::Relaxed);
}

pub fn marcar_tray(activo: bool) {
    TRAY.store(activo, Ordering::Relaxed);
}

pub fn hay_tray() -> bool {
    TRAY.load(Ordering::Relaxed)
}

pub fn aviso_actualizacion() -> String {
    AVISO.lock().map(|a| a.clone()).unwrap_or_default()
}

pub fn poner_aviso_actualizacion(texto: &str) {
    if let Ok(mut a) = AVISO.lock() {
        *a = texto.to_string();
    }
}

// Para que la ventana sepa si el boton tiene que mostrar "Buscando...".
pub fn marcar_revisando(activo: bool) {
    REVISANDO_VISTA.store(activo, Ordering::Relaxed);
}

pub fn revisando() -> bool {
    REVISANDO_VISTA.load(Ordering::Relaxed)
}
