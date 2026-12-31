// Descubrimiento en la red local por UDP y conexion TCP.

use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

// El saludo viejo se mantiene igual a proposito: asi una 0.5.0 y una 0.6.0
// se siguen encontrando aunque actualicen en momentos distintos.
const MAGIA: &[u8] = b"PUENTE?";

// Anfitrion: contesta a quien pregunte con su puerto TCP.
pub fn responder_descubrimiento(puerto_udp: u16, puerto_tcp: u16) {
    thread::spawn(move || {
        // Reintentar el bind: al reiniciar (o actualizar) el puerto puede estar
        // ocupado un momento por el proceso anterior.
        let mut ultimo_error = None;
        let mut sock_opt = None;
        for intento in 0..15 {
            match UdpSocket::bind(("0.0.0.0", puerto_udp)) {
                Ok(s) => {
                    sock_opt = Some(s);
                    break;
                }
                Err(e) => {
                    ultimo_error = Some(e);
                    if intento < 14 {
                        thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        }
        let sock = match sock_opt {
            Some(s) => s,
            None => {
                crate::decir!(
                    "aviso: no se pudo abrir el puerto de descubrimiento {}: {}",
                    puerto_udp,
                    ultimo_error.map(|e| e.to_string()).unwrap_or_default()
                );
                return;
            }
        };
        let mut buf = [0u8; 64];
        loop {
            // Un error suelto (Windows a veces devuelve error por un ICMP de
            // algun cliente que ya se fue) no tiene que apagar el descubrimiento.
            let (n, origen) = match sock.recv_from(&mut buf) {
                Ok(v) => v,
                Err(_) => {
                    thread::sleep(Duration::from_millis(20));
                    continue;
                }
            };
            if &buf[..n] == MAGIA {
                let _ = sock.send_to(format!("PUENTE!{}", puerto_tcp).as_bytes(), origen);
            }
        }
    });
}

// Lee la respuesta del anfitrion ("PUENTE!<puerto>") y devuelve su puerto TCP.
pub fn leer_respuesta(datos: &[u8]) -> Option<u16> {
    let texto = std::str::from_utf8(datos).ok()?;
    let resto = texto.strip_prefix("PUENTE!")?;
    let puerto: u16 = resto.trim().parse().ok()?;
    if puerto == 0 {
        return None;
    }
    Some(puerto)
}

// Cliente: busca al anfitrion en la red. Devuelve la IP y el puerto TCP que
// dice el anfitrion (asi funciona aunque cada compu tenga otro puerto en su txt).
// Pregunta por todas las placas de red de esta compu: si tiene wifi, cable o
// alguna placa virtual, el aviso sale por cada una y no se pierde.
pub fn buscar_anfitrion(puerto_udp: u16) -> Option<(String, u16)> {
    let mut sockets: Vec<(UdpSocket, Vec<SocketAddr>)> = Vec::new();

    // Una por cada placa con IP propia: aviso general y aviso a su subred.
    for (ip, bcast) in interfaces() {
        let Ok(sock) = UdpSocket::bind((ip, 0)) else {
            continue;
        };
        if sock.set_broadcast(true).is_err() {
            continue;
        }
        let _ = sock.set_read_timeout(Some(Duration::from_millis(20)));
        let mut destinos = vec![
            SocketAddr::from((Ipv4Addr::BROADCAST, puerto_udp)),
            SocketAddr::new(std::net::IpAddr::V4(bcast), puerto_udp),
        ];
        if ip.is_loopback() {
            destinos.push(SocketAddr::from((Ipv4Addr::LOCALHOST, puerto_udp)));
        }
        sockets.push((sock, destinos));
    }

    // Una general por si no se pudo listar ninguna placa (o para la misma compu).
    if let Ok(sock) = UdpSocket::bind(("0.0.0.0", 0)) {
        if sock.set_broadcast(true).is_ok() {
            let _ = sock.set_read_timeout(Some(Duration::from_millis(20)));
            sockets.push((
                sock,
                vec![
                    SocketAddr::from((Ipv4Addr::BROADCAST, puerto_udp)),
                    SocketAddr::from((Ipv4Addr::LOCALHOST, puerto_udp)),
                ],
            ));
        }
    }
    if sockets.is_empty() {
        return None;
    }

    // Buscar como mucho ~0,7 s en total (antes podia tardar varios segundos si
    // habia varias placas de red y el anfitrion no estaba).
    let plazo = Instant::now() + Duration::from_millis(700);
    while Instant::now() < plazo {
        for (sock, destinos) in &sockets {
            for d in destinos {
                let _ = sock.send_to(MAGIA, d);
            }
        }
        for (sock, _) in &sockets {
            let mut buf = [0u8; 64];
            loop {
                match sock.recv_from(&mut buf) {
                    Ok((n, origen)) => {
                        if let Some(puerto) = leer_respuesta(&buf[..n]) {
                            return Some((origen.ip().to_string(), puerto));
                        }
                    }
                    Err(_) => break,
                }
            }
        }
        // No inundar la red: una ronda cada ~100 ms, y cortar apenas se cumple el plazo.
        let restante = plazo.saturating_duration_since(Instant::now());
        if restante.is_zero() {
            break;
        }
        thread::sleep(restante.min(Duration::from_millis(100)));
    }
    None
}

// Cada placa de red con IPv4: (ip local, direccion de difusion de su subred).
// En Windows se le pregunta a la tabla de direcciones IP; en otros sistemas
// queda vacio y se usa el aviso general.
#[cfg(windows)]
fn interfaces() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    #[repr(C)]
    struct FilaIp {
        addr: u32,
        indice: u32,
        mascara: u32,
        bcast: u32,
        reasm: u32,
        unused1: u16,
        unused2: u16,
    }

    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetIpAddrTable(tabla: *mut u8, tamano: *mut u32, ordenar: i32) -> u32;
    }

    unsafe {
        let mut tamano: u32 = 0;
        let mut r = GetIpAddrTable(std::ptr::null_mut(), &mut tamano, 0);
        // ERROR_INSUFFICIENT_BUFFER = 122
        if r != 122 || tamano == 0 {
            // A veces ya devuelve el tamano en el primer intento.
            if r != 0 || tamano == 0 {
                return Vec::new();
            }
        }
        let mut datos = vec![0u8; tamano as usize];
        r = GetIpAddrTable(datos.as_mut_ptr(), &mut tamano, 0);
        if r != 0 {
            return Vec::new();
        }
        let cantidad = u32::from_ne_bytes([datos[0], datos[1], datos[2], datos[3]]) as usize;
        let inicio = &datos[4..];
        let fila = std::mem::size_of::<FilaIp>();
        let mut salida = Vec::new();
        for i in 0..cantidad {
            let desde = i * fila;
            if desde + fila > inicio.len() {
                break;
            }
            let mut f = std::mem::MaybeUninit::<FilaIp>::uninit();
            std::ptr::copy_nonoverlapping(inicio.as_ptr().add(desde), f.as_mut_ptr() as *mut u8, fila);
            let f = f.assume_init();
            let ip = Ipv4Addr::from(f.addr.to_ne_bytes());
            let mascara = Ipv4Addr::from(f.mascara.to_ne_bytes());
            if ip.is_unspecified() || mascara.is_unspecified() || mascara == Ipv4Addr::new(255, 255, 255, 255) {
                continue;
            }
            if ip.is_loopback() {
                continue;
            }
            let ip_bytes = ip.octets();
            let m = mascara.octets();
            let bcast = Ipv4Addr::new(
                ip_bytes[0] | !m[0],
                ip_bytes[1] | !m[1],
                ip_bytes[2] | !m[2],
                ip_bytes[3] | !m[3],
            );
            salida.push((ip, bcast));
        }
        salida
    }
}

#[cfg(not(windows))]
fn interfaces() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    Vec::new()
}

// Saca sola la IP local de esta compu (la de la placa por la que sale a la red),
// sin preguntarle a Windows ni usar ipconfig. UDP connect no manda paquetes:
// solo elige la ruta y nos dice que IP usaria.
pub fn ip_local() -> Option<String> {
    // Primero la placa de la ruta por defecto (la que Windows usa para salir),
    // asi no mostramos la IP de un adaptador virtual (VPN, WSL, VirtualBox).
    let placas = interfaces();
    for destino in ["8.8.8.8:80", "192.168.1.1:80", "10.255.255.255:1"] {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", 0)) else {
            continue;
        };
        if sock.connect(destino).is_err() {
            continue;
        }
        if let Ok(dir) = sock.local_addr() {
            let ip = dir.ip();
            if ip.is_ipv4() && !ip.is_loopback() && !ip.is_unspecified() {
                if let Some(s) = ip.to_string().parse::<Ipv4Addr>().ok() {
                    if placas.iter().any(|(p, _)| *p == s) {
                        return Some(s.to_string());
                    }
                }
            }
        }
    }
    // Sin internet ni router conocido: la primera placa con IP propia.
    if let Some((ip, _)) = placas.into_iter().find(|(ip, _)| !ip.is_link_local()) {
        return Some(ip.to_string());
    }
    for destino in ["8.8.8.8:80", "192.168.1.1:80", "10.255.255.255:1"] {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", 0)) else {
            continue;
        };
        if sock.connect(destino).is_err() {
            continue;
        }
        if let Ok(dir) = sock.local_addr() {
            let ip = dir.ip();
            if ip.is_ipv4() && !ip.is_loopback() && !ip.is_unspecified() {
                return Some(ip.to_string());
            }
        }
    }
    None
}

#[cfg(windows)]
pub fn escuchar(puerto: u16) -> Result<TcpListener, String> {
    use std::os::windows::io::FromRawSocket;
    #[repr(C)]
    struct SockAddrIn {
        sin_family: u16,
        sin_port: u16,
        sin_addr: u32,
        sin_zero: [u8; 8],
    }
    #[link(name = "ws2_32")]
    extern "system" {
        fn WSAStartup(version: u16, datos: *mut u8) -> i32;
        fn socket(af: i32, tipo: i32, proto: i32) -> usize;
        fn setsockopt(s: usize, level: i32, opt: i32, val: *const u8, len: i32) -> i32;
        fn bind(s: usize, name: *const SockAddrIn, len: i32) -> i32;
        fn listen(s: usize, backlog: i32) -> i32;
        fn closesocket(s: usize) -> i32;
        fn WSAGetLastError() -> i32;
    }
    // Esta funcion usa socket() directo de Windows, asi que hay que inicializar
    // Winsock a mano (error 10093 si no se hace). Una sola vez por proceso.
    static WINSOCK: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    let wsa = *WINSOCK.get_or_init(|| unsafe {
        #[repr(C, align(8))]
        struct WsaDatos([u8; 512]);
        let mut datos = WsaDatos([0; 512]);
        WSAStartup(0x0202, datos.0.as_mut_ptr())
    });
    if wsa != 0 {
        return Err(format!("no se pudo iniciar Winsock (error {})", wsa));
    }
    let mut ultimo = 0i32;
    // Reintentar un rato: al actualizarse, el puerto puede seguir un momento
    // ocupado por la conexion vieja en TIME_WAIT.
    for _ in 0..15 {
        unsafe {
            let s = socket(2, 1, 6); // AF_INET, SOCK_STREAM, IPPROTO_TCP
            if s == usize::MAX {
                ultimo = WSAGetLastError();
            } else {
                // SO_REUSEADDR = 4, SOL_SOCKET = 0xffff
                let si: i32 = 1;
                let _ = setsockopt(s, 0xffff, 4, &si as *const i32 as *const u8, 4);
                let addr = SockAddrIn {
                    sin_family: 2,
                    sin_port: puerto.to_be(),
                    sin_addr: 0,
                    sin_zero: [0; 8],
                };
                if bind(s, &addr, 16) == 0 && listen(s, 0x7fff_ffff) == 0 {
                    return Ok(TcpListener::from_raw_socket(s as u64));
                }
                ultimo = WSAGetLastError();
                closesocket(s);
            }
        }
        thread::sleep(Duration::from_millis(200));
    }
    Err(format!(
        "no se pudo abrir el puerto {} (error {})",
        puerto, ultimo
    ))
}

#[cfg(not(windows))]
pub fn escuchar(puerto: u16) -> Result<TcpListener, String> {
    TcpListener::bind(("0.0.0.0", puerto))
        .map_err(|e| format!("no se pudo abrir el puerto {}: {}", puerto, e))
}

pub fn conectar(ip: &str, puerto: u16) -> Result<TcpStream, String> {
    // Con tiempo maximo: si la IP no responde, no quedarse colgado ~20 segundos.
    let destino = format!("{}:{}", ip, puerto);
    let direcciones = destino
        .to_socket_addrs()
        .map_err(|e| format!("no se pudo buscar {}: {}", destino, e))?;
    // Probar todas las direcciones (por ejemplo si el nombre resuelve primero
    // a IPv6 y el anfitrion escucha en IPv4).
    let mut ultimo_error = None;
    let mut hubo = false;
    for dir in direcciones {
        hubo = true;
        match TcpStream::connect_timeout(&dir, Duration::from_secs(3)) {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(e) => ultimo_error = Some(e),
        }
    }
    if !hubo {
        return Err(format!("no se pudo buscar {}", destino));
    }
    Err(format!(
        "no se pudo conectar a {}:{}: {}",
        ip,
        puerto,
        ultimo_error.map(|e| e.to_string()).unwrap_or_default()
    ))
}
