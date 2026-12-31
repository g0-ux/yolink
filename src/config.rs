// Ajustes de Yolink. Se leen de yolink.txt, en la misma carpeta que el exe.
// Si el archivo no existe, se crea con los valores de la tabla.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

pub const ARCHIVO: &str = "yolink.txt";
pub const ARCHIVO_VIEJO: &str = "puente.txt";
const URL_VIEJA: &str = "https://raw.githubusercontent.com/g0-ux/puente/main/version.txt";

// Tabla de ajustes por defecto.
pub const AJUSTES: Tabla = Tabla {
    modo: "anfitrion",
    segundo_plano: true,
    logs: false,
    portapapeles: true,
    actualizar: true,
    actualizar_url: "https://raw.githubusercontent.com/g0-ux/yolink/main/version.txt",
    puerto: 47800,
    puerto_descubrimiento: 47801,
    borde: Borde::Derecha,
    ip: "",
    ping_por_segundo: 500,
};

pub struct Tabla {
    pub modo: &'static str,        // anfitrion o cliente (para abrir el .exe sin argumentos)
    pub segundo_plano: bool,       // correr oculto con icono en la bandeja (si no, ventana normal)
    pub logs: bool,                // guardar los mensajes en yolink.log
    pub portapapeles: bool,        // compartir el portapapeles entre las dos compus
    pub actualizar: bool,          // buscar version nueva al arrancar
    pub actualizar_url: &'static str, // direccion fija del version.txt
    pub puerto: u16,                // puerto TCP por donde viajan mouse y teclado
    pub puerto_descubrimiento: u16, // puerto UDP para que se encuentren solas
    pub borde: Borde,               // por donde sale el puntero
    pub ip: &'static str,           // IP del anfitrion; vacio = buscar sola
    pub ping_por_segundo: u16,      // cuantas veces por segundo se manda el movimiento
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Borde {
    Izquierda,
    Derecha,
    Arriba,
    Abajo,
}

impl Borde {
    pub fn texto(&self) -> &'static str {
        match self {
            Borde::Izquierda => "izquierda",
            Borde::Derecha => "derecha",
            Borde::Arriba => "arriba",
            Borde::Abajo => "abajo",
        }
    }
}

#[derive(Clone)]
pub struct Config {
    pub modo: String,
    pub segundo_plano: bool,
    pub logs: bool,
    pub portapapeles: bool,
    pub actualizar: bool,
    pub actualizar_url: String,
    pub puerto: u16,
    pub puerto_descubrimiento: u16,
    pub borde: Borde,
    pub ip: String,
    pub ping_por_segundo: u16,
}

impl Config {
    // Cada cuanto se manda lo juntado, segun ping_por_segundo.
    pub fn cada(&self) -> Duration {
        let pps = (self.ping_por_segundo as u64).clamp(1, 1000);
        // Entre 1 y 8 ms: nunca mas lento que 8 ms por mas bajo que este el ajuste.
        Duration::from_millis((1000 / pps).clamp(1, 8))
    }

    pub fn cargar() -> Config {
        migrar_archivo_viejo();
        let mut cfg = Config {
            modo: AJUSTES.modo.to_string(),
            segundo_plano: AJUSTES.segundo_plano,
            logs: AJUSTES.logs,
            portapapeles: AJUSTES.portapapeles,
            actualizar: AJUSTES.actualizar,
            actualizar_url: AJUSTES.actualizar_url.to_string(),
            puerto: AJUSTES.puerto,
            puerto_descubrimiento: AJUSTES.puerto_descubrimiento,
            borde: AJUSTES.borde,
            ip: AJUSTES.ip.to_string(),
            ping_por_segundo: AJUSTES.ping_por_segundo,
        };
        let ruta = ruta_archivo();
        if !ruta.exists() {
            let _ = fs::write(&ruta, texto_por_defecto());
            return cfg;
        }
        let Ok(bytes) = fs::read(&ruta) else {
            return cfg;
        };
        aplicar_bytes(&mut cfg, &bytes);
        // Los dos puertos no pueden ser el mismo: el TCP y el UDP chocarian.
        if cfg.puerto == cfg.puerto_descubrimiento {
            cfg.puerto_descubrimiento = AJUSTES.puerto_descubrimiento;
            if cfg.puerto == cfg.puerto_descubrimiento {
                cfg.puerto = AJUSTES.puerto;
            }
        }
        cfg
    }
}

// Aplica el contenido tal cual salga del archivo, aunque no sea UTF-8 valido
// (por ejemplo un yolink.txt guardado como ANSI en Windows).
pub fn aplicar_bytes(cfg: &mut Config, bytes: &[u8]) {
    let texto = String::from_utf8_lossy(bytes);
    aplicar(cfg, &texto);
}

// Lee un si/no de yolink.txt. Acepta si, si, true, 1, on / no, false, 0, off.
fn si_o_no(valor: &str) -> Option<bool> {
    match valor.to_lowercase().as_str() {
        "si" | "sí" | "s" | "true" | "1" | "on" | "yes" => Some(true),
        "no" | "n" | "false" | "0" | "off" => Some(false),
        _ => None,
    }
}

// Saca un comentario de fin de linea: solo cuenta un # al principio o despues
// de un espacio, asi una URL con # no se corta.
fn sin_comentario(valor: &str) -> &str {
    let bytes = valor.as_bytes();
    let mut corte = valor.len();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'#' && (i == 0 || bytes[i - 1].is_ascii_whitespace()) {
            corte = i;
            break;
        }
    }
    valor[..corte].trim()
}

// Aplica el texto de yolink.txt sobre la configuracion. Los valores invalidos
// se ignoran y queda el valor por defecto.
pub fn aplicar(cfg: &mut Config, contenido: &str) {
        // Si el archivo se guardo con BOM (algunos editores lo ponen), sacarlo.
        let contenido = contenido.strip_prefix('\u{feff}').unwrap_or(contenido);
        for linea in contenido.lines() {
            let linea = linea.trim();
            if linea.is_empty() || linea.starts_with('#') {
                continue;
            }
            let Some((clave, valor)) = linea.split_once('=') else {
                continue;
            };
            let clave = clave.trim().to_lowercase();
            // Lo que venga despues de # (con un espacio antes) es comentario;
            // un # pegado al valor (por ejemplo en una URL) es parte del valor.
            let valor = sin_comentario(valor);
            match clave.as_str() {
                "modo" => match valor.to_lowercase().as_str() {
                    "anfitrion" | "anfitrión" | "host" => cfg.modo = "anfitrion".to_string(),
                    "cliente" | "client" => cfg.modo = "cliente".to_string(),
                    _ => {}
                },
                "segundo_plano" => {
                    if let Some(v) = si_o_no(valor) {
                        cfg.segundo_plano = v;
                    }
                }
                "logs" => {
                    if let Some(v) = si_o_no(valor) {
                        cfg.logs = v;
                    }
                }
                "portapapeles" => {
                    if let Some(v) = si_o_no(valor) {
                        cfg.portapapeles = v;
                    }
                }
                "actualizar" => {
                    if let Some(v) = si_o_no(valor) {
                        cfg.actualizar = v;
                    }
                }
                "actualizar_url" => {
                    if url_segura(valor) {
                        cfg.actualizar_url = valor.to_string();
                    }
                }
                "puerto" => {
                    if let Ok(v) = valor.parse::<u16>() {
                        if v != 0 {
                            cfg.puerto = v;
                        }
                    }
                }
                "puerto_descubrimiento" => {
                    if let Ok(v) = valor.parse::<u16>() {
                        if v != 0 {
                            cfg.puerto_descubrimiento = v;
                        }
                    }
                }
                "ip" => {
                    let v = valor.to_lowercase();
                    if v == "auto" || v == "automatica" || v == "automática" || v == "automatico" {
                        cfg.ip = String::new();
                    } else if ip_valida(valor) {
                        cfg.ip = valor.to_string();
                    }
                }
                "ping_por_segundo" => {
                    if let Ok(v) = valor.parse::<u16>() {
                        if (1..=1000).contains(&v) {
                            cfg.ping_por_segundo = v;
                        }
                    }
                }
                "borde" => {
                    match valor.to_lowercase().as_str() {
                        "izquierda" => cfg.borde = Borde::Izquierda,
                        "arriba" => cfg.borde = Borde::Arriba,
                        "abajo" => cfg.borde = Borde::Abajo,
                        "derecha" => cfg.borde = Borde::Derecha,
                        _ => {}
                    }
                }
                _ => {}
            }
        }
}

// Solo http o https, sin espacios ni caracteres de control: una URL rara
// (file://, pipe, etc.) no tiene que poder colarse en la configuracion.
pub fn url_segura(valor: &str) -> bool {
    let v = valor.trim();
    let min = v.to_ascii_lowercase();
    if !(min.starts_with("http://") || min.starts_with("https://")) {
        return false;
    }
    if v.len() > 500 || v.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '<' || c == '>' || c == '\\') {
        return false;
    }
    let resto = if min.starts_with("https://") { &v[8..] } else { &v[7..] };
    !resto.is_empty() && resto.split('/').next().map(|h| !h.is_empty()).unwrap_or(false)
}

// Una IP o un nombre de equipo simple: letras, numeros, puntos, guiones y dos
// puntos (IPv6), sin espacios ni caracteres de control.
pub fn ip_valida(valor: &str) -> bool {
    let v = valor.trim();
    if v.is_empty() || v.len() > 64 {
        return false;
    }
    v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == ':' || c == '_') && !v.starts_with('-')
}

// Quita saltos de linea y espacios raros para que un valor no rompa yolink.txt.
fn una_linea(valor: &str) -> String {
    valor.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string()
}

// Carpeta del .exe; si no se puede, la carpeta actual.
fn carpeta_base() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.to_path_buf();
        }
    }
    PathBuf::from(".")
}

// La URL vieja del repo se actualiza sola; una URL puesta a mano se respeta.
pub fn texto_migrado(texto: &str) -> String {
    if texto.contains(URL_VIEJA) && !texto.contains(AJUSTES.actualizar_url) {
        texto.replace(URL_VIEJA, AJUSTES.actualizar_url)
    } else {
        texto.to_string()
    }
}

// Si viene de una version vieja (puente.txt) y todavia no hay yolink.txt, pasa
// los ajustes al archivo nuevo sin perder nada.
pub fn migrar_archivo_viejo() {
    let dir = carpeta_base();
    let nuevo = dir.join(ARCHIVO);
    let viejo = dir.join(ARCHIVO_VIEJO);
    if nuevo.exists() || !viejo.exists() {
        return;
    }
    let Ok(bytes) = fs::read(&viejo) else {
        return;
    };
    let texto = String::from_utf8_lossy(&bytes).to_string();
    let actualizado = texto_migrado(&texto);
    if fs::write(&nuevo, actualizado).is_ok() {
        let _ = fs::remove_file(&viejo);
    }
}

// El txt se busca junto al exe; si no esta, en la carpeta actual.
pub fn ruta_archivo() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let junto = dir.join(ARCHIVO);
            if junto.exists() {
                return junto;
            }
            let actual = PathBuf::from(ARCHIVO);
            if actual.exists() {
                return actual;
            }
            return junto;
        }
    }
    PathBuf::from(ARCHIVO)
}

fn si_no(v: bool) -> &'static str {
    if v { "si" } else { "no" }
}

fn texto_por_defecto() -> String {
    format!(
        "# Yolink: ajustes\n# modo = anfitrion o cliente: lo que hace este .exe si lo abris con doble clic\n# segundo_plano = si: corre sin ventana, con un icono al lado del reloj. no: ventana normal\n# logs = si: guarda los mensajes en yolink.log (no: no guarda nada)\n# portapapeles = si: lo que copias en una compu aparece en la otra (no: no comparte)\n# actualizar = si: al arrancar busca una version nueva y la instala sola\n# borde = por donde sale el puntero: izquierda, derecha, arriba o abajo\n# ip = IP del anfitrion (vacio = se busca solo en la red)\nmodo = {}\nsegundo_plano = {}\nlogs = {}\nportapapeles = {}\nactualizar = {}\npuerto = {}\npuerto_descubrimiento = {}\nborde = {}\nip =\nping_por_segundo = {}\nactualizar_url = {}\n",
        AJUSTES.modo,
        si_no(AJUSTES.segundo_plano),
        si_no(AJUSTES.logs),
        si_no(AJUSTES.portapapeles),
        si_no(AJUSTES.actualizar),
        AJUSTES.puerto,
        AJUSTES.puerto_descubrimiento,
        AJUSTES.borde.texto(),
        AJUSTES.ping_por_segundo,
        AJUSTES.actualizar_url
    )
}

// Arma el texto final de yolink.txt sin perder los comentarios ni las lineas
// que no conocemos. Actualiza las claves que ya estan y agrega las que faltan.
pub fn guardar(cfg: &Config) -> Result<(), String> {
    migrar_archivo_viejo();
    let ruta = ruta_archivo();
    let existente = fs::read(&ruta)
        .map(|b| String::from_utf8_lossy(&b).to_string())
        .unwrap_or_default();
    let salida = texto_guardado(&existente, cfg);
    fs::write(&ruta, salida).map_err(|e| format!("no se pudo guardar {}: {}", ARCHIVO, e))
}

// Version sin archivos de guardar(), para poder probarla facil.
pub fn texto_guardado(existente: &str, cfg: &Config) -> String {
    let existente = existente.strip_prefix('\u{feff}').unwrap_or(existente);
    let valores: [(&str, String); 11] = [
        ("actualizar", si_no(cfg.actualizar).to_string()),
        ("actualizar_url", una_linea(&cfg.actualizar_url)),
        ("borde", cfg.borde.texto().to_string()),
        ("ip", una_linea(&cfg.ip)),
        ("logs", si_no(cfg.logs).to_string()),
        ("modo", una_linea(&cfg.modo)),
        ("ping_por_segundo", cfg.ping_por_segundo.to_string()),
        ("portapapeles", si_no(cfg.portapapeles).to_string()),
        ("puerto", cfg.puerto.to_string()),
        ("puerto_descubrimiento", cfg.puerto_descubrimiento.to_string()),
        ("segundo_plano", si_no(cfg.segundo_plano).to_string()),
    ];
    let mut vistos: Vec<&str> = Vec::new();
    let mut salida = String::new();
    if !existente.trim().is_empty() {
        for linea in existente.lines() {
            let recortada = linea.trim();
            let clave = if recortada.starts_with('#') || !recortada.contains('=') {
                None
            } else {
                recortada.split_once('=').map(|(c, _)| c.trim().to_lowercase())
            };
            match clave {
                Some(ref k) => match valores.iter().find(|(nombre, _)| *nombre == k.as_str()) {
                    Some((nombre, valor)) if !vistos.contains(nombre) => {
                        salida.push_str(&format!("{} = {}\n", nombre, valor));
                        vistos.push(nombre);
                    }
                    Some(_) => {}
                    None => {
                        salida.push_str(linea);
                        salida.push('\n');
                    }
                },
                None => {
                    salida.push_str(linea);
                    salida.push('\n');
                }
            }
        }
    } else {
        // Archivo nuevo: solo los comentarios; las claves se agregan abajo.
        for linea in texto_por_defecto().lines() {
            if linea.trim_start().starts_with('#') {
                salida.push_str(linea);
                salida.push('\n');
            }
        }
    }
    for (nombre, valor) in &valores {
        if !vistos.contains(nombre) {
            salida.push_str(&format!("{} = {}\n", nombre, valor));
        }
    }
    salida
}
