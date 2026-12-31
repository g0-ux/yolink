// Modo diagnostico: prueba en esta compu las dos cosas que necesita puente.
// 1. Si puede mover el cursor (inyeccion).
// 2. Si puede escuchar el mouse y el teclado (captura).
// Uso: puente diagnostico

use std::time::{Duration, Instant};

use enigo::{Coordinate, Enigo, Mouse, Settings};

pub fn correr() {
    crate::decir!("== diagnostico de puente ==");
    match Enigo::new(&Settings::default()) {
        Ok(mut enigo) => {
            let pantalla = enigo.main_display();
            match &pantalla {
                Ok((w, h)) => crate::decir!("pantalla: {}x{}", w, h),
                Err(e) => crate::decir!("pantalla: error {:?}", e),
            }
            match enigo.location() {
                Ok((x, y)) => {
                    crate::decir!("cursor ahora en: {},{}", x, y);
                    // Si el cursor esta pegado al borde derecho, se prueba hacia
                    // la izquierda: si no, no hay lugar y daria FALLA sin motivo.
                    let paso: i32 = match &pantalla {
                        Ok((w, _)) if *w > 0 && x + 80 > *w - 1 => -80,
                        _ => 80,
                    };
                    crate::decir!("moviendolo 80 px a la {}...", if paso > 0 { "derecha" } else { "izquierda" });
                    let movio = enigo.move_mouse(paso, 0, Coordinate::Rel);
                    crate::decir!("resultado de mover: {:?}", movio);
                    if let Ok((x2, y2)) = enigo.location() {
                        crate::decir!("cursor quedo en: {},{}", x2, y2);
                        if x2 != x {
                            crate::decir!("OK: la inyeccion funciona");
                        } else {
                            crate::decir!("FALLA: el cursor no se movio");
                        }
                        let _ = enigo.move_mouse(x, y, Coordinate::Abs);
                    }
                }
                Err(e) => crate::decir!("no se pudo leer la posicion del cursor: {:?}", e),
            }
        }
        Err(e) => crate::decir!("no se pudo controlar el mouse: {:?}", e),
    }

    crate::decir!("");
    crate::decir!("ahora mueve el mouse y aprieta una tecla durante 6 segundos...");
    crate::decir!("(si no aparece nada, la captura no funciona)");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = rdev::listen(move |evento| {
            let _ = tx.send(evento);
        });
    });
    let inicio = Instant::now();
    let mut total = 0u32;
    let mut mostrados = 0u32;
    while inicio.elapsed() < Duration::from_secs(6) {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(ev) => {
                total += 1;
                if mostrados < 8 {
                    crate::decir!("capturado: {:?}", ev.event_type);
                    mostrados += 1;
                }
            }
            Err(_) => {}
        }
    }
    crate::decir!("eventos capturados en 6 s: {}", total);
    if total == 0 {
        crate::decir!("FALLA: no llego ningun evento del mouse ni del teclado");
    } else {
        crate::decir!("OK: la captura funciona");
    }
}
