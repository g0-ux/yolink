// Logica pura del cursor virtual: se puede probar sin mouse ni red.

use crate::config::Borde;

#[derive(Debug, PartialEq)]
pub enum Avance {
    Mover(i32, i32),
    Quedar,
    Volver,
}

// Aplica un movimiento (dx, dy) al cursor virtual que esta en (vx, vy) dentro
// de una pantalla de w x h. Si se empuja hacia afuera por el borde de entrada,
// pide volver. Si queda en el mismo lugar, no hay nada que mandar.
pub fn avanzar_virtual(
    vx: i32,
    vy: i32,
    dx: i32,
    dy: i32,
    w: i32,
    h: i32,
    entrada: Borde,
) -> Avance {
    if dx == 0 && dy == 0 {
        return Avance::Quedar;
    }
    if w <= 0 || h <= 0 {
        return Avance::Quedar;
    }
    let volver = match entrada {
        Borde::Izquierda => vx <= 0 && dx < 0,
        Borde::Derecha => vx >= w - 1 && dx > 0,
        Borde::Arriba => vy <= 0 && dy < 0,
        Borde::Abajo => vy >= h - 1 && dy > 0,
    };
    if volver {
        return Avance::Volver;
    }
    // Sumar en i64 para que un movimiento enorme no desborde i32.
    let nx = (vx as i64 + dx as i64).clamp(0, w as i64 - 1) as i32;
    let ny = (vy as i64 + dy as i64).clamp(0, h as i64 - 1) as i32;
    if nx == vx && ny == vy {
        Avance::Quedar
    } else {
        Avance::Mover(nx, ny)
    }
}

// Redondea una posicion a lo que entra en el mensaje MOVER (i16).
pub fn para_mover(v: i32) -> i16 {
    v.clamp(0, 32767) as i16
}
