// Portapapeles compartido: texto, imagenes, archivos y carpetas.
// Se vigila el numero de secuencia del portapapeles (cambia en cada copia) y
// solo se lee el contenido cuando cambio. Lo que llega de la otra compu se
// anota como ultimo para no reenviarlo y que no rebote en circulos.
//
// Los archivos y carpetas viajan por pedazos (TRANSFER_INICIO / DATOS / FIN)
// y se recrean tal cual en Descargas\Puente de la otra compu.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

// Tope del texto que viaja.
pub const MAX_TEXTO: usize = 5_000_000;
// Tope de una imagen (CF_DIB / CF_DIBV5).
pub const MAX_IMAGEN: usize = 64 * 1024 * 1024;
// Pedazo de archivo que viaja en cada mensaje.
pub const PEDAZO: usize = 128 * 1024;
// A partir de este peso se pregunta antes de mandar.
pub const GRANDE: u64 = 500 * 1024 * 1024;

// Lo que se copio en esta compu (o se va a pegar en la otra).
#[derive(Debug)]
pub enum Item {
    Texto(String),
    // tipo (0 = DIB, 1 = DIBV5) y los bytes crudos.
    Imagen(u8, Vec<u8>),
    Archivos(Vec<PathBuf>),
}

struct Estado {
    seq: u32,
    iniciado: bool,
    huella: Option<Huella>,
    // Veces seguidas que cambio el portapapeles y no se pudo leer nada (por
    // ejemplo un formato que no manejamos): despues de unas se da por visto.
    intentos: u8,
}

#[derive(PartialEq)]
enum Huella {
    Texto(String),
    Imagen(u8, usize, u64),
    Archivos(Vec<String>),
}

static ESTADO: OnceLock<Mutex<Estado>> = OnceLock::new();
static SIGUIENTE_ID: AtomicU32 = AtomicU32::new(1);

fn estado() -> &'static Mutex<Estado> {
    ESTADO.get_or_init(|| {
        Mutex::new(Estado {
            seq: 0,
            iniciado: false,
            huella: None,
            intentos: 0,
        })
    })
}

fn huella_imagen(tipo: u8, datos: &[u8]) -> Huella {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in datos {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    Huella::Imagen(tipo, datos.len(), h)
}

// Devuelve lo copiado si es nuevo en esta compu (y no es lo que acabamos de
// recibir de la otra).
pub fn revisar() -> Option<Item> {
    imp::revisar()
}

// Pone en el portapapeles de esta compu el texto que llego de la otra.
pub fn aplicar_texto(texto: &str) {
    if texto.is_empty() || texto.len() > MAX_TEXTO {
        return;
    }
    let Ok(mut e) = estado().lock() else {
        return;
    };
    e.iniciado = true;
    e.huella = Some(Huella::Texto(texto.to_string()));
    imp::poner_texto(texto);
    e.seq = imp::secuencia();
}

// Pone una imagen que llego de la otra.
pub fn aplicar_imagen(tipo: u8, datos: &[u8]) {
    if tipo > 1 || datos.is_empty() || datos.len() > MAX_IMAGEN {
        return;
    }
    let Ok(mut e) = estado().lock() else {
        return;
    };
    e.iniciado = true;
    e.huella = Some(huella_imagen(tipo, datos));
    imp::poner_imagen(tipo, datos);
    e.seq = imp::secuencia();
}

// Pregunta en pantalla si mandar algo muy grande. Devuelve true si dice que si.
pub fn confirmar_grande(total: u64, cantidad: usize) -> bool {
    let peso = if total >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", total as f64 / (1024.0 * 1024.0 * 1024.0))
    } else {
        format!("{} MB", total / (1024 * 1024))
    };
    let texto = format!(
        "puente: vas a mandar {} ({} archivos/carpetas) a la otra compu.\n\n¿Mandarlos?",
        peso, cantidad
    );
    imp::preguntar(&texto)
}

// Cuantos archivos y cuanto pesa lo copiado (para el aviso de muy grande).
pub fn medir(paths: &[PathBuf]) -> (usize, u64) {
    let mut cantidad = 0usize;
    let mut total = 0u64;
    let mut visitados: HashSet<PathBuf> = HashSet::new();
    for p in paths {
        medir_uno(p, &mut cantidad, &mut total, &mut visitados, 0);
    }
    (cantidad, total)
}

fn medir_uno(
    p: &std::path::Path,
    cantidad: &mut usize,
    total: &mut u64,
    visitados: &mut HashSet<PathBuf>,
    profundidad: u32,
) {
    // Demasiados niveles (o un junction raro que no se pudo resolver): cortar.
    if profundidad > 64 || *cantidad > 500_000 {
        return;
    }
    let Ok(meta) = std::fs::metadata(p) else {
        return;
    };
    if meta.is_dir() {
        // No entrar dos veces a la misma carpeta (un acceso directo o junction
        // puede apuntar a una carpeta de arriba y armar un circulo sin fin).
        match std::fs::canonicalize(p) {
            Ok(canon) => {
                if !visitados.insert(canon) {
                    return;
                }
            }
            Err(_) => return,
        }
        *cantidad += 1;
        if let Ok(leer) = std::fs::read_dir(p) {
            for hijo in leer.flatten() {
                medir_uno(&hijo.path(), cantidad, total, visitados, profundidad + 1);
            }
        }
    } else {
        *cantidad += 1;
        *total = total.saturating_add(meta.len());
    }
}

// Un envio de archivos por pedazos.
pub struct Envio {
    id: u32,
    archivos: Vec<(PathBuf, u64)>,
    idx: usize,
    actual: Option<std::fs::File>,
    restante: u64,
    // Ceros que faltan mandar por un archivo que no se pudo abrir o se corto.
    relleno: u64,
}

impl Envio {
    // Arma los datos del mensaje TRANSFER_INICIO y el envio listo para mandar
    // archivos con siguiente().
    pub fn nuevo(paths: &[PathBuf]) -> Option<(Vec<u8>, Envio)> {
        let id = SIGUIENTE_ID.fetch_add(1, Ordering::Relaxed);
        let mut entradas: Vec<(String, bool, u64)> = Vec::new();
        let mut archivos: Vec<(PathBuf, u64)> = Vec::new();
        let mut visitados: HashSet<PathBuf> = HashSet::new();
        // Nombres de primer nivel ya usados: si se copian dos archivos con el
        // mismo nombre de carpetas distintas, el segundo se renombra para que
        // no se pisen en la otra compu.
        let mut usados: HashSet<String> = HashSet::new();
        for p in paths {
            let Some(nombre) = p.file_name() else {
                continue;
            };
            let mut nombre = nombre.to_string_lossy().to_string();
            if usados.contains(&nombre.to_lowercase()) {
                let base_nombre = nombre.clone();
                let mut n = 2usize;
                loop {
                    let candidato = format!("{} ({})", base_nombre, n);
                    if !usados.contains(&candidato.to_lowercase()) {
                        nombre = candidato;
                        break;
                    }
                    n += 1;
                }
            }
            usados.insert(nombre.to_lowercase());
            agregar_entrada(p, &nombre, &mut entradas, &mut archivos, &mut visitados, 0);
        }
        if entradas.is_empty() {
            return None;
        }
        let mut inicio = Vec::new();
        inicio.extend_from_slice(&id.to_le_bytes());
        inicio.extend_from_slice(&(entradas.len() as u32).to_le_bytes());
        for (ruta, es_dir, tam) in &entradas {
            inicio.push(if *es_dir { 1 } else { 0 });
            inicio.extend_from_slice(&tam.to_le_bytes());
            inicio.extend_from_slice(&(ruta.len() as u32).to_le_bytes());
            inicio.extend_from_slice(ruta.as_bytes());
        }
        Some((
            inicio,
            Envio {
                id,
                archivos,
                idx: 0,
                actual: None,
                restante: 0,
                relleno: 0,
            },
        ))
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    // Siguiente pedazo de archivo (datos del mensaje TRANSFER_DATOS), o None
    // cuando ya se mandaron todos.
    pub fn siguiente(&mut self) -> Option<Vec<u8>> {
        loop {
            if self.relleno > 0 {
                // Los ceros van de a pedazos chicos, igual que los datos, para
                // no armar un bloque enorme de una sola vez.
                let n = PEDAZO.min(self.relleno as usize);
                let mut datos = Vec::with_capacity(4 + n);
                datos.extend_from_slice(&self.id.to_le_bytes());
                datos.resize(4 + n, 0);
                self.relleno -= n as u64;
                return Some(datos);
            }
            if self.actual.is_none() {
                let (ruta, tam) = self.archivos.get(self.idx)?;
                if *tam == 0 {
                    self.idx += 1;
                    continue;
                }
                match std::fs::File::open(ruta) {
                    Ok(f) => {
                        self.actual = Some(f);
                        self.restante = *tam;
                    }
                    Err(_) => {
                        // Si el archivo desaparecio o no se puede leer, igual se
                        // mandan ceros de su tamano: la otra compu espera esos
                        // bytes y si no, se corren todos los archivos siguientes.
                        self.idx += 1;
                        self.relleno = *tam;
                        continue;
                    }
                }
            }
            use std::io::Read;
            let mut pedazo = vec![0u8; PEDAZO.min(self.restante as usize)];
            let f = self.actual.as_mut()?;
            match f.read(&mut pedazo) {
                Ok(0) | Err(_) => {
                    // El archivo se acorto: mandar ceros por lo que falta para
                    // que la otra compu siga recibiendo en orden.
                    let faltan = self.restante;
                    self.actual = None;
                    self.restante = 0;
                    self.idx += 1;
                    self.relleno = faltan;
                    continue;
                }
                Ok(n) => {
                    pedazo.truncate(n);
                    self.restante = self.restante.saturating_sub(n as u64);
                    if self.restante == 0 {
                        self.actual = None;
                        self.idx += 1;
                    }
                    let mut datos = Vec::with_capacity(4 + n);
                    datos.extend_from_slice(&self.id.to_le_bytes());
                    datos.extend_from_slice(&pedazo);
                    return Some(datos);
                }
            }
        }
    }
}

fn agregar_entrada(
    p: &std::path::Path,
    rel: &str,
    entradas: &mut Vec<(String, bool, u64)>,
    archivos: &mut Vec<(PathBuf, u64)>,
    visitados: &mut HashSet<PathBuf>,
    profundidad: u32,
) {
    if profundidad > 64 || entradas.len() > 500_000 {
        return;
    }
    let Ok(meta) = std::fs::metadata(p) else {
        return;
    };
    if meta.is_dir() {
        match std::fs::canonicalize(p) {
            Ok(canon) => {
                if !visitados.insert(canon) {
                    return;
                }
            }
            Err(_) => return,
        }
        entradas.push((rel.to_string(), true, 0));
        if let Ok(leer) = std::fs::read_dir(p) {
            for hijo in leer.flatten() {
                let ruta = hijo.path();
                if let Some(nombre) = ruta.file_name() {
                    let sub = format!("{}\\{}", rel, nombre.to_string_lossy());
                    agregar_entrada(&ruta, &sub, entradas, archivos, visitados, profundidad + 1);
                }
            }
        }
    } else {
        let tam = meta.len();
        entradas.push((rel.to_string(), false, tam));
        archivos.push((p.to_path_buf(), tam));
    }
}

// Limpia una ruta relativa que llega de la otra compu: nada de "..", rutas
// absolutas, unidades (C:) ni nombres vacios.
fn nombre_reservado(parte: &str) -> bool {
    let base = parte.split('.').next().unwrap_or("").trim().to_uppercase();
    match base.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" => true,
        _ => {
            let b = base.as_bytes();
            b.len() == 4
                && (base.starts_with("COM") || base.starts_with("LPT"))
                && (b'1'..=b'9').contains(&b[3])
        }
    }
}

fn sanitizar_rel(r: &str) -> Option<String> {
    if r.is_empty() || r.len() > 4096 {
        return None;
    }
    let mut partes: Vec<&str> = Vec::new();
    for parte in r.split(['\\', '/']) {
        if parte.is_empty() || parte == "." || parte == ".." || parte.len() > 255 {
            return None;
        }
        // Caracteres que Windows no acepta en nombres, controles, y puntos o
        // espacios al final (Windows los recorta y podria pisar otro archivo).
        if parte.chars().any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')) {
            return None;
        }
        if parte.ends_with('.') || parte.ends_with(' ') || parte.starts_with(' ') {
            return None;
        }
        if nombre_reservado(parte) {
            return None;
        }
        partes.push(parte);
    }
    if partes.is_empty() || partes.len() > 128 {
        return None;
    }
    Some(partes.join("\\"))
}

// Recrea en esta compu los archivos que llegan de la otra.
// Se le va dando inicio / datos / fin tal como llegan.
pub struct Recepcion {
    id: u32,
    base: PathBuf,
    // (ruta relativa final, es_dir, tamano)
    entradas: Vec<(String, bool, u64)>,
    // Indice del archivo que se esta esperando / escribiendo.
    idx_archivo: usize,
    actual: Option<std::fs::File>,
    actual_ruta: Option<PathBuf>,
    restante: u64,
    // Bytes que se tiran de un archivo que no se pudo crear o escribir.
    descartar: u64,
    // Archivos con contenido que todavia no estan completos (se borran si la
    // transferencia se corta).
    pendientes: Vec<PathBuf>,
    // Rutas de lo que quedo en la raiz (para dejarlo en el portapapeles).
    raices: Vec<PathBuf>,
    // Lo que se creo de cero, para borrarlo si la transferencia se corta.
    creados: Vec<PathBuf>,
    // Se marco al recibir el FIN con todo completo.
    completa: bool,
}

impl Drop for Recepcion {
    fn drop(&mut self) {
        self.actual = None;
        if self.completa {
            return;
        }
        for p in self.pendientes.drain(..) {
            let _ = std::fs::remove_file(p);
        }
        // Lo que se alcanzo a crear a medias tambien se limpia (primero los
        // archivos y despues las carpetas, de la mas profunda a la raiz).
        let mut restantes: Vec<PathBuf> = self.creados.drain(..).collect();
        restantes.sort_by(|a, b| b.components().count().cmp(&a.components().count()));
        // Primero todos los archivos, despues las carpetas de adentro hacia afuera.
        for p in restantes.iter().filter(|p| !p.is_dir()) {
            let _ = std::fs::remove_file(p);
        }
        for p in restantes.iter().filter(|p| p.is_dir()) {
            let _ = std::fs::remove_dir(p);
        }
    }
}

impl Recepcion {
    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn iniciar(datos: &[u8]) -> Option<Recepcion> {
        if datos.len() < 8 {
            return None;
        }
        let id = u32::from_le_bytes([datos[0], datos[1], datos[2], datos[3]]);
        let cantidad = u32::from_le_bytes([datos[4], datos[5], datos[6], datos[7]]) as usize;
        // Una lista absurda no puede hacer trabajar a la otra compu sin fin.
        if cantidad == 0 || cantidad > 200_000 {
            return None;
        }
        let mut pos = 8;
        let mut meta: Vec<(String, bool, u64)> = Vec::new();
        let mut rel_vistas: HashSet<String> = HashSet::new();
        let mut total_declarado: u64 = 0;
        for _ in 0..cantidad {
            if pos + 1 + 8 + 4 > datos.len() {
                return None;
            }
            let es_dir = match datos[pos] {
                0 => false,
                1 => true,
                _ => return None,
            };
            pos += 1;
            let tam = u64::from_le_bytes([
                datos[pos],
                datos[pos + 1],
                datos[pos + 2],
                datos[pos + 3],
                datos[pos + 4],
                datos[pos + 5],
                datos[pos + 6],
                datos[pos + 7],
            ]);
            pos += 8;
            let largo = u32::from_le_bytes([datos[pos], datos[pos + 1], datos[pos + 2], datos[pos + 3]])
                as usize;
            pos += 4;
            if pos + largo > datos.len() {
                return None;
            }
            let ruta = String::from_utf8_lossy(&datos[pos..pos + largo]).to_string();
            pos += largo;
            let ruta = sanitizar_rel(&ruta)?;
            // Una carpeta no tiene contenido; y no puede haber dos entradas con
            // la misma ruta (se pisarian entre si).
            if (es_dir && tam != 0) || !rel_vistas.insert(ruta.clone()) {
                return None;
            }
            total_declarado = total_declarado.saturating_add(tam);
            if total_declarado > 1 << 50 {
                return None;
            }
            meta.push((ruta, es_dir, tam));
        }
        // Que las entradas hijas vengan despues de su carpeta padre (el orden
        // en que se crean y reciben). Si no, se rechaza.
        let mut carpetas: HashSet<String> = HashSet::new();
        for (ruta, es_dir, _) in &meta {
            if let Some((padre, _)) = ruta.rsplit_once('\\') {
                // El padre directo tiene que estar declarado como carpeta antes.
                if !carpetas.contains(padre) {
                    // Puede venir declarado en otro momento? No: se exige orden.
                    return None;
                }
            }
            if *es_dir {
                carpetas.insert(ruta.clone());
            }
        }
        if meta.is_empty() {
            return None;
        }

        let base = carpeta_destino();
        if std::fs::create_dir_all(&base).is_err() || !base.is_dir() {
            return None;
        }

        // Resolver choques de nombre solo en el primer nivel (la carpeta/archivo
        // copiado), manteniendo la estructura de adentro tal cual.
        let mut nombres_finales: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        let mut raices_vistas: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        let mut raices: Vec<PathBuf> = Vec::new();
        let mut entradas: Vec<(String, bool, u64)> = Vec::new();
        for (rel, es_dir, tam) in &meta {
            let mut partes = rel.splitn(2, '\\');
            let primero = partes.next().unwrap_or("").to_string();
            let resto = partes.next().map(|s| s.to_string());
            // Dos raices con el mismo nombre en la misma transferencia se
            // pisarian entre si: se rechaza la transferencia.
            if resto.is_none() && !raices_vistas.insert(primero.clone()) {
                return None;
            }
            let final_primero = if let Some(f) = nombres_finales.get(&primero) {
                f.clone()
            } else {
                let f = libre(&base, &primero, resto.is_none() && *es_dir);
                nombres_finales.insert(primero.clone(), f.clone());
                let r = base.join(&f);
                raices.push(r.clone());
                f
            };
            let rel_final = match resto {
                Some(r) => format!("{}\\{}", final_primero, r),
                None => final_primero,
            };
            // El protocolo usa \ aunque sea Windows; en otro sistema se adapta.
            let rel_sistema = rel_final.replace('\\', &std::path::MAIN_SEPARATOR.to_string());
            entradas.push((rel_sistema, *es_dir, *tam));
        }

        // Crear carpetas y archivos vacios ya mismo, anotando lo que se crea
        // para poder limpiarlo si la transferencia no termina.
        let mut creados: Vec<PathBuf> = Vec::new();
        for (rel, es_dir, tam) in &entradas {
            let ruta = base.join(rel);
            if *es_dir {
                if !ruta.exists() && std::fs::create_dir(&ruta).is_ok() {
                    creados.push(ruta);
                }
            } else {
                if let Some(padre) = ruta.parent() {
                    if !padre.exists() {
                        // Crear la cadena de padres faltantes (solo debajo de una
                        // raiz nueva, asi no se tocan carpetas existentes).
                        if std::fs::create_dir_all(padre).is_ok() {
                            creados.push(padre.to_path_buf());
                        }
                    }
                }
                if *tam == 0 && !ruta.exists() && std::fs::File::create(&ruta).is_ok() {
                    creados.push(ruta);
                }
            }
        }

        Some(Recepcion {
            id,
            base,
            entradas,
            idx_archivo: 0,
            actual: None,
            actual_ruta: None,
            restante: 0,
            descartar: 0,
            pendientes: Vec::new(),
            raices,
            creados,
            completa: false,
        })
    }

    pub fn datos(&mut self, datos: &[u8]) {
        if datos.len() < 4 {
            return;
        }
        let id = u32::from_le_bytes([datos[0], datos[1], datos[2], datos[3]]);
        if id != self.id {
            return;
        }
        let trozo = &datos[4..];
        let mut resto = trozo;
        while !resto.is_empty() {
            if self.descartar > 0 {
                let n = (resto.len() as u64).min(self.descartar) as usize;
                self.descartar -= n as u64;
                resto = &resto[n..];
                continue;
            }
            if self.actual.is_none() {
                // Buscar el proximo archivo con contenido.
                loop {
                    let Some((ruta, es_dir, tam)) = self.entradas.get(self.idx_archivo) else {
                        return;
                    };
                    let ruta = ruta.clone();
                    let es_dir = *es_dir;
                    let tam = *tam;
                    if es_dir || tam == 0 {
                        self.idx_archivo += 1;
                        continue;
                    }
                    self.idx_archivo += 1;
                    let ruta = self.base.join(&ruta);
                    match std::fs::File::create(&ruta) {
                        Ok(f) => {
                            self.actual = Some(f);
                            self.restante = tam;
                            self.actual_ruta = Some(ruta.clone());
                            self.pendientes.push(ruta);
                        }
                        Err(_) => {
                            // No se pudo crear: se tiran sus bytes para no
                            // correr el resto de los archivos.
                            self.descartar = tam;
                        }
                    }
                    break;
                }
                if self.descartar > 0 {
                    continue;
                }
            }
            let Some(f) = self.actual.as_mut() else {
                return;
            };
            use std::io::Write;
            let n = resto.len().min(self.restante as usize);
            if f.write_all(&resto[..n]).is_err() {
                // Error escribiendo: se tira lo que falta de este archivo y se
                // borra el pedazo que habia quedado, sin frenar los demas.
                self.actual = None;
                if let Some(ruta) = self.actual_ruta.take() {
                    if let Some(pos) = self.pendientes.iter().position(|p| p == &ruta) {
                        self.pendientes.remove(pos);
                    }
                    let _ = std::fs::remove_file(&ruta);
                }
                self.descartar = self.restante;
                self.restante = 0;
                continue;
            }
            self.restante = self.restante.saturating_sub(n as u64);
            if self.restante == 0 {
                self.actual = None;
                if let Some(ruta) = self.actual_ruta.take() {
                    if let Some(pos) = self.pendientes.iter().position(|p| p == &ruta) {
                        self.pendientes.remove(pos);
                    }
                }
            }
            resto = &resto[n..];
        }
    }

    pub fn terminar(mut self) {
        drop(self.actual.take());
        // Completar: no quedan bytes por tirar, ni archivos a medio escribir,
        // ni archivos con contenido pendientes de empezar.
        let mut i = self.idx_archivo;
        let mut falta = false;
        while let Some((_, es_dir, tam)) = self.entradas.get(i) {
            if !*es_dir && *tam > 0 {
                falta = true;
                break;
            }
            i += 1;
        }
        let completa = self.descartar == 0 && self.pendientes.is_empty() && !falta;
        if !completa {
            // Lo que quedo a medias se borra solo al soltar la recepcion.
            return;
        }
        self.raices.retain(|p| p.exists());
        if self.raices.is_empty() {
            return;
        }
        self.completa = true;
        let Ok(mut e) = estado().lock() else {
            return;
        };
        let huella = Huella::Archivos(
            self.raices
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect(),
        );
        e.iniciado = true;
        e.huella = Some(huella);
        imp::poner_archivos(&self.raices);
        e.seq = imp::secuencia();
        let _ = &self.base;
    }
}

#[cfg(windows)]
fn carpeta_destino() -> PathBuf {
    // Preguntar a Windows cual es la carpeta Descargas de verdad (puede estar
    // movida, por ejemplo a OneDrive). Si falla, usar USERPROFILE\Downloads.
    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }
    const FOLDERID_DOWNLOADS: Guid = Guid {
        data1: 0x374DE290,
        data2: 0x123F,
        data3: 0x4565,
        data4: [0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B],
    };
    #[link(name = "shell32")]
    extern "system" {
        fn SHGetKnownFolderPath(
            rfid: *const Guid,
            flags: u32,
            token: isize,
            path: *mut *mut u16,
        ) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(p: *mut std::ffi::c_void);
    }
    unsafe {
        let mut p: *mut u16 = std::ptr::null_mut();
        let hr = SHGetKnownFolderPath(&FOLDERID_DOWNLOADS, 0, 0, &mut p);
        if hr == 0 && !p.is_null() {
            let mut largo = 0usize;
            while *p.add(largo) != 0 {
                largo += 1;
            }
            let texto = String::from_utf16_lossy(std::slice::from_raw_parts(p, largo));
            CoTaskMemFree(p as *mut std::ffi::c_void);
            if !texto.is_empty() {
                return PathBuf::from(texto).join("Puente");
            }
        }
    }
    if let Ok(perfil) = std::env::var("USERPROFILE") {
        return PathBuf::from(perfil).join("Downloads").join("Puente");
    }
    PathBuf::from("Puente")
}

#[cfg(not(windows))]
fn carpeta_destino() -> PathBuf {
    if let Ok(perfil) = std::env::var("USERPROFILE") {
        return PathBuf::from(perfil).join("Downloads").join("Puente");
    }
    PathBuf::from("Puente")
}

// Nombre libre dentro de la carpeta: "foto.png", "foto (1).png", ...
fn libre(base: &std::path::Path, nombre: &str, es_dir: bool) -> String {
    if !base.join(nombre).exists() {
        return nombre.to_string();
    }
    let ruta = std::path::Path::new(nombre);
    let tallo = ruta
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| nombre.to_string());
    // Una carpeta con punto en el nombre ("mi.cosa") no tiene extension.
    let ext = if es_dir {
        None
    } else {
        ruta.extension().map(|s| format!(".{}", s.to_string_lossy()))
    };
    let tallo = if es_dir || ext.is_none() {
        nombre.to_string()
    } else {
        tallo
    };
    for i in 1..10_000 {
        let candidato = match &ext {
            Some(e) => format!("{} ({}){}", tallo, i, e),
            None => format!("{} ({})", tallo, i),
        };
        if !base.join(&candidato).exists() {
            return candidato;
        }
    }
    format!("{} ({})", tallo, imp::secuencia())
}

#[cfg(windows)]
mod imp {
    use super::{estado, huella_imagen, Huella, Item, MAX_IMAGEN, MAX_TEXTO};
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::ptr;
    use std::time::Duration;

    const CF_UNICODETEXT: u32 = 13;
    const CF_DIB: u32 = 8;
    const CF_DIBV5: u32 = 17;
    const CF_HDROP: u32 = 15;
    const GMEM_MOVEABLE: u32 = 2;

    #[repr(C)]
    struct DropFiles {
        p_files: u32,
        x: i32,
        y: i32,
        f_nc: i32,
        f_wide: i32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
        fn GlobalLock(mem: isize) -> *mut c_void;
        fn GlobalUnlock(mem: isize) -> i32;
        fn GlobalFree(mem: isize) -> isize;
    }

    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn GetClipboardData(format: u32) -> isize;
        fn SetClipboardData(format: u32, mem: isize) -> isize;
        fn GetClipboardSequenceNumber() -> u32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn MessageBoxW(
            hwnd: isize,
            texto: *const u16,
            titulo: *const u16,
            tipo: u32,
        ) -> i32;
    }

    pub fn secuencia() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    fn abrir() -> bool {
        for _ in 0..5 {
            if unsafe { OpenClipboard(0) } != 0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    // Copia un bloque de memoria al portapapeles en el formato pedido.
    fn pegar_bloque(formato: u32, bytes: &[u8]) -> bool {
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
            if mem == 0 {
                return false;
            }
            let p = GlobalLock(mem);
            if p.is_null() {
                let _ = GlobalFree(mem);
                return false;
            }
            ptr::copy_nonoverlapping(bytes.as_ptr(), p as *mut u8, bytes.len());
            let _ = GlobalUnlock(mem);
            if !abrir() {
                let _ = GlobalFree(mem);
                return false;
            }
            let _ = EmptyClipboard();
            let ok = SetClipboardData(formato, mem) != 0;
            if !ok {
                let _ = GlobalFree(mem);
            }
            let _ = CloseClipboard();
            ok
        }
    }

    // Tamanio real del bloque global del portapapeles.
    unsafe fn global_size(mem: isize) -> usize {
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalSize(mem: isize) -> usize;
        }
        GlobalSize(mem)
    }

    // Copia el bloque del portapapeles a memoria (llamar con portapapeles abierto).
    unsafe fn leer_bloque(mem: isize, tope: usize) -> Option<Vec<u8>> {
        if mem == 0 {
            return None;
        }
        let n = global_size(mem);
        if n == 0 || n > tope {
            return None;
        }
        let p = GlobalLock(mem);
        if p.is_null() {
            return None;
        }
        let datos = std::slice::from_raw_parts(p as *const u8, n).to_vec();
        let _ = GlobalUnlock(mem);
        Some(datos)
    }

    fn leer_texto() -> Option<String> {
        if !abrir() {
            return None;
        }
        let mut texto = None;
        unsafe {
            let mem = GetClipboardData(CF_UNICODETEXT);
            if mem != 0 {
                // Un texto de mas de MAX_TEXTO bytes UTF-8 no entra (en UTF-16
                // ocupa como mucho la mitad de bytes). Si el bloque es mas
                // grande, se descarta entero en vez de mandar un pedazo.
                if let Some(bytes) = leer_bloque(mem, MAX_TEXTO * 2 + 2) {
                    let mut unidades: Vec<u16> = Vec::new();
                    let mut encontrado = false;
                    for par in bytes.chunks_exact(2) {
                        let u = u16::from_le_bytes([par[0], par[1]]);
                        if u == 0 {
                            encontrado = true;
                            break;
                        }
                        unidades.push(u);
                    }
                    if encontrado {
                        texto = Some(String::from_utf16_lossy(&unidades));
                    }
                }
            }
            let _ = CloseClipboard();
        }
        texto
    }

    fn leer_imagen() -> Option<(u8, Vec<u8>)> {
        if !abrir() {
            return None;
        }
        let mut salida = None;
        unsafe {
            let (tipo, formato) = if IsClipboardFormatAvailable(CF_DIB) != 0 {
                (0u8, CF_DIB)
            } else if IsClipboardFormatAvailable(CF_DIBV5) != 0 {
                (1u8, CF_DIBV5)
            } else {
                let _ = CloseClipboard();
                return None;
            };
            let mem = GetClipboardData(formato);
            // Si la imagen es mas grande que el tope, se descarta entera: no
            // mandar una imagen cortada que al pegarla se ve rota.
            if let Some(datos) = leer_bloque(mem, MAX_IMAGEN) {
                if !datos.is_empty() {
                    salida = Some((tipo, datos));
                }
            }
            let _ = CloseClipboard();
        }
        salida
    }

    fn leer_archivos() -> Option<Vec<PathBuf>> {
        if !abrir() {
            return None;
        }
        let mut salida: Vec<PathBuf> = Vec::new();
        unsafe {
            let mem = GetClipboardData(CF_HDROP);
            if mem != 0 {
                // Se lee como mucho 4 MB y siempre dentro del tamano real del
                // bloque, para no leer de mas ni cortar una lista a la mitad.
                if let Some(bytes) = leer_bloque(mem, 4 * 1024 * 1024) {
                    if bytes.len() >= std::mem::size_of::<DropFiles>() {
                        let encabezado =
                            std::ptr::read_unaligned(bytes.as_ptr() as *const DropFiles);
                        let p_files = encabezado.p_files as usize;
                        let ancho = encabezado.f_wide != 0;
                        if p_files >= std::mem::size_of::<DropFiles>() && p_files <= bytes.len() {
                            let resto = &bytes[p_files..];
                            if ancho {
                                let mut actual: Vec<u16> = Vec::new();
                                for par in resto.chunks_exact(2) {
                                    let c = u16::from_le_bytes([par[0], par[1]]);
                                    if c == 0 {
                                        if actual.is_empty() {
                                            break;
                                        }
                                        salida.push(PathBuf::from(String::from_utf16_lossy(
                                            &actual,
                                        )));
                                        actual.clear();
                                    } else {
                                        actual.push(c);
                                    }
                                }
                            } else {
                                let mut actual: Vec<u8> = Vec::new();
                                for &c in resto {
                                    if c == 0 {
                                        if actual.is_empty() {
                                            break;
                                        }
                                        salida.push(PathBuf::from(
                                            String::from_utf8_lossy(&actual).to_string(),
                                        ));
                                        actual.clear();
                                    } else {
                                        actual.push(c);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let _ = CloseClipboard();
        }
        if salida.is_empty() {
            None
        } else {
            Some(salida)
        }
    }

    pub fn poner_texto(texto: &str) {
        let mut utf16: Vec<u16> = texto.encode_utf16().collect();
        utf16.push(0);
        let bytes = unsafe {
            std::slice::from_raw_parts(utf16.as_ptr() as *const u8, utf16.len() * 2)
        };
        let _ = pegar_bloque(CF_UNICODETEXT, bytes);
    }

    pub fn poner_imagen(tipo: u8, datos: &[u8]) {
        let formato = if tipo == 1 { CF_DIBV5 } else { CF_DIB };
        let _ = pegar_bloque(formato, datos);
    }

    pub fn poner_archivos(paths: &[PathBuf]) {
        let mut lista: Vec<u16> = Vec::new();
        for p in paths {
            lista.extend(p.to_string_lossy().encode_utf16());
            lista.push(0);
        }
        lista.push(0);
        let header = std::mem::size_of::<DropFiles>();
        let mut bytes = vec![0u8; header + lista.len() * 2];
        let h = DropFiles {
            p_files: header as u32,
            x: 0,
            y: 0,
            f_nc: 0,
            f_wide: 1,
        };
        unsafe {
            ptr::copy_nonoverlapping(&h as *const DropFiles as *const u8, bytes.as_mut_ptr(), header);
            ptr::copy_nonoverlapping(
                lista.as_ptr() as *const u8,
                bytes.as_mut_ptr().add(header),
                lista.len() * 2,
            );
        }
        let _ = pegar_bloque(CF_HDROP, &bytes);
    }

    pub fn preguntar(texto: &str) -> bool {
        let t: Vec<u16> = texto.encode_utf16().chain(std::iter::once(0)).collect();
        let titulo: Vec<u16> = "puente".encode_utf16().chain(std::iter::once(0)).collect();
        // MB_YESNO (4) | MB_ICONQUESTION (0x20) | MB_TOPMOST (0x40000) | MB_SETFOREGROUND (0x10000)
        let r = unsafe { MessageBoxW(0, t.as_ptr(), titulo.as_ptr(), 4 | 0x20 | 0x40000 | 0x10000) };
        // IDYES = 6
        r == 6
    }

    pub fn revisar() -> Option<Item> {
        let Ok(mut e) = estado().lock() else {
            return None;
        };
        let seq = secuencia();
        if !e.iniciado {
            e.iniciado = true;
            e.seq = seq;
            return None;
        }
        if seq == e.seq {
            e.intentos = 0;
            return None;
        }
        // Ojo: e.seq se actualiza recien cuando se pudo leer algo. Si el
        // portapapeles estaba ocupado o Explorer todavia no habia puesto los
        // archivos, el proximo intento lo vuelve a leer.
        let mut visto = false;

        // Archivos y carpetas primero (si no, Explorer a veces pone texto tambien).
        if let Some(paths) = leer_archivos() {
            let huella = Huella::Archivos(
                paths.iter().map(|p| p.to_string_lossy().to_string()).collect(),
            );
            if e.huella.as_ref() == Some(&huella) {
                e.seq = seq;
                return None;
            }
            e.huella = Some(huella);
            e.seq = seq;
            return Some(Item::Archivos(paths));
        }

        if let Some(texto) = leer_texto() {
            if !texto.is_empty() && texto.len() <= MAX_TEXTO {
                let huella = Huella::Texto(texto.clone());
                if e.huella.as_ref() == Some(&huella) {
                    e.seq = seq;
                    return None;
                }
                e.huella = Some(huella);
                e.seq = seq;
                return Some(Item::Texto(texto));
            }
        }

        if let Some((tipo, datos)) = leer_imagen() {
            visto = true;
            let huella = huella_imagen(tipo, &datos);
            if e.huella.as_ref() == Some(&huella) {
                e.seq = seq;
                return None;
            }
            e.huella = Some(huella);
            e.seq = seq;
            return Some(Item::Imagen(tipo, datos));
        }

        if visto {
            e.seq = seq;
            e.intentos = 0;
            return None;
        }
        // No se pudo leer nada de lo que hay ahora (formato no soportado o
        // Explorer todavia no lo puso): reintentar unas veces y si no, darlo
        // por visto para no releer el portapapeles sin parar.
        e.intentos = e.intentos.saturating_add(1);
        if e.intentos >= 6 {
            e.seq = seq;
            e.intentos = 0;
        }
        None
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Item;
    use std::path::PathBuf;

    pub fn secuencia() -> u32 {
        0
    }
    pub fn poner_texto(_texto: &str) {}
    pub fn poner_imagen(_tipo: u8, _datos: &[u8]) {}
    pub fn poner_archivos(_paths: &[PathBuf]) {}
    pub fn preguntar(_texto: &str) -> bool {
        true
    }
    pub fn revisar() -> Option<Item> {
        None
    }
}
