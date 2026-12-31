// Mensajes cortos en binario. Cada mensaje es:
// [tipo: 1 byte][largo: 4 bytes][datos: largo bytes]

use std::io::{self, Read, Write};

pub const MOVER: u8 = 1; // i16 x, i16 y absolutos en la pantalla del cliente
pub const BOTON: u8 = 2; // u8 boton (0 izq, 1 der, 2 medio), u8 abajo (0/1)
pub const RUEDA: u8 = 3; // i16 dx, i16 dy
pub const TECLA: u8 = 4; // u8 codigo, u8 abajo (0/1)
pub const VOLVER: u8 = 5; // el puntero vuelve al anfitrion
pub const ESTADO: u8 = 6; // u8 donde esta el puntero: 1 = en el cliente, 0 = en el anfitrion
pub const TAMANO: u8 = 7; // i32 ancho, i32 alto de la pantalla del cliente
pub const PING: u8 = 8; // latido del anfitrion: "estoy vivo"
pub const PONG: u8 = 9; // respuesta del cliente al latido
pub const PORTAPAPELES: u8 = 10; // texto UTF-8 que se copio en la otra compu
pub const IMAGEN: u8 = 11; // u8 tipo (0 DIB, 1 DIBV5) + bytes de la imagen
pub const TRANSFER_INICIO: u8 = 12; // lista de archivos/carpetas que empiezan a viajar
pub const TRANSFER_DATOS: u8 = 13; // u32 id + pedazo de archivo
pub const TRANSFER_FIN: u8 = 14; // u32 id: se termino la transferencia

// Tope de un solo mensaje (para no reservar memoria por un dato corrupto).
pub const MAX_MENSAJE: usize = 80 * 1024 * 1024;

pub fn enviar(stream: &mut impl Write, tipo: u8, datos: &[u8]) -> io::Result<()> {
    if datos.len() > MAX_MENSAJE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "mensaje demasiado grande",
        ));
    }
    // Un solo write por mensaje: menos llamadas y menos delay.
    let mut paquete = Vec::with_capacity(5 + datos.len());
    paquete.push(tipo);
    paquete.extend_from_slice(&(datos.len() as u32).to_le_bytes());
    paquete.extend_from_slice(datos);
    stream.write_all(&paquete)?;
    stream.flush()
}

#[allow(dead_code)]
pub fn recibir(stream: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    let mut cabecera = [0u8; 5];
    stream.read_exact(&mut cabecera)?;
    let largo = u32::from_le_bytes([cabecera[1], cabecera[2], cabecera[3], cabecera[4]]) as usize;
    if largo > MAX_MENSAJE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "mensaje demasiado grande"));
    }
    let mut datos = vec![0u8; largo];
    if largo > 0 {
        stream.read_exact(&mut datos)?;
    }
    Ok((cabecera[0], datos))
}

pub fn mover_bytes(dx: i16, dy: i16) -> [u8; 4] {
    let mut b = [0u8; 4];
    b[0..2].copy_from_slice(&dx.to_le_bytes());
    b[2..4].copy_from_slice(&dy.to_le_bytes());
    b
}

pub fn rueda_bytes(dx: i16, dy: i16) -> [u8; 4] {
    let mut b = [0u8; 4];
    b[0..2].copy_from_slice(&dx.to_le_bytes());
    b[2..4].copy_from_slice(&dy.to_le_bytes());
    b
}

pub fn leer_rueda(datos: &[u8]) -> Option<(i16, i16)> {
    leer_mover(datos)
}

pub fn tamano_bytes(ancho: i32, alto: i32) -> [u8; 8] {
    let mut b = [0u8; 8];
    b[0..4].copy_from_slice(&ancho.to_le_bytes());
    b[4..8].copy_from_slice(&alto.to_le_bytes());
    b
}

pub fn leer_tamano(datos: &[u8]) -> Option<(i32, i32)> {
    if datos.len() != 8 {
        return None;
    }
    let ancho = i32::from_le_bytes([datos[0], datos[1], datos[2], datos[3]]);
    let alto = i32::from_le_bytes([datos[4], datos[5], datos[6], datos[7]]);
    // Nada real mide menos de 320x200 ni mas de 32767 (lo que entra en MOVER).
    if !(320..=32767).contains(&ancho) || !(200..=32767).contains(&alto) {
        return None;
    }
    Some((ancho, alto))
}

// BOTON: u8 boton (0 izq, 1 der, 2 medio, 3 atras, 4 adelante), u8 abajo (0/1).
pub fn leer_boton(datos: &[u8]) -> Option<(u8, bool)> {
    if datos.len() != 2 {
        return None;
    }
    let boton = datos[0];
    if boton > 4 {
        return None;
    }
    match datos[1] {
        0 => Some((boton, false)),
        1 => Some((boton, true)),
        _ => None,
    }
}

// TECLA: u8 codigo, u8 abajo (0/1).
pub fn leer_tecla(datos: &[u8]) -> Option<(u8, bool)> {
    if datos.len() != 2 {
        return None;
    }
    match datos[1] {
        0 => Some((datos[0], false)),
        1 => Some((datos[0], true)),
        _ => None,
    }
}

pub fn leer_mover(datos: &[u8]) -> Option<(i16, i16)> {
    if datos.len() < 4 {
        return None;
    }
    Some((
        i16::from_le_bytes([datos[0], datos[1]]),
        i16::from_le_bytes([datos[2], datos[3]]),
    ))
}

// Como recibir(), pero sirve para leer con tiempo de espera: si se cumple el
// tiempo devuelve Ok(None) sin perder nada (lo leido queda en `buf`).
pub fn recibir_lento(stream: &mut impl Read, buf: &mut Vec<u8>) -> Result<Option<(u8, Vec<u8>)>, ()> {
    loop {
        if buf.len() >= 5 {
            let largo = u32::from_le_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
            if largo > MAX_MENSAJE {
                return Err(());
            }
            let total = 5 + largo;
            if buf.len() >= total {
                let tipo = buf[0];
                let datos = buf[5..total].to_vec();
                buf.drain(..total);
                return Ok(Some((tipo, datos)));
            }
        }
        let mut tmp = [0u8; 65536];
        match stream.read(&mut tmp) {
            Ok(0) => return Err(()),
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut => {
                return Ok(None)
            }
            Err(_) => return Err(()),
        }
    }
}
