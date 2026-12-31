// Cliente: recibe los movimientos del anfitrion y mueve su propio cursor.
// Tambien escucha su teclado: si el puntero esta en el anfitrion, le manda
// las teclas para que actuen alla (el teclado sigue al puntero).
//
// Si se corta la conexion, el teclado vuelve a funcionar aca y se reconecta solo.
//
// Todo lo que sale por la red lo escribe un solo hilo (el escritor), en orden.
// El gancho del teclado solo anota la tecla en una cola: nunca espera a la red.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use enigo::{Axis, Button, Coordinate, Direction, Enigo, Mouse, Settings};
use rdev::EventType;

use crate::config::{Borde, Config};
use crate::keys;
use crate::portapapeles;
use crate::protocolo::{self, BOTON, ESTADO, IMAGEN, MOVER, PING, PONG, PORTAPAPELES, RUEDA, TAMANO, TECLA, TRANSFER_DATOS, TRANSFER_FIN, TRANSFER_INICIO, VOLVER};
use crate::red;

fn opuesto(b: Borde) -> Borde {
    match b {
        Borde::Derecha => Borde::Izquierda,
        Borde::Izquierda => Borde::Derecha,
        Borde::Arriba => Borde::Abajo,
        Borde::Abajo => Borde::Arriba,
    }
}

type Escritor = Arc<Mutex<Option<TcpStream>>>;

// Lo que se manda al anfitrion. Pasa todo por el hilo escritor, asi se respeta
// el orden aunque el gancho del teclado y el lector manden cosas a la vez.
enum Orden {
    Tecla(u8, bool),
    Volver,
    Pong,   // respuesta al latido del anfitrion
    Ping,   // ping propio para medir la latencia
    Soltar, // soltar en el anfitrion todo lo que quedo apretado desde aca
    Tamano(i32, i32),
    Portapapeles(portapapeles::Item), // copiado en esta compu (cliente)
    Limpiar(Sender<()>), // avisar cuando ya paso todo lo anterior (para reconectar)
    Cerrar, // soltar lo pendiente, cortar el envio y soltar la conexion
}

pub fn correr(cfg: Config) -> Result<(), String> {
    let mut enigo = Enigo::new(&Settings::default())
        .map_err(|e| format!("no se pudo controlar el mouse: {:?}", e))?;
    let (ancho, alto) = enigo
        .main_display()
        .map_err(|e| format!("no se encontro la pantalla: {:?}", e))?;
    if let Some(ip) = red::ip_local() {
        crate::decir!("puente cliente: tu IP local es {}", ip);
    }

    let escritor: Escritor = Arc::new(Mutex::new(None));
    // puntero_aqui = true cuando el puntero esta en esta compu (cliente).
    // Sin conexion las teclas actuan aca.
    let puntero_aqui = Arc::new(AtomicBool::new(true));
    let conectado = Arc::new(AtomicBool::new(false));
    let (tx_ordenes, rx_ordenes) = channel::<Orden>();
    let (tx_cerrado, rx_cerrado) = channel::<()>();

    // Hilo escritor: unico que escribe en la red.
    {
        let escritor = Arc::clone(&escritor);
        thread::spawn(move || {
            // Teclas que se mandaron apretadas al anfitrion y siguen apretadas.
            let mut apretadas: HashSet<u8> = HashSet::new();
            let mut envio: Option<portapapeles::Envio> = None;
            // Copias de archivos que llegaron mientras el anterior viajaba.
            let mut pendientes: VecDeque<(Vec<u8>, portapapeles::Envio)> = VecDeque::new();
            loop {
                // Con archivos viajando se atienden las ordenes cada 2 ms y,
                // si no hay nada, se manda el pedazo siguiente.
                let recibido = if envio.is_some() {
                    match rx_ordenes.recv_timeout(Duration::from_millis(2)) {
                        Ok(o) => Some(o),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                } else {
                    match rx_ordenes.recv() {
                        Ok(o) => Some(o),
                        Err(_) => break,
                    }
                };
                let Ok(mut w) = escritor.lock() else {
                    continue;
                };
                let mut cerrar = false;
                let mut fallo = false;
                if let Some(orden) = recibido {
                    match orden {
                        Orden::Volver => {
                            if let Some(s) = w.as_mut() {
                                if protocolo::enviar(s, VOLVER, &[]).is_err() {
                                    fallo = true;
                                }
                            }
                        }
                        Orden::Pong => {
                            if let Some(s) = w.as_mut() {
                                if protocolo::enviar(s, protocolo::PONG, &[]).is_err() {
                                    fallo = true;
                                }
                            }
                        }
                        Orden::Ping => {
                            if let Some(s) = w.as_mut() {
                                if protocolo::enviar(s, PING, &[]).is_err() {
                                    fallo = true;
                                } else {
                                    crate::estado::ping_enviado();
                                }
                            }
                        }
                        Orden::Tamano(aw, ah) => {
                            if let Some(s) = w.as_mut() {
                                if protocolo::enviar(s, TAMANO, &protocolo::tamano_bytes(aw, ah))
                                    .is_err()
                                {
                                    fallo = true;
                                }
                            }
                        }
                        Orden::Portapapeles(item) => {
                            if let Some(s) = w.as_mut() {
                                match item {
                                    portapapeles::Item::Texto(texto) => {
                                        if protocolo::enviar(s, PORTAPAPELES, texto.as_bytes())
                                            .is_err()
                                        {
                                            fallo = true;
                                        }
                                    }
                                    portapapeles::Item::Imagen(tipo, datos) => {
                                        let mut cuerpo = Vec::with_capacity(1 + datos.len());
                                        cuerpo.push(tipo);
                                        cuerpo.extend_from_slice(&datos);
                                        if protocolo::enviar(s, IMAGEN, &cuerpo).is_err() {
                                            fallo = true;
                                        }
                                    }
                                    portapapeles::Item::Archivos(paths) => {
                                        if let Some((inicio, nuevo)) =
                                            portapapeles::Envio::nuevo(&paths)
                                        {
                                            if envio.is_none() {
                                                if protocolo::enviar(s, TRANSFER_INICIO, &inicio)
                                                    .is_err()
                                                {
                                                    fallo = true;
                                                } else {
                                                    envio = Some(nuevo);
                                                }
                                            } else {
                                                pendientes.push_back((inicio, nuevo));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        Orden::Soltar => {
                            if let Some(s) = w.as_mut() {
                                for codigo in apretadas.drain() {
                                    if protocolo::enviar(s, TECLA, &[codigo, 0]).is_err() {
                                        fallo = true;
                                        break;
                                    }
                                }
                            } else {
                                apretadas.clear();
                            }
                        }
                        Orden::Tecla(codigo, abajo) => {
                            if let Some(s) = w.as_mut() {
                                if abajo {
                                    apretadas.insert(codigo);
                                } else {
                                    apretadas.remove(&codigo);
                                }
                                if protocolo::enviar(s, TECLA, &[codigo, if abajo { 1 } else { 0 }])
                                    .is_err()
                                {
                                    fallo = true;
                                }
                            }
                        }
                        Orden::Limpiar(aviso) => {
                            let _ = aviso.send(());
                        }
                        Orden::Cerrar => {
                            envio = None;
                            pendientes.clear();
                            cerrar = true;
                            if let Some(s) = w.as_mut() {
                                for codigo in apretadas.drain() {
                                    let _ = protocolo::enviar(s, TECLA, &[codigo, 0]);
                                }
                                let _ = s.shutdown(Shutdown::Both);
                            } else {
                                apretadas.clear();
                            }
                            let _ = tx_cerrado.send(());
                        }
                    }
                }
                if fallo {
                    // Se corto la conexion mientras se escribia: soltar todo y
                    // cerrar el stream para que el lector se entere y reconecte.
                    envio = None;
                    pendientes.clear();
                    apretadas.clear();
                    if let Some(s) = w.as_ref() {
                        let _ = s.shutdown(Shutdown::Both);
                    }
                    *w = None;
                    continue;
                }
                if cerrar {
                    *w = None;
                    continue;
                }
                if w.is_some() {
                    let mut termino_envio = false;
                    if let Some(env) = envio.as_mut() {
                        match env.siguiente() {
                            Some(datos) => {
                                if let Some(s) = w.as_mut() {
                                    if protocolo::enviar(s, TRANSFER_DATOS, &datos).is_err() {
                                        fallo = true;
                                    }
                                }
                            }
                            None => {
                                let id = env.id();
                                termino_envio = true;
                                if let Some(s) = w.as_mut() {
                                    if protocolo::enviar(s, TRANSFER_FIN, &id.to_le_bytes()).is_err()
                                    {
                                        fallo = true;
                                    }
                                }
                            }
                        }
                    }
                    if termino_envio && !fallo {
                        envio = None;
                        if let Some((inicio, nuevo)) = pendientes.pop_front() {
                            if let Some(s) = w.as_mut() {
                                if protocolo::enviar(s, TRANSFER_INICIO, &inicio).is_err() {
                                    fallo = true;
                                } else {
                                    envio = Some(nuevo);
                                }
                            }
                        }
                    }
                    if fallo {
                        envio = None;
                        pendientes.clear();
                        apretadas.clear();
                        if let Some(s) = w.as_ref() {
                            let _ = s.shutdown(Shutdown::Both);
                        }
                        *w = None;
                    }
                }
            }
        });
    }
    let tx_main: Sender<Orden> = tx_ordenes.clone();

    // Portapapeles compartido: lo que se copia aca viaja al anfitrion.
    // El hilo queda siempre; el interruptor de la ventana se consulta en vivo.
    {
        let tx_clip = tx_ordenes.clone();
        let conectado_clip = Arc::clone(&conectado);
        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(150));
            if let Some(item) = portapapeles::revisar() {
                if !crate::estado::portapapeles() {
                    continue;
                }
                // Sin conexion no tiene a donde ir: no encolarlo.
                if !conectado_clip.load(Ordering::Relaxed) {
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
                if tx_clip.send(Orden::Portapapeles(item)).is_err() {
                    break;
                }
            }
        });
    }

    // Hilo del teclado local: si el puntero esta en el anfitrion, encola las
    // teclas para que las mande el hilo escritor.
    {
        let puntero_aqui = Arc::clone(&puntero_aqui);
        let conectado = Arc::clone(&conectado);
        thread::spawn(move || loop {
            let tx_ordenes = tx_ordenes.clone();
            let puntero_aqui = Arc::clone(&puntero_aqui);
            let conectado = Arc::clone(&conectado);
            let ctrl = AtomicBool::new(false);
            let alt = AtomicBool::new(false);
            let altgr = AtomicBool::new(false);
            // Donde se apreto cada tecla que puede seguir apretada: true si la
            // pulsacion se mando al anfitrion, false si se apreto en esta compu.
            let origen: RefCell<HashMap<u8, bool>> = RefCell::new(HashMap::new());
            let resultado = rdev::grab(move |evento| {
                if let EventType::KeyPress(key) | EventType::KeyRelease(key) = evento.event_type {
                    let abajo = matches!(evento.event_type, EventType::KeyPress(_));
                    if matches!(key, rdev::Key::ControlLeft | rdev::Key::ControlRight) {
                        ctrl.store(abajo, Ordering::Relaxed);
                    }
                    if matches!(key, rdev::Key::Alt) {
                        alt.store(abajo, Ordering::Relaxed);
                    }
                    if matches!(key, rdev::Key::AltGr) {
                        altgr.store(abajo, Ordering::Relaxed);
                    }
                    // Ctrl+Alt+P con el puntero en esta compu: pide que lo traigan.
                    // Con AltGr no es el atajo (escribiendo simbolos).
                    if key == rdev::Key::KeyP
                        && ctrl.load(Ordering::Relaxed)
                        && alt.load(Ordering::Relaxed)
                        && !altgr.load(Ordering::Relaxed)
                    {
                        if abajo && puntero_aqui.load(Ordering::Relaxed) {
                            let _ = tx_ordenes.send(Orden::Volver);
                            return None;
                        }
                    }
                    if let Some(codigo) = keys::codigo(key) {
                        if abajo {
                            // Repeticion de una tecla que esta apretada en esta compu:
                            // sigue siendo de aca aunque el puntero ya haya cruzado.
                            if let Some(&false) = origen.borrow().get(&codigo) {
                                return Some(evento);
                            }
                            if puntero_aqui.load(Ordering::Relaxed) {
                                // Se aprieta en esta compu (aunque antes se haya mandado
                                // al anfitrion: ya no cuenta como apretada alla).
                                origen.borrow_mut().insert(codigo, false);
                                return Some(evento);
                            }
                            // Puntero en el anfitrion: se la mandamos y la bloqueamos
                            // aca, asi no actua en las dos compus a la vez.
                            if conectado.load(Ordering::Relaxed) {
                                origen.borrow_mut().insert(codigo, true);
                                if tx_ordenes.send(Orden::Tecla(codigo, true)).is_ok() {
                                    return None;
                                }
                                origen.borrow_mut().remove(&codigo);
                            }
                            // Sin conexion: la tecla actua aca.
                            origen.borrow_mut().insert(codigo, false);
                            return Some(evento);
                        }
                        // Soltar: depende de donde se apreto.
                        match origen.borrow_mut().remove(&codigo) {
                            Some(true) => {
                                // Se apreto en el anfitrion: el soltar va para alla.
                                let _ = tx_ordenes.send(Orden::Tecla(codigo, false));
                                return None;
                            }
                            Some(false) => return Some(evento),
                            None => {
                                // No sabemos donde se apreto: si el puntero esta en
                                // el anfitrion, avisar que se suelte alla.
                                if puntero_aqui.load(Ordering::Relaxed) {
                                    return Some(evento);
                                }
                                if conectado.load(Ordering::Relaxed) {
                                    let _ = tx_ordenes.send(Orden::Tecla(codigo, false));
                                    return None;
                                }
                                return Some(evento);
                            }
                        }
                    }
                }
                Some(evento)
            });
            if let Err(e) = resultado {
                crate::decir!("no se pudo escuchar el teclado: {:?}", e);
                // Reintentar: si el gancho se cae una vez, el teclado tiene que
                // seguir funcionando cuando se recupere.
                thread::sleep(Duration::from_secs(1));
            }
        });
    }

    let entrada = opuesto(cfg.borde);
    let mut primer_intento = true;

    loop {
        let mut elegido: Option<(String, u16, TcpStream)> = None;
        if !cfg.ip.is_empty() {
            let ip = cfg.ip.clone();
            let puerto = cfg.puerto;
            crate::decir!("conectando a {}:{}...", ip, puerto);
            match red::conectar(&ip, puerto) {
                Ok(s) => elegido = Some((ip, puerto, s)),
                Err(e) => {
                    crate::decir!("{}", e);
                    crate::decir!("buscando al anfitrion en la red...");
                }
            }
        } else if primer_intento {
            crate::decir!("buscando al anfitrion en la red...");
        }
        let (ip_remoto, _, stream) = if let Some(v) = elegido {
            v
        } else {
            let Some((ip, puerto)) = red::buscar_anfitrion(cfg.puerto_descubrimiento) else {
                crate::decir!("no encontre al anfitrion. revisa que este abierto y en la misma red, o pon su IP en puente.txt");
                thread::sleep(Duration::from_secs(2));
                continue;
            };
            crate::decir!("anfitrion encontrado en {}:{}", ip, puerto);
            match red::conectar(&ip, puerto) {
                Ok(s) => (ip, puerto, s),
                Err(e) => {
                    crate::decir!("{}", e);
                    crate::decir!("reintentando en 2 segundos...");
                    thread::sleep(Duration::from_secs(2));
                    continue;
                }
            }
        };
        primer_intento = false;
        crate::decir!("conectado. el puntero entra por el borde {}", entrada.texto());
        crate::estado::conectado(&ip_remoto);

        match stream.try_clone() {
            Ok(copia) => {
                let _ = copia.set_write_timeout(Some(Duration::from_secs(5)));
                if let Ok(mut w) = escritor.lock() {
                    *w = Some(copia);
                }
            }
            Err(e) => {
                crate::decir!("no se pudo abrir la conexion: {}", e);
                crate::estado::desconectado();
                thread::sleep(Duration::from_secs(2));
                continue;
            }
        }
        // Avisar el tamano de esta pantalla para que el anfitrion frene el cursor en los bordes.
        let _ = tx_main.send(Orden::Tamano(ancho, alto));
        conectado.store(true, Ordering::Relaxed);
        puntero_aqui.store(false, Ordering::Relaxed);
        // Leer con tiempo de espera para poder vigilar el latido del anfitrion.
        let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
        let mut stream = stream;
        let mut buf: Vec<u8> = Vec::new();
        let mut ultimo_recibo = Instant::now();
        let mut recepcion: Option<portapapeles::Recepcion> = None;

        let mut movimientos: u32 = 0;
        let mut ultimo_ping = Instant::now();
        // Teclas y botones que el anfitrion dejo apretados en esta compu.
        let mut teclas_inyectadas: HashSet<u8> = HashSet::new();
        let mut botones_inyectados: HashSet<u8> = HashSet::new();

        loop {
            if ultimo_ping.elapsed() >= Duration::from_millis(1000) {
                ultimo_ping = Instant::now();
                let _ = tx_main.send(Orden::Ping);
            }
            let antes = buf.len();
            let (tipo, datos) = match protocolo::recibir_lento(&mut stream, &mut buf) {
                Ok(Some(v)) => v,
                Ok(None) => {
                    // Llegaron bytes de un mensaje grande que todavia no termina:
                    // el anfitrion esta vivo, no cortar por latido.
                    if buf.len() != antes {
                        ultimo_recibo = Instant::now();
                        continue;
                    }
                    // Sin noticias del anfitrion por 3 segundos: la conexion se
                    // murio en silencio (wifi, cable); reconectar.
                    if ultimo_recibo.elapsed() >= Duration::from_secs(3) {
                        break;
                    }
                    continue;
                }
                Err(()) => break,
            };
            ultimo_recibo = Instant::now();
            if tipo == PING {
                let _ = tx_main.send(Orden::Pong);
                continue;
            }
            if tipo == PONG {
                crate::estado::ping_recibido();
                continue;
            }
            match tipo {
                ESTADO => {
                    if let Some(&v) = datos.first() {
                        let ahora = v == 1;
                        let antes = puntero_aqui.swap(ahora, Ordering::Relaxed);
                        if ahora && !antes {
                            // El puntero llega a esta compu: soltar lo que quedaba
                            // apretado en el anfitrion. Va por el hilo escritor para
                            // respetar el orden con las teclas que se acabaron de mandar.
                            let _ = tx_main.send(Orden::Soltar);
                        }
                    }
                }
                MOVER => {
                    let Some((x, y)) = protocolo::leer_mover(&datos) else {
                        continue;
                    };
                    // Una posicion negativa (mensaje roto) sacaria el cursor de la pantalla.
                    if x < 0 || y < 0 {
                        continue;
                    }
                    movimientos += 1;
                    if movimientos <= 3 {
                        crate::decir!("moviendo cursor: x={} y={}", x, y);
                    }
                    if let Err(e) = enigo.move_mouse(x as i32, y as i32, Coordinate::Abs) {
                        crate::decir!("no se pudo mover el cursor: {:?}", e);
                    }
                }
                BOTON => {
                    let Some((codigo, abajo)) = protocolo::leer_boton(&datos) else {
                        continue;
                    };
                    let boton = match codigo {
                        0 => Button::Left,
                        1 => Button::Right,
                        2 => Button::Middle,
                        3 => Button::Back,
                        4 => Button::Forward,
                        _ => continue,
                    };
                    let dir = if abajo { Direction::Press } else { Direction::Release };
                    if abajo {
                        botones_inyectados.insert(codigo);
                    } else {
                        botones_inyectados.remove(&codigo);
                    }
                    let _ = enigo.button(boton, dir);
                }
                RUEDA => {
                    let Some((dx, dy)) = protocolo::leer_rueda(&datos) else {
                        continue;
                    };
                    // enigo manda la rueda vertical al reves, por eso el signo menos.
                    if dy != 0 {
                        let _ = enigo.scroll(-(dy as i32), Axis::Vertical);
                    }
                    if dx != 0 {
                        let _ = enigo.scroll(dx as i32, Axis::Horizontal);
                    }
                }
                PORTAPAPELES => {
                    if crate::estado::portapapeles() && datos.len() <= portapapeles::MAX_TEXTO {
                        let texto = String::from_utf8_lossy(&datos);
                        portapapeles::aplicar_texto(&texto);
                    }
                }
                IMAGEN => {
                    if crate::estado::portapapeles() {
                        if let Some((&tipo_img, resto)) = datos.split_first() {
                            portapapeles::aplicar_imagen(tipo_img, resto);
                        }
                    }
                }
                TRANSFER_INICIO => {
                    if crate::estado::portapapeles() {
                        recepcion = portapapeles::Recepcion::iniciar(&datos);
                    }
                }
                TRANSFER_DATOS => {
                    if crate::estado::portapapeles() {
                        if let Some(r) = recepcion.as_mut() {
                            r.datos(&datos);
                        }
                    }
                }
                TRANSFER_FIN => {
                    if crate::estado::portapapeles() {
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
                TECLA => {
                    let Some((codigo, abajo)) = protocolo::leer_tecla(&datos) else {
                        continue;
                    };
                    if abajo {
                        teclas_inyectadas.insert(codigo);
                    } else {
                        teclas_inyectadas.remove(&codigo);
                    }
                    keys::inyectar(&mut enigo, codigo, abajo);
                }
                _ => {}
            }
        }

        // Se corto la conexion: que el teclado vuelva a funcionar aca enseguida,
        // soltar lo que haya quedado apretado en las dos compus y reconectar.
        conectado.store(false, Ordering::Relaxed);
        puntero_aqui.store(true, Ordering::Relaxed);
        crate::estado::desconectado();
        let _ = tx_main.send(Orden::Cerrar);
        let _ = rx_cerrado.recv_timeout(Duration::from_secs(6));
        // Esperar a que el escritor termine con lo viejo antes de abrir otra
        // conexion, asi no se cuela nada en la nueva.
        let (aviso_listo, espera_listo) = channel::<()>();
        let _ = tx_main.send(Orden::Limpiar(aviso_listo));
        let _ = espera_listo.recv_timeout(Duration::from_secs(2));
        for codigo in teclas_inyectadas.drain() {
            keys::inyectar(&mut enigo, codigo, false);
        }
        for codigo in botones_inyectados.drain() {
            let boton = match codigo {
                0 => Button::Left,
                1 => Button::Right,
                2 => Button::Middle,
                3 => Button::Back,
                4 => Button::Forward,
                _ => continue,
            };
            let _ = enigo.button(boton, Direction::Release);
        }
        crate::decir!("se corto la conexion con el anfitrion, reconectando en 2 segundos...");
        thread::sleep(Duration::from_secs(2));
    }
}
