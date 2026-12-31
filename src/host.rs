// Anfitrion: es la compu donde esta el puntero al empezar.
//
// El gancho del mouse SOLO copia eventos a una cola y vuelve enseguida.
// Todo el trabajo (mover el cursor, mandar por la red) lo hace otro hilo.
// Los movimientos se juntan y se mandan cada pocos milisegundos, asi no se
// satura la red y el puntero no se atrasa.
//
// El cursor solo se recentra cuando se aleja mucho del centro de la pantalla,
// asi se evitan miles de movimientos inyectados por segundo.

use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use enigo::{Coordinate, Enigo, Mouse, Settings};
use rdev::{Button as RBoton, Event, EventType};

use crate::config::{Borde, Config};
use crate::keys;
use crate::logica::{avanzar_virtual, para_mover, Avance};
use crate::portapapeles;
use crate::protocolo::{self, BOTON, ESTADO, IMAGEN, MOVER, PING, PONG, PORTAPAPELES, RUEDA, TAMANO, TECLA, TRANSFER_DATOS, TRANSFER_FIN, TRANSFER_INICIO, VOLVER};
use crate::red;

// Distancia al centro a la que se recentra el cursor (en pixeles).
pub const UMBRAL_RECENTRADO: i32 = 90;

enum Entrada {
    Evento(Event),
    Volver(u64),
    TeclaRemota(u64, u8, bool),
    TeclaHost(u8, bool),
    Tamano(u64, i32, i32),
    Latido(u64),
    Cortar(u64),
    ResponderPing(u64),
    Portapapeles(portapapeles::Item), // copiado en esta compu (anfitrion)
}

struct Estado {
    capturado: bool,
    ancho: i32,
    alto: i32,
    centro_x: i32,
    centro_y: i32,
    ref_x: i32, // ultima posicion conocida del cursor
    ref_y: i32,
    esperando_eco: bool, // recien recentrado: ignorar eventos viejos de la cola
    limite_eco: Instant,
    borde: Borde,
    entrada_cliente: Borde, // borde de la pantalla del cliente por donde entra
    tamano_cliente: Option<(i32, i32)>,
    virtual_listo: bool,
    vx: i32, // cursor virtual dentro de la pantalla del cliente
    vy: i32,
    pide_volver: bool,
    ctrl: bool,
    alt: bool,
    altgr: bool,
    rebote_hasta: Instant, // ignora movimientos viejos en el borde al recien soltar
    acum_x: i32,
    acum_y: i32,
    ultimo_envio: Instant,
}

impl Estado {
    fn en_borde(&self, x: i32, y: i32) -> bool {
        match self.borde {
            Borde::Derecha => x >= self.ancho - 1,
            Borde::Izquierda => x <= 0,
            Borde::Arriba => y <= 0,
            Borde::Abajo => y >= self.alto - 1,
        }
    }

    // Pone el cursor en el centro y guarda donde quedo de verdad (puede diferir 1 px).
    // Despues de recentrar hay eventos viejos en la cola con coordenadas de antes
    // del salto: se ignoran hasta ver el eco del recentrado o que pase el limite.
    fn centrar(&mut self, enigo: &mut Enigo) {
        let (cx, cy) = (self.centro_x, self.centro_y);
        let _ = enigo.move_mouse(cx, cy, Coordinate::Abs);
        match enigo.location() {
            Ok((x, y)) => {
                self.ref_x = x;
                self.ref_y = y;
            }
            Err(_) => {
                self.ref_x = cx;
                self.ref_y = cy;
            }
        }
        self.esperando_eco = true;
        self.limite_eco = Instant::now() + Duration::from_millis(50);
    }

    fn recentrar_si_lejos(&mut self, enigo: &mut Enigo) {
        let lejos_x = (self.ref_x - self.centro_x).abs() > UMBRAL_RECENTRADO;
        let lejos_y = (self.ref_y - self.centro_y).abs() > UMBRAL_RECENTRADO;
        if lejos_x || lejos_y {
            self.centrar(enigo);
        }
    }
}

// Manda la posicion absoluta del cursor virtual dentro de la pantalla del
// cliente, frenando en los bordes. Si empuja hacia afuera por el borde de
// entrada, marca pide_volver.
fn mandar_acumulado(estado: &mut Estado, stream: &mut TcpStream) -> bool {
    if estado.acum_x == 0 && estado.acum_y == 0 {
        return true;
    }
    let dx = estado.acum_x;
    let dy = estado.acum_y;
    estado.acum_x = 0;
    estado.acum_y = 0;
    let Some((w, h)) = estado.tamano_cliente else {
        // Todavia no llego el tamano de la pantalla del cliente: guardar el
        // movimiento para cuando llegue, no perderlo.
        estado.acum_x = dx;
        estado.acum_y = dy;
        return true;
    };
    if w <= 0 || h <= 0 || !estado.virtual_listo {
        estado.acum_x = dx;
        estado.acum_y = dy;
        return true;
    }
    match avanzar_virtual(estado.vx, estado.vy, dx, dy, w, h, estado.entrada_cliente) {
        Avance::Volver => {
            estado.ultimo_envio = Instant::now();
            estado.pide_volver = true;
            return true;
        }
        Avance::Quedar => return true,
        Avance::Mover(nx, ny) => {
            estado.vx = nx;
            estado.vy = ny;
        }
    }
    estado.ultimo_envio = Instant::now();
    let datos = protocolo::mover_bytes(para_mover(estado.vx), para_mover(estado.vy));
    match protocolo::enviar(stream, MOVER, &datos) {
        Ok(()) => true,
        Err(e) => {
            crate::decir!("no se pudo mandar el movimiento: {}", e);
            false
        }
    }
}

// Pone el cursor virtual en la entrada de la pantalla del cliente y manda la
// posicion, para que el cliente no tenga que adivinar por donde entra.
fn inicio_cliente(estado: &mut Estado, stream: &mut TcpStream) {
    let Some((w, h)) = estado.tamano_cliente else {
        return;
    };
    if w <= 0 || h <= 0 {
        return;
    }
    (estado.vx, estado.vy) = match estado.entrada_cliente {
        Borde::Izquierda => (0, h / 2),
        Borde::Derecha => (w - 1, h / 2),
        Borde::Arriba => (w / 2, 0),
        Borde::Abajo => (w / 2, h - 1),
    };
    estado.virtual_listo = true;
    let datos = protocolo::mover_bytes(para_mover(estado.vx), para_mover(estado.vy));
    let _ = protocolo::enviar(stream, MOVER, &datos);
}

// Manda lo juntado y, si corresponde, trae el puntero de vuelta.
fn atender(
    estado: &mut Estado,
    enigo: &mut Enigo,
    stream: &mut TcpStream,
    capturado: &AtomicBool,
    enviadas: &mut HashSet<u8>,
    botones_enviadas: &mut HashSet<u8>,
) -> bool {
    if !mandar_acumulado(estado, stream) {
        return false;
    }
    if estado.pide_volver {
        estado.pide_volver = false;
        soltar(estado, enigo, stream, capturado, enviadas, botones_enviadas);
    }
    true
}

// Suelta las teclas y los botones que quedaron apretados en la otra compu.
fn soltar_enviadas(
    estado: &mut Estado,
    stream: &mut TcpStream,
    enviadas: &mut HashSet<u8>,
    botones_enviadas: &mut HashSet<u8>,
) {
    for codigo in enviadas.drain() {
        let _ = protocolo::enviar(stream, TECLA, &[codigo, 0]);
    }
    for boton in botones_enviadas.drain() {
        let _ = protocolo::enviar(stream, BOTON, &[boton, 0]);
    }
    estado.acum_x = 0;
    estado.acum_y = 0;
}

fn soltar(
    estado: &mut Estado,
    enigo: &mut Enigo,
    stream: &mut TcpStream,
    capturado: &AtomicBool,
    enviadas: &mut HashSet<u8>,
    botones_enviadas: &mut HashSet<u8>,
) {
    if !estado.capturado {
        return;
    }
    estado.capturado = false;
    soltar_enviadas(estado, stream, enviadas, botones_enviadas);
    crate::decir!("puntero de vuelta en esta compu");
    capturado.store(false, Ordering::Relaxed);
    let _ = protocolo::enviar(stream, ESTADO, &[0]);
    estado.ctrl = false;
    estado.alt = false;
    estado.altgr = false;
    // Los movimientos que ya estaban en la cola (de antes de soltar) no tienen
    // que volver a capturar el puntero: se ignoran un momento.
    estado.rebote_hasta = Instant::now() + Duration::from_millis(30);
    // Dejar el puntero un poco adentro del borde, para poder volver a salir
    // sin recapturarlo sin querer.
    let mx = 40.min(estado.ancho / 4);
    let my = 40.min(estado.alto / 4);
    let (x, y) = match estado.borde {
        Borde::Derecha => (estado.ancho - 1 - mx, estado.centro_y),
        Borde::Izquierda => (mx, estado.centro_y),
        Borde::Arriba => (estado.centro_x, my),
        Borde::Abajo => (estado.centro_x, estado.alto - 1 - my),
    };
    let _ = enigo.move_mouse(x.max(0), y.max(0), Coordinate::Abs);
}

// Devuelve el receptor para que lo use la proxima conexion.
fn trabajar(
    rx: Receiver<Entrada>,
    mut enigo: Enigo,
    mut stream: TcpStream,
    config: Config,
    capturado: Arc<AtomicBool>,
    sesion_id: u64,
) -> Receiver<Entrada> {
    let (ancho, alto) = match enigo.main_display() {
        Ok(v) => v,
        Err(e) => {
            crate::decir!("no se encontro la pantalla: {:?}", e);
            return rx;
        }
    };
    let cada = config.cada();
    let entrada_cliente = match config.borde {
        Borde::Derecha => Borde::Izquierda,
        Borde::Izquierda => Borde::Derecha,
        Borde::Arriba => Borde::Abajo,
        Borde::Abajo => Borde::Arriba,
    };
    let mut e = Estado {
        capturado: false,
        ancho,
        alto,
        centro_x: ancho / 2,
        centro_y: alto / 2,
        ref_x: ancho / 2,
        ref_y: ancho / 2,
        esperando_eco: false,
        limite_eco: Instant::now(),
        borde: config.borde,
        entrada_cliente,
        tamano_cliente: None,
        virtual_listo: false,
        vx: 0,
        vy: 0,
        pide_volver: false,
        ctrl: false,
        alt: false,
        altgr: false,
        rebote_hasta: Instant::now(),
        acum_x: 0,
        acum_y: 0,
        ultimo_envio: Instant::now(),
    };
    // Teclas y botones que mandamos a la compu cliente y siguen apretados.
    let mut enviadas: HashSet<u8> = HashSet::new();
    let mut botones_enviadas: HashSet<u8> = HashSet::new();
    // Envio de archivos/carpetas en curso (se manda de a un pedazo por vuelta).
    let mut envio: Option<portapapeles::Envio> = None;
    // Copias de archivos que llegaron mientras el anterior viajaba: se empiezan
    // recien cuando el anterior manda su FIN, asi no se corta ninguno.
    let mut pendientes: VecDeque<(Vec<u8>, portapapeles::Envio)> = VecDeque::new();
    // Teclas que el cliente mando y estan inyectadas aca.
    let mut remotas: HashSet<u8> = HashSet::new();
    // Latido: cada 500 ms se pregunta al cliente si sigue vivo. Si no contesta
    // en 2,5 s, la conexion se murio en silencio (wifi, cable) y se corta.
    let mut ultimo_ping = Instant::now();
    let mut ultimo_latido = Instant::now();

    'sesion: loop {
        let recibido = rx.recv_timeout(cada);
        if ultimo_ping.elapsed() >= Duration::from_millis(500) {
            ultimo_ping = Instant::now();
            if protocolo::enviar(&mut stream, PING, &[]).is_err() {
                break 'sesion;
            }
            crate::estado::ping_enviado();
        }
        if ultimo_latido.elapsed() >= Duration::from_millis(2500) {
            crate::decir!("el cliente dejo de responder");
            break 'sesion;
        }
        // Si hay archivos viajando, mandar el pedazo siguiente.
        if let Some(envio_actual) = envio.as_mut() {
            match envio_actual.siguiente() {
                Some(datos) => {
                    if protocolo::enviar(&mut stream, TRANSFER_DATOS, &datos).is_err() {
                        break 'sesion;
                    }
                }
                None => {
                    let id = envio_actual.id();
                    if protocolo::enviar(&mut stream, TRANSFER_FIN, &id.to_le_bytes()).is_err() {
                        break 'sesion;
                    }
                    envio = None;
                    if let Some((inicio, nuevo)) = pendientes.pop_front() {
                        if protocolo::enviar(&mut stream, TRANSFER_INICIO, &inicio).is_err() {
                            break 'sesion;
                        }
                        envio = Some(nuevo);
                    }
                }
            }
        }
        let entrada = match recibido {
            Ok(v) => v,
            Err(RecvTimeoutError::Timeout) => {
                if !atender(&mut e, &mut enigo, &mut stream, &capturado, &mut enviadas, &mut botones_enviadas) {
                    break 'sesion;
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break 'sesion,
        };
        // Mensajes de una conexion vieja: se ignoran.
        match entrada {
            Entrada::Cortar(id) => {
                if id == sesion_id {
                    break 'sesion;
                }
                continue;
            }
            Entrada::Volver(id) => {
                if id == sesion_id {
                    soltar(&mut e, &mut enigo, &mut stream, &capturado, &mut enviadas, &mut botones_enviadas);
                }
                continue;
            }
            Entrada::Latido(id) => {
                if id == sesion_id {
                    ultimo_latido = Instant::now();
                }
                continue;
            }
            Entrada::ResponderPing(id) => {
                if id == sesion_id {
                    if protocolo::enviar(&mut stream, PONG, &[]).is_err() {
                        break 'sesion;
                    }
                }
                continue;
            }
            Entrada::Tamano(id, w, h) => {
                if id == sesion_id && (320..=32767).contains(&w) && (200..=32767).contains(&h) {
                    e.tamano_cliente = Some((w, h));
                    if e.capturado && e.virtual_listo {
                        // Si cambio el tamano de la pantalla del cliente, el
                        // cursor virtual no puede quedar afuera de ella; y hay
                        // que avisarle la posicion nueva al cliente.
                        let nx = e.vx.clamp(0, w - 1);
                        let ny = e.vy.clamp(0, h - 1);
                        if nx != e.vx || ny != e.vy {
                            e.vx = nx;
                            e.vy = ny;
                            let datos = protocolo::mover_bytes(
                                para_mover(e.vx),
                                para_mover(e.vy),
                            );
                            let _ = protocolo::enviar(&mut stream, MOVER, &datos);
                        }
                    }
                    if e.capturado && !e.virtual_listo {
                        inicio_cliente(&mut e, &mut stream);
                    }
                }
                continue;
            }
            Entrada::Portapapeles(item) => {
                match item {
                    portapapeles::Item::Texto(texto) => {
                        if protocolo::enviar(&mut stream, PORTAPAPELES, texto.as_bytes()).is_err() {
                            break 'sesion;
                        }
                    }
                    portapapeles::Item::Imagen(tipo, datos) => {
                        let mut cuerpo = Vec::with_capacity(1 + datos.len());
                        cuerpo.push(tipo);
                        cuerpo.extend_from_slice(&datos);
                        if protocolo::enviar(&mut stream, IMAGEN, &cuerpo).is_err() {
                            break 'sesion;
                        }
                    }
                    portapapeles::Item::Archivos(paths) => {
                        if let Some((inicio, nuevo)) = portapapeles::Envio::nuevo(&paths) {
                            if envio.is_none() {
                                if protocolo::enviar(&mut stream, TRANSFER_INICIO, &inicio).is_err() {
                                    break 'sesion;
                                }
                                envio = Some(nuevo);
                            } else {
                                pendientes.push_back((inicio, nuevo));
                            }
                        }
                    }
                }
                continue;
            }
            Entrada::TeclaRemota(id, codigo, abajo) => {
                if id != sesion_id {
                    continue;
                }
                if abajo {
                    remotas.insert(codigo);
                } else {
                    remotas.remove(&codigo);
                }
                // Teclas que llegan desde el teclado del cliente cuando el
                // puntero esta en esta compu.
                if !e.capturado {
                    keys::inyectar(&mut enigo, codigo, abajo);
                }
                continue;
            }
            Entrada::TeclaHost(codigo, abajo) => {
                if codigo == 43 || codigo == 104 {
                    e.ctrl = abajo;
                }
                if codigo == 44 {
                    e.alt = abajo;
                }
                if codigo == 45 {
                    e.altgr = abajo;
                }
                if !e.capturado {
                    continue;
                }
                // Ctrl+Alt+P suelta el puntero y lo trae de vuelta.
                // Con AltGr apretado no es el atajo (escribiendo simbolos).
                if codigo == 16 && e.ctrl && e.alt && !e.altgr {
                    if abajo {
                        soltar(&mut e, &mut enigo, &mut stream, &capturado, &mut enviadas, &mut botones_enviadas);
                    }
                    continue;
                }
                if !atender(&mut e, &mut enigo, &mut stream, &capturado, &mut enviadas, &mut botones_enviadas) {
                    break 'sesion;
                }
                if !e.capturado {
                    continue;
                }
                if abajo {
                    enviadas.insert(codigo);
                } else {
                    enviadas.remove(&codigo);
                }
                if protocolo::enviar(&mut stream, TECLA, &[codigo, if abajo { 1 } else { 0 }]).is_err() {
                    break 'sesion;
                }
            }
            Entrada::Evento(ev) => {
                match ev.event_type {
                    EventType::MouseMove { x, y } => {
                        let x = x as i32;
                        let y = y as i32;
                        if !e.capturado {
                            if Instant::now() < e.rebote_hasta {
                                continue;
                            }
                            if e.en_borde(x, y) {
                                e.capturado = true;
                                e.acum_x = 0;
                                e.acum_y = 0;
                                // Soltar las teclas que habia inyectado del cliente.
                                for codigo in remotas.drain() {
                                    keys::inyectar(&mut enigo, codigo, false);
                                }
                                e.centrar(&mut enigo);
                                e.pide_volver = false;
                                e.ctrl = false;
                                e.alt = false;
                                e.altgr = false;
                                e.virtual_listo = false;
                                botones_enviadas.clear();
                                capturado.store(true, Ordering::Relaxed);
                                let _ = protocolo::enviar(&mut stream, ESTADO, &[1]);
                                // El cursor virtual arranca en la entrada de la pantalla del cliente.
                                inicio_cliente(&mut e, &mut stream);
                                crate::decir!(
                                    "puntero capturado en ({},{}) de {}x{}: ahora mueve la otra compu",
                                    x, y, e.ancho, e.alto
                                );
                            }
                            continue;
                        }
                        // Si recien se centro el cursor, descartar los eventos
                        // que estaban en la cola desde antes del salto.
                        if e.esperando_eco {
                            let cerca = (x - e.ref_x).abs() <= 4 && (y - e.ref_y).abs() <= 4;
                            if cerca || Instant::now() >= e.limite_eco {
                                e.esperando_eco = false;
                                e.ref_x = x;
                                e.ref_y = y;
                            }
                            continue;
                        }
                        // Movimiento relativo real desde el ultimo evento.
                        let dx = x - e.ref_x;
                        let dy = y - e.ref_y;
                        e.ref_x = x;
                        e.ref_y = y;
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        e.acum_x = e.acum_x.saturating_add(dx);
                        e.acum_y = e.acum_y.saturating_add(dy);
                        e.recentrar_si_lejos(&mut enigo);
                        if e.ultimo_envio.elapsed() >= cada {
                            if !atender(&mut e, &mut enigo, &mut stream, &capturado, &mut enviadas, &mut botones_enviadas) {
                                break 'sesion;
                            }
                        }
                    }
                    EventType::ButtonPress(button) | EventType::ButtonRelease(button) => {
                        if !e.capturado {
                            continue;
                        }
                        if !atender(&mut e, &mut enigo, &mut stream, &capturado, &mut enviadas, &mut botones_enviadas) {
                            break 'sesion;
                        }
                        if !e.capturado {
                            continue;
                        }
                        let b = match button {
                            RBoton::Left => 0u8,
                            RBoton::Right => 1,
                            RBoton::Middle => 2,
                            RBoton::Unknown(1) => 3,
                            RBoton::Unknown(2) => 4,
                            _ => continue,
                        };
                        let abajo = matches!(ev.event_type, EventType::ButtonPress(_));
                        if abajo {
                            botones_enviadas.insert(b);
                        } else {
                            botones_enviadas.remove(&b);
                        }
                        if protocolo::enviar(&mut stream, BOTON, &[b, if abajo { 1 } else { 0 }]).is_err() {
                            break 'sesion;
                        }
                    }
                    EventType::Wheel { delta_x, delta_y } => {
                        if !e.capturado {
                            continue;
                        }
                        if !atender(&mut e, &mut enigo, &mut stream, &capturado, &mut enviadas, &mut botones_enviadas) {
                            break 'sesion;
                        }
                        if !e.capturado {
                            continue;
                        }
                        let dy = delta_y.clamp(-32767, 32767) as i16;
                        let dx = delta_x.clamp(-32767, 32767) as i16;
                        if protocolo::enviar(&mut stream, RUEDA, &protocolo::rueda_bytes(dx, dy)).is_err() {
                            break 'sesion;
                        }
                    }
                    // Las teclas llegan por Entrada::TeclaHost, no por aca.
                    EventType::KeyPress(_) | EventType::KeyRelease(_) => {}
                }
            }
        }
    }

    // Se corto la conexion: soltar las teclas del cliente que hayan quedado
    // apretadas aca y devolver el puntero si estaba afuera.
    for codigo in remotas.drain() {
        keys::inyectar(&mut enigo, codigo, false);
    }
    if e.capturado {
        e.capturado = false;
        capturado.store(false, Ordering::Relaxed);
        e.ctrl = false;
        e.alt = false;
        e.altgr = false;
        e.rebote_hasta = Instant::now() + Duration::from_millis(30);
        let mx = 40.min(e.ancho / 4);
        let my = 40.min(e.alto / 4);
        let (x, y) = match e.borde {
            Borde::Derecha => (e.ancho - 1 - mx, e.centro_y),
            Borde::Izquierda => (mx, e.centro_y),
            Borde::Arriba => (e.centro_x, my),
            Borde::Abajo => (e.centro_x, e.alto - 1 - my),
        };
        let _ = enigo.move_mouse(x.max(0), y.max(0), Coordinate::Abs);
        crate::decir!("puntero de vuelta en esta compu");
    }
    let _ = stream.shutdown(std::net::Shutdown::Both);
    rx
}

fn sesion(
    stream: TcpStream,
    cfg: Config,
    capturado: Arc<AtomicBool>,
    rx_compartido: Arc<Mutex<Option<Receiver<Entrada>>>>,
    tx: Sender<Entrada>,
    sesion_id: u64,
    compartir: bool,
) {
    let enigo = match Enigo::new(&Settings::default()) {
        Ok(e) => e,
        Err(e) => {
            crate::decir!("no se pudo controlar el mouse: {:?}", e);
            return;
        }
    };
    let rx = match rx_compartido.lock() {
        Ok(mut g) => g.take(),
        Err(_) => None,
    };
    let Some(rx) = rx else {
        return;
    };
    // Nada viejo de antes de que este cliente estuviera conectado.
    while rx.try_recv().is_ok() {}

    // Hilo lector: avisos y teclas que manda el cliente.
    let stream_lector = match stream.try_clone() {
        Ok(s) => s,
        Err(e) => {
            crate::decir!("no se pudo abrir la conexion: {}", e);
            if let Ok(mut g) = rx_compartido.lock() {
                *g = Some(rx);
            }
            return;
        }
    };
    let tx_lector = tx.clone();
    thread::spawn(move || {
        let mut lector = stream_lector;
        let _ = lector.set_read_timeout(Some(Duration::from_millis(250)));
        let mut leer_buf: Vec<u8> = Vec::new();
        let mut recepcion: Option<portapapeles::Recepcion> = None;
        loop {
            let antes = leer_buf.len();
            let (tipo, datos) = match protocolo::recibir_lento(&mut lector, &mut leer_buf) {
                Ok(Some(v)) => v,
                Ok(None) => {
                    // Llegaron bytes de un mensaje grande que todavia no termina:
                    // el cliente esta vivo, no cortar por latido.
                    if leer_buf.len() != antes {
                        let _ = tx_lector.send(Entrada::Latido(sesion_id));
                    }
                    continue;
                }
                Err(()) => break,
            };
            // Cualquier mensaje completo del cliente cuenta como que sigue vivo.
            let _ = tx_lector.send(Entrada::Latido(sesion_id));
            match tipo {
                VOLVER => {
                    let _ = tx_lector.send(Entrada::Volver(sesion_id));
                }
                TECLA => {
                    if let Some((codigo, abajo)) = protocolo::leer_tecla(&datos) {
                        let _ = tx_lector.send(Entrada::TeclaRemota(sesion_id, codigo, abajo));
                    }
                }
                TAMANO => {
                    if let Some((w, h)) = protocolo::leer_tamano(&datos) {
                        let _ = tx_lector.send(Entrada::Tamano(sesion_id, w, h));
                    }
                }
                PING => {
                    // El cliente tambien mide el ping: le contestamos.
                    let _ = tx_lector.send(Entrada::ResponderPing(sesion_id));
                }
                PONG => {
                    crate::estado::ping_recibido();
                    let _ = tx_lector.send(Entrada::Latido(sesion_id));
                }
                PORTAPAPELES => {
                    if compartir && crate::estado::portapapeles() && datos.len() <= portapapeles::MAX_TEXTO {
                        let texto = String::from_utf8_lossy(&datos);
                        portapapeles::aplicar_texto(&texto);
                    }
                }
                IMAGEN => {
                    if compartir && crate::estado::portapapeles() {
                        if let Some((&tipo_img, resto)) = datos.split_first() {
                            portapapeles::aplicar_imagen(tipo_img, resto);
                        }
                    }
                }
                TRANSFER_INICIO => {
                    if compartir && crate::estado::portapapeles() {
                        recepcion = portapapeles::Recepcion::iniciar(&datos);
                    }
                }
                TRANSFER_DATOS => {
                    if compartir && crate::estado::portapapeles() {
                        if let Some(r) = recepcion.as_mut() {
                            r.datos(&datos);
                        }
                    }
                }
                TRANSFER_FIN => {
                    if compartir && crate::estado::portapapeles() {
                        if let Some(r) = recepcion.as_ref() {
                            if datos.len() == 4 {
                                let id = u32::from_le_bytes([datos[0], datos[1], datos[2], datos[3]]);
                                if r.id() == id {
                                    if let Some(r) = recepcion.take() {
                                        r.terminar();
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let _ = tx_lector.send(Entrada::Cortar(sesion_id));
    });

    // Hilo de trabajo: recibe las entradas y mueve el mouse.
    let capturado_trabajo = Arc::clone(&capturado);
    let cfg_trabajo = cfg.clone();
    let hilo = thread::spawn(move || trabajar(rx, enigo, stream, cfg_trabajo, capturado_trabajo, sesion_id));
    if let Ok(devuelto) = hilo.join() {
        while devuelto.try_recv().is_ok() {}
        if let Ok(mut g) = rx_compartido.lock() {
            *g = Some(devuelto);
        }
    }
}

pub fn correr(cfg: Config) -> Result<(), String> {
    let listener = red::escuchar(cfg.puerto)?;
    red::responder_descubrimiento(cfg.puerto_descubrimiento, cfg.puerto);
    crate::decir!("Yolink anfitrion: borde {}, puerto {}", cfg.borde.texto(), cfg.puerto);
    if let Some(ip) = red::ip_local() {
        crate::decir!(
            "tu IP local es {} (si el cliente no te encuentra, ponela en ip = de su yolink.txt)",
            ip
        );
    }
    crate::decir!("esperando cliente... (Ctrl+C para cerrar)");

    let capturado = Arc::new(AtomicBool::new(false));
    let activo = Arc::new(AtomicBool::new(false));
    let siguiente_sesion = Arc::new(AtomicU64::new(1));
    let (tx, rx) = channel::<Entrada>();
    let rx_compartido: Arc<Mutex<Option<Receiver<Entrada>>>> = Arc::new(Mutex::new(Some(rx)));

    // Portapapeles compartido: vigila lo que se copia aca y lo manda al cliente.
    // El hilo queda siempre; el interruptor de la ventana se consulta en vivo.
    {
        let tx_clip = tx.clone();
        let activo_clip = Arc::clone(&activo);
        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(150));
            if let Some(item) = portapapeles::revisar() {
                if !crate::estado::portapapeles() {
                    continue;
                }
                // Sin cliente conectado no se encola nada (antes se juntaban
                // imagenes enormes en memoria que despues se tiraban).
                if !activo_clip.load(Ordering::Relaxed) {
                    continue;
                }
                if let portapapeles::Item::Archivos(ref paths) = item {
                    let (cantidad, total) = portapapeles::medir(paths);
                    if total >= portapapeles::GRANDE
                        && !portapapeles::confirmar_grande(total, cantidad)
                    {
                        continue;
                    }
                }
                if tx_clip.send(Entrada::Portapapeles(item)).is_err() {
                    break;
                }
            }
        });
    }

    // Hilo de sesiones: acepta cliente, corre la sesion y vuelve a esperar.
    {
        let cfg = cfg.clone();
        let capturado = Arc::clone(&capturado);
        let activo = Arc::clone(&activo);
        let rx_compartido = Arc::clone(&rx_compartido);
        let tx = tx.clone();
        let siguiente_sesion = Arc::clone(&siguiente_sesion);
        thread::spawn(move || loop {
            match listener.accept() {
                Ok((stream, origen)) => {
                    let _ = stream.set_nodelay(true);
                    let sesion_id = siguiente_sesion.fetch_add(1, Ordering::Relaxed);
                    crate::decir!("cliente conectado: {}", origen);
                    crate::estado::conectado(&origen.ip().to_string());
                    activo.store(true, Ordering::Relaxed);
                    sesion(
                        stream,
                        cfg.clone(),
                        Arc::clone(&capturado),
                        Arc::clone(&rx_compartido),
                        tx.clone(),
                        sesion_id,
                        true,
                    );
                    activo.store(false, Ordering::Relaxed);
                    capturado.store(false, Ordering::Relaxed);
                    crate::estado::desconectado();
                    crate::decir!("se corto la conexion con el cliente");
                    crate::decir!("esperando cliente... (Ctrl+C para cerrar)");
                }
                Err(e) => {
                    crate::decir!("error esperando al cliente: {}", e);
                    thread::sleep(Duration::from_millis(500));
                }
            }
        });
    }

    // Teclas apretadas en esta compu (0) y teclas que se mandaron a la otra (1).
    let teclas: Arc<Mutex<(HashSet<u8>, HashSet<u8>)>> =
        Arc::new(Mutex::new((HashSet::new(), HashSet::new())));

    // Botones del mouse que se apretaron en esta compu (para no bloquear su soltar).
    let botones: RefCell<HashSet<u8>> = RefCell::new(HashSet::new());

    // El gancho corre en el hilo principal. Solo encola y, cuando el puntero
    // esta afuera, bloquea las teclas y los clics para que no actuen aca.
    rdev::grab(move |evento| {
        let afuera = capturado.load(Ordering::Relaxed);
        let hay_sesion = activo.load(Ordering::Relaxed);
        match evento.event_type {
            EventType::MouseMove { .. } => {
                if hay_sesion {
                    let _ = tx.send(Entrada::Evento(evento.clone()));
                }
                Some(evento)
            }
            EventType::KeyPress(key) | EventType::KeyRelease(key) => {
                let abajo = matches!(evento.event_type, EventType::KeyPress(_));
                let Some(codigo) = keys::codigo(key) else {
                    // Tecla que no sabemos mandar: con el puntero afuera no tiene
                    // que actuar en esta compu (el teclado sigue al puntero).
                    return if afuera { None } else { Some(evento) };
                };
                let Ok(mut t) = teclas.lock() else {
                    return Some(evento);
                };
                if abajo {
                    if afuera {
                        // Repeticion de una tecla que se apreto antes de cruzar:
                        // no tiene que actuar en ninguna de las dos compus.
                        if t.0.contains(&codigo) {
                            return None;
                        }
                        t.1.insert(codigo);
                        drop(t);
                        let _ = tx.send(Entrada::TeclaHost(codigo, true));
                        None
                    } else {
                        t.0.insert(codigo);
                        Some(evento)
                    }
                } else if t.0.remove(&codigo) {
                    // Se apreto y se solto en esta compu.
                    Some(evento)
                } else if t.1.remove(&codigo) {
                    if afuera {
                        drop(t);
                        let _ = tx.send(Entrada::TeclaHost(codigo, false));
                        None
                    } else {
                        Some(evento)
                    }
                } else {
                    Some(evento)
                }
            }
            EventType::ButtonPress(boton) => {
                let cod = match boton {
                    RBoton::Left => 0u8,
                    RBoton::Right => 1,
                    RBoton::Middle => 2,
                    RBoton::Unknown(1) => 3,
                    RBoton::Unknown(2) => 4,
                    _ => 255,
                };
                if !afuera {
                    if cod != 255 {
                        botones.borrow_mut().insert(cod);
                    }
                    if hay_sesion {
                        let _ = tx.send(Entrada::Evento(evento.clone()));
                    }
                    Some(evento)
                } else {
                    if hay_sesion {
                        let _ = tx.send(Entrada::Evento(evento.clone()));
                    }
                    None
                }
            }
            EventType::ButtonRelease(boton) => {
                let cod = match boton {
                    RBoton::Left => 0u8,
                    RBoton::Right => 1,
                    RBoton::Middle => 2,
                    RBoton::Unknown(1) => 3,
                    RBoton::Unknown(2) => 4,
                    _ => 255,
                };
                // Si el clic se apreto en esta compu, el soltar tambien es de aca
                // (aunque el puntero ya haya cruzado), si no quedaria apretado.
                if cod != 255 && botones.borrow_mut().remove(&cod) {
                    return Some(evento);
                }
                if hay_sesion {
                    let _ = tx.send(Entrada::Evento(evento.clone()));
                }
                if afuera {
                    None
                } else {
                    Some(evento)
                }
            }
            EventType::Wheel { .. } => {
                if hay_sesion {
                    let _ = tx.send(Entrada::Evento(evento.clone()));
                }
                if afuera {
                    None
                } else {
                    Some(evento)
                }
            }
        }
    })
    .map_err(|e| format!("no se pudo escuchar el mouse: {:?}", e))
}
