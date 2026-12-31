// Pruebas que corren en cualquier sistema (sin mouse, sin red externa).
// Compilar y correr:  rustc --edition 2021 --test pruebas/nativo.rs -o /tmp/pruebas && /tmp/pruebas

#[path = "../src/config.rs"]
mod config;
#[path = "../src/logica.rs"]
mod logica;
#[path = "../src/portapapeles.rs"]
mod portapapeles;
#[path = "../src/protocolo.rs"]
mod protocolo;
#[path = "../src/registro.rs"]
mod registro;
#[path = "../src/red.rs"]
mod red;
#[path = "../src/sha256.rs"]
mod sha256;

use config::{Borde, Config};
use logica::{avanzar_virtual, para_mover, Avance};

fn base() -> Config {
    Config {
        modo: config::AJUSTES.modo.to_string(),
        segundo_plano: config::AJUSTES.segundo_plano,
        logs: config::AJUSTES.logs,
        portapapeles: config::AJUSTES.portapapeles,
        actualizar: config::AJUSTES.actualizar,
        actualizar_url: config::AJUSTES.actualizar_url.to_string(),
        puerto: config::AJUSTES.puerto,
        puerto_descubrimiento: config::AJUSTES.puerto_descubrimiento,
        borde: config::AJUSTES.borde,
        ip: config::AJUSTES.ip.to_string(),
        ping_por_segundo: config::AJUSTES.ping_por_segundo,
    }
}

#[test]
fn config_lee_valores() {
    let mut c = base();
    config::aplicar(
        &mut c,
        "# comentario\nmodo = cliente\npuerto = 50000\npuerto_descubrimiento = 50001\nborde = izquierda\nip = 192.168.0.5\nping_por_segundo = 250\n",
    );
    assert_eq!(c.modo, "cliente");
    assert_eq!(c.puerto, 50000);
    assert_eq!(c.puerto_descubrimiento, 50001);
    assert_eq!(c.borde, Borde::Izquierda);
    assert_eq!(c.ip, "192.168.0.5");
    assert_eq!(c.ping_por_segundo, 250);
}

#[test]
fn config_guardar_conserva_comentarios_y_valores() {
    let mut c = base();
    c.modo = "cliente".to_string();
    c.puerto = 51000;
    c.borde = Borde::Arriba;
    c.ip = "10.0.0.9".to_string();
    c.ping_por_segundo = 300;
    c.portapapeles = false;
    let viejo = "# comentario propio\nmodo = anfitrion\nbasura = queda\npuerto = 51000\npuerto = 9999\nborde = arriba\nip = 10.0.0.9\nping_por_segundo = 300\nportapapeles = si\n";
    let salida = config::texto_guardado(viejo, &c);
    assert!(salida.contains("# comentario propio"));
    assert!(salida.contains("basura = queda"));
    assert_eq!(salida.matches("puerto = ").count(), 1);
    assert!(!salida.contains("puerto = 9999"));
    let mut vuelta = base();
    config::aplicar(&mut vuelta, &salida);
    assert_eq!(vuelta.modo, "cliente");
    assert_eq!(vuelta.puerto, 51000);
    assert_eq!(vuelta.borde, Borde::Arriba);
    assert_eq!(vuelta.ip, "10.0.0.9");
    assert_eq!(vuelta.ping_por_segundo, 300);
    assert!(!vuelta.portapapeles);
    // Archivo vacio: se crea con todos los ajustes.
    let nuevo = config::texto_guardado("", &c);
    assert!(nuevo.contains("modo = cliente"));
    assert!(nuevo.contains("actualizar_url = https://"));
}

#[test]
fn config_ignora_puerto_cero_e_invalidos() {
    let mut c = base();
    config::aplicar(&mut c, "puerto = 0\npuerto_descubrimiento = 0\nping_por_segundo = abc\nborde = raro\n");
    assert_eq!(c.puerto, config::AJUSTES.puerto);
    assert_eq!(c.puerto_descubrimiento, config::AJUSTES.puerto_descubrimiento);
    assert_eq!(c.ping_por_segundo, config::AJUSTES.ping_por_segundo);
    assert_eq!(c.borde, Borde::Derecha);
}

#[test]
fn config_cada_entre_1_y_8_ms() {
    let mut c = base();
    c.ping_por_segundo = 1000;
    assert_eq!(c.cada().as_millis(), 1);
    c.ping_por_segundo = 500;
    assert_eq!(c.cada().as_millis(), 2);
    c.ping_por_segundo = 1;
    assert_eq!(c.cada().as_millis(), 8);
}

#[test]
fn red_lee_el_puerto_de_la_respuesta() {
    assert_eq!(red::leer_respuesta(b"PUENTE!47800"), Some(47800));
    assert_eq!(red::leer_respuesta(b"PUENTE!50000"), Some(50000));
    assert_eq!(red::leer_respuesta(b"PUENTE!0"), None);
    assert_eq!(red::leer_respuesta(b"PUENTE!"), None);
    assert_eq!(red::leer_respuesta(b"otra cosa"), None);
    assert_eq!(red::leer_respuesta(b"PUENTE!x"), None);
}

#[test]
fn red_descubre_y_devuelve_el_puerto_del_anfitrion() {
    // El anfitrion anuncia un puerto TCP distinto del que tiene el cliente en su txt.
    red::responder_descubrimiento(47991, 50000);
    std::thread::sleep(std::time::Duration::from_millis(100));
    let (ip, puerto) = red::buscar_anfitrion(47991).expect("no encontro al anfitrion");
    assert!(!ip.is_empty());
    assert_eq!(puerto, 50000);
}

#[test]
fn protocolo_ida_y_vuelta_por_tcp() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let dir = listener.local_addr().unwrap();
    let hilo = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let a = protocolo::recibir(&mut s).unwrap();
        let b = protocolo::recibir(&mut s).unwrap();
        let c = protocolo::recibir(&mut s).unwrap();
        assert_eq!(a, (protocolo::MOVER, protocolo::mover_bytes(1234, 777).to_vec()));
        assert_eq!(b, (protocolo::RUEDA, protocolo::rueda_bytes(-1, 3).to_vec()));
        assert_eq!(c, (protocolo::TAMANO, protocolo::tamano_bytes(1920, 1080).to_vec()));
    });
    let mut cli = std::net::TcpStream::connect(dir).unwrap();
    protocolo::enviar(&mut cli, protocolo::MOVER, &protocolo::mover_bytes(1234, 777)).unwrap();
    protocolo::enviar(&mut cli, protocolo::RUEDA, &protocolo::rueda_bytes(-1, 3)).unwrap();
    protocolo::enviar(&mut cli, protocolo::TAMANO, &protocolo::tamano_bytes(1920, 1080)).unwrap();
    hilo.join().unwrap();
}

#[test]
fn protocolo_lee_bien() {
    assert_eq!(protocolo::leer_mover(&protocolo::mover_bytes(-5, 300)), Some((-5, 300)));
    assert_eq!(protocolo::leer_rueda(&protocolo::rueda_bytes(2, -2)), Some((2, -2)));
    assert_eq!(protocolo::leer_tamano(&protocolo::tamano_bytes(2560, 1440)), Some((2560, 1440)));
    assert_eq!(protocolo::leer_mover(&[1, 2, 3]), None);
    assert_eq!(protocolo::leer_tamano(&[0; 4]), None);
}

#[test]
fn virtual_frena_en_los_bordes_y_vuelve_por_la_entrada() {
    // Entra por la izquierda del cliente (el anfitrion sale por la derecha).
    // Moverse a la derecha adentro anda.
    assert_eq!(avanzar_virtual(0, 500, 10, 0, 1920, 1080, Borde::Izquierda), Avance::Mover(10, 500));
    // En el borde de entrada empujando hacia afuera: volver.
    assert_eq!(avanzar_virtual(0, 500, -1, 0, 1920, 1080, Borde::Izquierda), Avance::Volver);
    // En el borde opuesto empujando hacia afuera: se frena, no vuelve.
    assert_eq!(avanzar_virtual(1919, 500, 5, 0, 1920, 1080, Borde::Izquierda), Avance::Quedar);
    // Llega al borde opuesto sin pasarse.
    assert_eq!(avanzar_virtual(1915, 500, 20, 0, 1920, 1080, Borde::Izquierda), Avance::Mover(1919, 500));
    // Vertical frena arriba y abajo.
    assert_eq!(avanzar_virtual(10, 0, 0, -3, 1920, 1080, Borde::Izquierda), Avance::Quedar);
    assert_eq!(avanzar_virtual(10, 0, 0, 3, 1920, 1080, Borde::Izquierda), Avance::Mover(10, 3));
    assert_eq!(avanzar_virtual(10, 1079, 0, 3, 1920, 1080, Borde::Izquierda), Avance::Quedar);
    // Sin movimiento no hay nada que mandar.
    assert_eq!(avanzar_virtual(10, 10, 0, 0, 1920, 1080, Borde::Izquierda), Avance::Quedar);
    // Pantalla invalida no rompe.
    assert_eq!(avanzar_virtual(0, 0, 5, 5, 0, 0, Borde::Izquierda), Avance::Quedar);
}

#[test]
fn virtual_con_otras_entradas() {
    // Anfitrion a la izquierda del cliente... no: cliente entra por derecha.
    assert_eq!(avanzar_virtual(1919, 500, 1, 0, 1920, 1080, Borde::Derecha), Avance::Volver);
    assert_eq!(avanzar_virtual(1919, 500, -1, 0, 1920, 1080, Borde::Derecha), Avance::Mover(1918, 500));
    assert_eq!(avanzar_virtual(500, 0, 0, -1, 1920, 1080, Borde::Arriba), Avance::Volver);
    assert_eq!(avanzar_virtual(500, 1079, 0, 1, 1920, 1080, Borde::Abajo), Avance::Volver);
    assert_eq!(avanzar_virtual(500, 1078, 0, 1, 1920, 1080, Borde::Arriba), Avance::Mover(500, 1079));
}

#[test]
fn mover_cabe_en_i16() {
    assert_eq!(para_mover(0), 0);
    assert_eq!(para_mover(1920), 1920);
    assert_eq!(para_mover(40000), 32767);
    assert_eq!(para_mover(-5), 0);
}

#[test]
fn config_segundo_plano_y_logs() {
    let mut c = base();
    assert!(c.segundo_plano);
    assert!(!c.logs);
    config::aplicar(&mut c, "segundo_plano = no\nlogs = si\n");
    assert!(!c.segundo_plano);
    assert!(c.logs);
    config::aplicar(&mut c, "segundo_plano = si\nlogs = 0\n");
    assert!(c.segundo_plano);
    assert!(!c.logs);
    // Valores raros no cambian nada.
    config::aplicar(&mut c, "segundo_plano = tal vez\nlogs = quizas\n");
    assert!(c.segundo_plano);
    assert!(!c.logs);
    assert!(c.portapapeles);
    config::aplicar(&mut c, "portapapeles = no\n");
    assert!(!c.portapapeles);
}

#[test]
fn config_aguanta_bom_y_comentarios_en_la_linea() {
    let mut c = base();
    config::aplicar(
        &mut c,
        "\u{feff}puerto = 51000 # puerto principal\nborde = arriba # arriba\nip = 10.0.0.2 # la otra compu\n",
    );
    assert_eq!(c.puerto, 51000);
    assert_eq!(c.borde, Borde::Arriba);
    assert_eq!(c.ip, "10.0.0.2");
}

#[test]
fn config_lee_archivo_ansi() {
    // Un yolink.txt guardado como ANSI (Windows-1252) con una tilde en un comentario.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"# configuraci\xF3n\r\npuerto = 52000\r\nborde = abajo\r\n");
    let mut c = base();
    config::aplicar_bytes(&mut c, &bytes);
    assert_eq!(c.puerto, 52000);
    assert_eq!(c.borde, Borde::Abajo);
}

#[test]
fn recibir_lento_junta_pedazos_y_no_pierde_nada() {
    use std::io::Write;
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let dir = listener.local_addr().unwrap();
    let mut cliente = TcpStream::connect(dir).unwrap();
    let (mut servidor, _) = listener.accept().unwrap();
    servidor.set_read_timeout(Some(Duration::from_millis(80))).unwrap();

    let mut buf: Vec<u8> = Vec::new();
    // Todavia no llego nada: tiempo agotado, sin error.
    assert!(matches!(protocolo::recibir_lento(&mut servidor, &mut buf), Ok(None)));
    // Llega el mensaje en dos pedazos, con una pausa en el medio.
    let paquete = {
        let mut v = vec![protocolo::MOVER];
        v.extend_from_slice(&4u32.to_le_bytes());
        v.extend_from_slice(&protocolo::mover_bytes(300, 400));
        v
    };
    cliente.write_all(&paquete[..4]).unwrap();
    cliente.flush().unwrap();
    // Con medio mensaje todavia no hay nada completo.
    assert!(matches!(protocolo::recibir_lento(&mut servidor, &mut buf), Ok(None)));
    cliente.write_all(&paquete[4..]).unwrap();
    cliente.flush().unwrap();
    let (tipo, datos) = loop {
        match protocolo::recibir_lento(&mut servidor, &mut buf) {
            Ok(Some(v)) => break v,
            Ok(None) => continue,
            Err(()) => panic!("se corto"),
        }
    };
    assert_eq!(tipo, protocolo::MOVER);
    assert_eq!(protocolo::leer_mover(&datos), Some((300, 400)));
    // El mensaje siguiente se lee entero.
    protocolo::enviar(&mut cliente, protocolo::PING, &[]).unwrap();
    let (tipo, _) = loop {
        match protocolo::recibir_lento(&mut servidor, &mut buf) {
            Ok(Some(v)) => break v,
            Ok(None) => continue,
            Err(()) => panic!("se corto"),
        }
    };
    assert_eq!(tipo, protocolo::PING);
}

#[test]
fn sha256_conocido() {
    assert_eq!(
        sha256::hex(&sha256::hash(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256::hex(&sha256::hash(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256::hex(&sha256::hash(b"The quick brown fox jumps over the lazy dog")),
        "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"
    );
}

#[test]
fn config_actualizar() {
    let mut c = base();
    assert!(c.actualizar);
    assert!(c.actualizar_url.contains("g0-ux/yolink"));
    config::aplicar(&mut c, "actualizar = no\nactualizar_url = https://ejemplo.com/v.txt\n");
    assert!(!c.actualizar);
    assert_eq!(c.actualizar_url, "https://ejemplo.com/v.txt");
}

#[test]
fn archivos_y_carpetas_ida_y_vuelta() {
    use std::fs;
    // Origen con una carpeta, subcarpeta y dos archivos.
    let raiz = std::env::temp_dir().join(format!("yolink_prueba_origen_{}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    fs::create_dir_all(raiz.join("fotos").join("sub")).unwrap();
    fs::create_dir_all(raiz.join("vacia")).unwrap();
    fs::write(raiz.join("fotos").join("a.txt"), b"hola mundo").unwrap();
    fs::write(raiz.join("fotos").join("sub").join("b.bin"), vec![7u8; 300_000]).unwrap();
    fs::write(raiz.join("suelto.txt"), b"archivo suelto").unwrap();
    let paths = vec![raiz.join("fotos"), raiz.join("vacia"), raiz.join("suelto.txt")];

    let (inicio, mut envio) = portapapeles::Envio::nuevo(&paths).expect("no armo el envio");
    let mut recepcion = portapapeles::Recepcion::iniciar(&inicio).expect("no inicio recepcion");
    let mut pedazos = 0;
    while let Some(datos) = envio.siguiente() {
        recepcion.datos(&datos);
        pedazos += 1;
    }
    assert!(pedazos >= 3, "tenia que mandar varios pedazos, mando {}", pedazos);
    recepcion.terminar();

    // Buscar la carpeta destino que se creo (Descargas\Yolink o Yolink).
    let base = if let Ok(p) = std::env::var("USERPROFILE") {
        std::path::PathBuf::from(p).join("Downloads").join("Yolink")
    } else {
        std::path::PathBuf::from("Yolink")
    };
    let fotos = base.join("fotos");
    assert_eq!(fs::read(fotos.join("a.txt")).unwrap(), b"hola mundo");
    assert_eq!(fs::read(fotos.join("sub").join("b.bin")).unwrap(), vec![7u8; 300_000]);
    assert!(base.join("vacia").is_dir());
    assert_eq!(fs::read(base.join("suelto.txt")).unwrap(), b"archivo suelto");

    let _ = fs::remove_dir_all(&raiz);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn conectar_anda_y_falla_rapido() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let dir = listener.local_addr().unwrap();
    let hilo = std::thread::spawn(move || {
        let _ = listener.accept();
    });
    let s = red::conectar("127.0.0.1", dir.port());
    assert!(s.is_ok());
    hilo.join().unwrap();
    // Un puerto cerrado devuelve error (no se cuelga).
    assert!(red::conectar("127.0.0.1", 1).is_err());
}

#[test]
fn config_valores_invalidos_no_pisan_los_buenos() {
    let mut c = base();
    config::aplicar(
        &mut c,
        "modo = cliente\nborde = izquierda\nping_por_segundo = 250\n",
    );
    config::aplicar(
        &mut c,
        "modo = cualquier_cosa\nborde = raro\nping_por_segundo = 0\n",
    );
    assert_eq!(c.modo, "cliente");
    assert_eq!(c.borde, Borde::Izquierda);
    assert_eq!(c.ping_por_segundo, 250);
    config::aplicar(&mut c, "ping_por_segundo = 5000\n");
    assert_eq!(c.ping_por_segundo, 250);
}

#[test]
fn config_no_corta_url_con_en_almedio() {
    let mut c = base();
    config::aplicar(
        &mut c,
        "actualizar_url = https://ejemplo.com/algo#parte # comentario de verdad\n",
    );
    assert_eq!(c.actualizar_url, "https://ejemplo.com/algo#parte");
}

#[test]
fn archivo_que_desaparece_no_corre_al_siguiente() {
    use std::fs;
    let raiz = std::env::temp_dir().join(format!("yolink_prueba_falta_{}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    fs::create_dir_all(&raiz).unwrap();
    let a = raiz.join("a_borrar.txt");
    let b = raiz.join("b_quedar.txt");
    fs::write(&a, vec![1u8; 1000]).unwrap();
    fs::write(&b, b"contenido bueno").unwrap();
    let (inicio, mut envio) = portapapeles::Envio::nuevo(&[a.clone(), b.clone()]).unwrap();
    fs::remove_file(&a).unwrap();
    let mut r = portapapeles::Recepcion::iniciar(&inicio).unwrap();
    while let Some(d) = envio.siguiente() {
        r.datos(&d);
    }
    r.terminar();
    let base = if let Ok(p) = std::env::var("USERPROFILE") {
        std::path::PathBuf::from(p).join("Downloads").join("Yolink")
    } else {
        std::path::PathBuf::from("Yolink")
    };
    // El que desaparecio queda con ceros de su tamano y el siguiente queda bien.
    assert_eq!(fs::read(base.join("b_quedar.txt")).unwrap(), b"contenido bueno");
    let a_recibido = fs::read(base.join("a_borrar.txt")).unwrap();
    assert_eq!(a_recibido.len(), 1000);
    assert!(a_recibido.iter().all(|&x| x == 0));
    let _ = fs::remove_dir_all(&raiz);
    let _ = fs::remove_file(base.join("a_borrar.txt"));
    let _ = fs::remove_file(base.join("b_quedar.txt"));
}

#[test]
fn recepcion_ignora_datos_de_otra_transferencia() {
    use std::fs;
    let raiz = std::env::temp_dir().join(format!("yolink_prueba_id_{}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    fs::create_dir_all(&raiz).unwrap();
    let f = raiz.join("ident.txt");
    fs::write(&f, b"hola").unwrap();
    let (inicio, _envio) = portapapeles::Envio::nuevo(&[f.clone()]).unwrap();
    let mut r = portapapeles::Recepcion::iniciar(&inicio).unwrap();
    let id = u32::from_le_bytes([inicio[0], inicio[1], inicio[2], inicio[3]]);
    // Datos con otro id: no tienen que escribir nada.
    let mut malo = (id + 77).to_le_bytes().to_vec();
    malo.extend_from_slice(b"basura");
    r.datos(&malo);
    let base = if let Ok(p) = std::env::var("USERPROFILE") {
        std::path::PathBuf::from(p).join("Downloads").join("Yolink")
    } else {
        std::path::PathBuf::from("Yolink")
    };
    assert!(!base.join("ident.txt").exists());
    drop(r);
    let _ = fs::remove_dir_all(&raiz);
}

fn inicio_manual(id: u32, entradas: &[(&str, bool, u64)]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&id.to_le_bytes());
    v.extend_from_slice(&(entradas.len() as u32).to_le_bytes());
    for (ruta, es_dir, tam) in entradas {
        v.push(if *es_dir { 1 } else { 0 });
        v.extend_from_slice(&tam.to_le_bytes());
        v.extend_from_slice(&(ruta.len() as u32).to_le_bytes());
        v.extend_from_slice(ruta.as_bytes());
    }
    v
}

#[test]
fn recepcion_rechaza_rutas_que_se_escapan() {
    for mala in ["..\\evil.txt", "C:\\Windows\\evil.txt", "fotos\\..\\..\\evil.txt", "\\evil.txt"] {
        let datos = inicio_manual(9, &[(mala, false, 0)]);
        assert!(portapapeles::Recepcion::iniciar(&datos).is_none(), "acepto {}", mala);
    }
    let malas = inicio_manual(9, &[("x", false, 0), ("x", false, 0)]);
    assert!(portapapeles::Recepcion::iniciar(&malas).is_none());
}

#[test]
fn recepcion_cortada_no_deja_archivos_a_medias() {
    use std::fs;
    let base = if let Ok(p) = std::env::var("USERPROFILE") {
        std::path::PathBuf::from(p).join("Downloads").join("Yolink")
    } else {
        std::path::PathBuf::from("Yolink")
    };
    let nombre = format!("cortada_{}.bin", std::process::id());
    let datos = inicio_manual(5, &[(&nombre, false, 100)]);
    {
        let mut r = portapapeles::Recepcion::iniciar(&datos).unwrap();
        let mut parte = 5u32.to_le_bytes().to_vec();
        parte.extend_from_slice(&[9u8; 40]);
        r.datos(&parte);
        assert!(base.join(&nombre).exists());
        // Se corta la transferencia (drop sin terminar).
    }
    assert!(!base.join(&nombre).exists());
}

#[test]
fn protocolo_valida_tamano_boton_y_tecla() {
    assert_eq!(protocolo::leer_tamano(&protocolo::tamano_bytes(1920, 1080)), Some((1920, 1080)));
    assert!(protocolo::leer_tamano(&protocolo::tamano_bytes(0, 1080)).is_none());
    assert!(protocolo::leer_tamano(&protocolo::tamano_bytes(-5, 1080)).is_none());
    assert!(protocolo::leer_tamano(&protocolo::tamano_bytes(40000, 1080)).is_none());
    assert!(protocolo::leer_tamano(&protocolo::tamano_bytes(1920, 1080).repeat(2)).is_none());
    assert_eq!(protocolo::leer_boton(&[0, 1]), Some((0, true)));
    assert_eq!(protocolo::leer_boton(&[4, 0]), Some((4, false)));
    assert!(protocolo::leer_boton(&[9, 1]).is_none());
    assert!(protocolo::leer_boton(&[1, 2]).is_none());
    assert!(protocolo::leer_boton(&[1]).is_none());
    assert_eq!(protocolo::leer_tecla(&[38, 1]), Some((38, true)));
    assert!(protocolo::leer_tecla(&[38, 5]).is_none());
    assert!(protocolo::leer_tecla(&[38]).is_none());
}

#[test]
fn config_migra_url_vieja_y_respeta_la_propia() {
    let viejo = config::texto_migrado(
        "modo = cliente\nactualizar_url = https://raw.githubusercontent.com/g0-ux/puente/main/version.txt\n",
    );
    assert!(viejo.contains("modo = cliente"));
    assert!(viejo.contains("g0-ux/yolink/main/version.txt"));
    assert!(!viejo.contains("g0-ux/puente"));
    let propio = "actualizar_url = https://mi-servidor.example/version.txt\n";
    assert_eq!(config::texto_migrado(propio), propio);
}

#[test]
fn config_valida_url_e_ip() {
    assert!(config::url_segura("https://raw.githubusercontent.com/g0-ux/yolink/main/version.txt"));
    assert!(config::url_segura("http://192.168.1.10/version.txt"));
    assert!(!config::url_segura("file:///C:/version.txt"));
    assert!(!config::url_segura("ftp://x/version.txt"));
    assert!(!config::url_segura("https://"));
    assert!(!config::url_segura("https://x/version.txt con espacio"));
    assert!(!config::url_segura("https://x/\"version.txt"));
    assert!(!config::url_segura("https://x\\version.txt"));
    assert!(config::ip_valida("192.168.1.20"));
    assert!(config::ip_valida("mi-compu"));
    assert!(!config::ip_valida("192.168.1.20 basura"));
    assert!(!config::ip_valida("192.168.1.20;calc"));
    let mut cfg = config::Config::cargar();
    config::aplicar(&mut cfg, "actualizar_url = file:///C:/evil.exe\nip = 1.2.3.4 malo\n");
    assert!(cfg.actualizar_url.starts_with("https://"));
    assert_ne!(cfg.ip, "1.2.3.4 malo");
}

#[test]
fn config_guardar_no_rompe_lineas() {
    let mut cfg = config::Config::cargar();
    cfg.ip = "1.2.3.4\nmodo = cliente".to_string();
    cfg.actualizar_url = "https://x/version.txt\rmalo".to_string();
    let texto = config::texto_guardado("", &cfg);
    assert!(texto.lines().any(|l| l == "modo = anfitrion"));
    let lineas: Vec<&str> = texto.lines().filter(|l| l.starts_with("ip = ")).collect();
    assert_eq!(lineas, vec!["ip = 1.2.3.4modo = cliente"]);
}

#[test]
fn recepcion_rechaza_nombres_y_duplicados() {
    use std::fs;
    let base = if let Ok(p) = std::env::var("USERPROFILE") {
        std::path::PathBuf::from(p).join("Downloads").join("Yolink")
    } else {
        std::path::PathBuf::from("Yolink")
    };
    let raiz = format!("reserv_{}", std::process::id());
    for mala in [
        "CON.txt".to_string(),
        "carpeta\\NUL".to_string(),
        "aux ".to_string(),
        "COM1.log".to_string(),
        "mal*ito.txt".to_string(),
        "fin.txt.".to_string(),
    ] {
        let datos = inicio_manual(9, &[(&mala, false, 0)]);
        assert!(portapapeles::Recepcion::iniciar(&datos).is_none(), "acepto {}", mala);
    }
    // Hijo antes que su carpeta padre: no se puede recibir.
    let sin_padre = inicio_manual(9, &[("carpeta\\hijo.txt", false, 0)]);
    assert!(portapapeles::Recepcion::iniciar(&sin_padre).is_none());
    // Duplicadas.
    let dup = inicio_manual(9, &[("carpeta", true, 0), ("carpeta", true, 0)]);
    assert!(portapapeles::Recepcion::iniciar(&dup).is_none());
    // Carpeta con tamano: invalido.
    let con_tam = inicio_manual(9, &[("carpeta", true, 10)]);
    assert!(portapapeles::Recepcion::iniciar(&con_tam).is_none());
    // Transferencia cortada: no deja ni carpetas ni archivos vacios creados.
    let datos = inicio_manual(7, &[(&raiz, true, 0), (&format!("{}\\vacio.txt", raiz), false, 0), (&format!("{}\\a.bin", raiz), false, 50)]);
    {
        let mut r = portapapeles::Recepcion::iniciar(&datos).unwrap();
        assert!(base.join(&raiz).join("vacio.txt").exists());
        let mut parte = 7u32.to_le_bytes().to_vec();
        parte.extend_from_slice(&[1u8; 10]);
        r.datos(&parte);
    }
    assert!(!base.join(&raiz).exists());
    let _ = fs::remove_dir_all(base.join(&raiz));
}
