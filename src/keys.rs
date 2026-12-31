// Traduce teclas de rdev a un numero corto que viaja por la red,
// y del numero a una tecla de enigo para inyectarla en la otra compu.

use enigo::{Direction, Enigo, Key as EKey, Keyboard};
use rdev::Key as RKey;

pub fn codigo(k: RKey) -> Option<u8> {
    use rdev::Key as K;
    Some(match k {
        K::KeyA => 1, K::KeyB => 2, K::KeyC => 3, K::KeyD => 4, K::KeyE => 5,
        K::KeyF => 6, K::KeyG => 7, K::KeyH => 8, K::KeyI => 9, K::KeyJ => 10,
        K::KeyK => 11, K::KeyL => 12, K::KeyM => 13, K::KeyN => 14, K::KeyO => 15,
        K::KeyP => 16, K::KeyQ => 17, K::KeyR => 18, K::KeyS => 19, K::KeyT => 20,
        K::KeyU => 21, K::KeyV => 22, K::KeyW => 23, K::KeyX => 24, K::KeyY => 25,
        K::KeyZ => 26,
        K::Num0 => 27, K::Num1 => 28, K::Num2 => 29, K::Num3 => 30, K::Num4 => 31,
        K::Num5 => 32, K::Num6 => 33, K::Num7 => 34, K::Num8 => 35, K::Num9 => 36,
        K::Space => 37, K::Return => 38, K::Escape => 39, K::Backspace => 40,
        K::Tab => 41, K::ShiftLeft => 42, K::ShiftRight => 103,
        K::ControlLeft => 43, K::ControlRight => 104, K::Alt => 44, K::AltGr => 45,
        K::MetaLeft => 46, K::MetaRight => 102,
        K::LeftArrow => 47, K::RightArrow => 48, K::UpArrow => 49, K::DownArrow => 50,
        K::Delete => 51, K::Home => 52, K::End => 53, K::PageUp => 54,
        K::PageDown => 55, K::Insert => 56, K::CapsLock => 57,
        K::F1 => 58, K::F2 => 59, K::F3 => 60, K::F4 => 61, K::F5 => 62,
        K::F6 => 63, K::F7 => 64, K::F8 => 65, K::F9 => 66, K::F10 => 67,
        K::F11 => 68, K::F12 => 69,
        K::Minus => 70, K::Equal => 71, K::LeftBracket => 72,
        K::RightBracket => 73, K::BackSlash => 74, K::SemiColon => 75,
        K::Quote => 76, K::BackQuote => 77, K::Comma => 78, K::Dot => 79,
        K::Slash => 80, K::PrintScreen => 81, K::Pause => 82, K::NumLock => 83,
        // Numpad: rdev en Windows los llama Kp0..Kp9, KpPlus, etc.
        K::Kp0 => 84, K::Kp1 => 85, K::Kp2 => 86, K::Kp3 => 87, K::Kp4 => 88,
        K::Kp5 => 89, K::Kp6 => 90, K::Kp7 => 91, K::Kp8 => 92, K::Kp9 => 93,
        K::KpMultiply => 94, K::KpPlus => 95, K::KpMinus => 96,
        K::KpDelete => 97, K::KpDivide => 98, K::KpReturn => 38,
        // Por si rdev los entrega como codigos sin nombre.
        K::Unknown(v) => match v {
            0x60 => 84, 0x61 => 85, 0x62 => 86, 0x63 => 87, 0x64 => 88,
            0x65 => 89, 0x66 => 90, 0x67 => 91, 0x68 => 92, 0x69 => 93,
            0x6A => 94, 0x6B => 95, 0x6D => 96, 0x6E => 97, 0x6F => 98,
            0x5D => 99,
            0x5C => 102, // tecla Windows derecha
            // Teclas multimedia: las que suelen mandar las combinaciones con Fn.
            0xAD => 105, // silencio
            0xAE => 106, // bajar volumen
            0xAF => 107, // subir volumen
            0xB0 => 108, // siguiente
            0xB1 => 109, // anterior
            0xB2 => 110, // stop
            0xB3 => 111, // play / pausa
            0xA6 => 112, // atras (navegador)
            0xA7 => 113, // adelante
            0xA8 => 114, // actualizar
            0xA9 => 115, // detener
            0xAA => 116, // buscar
            0xAB => 117, // favoritos
            0xAC => 118, // inicio
            0xB4 => 119, // correo
            0xB5 => 120, // multimedia
            0xB6 => 121, // app 1
            0xB7 => 122, // app 2
            _ => return None,
        },
        K::ScrollLock => 100,
        // La tecla < > al lado del Shift izquierdo (teclado espanol).
        K::IntlBackslash => 101,
        _ => return None,
    })
}

pub fn tecla(c: u8) -> Option<EKey> {
    use enigo::Key as K;
    Some(match c {
        1 => K::A, 2 => K::B, 3 => K::C,
        4 => K::D, 5 => K::E, 6 => K::F,
        7 => K::G, 8 => K::H, 9 => K::I,
        10 => K::J, 11 => K::K, 12 => K::L,
        13 => K::M, 14 => K::N, 15 => K::O,
        16 => K::P, 17 => K::Q, 18 => K::R,
        19 => K::S, 20 => K::T, 21 => K::U,
        22 => K::V, 23 => K::W, 24 => K::X,
        25 => K::Y, 26 => K::Z,
        27 => K::Num0, 28 => K::Num1, 29 => K::Num2,
        30 => K::Num3, 31 => K::Num4, 32 => K::Num5,
        33 => K::Num6, 34 => K::Num7, 35 => K::Num8,
        36 => K::Num9,
        37 => K::Space, 38 => K::Return, 39 => K::Escape, 40 => K::Backspace,
        41 => K::Tab, 42 => K::LShift, 43 => K::LControl, 44 => K::LMenu,
        45 => K::RMenu, 46 => K::Meta,
        47 => K::LeftArrow, 48 => K::RightArrow, 49 => K::UpArrow,
        50 => K::DownArrow, 51 => K::Delete, 52 => K::Home, 53 => K::End,
        54 => K::PageUp, 55 => K::PageDown, 56 => K::Insert, 57 => K::CapsLock,
        58 => K::F1, 59 => K::F2, 60 => K::F3, 61 => K::F4, 62 => K::F5,
        63 => K::F6, 64 => K::F7, 65 => K::F8, 66 => K::F9, 67 => K::F10,
        68 => K::F11, 69 => K::F12,
        70 => K::OEMMinus, 71 => K::OEMPlus, 72 => K::OEM4,
        73 => K::OEM6, 74 => K::OEM5, 75 => K::OEM1,
        76 => K::OEM7, 77 => K::OEM3, 78 => K::OEMComma,
        79 => K::OEMPeriod, 80 => K::OEM2,
        81 => K::Snapshot, 82 => K::Pause, 83 => K::Numlock,
        84 => K::Numpad0, 85 => K::Numpad1, 86 => K::Numpad2, 87 => K::Numpad3,
        88 => K::Numpad4, 89 => K::Numpad5, 90 => K::Numpad6, 91 => K::Numpad7,
        92 => K::Numpad8, 93 => K::Numpad9, 94 => K::Multiply, 95 => K::Add,
        96 => K::Subtract, 97 => K::Decimal, 98 => K::Divide, 99 => K::Apps,
        100 => K::Scroll, 101 => K::OEM102,
        102 => K::RWin, 103 => K::RShift, 104 => K::RControl,
        105 => K::VolumeMute, 106 => K::VolumeDown, 107 => K::VolumeUp,
        108 => K::MediaNextTrack, 109 => K::MediaPrevTrack,
        110 => K::MediaStop, 111 => K::MediaPlayPause,
        112 => K::BrowserBack, 113 => K::BrowserForward,
        114 => K::BrowserRefresh, 115 => K::BrowserStop,
        116 => K::BrowserSearch, 117 => K::BrowserFavorites,
        118 => K::BrowserHome, 119 => K::LaunchMail,
        120 => K::LaunchMediaSelect, 121 => K::LaunchApp1,
        122 => K::LaunchApp2,
        _ => return None,
    })
}

// Inyecta una tecla en esta compu. Casi todas van por enigo; las que Windows
// marca como "extendidas" (Windows izquierda y derecha, y la tecla Menu) no
// llevan esa marca en enigo y pueden no funcionar, asi que van por su codigo
// de scan con la marca puesta.
pub fn inyectar(enigo: &mut Enigo, codigo: u8, abajo: bool) {
    let dir = if abajo { Direction::Press } else { Direction::Release };
    let scan_extendido = match codigo {
        46 => Some(0xDB),  // Windows izquierda: scan 0x5B con la marca extendida
        102 => Some(0xDC), // Windows derecha: scan 0x5C
        99 => Some(0xDD),  // Menu: scan 0x5D
        _ => None,
    };
    if let Some(scan) = scan_extendido {
        let _ = enigo.raw(scan, dir);
        return;
    }
    if let Some(tecla) = tecla(codigo) {
        let _ = enigo.key(tecla, dir);
    }
}
