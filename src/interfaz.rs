// Ventana de Yolink (oscura, minimal). Se abre con clic izquierdo en el icono
// de la bandeja o al abrir Yolink si segundo_plano = no.
// Corre en su propio hilo: el motor (anfitrion o cliente) sigue en el principal.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use eframe::egui;
use egui::{
    Align, Color32, FontFamily, FontId, Frame, Layout, Margin, RichText, Rounding, ScrollArea,
    Sense, Stroke, TextStyle, Ui,
};

use crate::config::{Borde, Config};

// Colores.
const FONDO: Color32 = Color32::from_rgb(14, 16, 21);
const TARJETA: Color32 = Color32::from_rgb(23, 26, 34);
const TARJETA_BORDE: Color32 = Color32::from_rgb(38, 43, 56);
const CAMPO: Color32 = Color32::from_rgb(15, 18, 25);
const TEXTO: Color32 = Color32::from_rgb(232, 236, 244);
const TENUE: Color32 = Color32::from_rgb(135, 145, 165);
const APAGADO: Color32 = Color32::from_rgb(72, 79, 95);
const VERDE: Color32 = Color32::from_rgb(61, 214, 140);
const AMARILLO: Color32 = Color32::from_rgb(242, 201, 76);
const ROJO: Color32 = Color32::from_rgb(240, 98, 98);
const AZUL: Color32 = Color32::from_rgb(68, 120, 235);
const AZUL_SUAVE: Color32 = Color32::from_rgb(35, 52, 92);

static ARRANCADA: AtomicBool = AtomicBool::new(false);
static MOSTRAR: AtomicBool = AtomicBool::new(false);
static CONTEXTO: Mutex<Option<egui::Context>> = Mutex::new(None);

// Se llama una vez al arrancar Yolink. Con bandeja (segundo_plano = si), la
// ventana se crea recien cuando el usuario hace clic en el icono.
pub fn iniciar(segundo_plano: bool) {
    if !segundo_plano {
        arrancar();
    }
}

// La bandeja llama aca cuando el usuario hace clic en el icono.
pub fn mostrar() {
    MOSTRAR.store(true, Ordering::Relaxed);
    if !ARRANCADA.load(Ordering::Relaxed) {
        arrancar();
        return;
    }
    if let Ok(guardado) = CONTEXTO.lock() {
        if let Some(ctx) = guardado.as_ref() {
            ctx.request_repaint();
        }
    }
}

fn arrancar() {
    if ARRANCADA.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        // Icono de la ventana: 64x64 en RGBA, el mismo dibujo de la bandeja.
        let icono = egui::IconData {
            rgba: include_bytes!("../recursos/icono.rgba").to_vec(),
            width: 64,
            height: 64,
        };
        let mut opciones = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("Yolink")
                .with_icon(icono)
                .with_inner_size([440.0, 720.0])
                .with_min_inner_size([400.0, 560.0])
                .with_resizable(true),
            ..Default::default()
        };
        // La ventana corre en su propio hilo (el motor queda en el principal):
        // en Windows hay que pedir permiso explicito para crear el bucle de
        // eventos fuera del hilo principal.
        #[cfg(target_os = "windows")]
        {
            use winit::platform::windows::EventLoopBuilderExtWindows;
            opciones.event_loop_builder = Some(Box::new(|builder| {
                builder.with_any_thread(true);
            }));
        }
        let resultado = eframe::run_native(
            "Yolink",
            opciones,
            Box::new(|cc| Ok(Box::new(Aplicacion::nueva(cc)))),
        );
        ARRANCADA.store(false, Ordering::SeqCst);
        if let Err(e) = resultado {
            crate::decir!("no se pudo abrir la ventana: {}", e);
            crate::estado::poner_aviso_actualizacion("No se pudo abrir la ventana de ajustes.");
        }
    });
}

struct Aplicacion {
    original: Config,
    modo: String,
    segundo_plano: bool,
    logs: bool,
    portapapeles: bool,
    actualizar: bool,
    puerto: String,
    puerto_descubrimiento: String,
    borde: Borde,
    ip: String,
    ping: u16,
    actualizar_url: String,
    mensaje: String,
    error: bool,
    visible: bool,
}

impl Aplicacion {
    fn nueva(cc: &eframe::CreationContext<'_>) -> Self {
        let cfg = Config::cargar();
        estilo(&cc.egui_ctx);
        if let Ok(mut g) = CONTEXTO.lock() {
            *g = Some(cc.egui_ctx.clone());
        }
        Self {
            modo: cfg.modo.clone(),
            segundo_plano: cfg.segundo_plano,
            logs: cfg.logs,
            portapapeles: cfg.portapapeles,
            actualizar: cfg.actualizar,
            puerto: cfg.puerto.to_string(),
            puerto_descubrimiento: cfg.puerto_descubrimiento.to_string(),
            borde: cfg.borde,
            ip: cfg.ip.clone(),
            ping: cfg.ping_por_segundo,
            actualizar_url: cfg.actualizar_url.clone(),
            original: cfg,
            mensaje: String::new(),
            error: false,
            visible: true,
        }
    }

    fn puerto_valido(texto: &str) -> Option<u16> {
        let valor: u16 = texto.trim().parse().ok()?;
        if valor == 0 {
            None
        } else {
            Some(valor)
        }
    }

    fn hay_cambios(&self) -> bool {
        self.modo != self.original.modo
            || self.segundo_plano != self.original.segundo_plano
            || self.logs != self.original.logs
            || self.portapapeles != self.original.portapapeles
            || self.actualizar != self.original.actualizar
            || self.borde != self.original.borde
            || self.ping != self.original.ping_por_segundo
            || self.ip.trim() != self.original.ip
            || self.actualizar_url.trim() != self.original.actualizar_url
            || Self::puerto_valido(&self.puerto) != Some(self.original.puerto)
            || Self::puerto_valido(&self.puerto_descubrimiento)
                != Some(self.original.puerto_descubrimiento)
    }

    fn necesita_reinicio(&self) -> bool {
        self.modo != self.original.modo
            || self.segundo_plano != self.original.segundo_plano
            || self.actualizar != self.original.actualizar
            || self.borde != self.original.borde
            || self.ping != self.original.ping_por_segundo
            || self.ip.trim() != self.original.ip
            || Self::puerto_valido(&self.puerto) != Some(self.original.puerto)
            || Self::puerto_valido(&self.puerto_descubrimiento)
                != Some(self.original.puerto_descubrimiento)
    }

    fn cambiar_algo(&mut self) {
        self.mensaje.clear();
        self.error = false;
    }

    fn guardar(&mut self, reiniciar: bool) {
        let Some(puerto) = Self::puerto_valido(&self.puerto) else {
            self.mensaje = "El puerto tiene que ser un numero entre 1 y 65535.".to_string();
            self.error = true;
            return;
        };
        let Some(puerto_descubrimiento) = Self::puerto_valido(&self.puerto_descubrimiento) else {
            self.mensaje = "El puerto de descubrimiento tiene que ser entre 1 y 65535.".to_string();
            self.error = true;
            return;
        };
        if puerto == puerto_descubrimiento {
            self.mensaje = "Los dos puertos tienen que ser distintos.".to_string();
            self.error = true;
            return;
        }
        let ip = self.ip.trim().to_string();
        if !ip.is_empty() && !crate::config::ip_valida(&ip) {
            self.mensaje = "La IP tiene caracteres que no van (solo numeros, puntos o el nombre de la compu).".to_string();
            self.error = true;
            return;
        }
        let url = self.actualizar_url.trim().to_string();
        if !crate::config::url_segura(&url) {
            self.mensaje = "La URL de actualizacion tiene que ser http:// o https:// y no tener espacios.".to_string();
            self.error = true;
            return;
        }
        let cfg = Config {
            modo: self.modo.clone(),
            segundo_plano: self.segundo_plano,
            logs: self.logs,
            portapapeles: self.portapapeles,
            actualizar: self.actualizar,
            actualizar_url: url,
            puerto,
            puerto_descubrimiento,
            borde: self.borde,
            ip,
            ping_por_segundo: self.ping.clamp(1, 1000),
        };
        if let Err(e) = crate::config::guardar(&cfg) {
            self.mensaje = e;
            self.error = true;
            return;
        }
        // Lo que se puede aplicar en vivo, se aplica ya.
        crate::estado::configurar_portapapeles(cfg.portapapeles);
        crate::registro::configurar(cfg.logs);
        self.original = cfg;
        self.error = false;
        if reiniciar {
            match reiniciar_proceso() {
                Ok(()) => crate::bandeja::salir(),
                Err(e) => {
                    self.mensaje = e;
                    self.error = true;
                }
            }
        } else {
            self.mensaje = "Cambios guardados.".to_string();
        }
    }
}

impl eframe::App for Aplicacion {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if MOSTRAR.swap(false, Ordering::Relaxed) {
            self.visible = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if crate::estado::hay_tray() {
                // Cerrar la ventana la esconde; Yolink sigue en la bandeja.
                self.visible = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            } else {
                crate::bandeja::salir();
            }
        }

        // Se refresca el estado cada poquito, solo mientras la ventana se ve.
        if self.visible {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }

        egui::CentralPanel::default()
            .frame(Frame::none().fill(FONDO).inner_margin(Margin::same(20.0)))
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.contenido(ui));
            });
    }
}

impl Aplicacion {
    fn contenido(&mut self, ui: &mut Ui) {
        self.cabecera(ui);
        ui.add_space(14.0);
        self.tarjeta_estado(ui);
        ui.add_space(14.0);
        self.interruptores(ui);
        ui.add_space(12.0);
        self.boton_actualizacion(ui);
        ui.add_space(16.0);
        self.ajustes(ui);
        ui.add_space(16.0);
        self.pie(ui);
    }

    fn cabecera(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Yolink").size(26.0).strong().color(TEXTO));
            ui.label(
                RichText::new(format!("v{}", crate::actualizar::version_actual()))
                    .size(12.0)
                    .color(TENUE),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // El rol que se muestra es el que esta corriendo de verdad, no
                // el que esta elegido sin guardar en los ajustes.
                let rol = if crate::estado::modo() == "anfitrion" {
                    "ANFITRION"
                } else {
                    "CLIENTE"
                };
                let texto = RichText::new(rol).size(10.0).strong().color(TENUE);
                Frame::none()
                    .fill(CAMPO)
                    .rounding(Rounding::same(20.0))
                    .inner_margin(Margin::symmetric(10.0, 5.0))
                    .show(ui, |ui| {
                        ui.label(texto);
                    });
            });
        });
    }

    fn tarjeta_estado(&mut self, ui: &mut Ui) {
        let conectado = crate::estado::esta_conectado();
        let remoto = crate::estado::remoto();
        let ping = crate::estado::ping_actual();
        let local = crate::estado::ip_local();
        let rol = crate::estado::modo();

        Frame::none()
            .fill(TARJETA)
            .rounding(Rounding::same(16.0))
            .stroke(Stroke::new(1.0_f32, TARJETA_BORDE))
            .inner_margin(Margin::same(18.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let color = if conectado { VERDE } else { AMARILLO };
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), Sense::hover());
                    let centro = rect.center();
                    if conectado {
                        ui.painter().circle_filled(centro, 6.0, color);
                    } else {
                        let t = ui.input(|i| i.time) as f32;
                        let pulso = 6.0 + ((t * 2.5).sin() + 1.0) * 3.0;
                        ui.painter()
                            .circle_stroke(centro, pulso, Stroke::new(1.5_f32, color.gamma_multiply(0.45)));
                        ui.painter().circle_filled(centro, 5.0, color);
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(if conectado {
                            if remoto.is_empty() {
                                "Conectado".to_string()
                            } else {
                                format!("Conectado con {}", remoto)
                            }
                        } else {
                            "Buscando otra computadora...".to_string()
                        })
                        .size(18.0)
                        .strong()
                        .color(TEXTO),
                    );
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    dato(ui, "ROL", &mayuscula(&rol));
                    ui.add_space(24.0);
                    dato(ui, "TU IP", if local.is_empty() { "-" } else { &local });
                    ui.add_space(24.0);
                    let ping_texto = if conectado && ping > 0 {
                        format!("{} ms", ping)
                    } else {
                        "-".to_string()
                    };
                    dato(ui, "PING", &ping_texto);
                });
            });
    }

    fn interruptores(&mut self, ui: &mut Ui) {
        if fila_interruptor(ui, "Portapapeles", "Compartir lo que copias entre las dos compus", &mut self.portapapeles) {
            self.cambiar_algo();
        }
        if fila_interruptor(ui, "Segundo plano", "Correr en la bandeja, sin ventana al abrir", &mut self.segundo_plano) {
            self.cambiar_algo();
        }
        if fila_interruptor(ui, "Actualizacion automatica", "Buscar version nueva al abrir", &mut self.actualizar) {
            self.cambiar_algo();
        }
        if fila_interruptor(ui, "Logs", "Guardar los mensajes en yolink.log", &mut self.logs) {
            self.cambiar_algo();
        }
        ui.add_space(2.0);
        ui.label(
            RichText::new("Segundo plano y Actualizacion se aplican al reiniciar Yolink.")
                .size(10.5)
                .color(APAGADO),
        );
    }


    fn boton_actualizacion(&mut self, ui: &mut Ui) {
        let revisando = crate::estado::revisando();
        let texto = if revisando {
            "Buscando actualizacion..."
        } else {
            "Buscar actualizacion"
        };
        let boton = egui::Button::new(RichText::new(texto).size(13.5).color(TEXTO))
            .fill(CAMPO)
            .rounding(Rounding::same(10.0))
            .stroke(Stroke::new(1.0_f32, TARJETA_BORDE));
        let respuesta = ui
            .add_enabled_ui(!revisando, |ui| {
                ui.add_sized([ui.available_width(), 38.0], boton)
            })
            .inner;
        if respuesta.clicked() {
            // Usar la URL guardada: lo que se este escribiendo sin guardar no
            // cuenta todavia (y puede estar a medio escribir).
            let url = self.original.actualizar_url.clone();
            crate::estado::poner_aviso_actualizacion("");
            std::thread::spawn(move || crate::actualizar::revisar(&url, true));
        }
        let aviso = crate::estado::aviso_actualizacion();
        if !aviso.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new(aviso).size(11.5).color(TENUE));
        }
    }

    fn ajustes(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("AJUSTES").size(10.5).strong().color(TENUE));
        ui.add_space(4.0);

        ui.label(RichText::new("Modo").size(12.0).color(TENUE));
        ui.horizontal(|ui| {
            let ancho = (ui.available_width() - 8.0) / 2.0;
            for (valor, nombre) in [("anfitrion", "Anfitrion"), ("cliente", "Cliente")] {
                let activo = self.modo == valor;
                let boton = egui::Button::new(
                    RichText::new(nombre)
                        .size(13.5)
                        .color(if activo { Color32::WHITE } else { TENUE }),
                )
                .fill(if activo { AZUL_SUAVE } else { TARJETA })
                .stroke(Stroke::new(
                    1.0_f32,
                    if activo { AZUL } else { TARJETA_BORDE },
                ))
                .rounding(Rounding::same(9.0));
                if ui.add_sized([ancho, 34.0], boton).clicked() && !activo {
                    self.modo = valor.to_string();
                    self.cambiar_algo();
                }
            }
        });
        ui.add_space(8.0);

        ui.label(RichText::new("Borde por donde sale el puntero").size(12.0).color(TENUE));
        ui.horizontal(|ui| {
            let ancho = (ui.available_width() - 18.0) / 4.0;
            for (valor, nombre) in [
                (Borde::Izquierda, "Izquierda"),
                (Borde::Derecha, "Derecha"),
                (Borde::Arriba, "Arriba"),
                (Borde::Abajo, "Abajo"),
            ] {
                let activo = self.borde == valor;
                let boton = egui::Button::new(
                    RichText::new(nombre)
                        .size(11.5)
                        .color(if activo { Color32::WHITE } else { TENUE }),
                )
                .fill(if activo { AZUL_SUAVE } else { TARJETA })
                .stroke(Stroke::new(
                    1.0_f32,
                    if activo { AZUL } else { TARJETA_BORDE },
                ))
                .rounding(Rounding::same(9.0));
                if ui.add_sized([ancho, 32.0], boton).clicked() && !activo {
                    self.borde = valor;
                    self.cambiar_algo();
                }
            }
        });
        ui.add_space(8.0);

        ui.label(RichText::new("IP del anfitrion (vacio = automatica)").size(12.0).color(TENUE));
        let cambio = ui
            .add(
                egui::TextEdit::singleline(&mut self.ip)
                    .hint_text("automatica")
                    .desired_width(f32::INFINITY),
            )
            .changed();
        if cambio {
            self.cambiar_algo();
        }
        ui.add_space(8.0);

        egui::CollapsingHeader::new(
            RichText::new("Avanzado").size(13.0).color(TENUE),
        )
        .default_open(false)
        .show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Puerto").size(12.0).color(TENUE));
                    let cambio = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.puerto)
                                .desired_width(120.0),
                        )
                        .changed();
                    if cambio {
                        self.cambiar_algo();
                    }
                });
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Puerto de descubrimiento")
                            .size(12.0)
                            .color(TENUE),
                    );
                    let cambio = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.puerto_descubrimiento)
                                .desired_width(140.0),
                        )
                        .changed();
                    if cambio {
                        self.cambiar_algo();
                    }
                });
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("Ping por segundo: {}", self.ping))
                    .size(12.0)
                    .color(TENUE),
            );
            let cambio = ui
                .add(egui::Slider::new(&mut self.ping, 1..=1000).show_value(false))
                .changed();
            if cambio {
                self.cambiar_algo();
            }
            ui.add_space(8.0);
            ui.label(RichText::new("URL de actualizacion").size(12.0).color(TENUE));
            let cambio = ui
                .add(
                    egui::TextEdit::singleline(&mut self.actualizar_url)
                        .desired_width(f32::INFINITY),
                )
                .changed();
            if cambio {
                self.cambiar_algo();
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new("Modo, segundo plano, actualizar, borde, puertos, IP y ping se aplican al reiniciar.")
                    .size(10.5)
                    .color(APAGADO),
            );
        });
    }

    fn pie(&mut self, ui: &mut Ui) {
        let cambios = self.hay_cambios();
        let reiniciar = self.necesita_reinicio();
        let etiqueta = if reiniciar {
            "Guardar y reiniciar"
        } else {
            "Guardar cambios"
        };
        let color = if reiniciar { AZUL } else { VERDE };
        let texto_color = if reiniciar {
            Color32::WHITE
        } else {
            Color32::from_rgb(10, 25, 18)
        };
        let boton = egui::Button::new(RichText::new(etiqueta).size(14.0).strong().color(texto_color))
            .fill(color)
            .rounding(Rounding::same(10.0));
        let respuesta = ui
            .add_enabled_ui(cambios, |ui| {
                ui.add_sized([ui.available_width(), 40.0], boton)
            })
            .inner;
        if respuesta.clicked() {
            self.guardar(reiniciar);
        }
        if !self.mensaje.is_empty() {
            ui.add_space(6.0);
            let color = if self.error { ROJO } else { VERDE };
            ui.label(RichText::new(&self.mensaje).size(12.0).color(color));
        }
        ui.add_space(6.0);
        let salir = egui::Button::new(RichText::new("Salir").size(13.0).color(TENUE))
            .fill(Color32::TRANSPARENT)
            .rounding(Rounding::same(10.0));
        if ui.add_sized([ui.available_width(), 34.0], salir).clicked() {
            crate::bandeja::salir();
        }
    }
}

fn fila_interruptor(ui: &mut Ui, titulo: &str, detalle: &str, valor: &mut bool) -> bool {
    let mut cambio = false;
    Frame::none()
        .fill(TARJETA)
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(titulo).size(14.0).color(TEXTO));
                    ui.label(RichText::new(detalle).size(11.0).color(TENUE));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if interruptor(ui, *valor) {
                        *valor = !*valor;
                        cambio = true;
                    }
                });
            });
        });
    ui.add_space(7.0);
    cambio
}

fn dato(ui: &mut Ui, titulo: &str, valor: &str) {
    ui.vertical(|ui| {
        ui.label(RichText::new(titulo).size(9.5).strong().color(APAGADO));
        ui.label(RichText::new(valor).size(13.0).color(TEXTO));
    });
}

fn mayuscula(texto: &str) -> String {
    match texto {
        "anfitrion" => "Anfitrion".to_string(),
        "cliente" => "Cliente".to_string(),
        otro => {
            let mut letras = otro.chars();
            match letras.next() {
                Some(p) => p.to_uppercase().collect::<String>() + letras.as_str(),
                None => String::new(),
            }
        }
    }
}

// Interruptor redondeado propio (el checkbox de egui no queda lindo).
fn interruptor(ui: &mut Ui, encendido: bool) -> bool {
    let (rect, respuesta) = ui.allocate_exact_size(egui::vec2(42.0, 24.0), Sense::click());
    let respuesta = respuesta.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let fondo = if encendido { VERDE } else { Color32::from_rgb(46, 52, 66) };
        ui.painter().rect_filled(rect, Rounding::same(12.0), fondo);
        let cx = if encendido {
            rect.right() - 12.0
        } else {
            rect.left() + 12.0
        };
        ui.painter().circle_filled(
            egui::pos2(cx, rect.center().y),
            8.5,
            if encendido { Color32::WHITE } else { Color32::from_rgb(180, 187, 200) },
        );
    }
    respuesta.clicked()
}

fn estilo(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXTO);
    visuals.panel_fill = FONDO;
    visuals.window_fill = FONDO;
    visuals.extreme_bg_color = CAMPO;
    visuals.faint_bg_color = TARJETA;
    visuals.widgets.inactive.bg_fill = CAMPO;
    visuals.widgets.inactive.weak_bg_fill = CAMPO;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, TARJETA_BORDE);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(28, 33, 44);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(28, 33, 44);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, APAGADO);
    visuals.widgets.active.bg_fill = Color32::from_rgb(34, 41, 55);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(34, 41, 55);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, AZUL);
    visuals.selection.bg_fill = AZUL;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.window_rounding = Rounding::same(12.0);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 8.0);
    style.spacing.interact_size.y = 30.0;
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(13.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13.5, FontFamily::Proportional),
    );
    ctx.set_style(style);
}

// Vuelve a abrir Yolink con la config nueva. Usa un .bat chiquito (igual que
// la actualizacion) porque pasar comandos con comillas por cmd.exe rompe las
// rutas con espacios.
fn reiniciar_proceso() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("no se encontro yolink.exe: {}", e))?;
    let dir = exe
        .parent()
        .ok_or_else(|| "no se encontro la carpeta de Yolink".to_string())?;
    let nombre = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "no se encontro el nombre del .exe".to_string())?;
    let bat = dir.join("yolink.reiniciar.bat");
    let guion = format!(
        "@echo off\r\ncd /d \"%~dp0\"\r\nping -n 2 127.0.0.1 >nul\r\nstart \"\" \"{}\"\r\n(goto) 2>nul & del \"%~f0\"\r\n",
        nombre.replace('"', "")
    );
    std::fs::write(&bat, guion).map_err(|e| format!("no se pudo preparar el reinicio: {}", e))?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.arg("/C").arg(&bat);
        cmd.current_dir(dir);
        cmd.creation_flags(0x0800_0000);
        cmd.spawn()
            .map(|_| ())
            .map_err(|e| format!("no se pudo reiniciar Yolink: {}", e))
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new(&exe)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("no se pudo reiniciar Yolink: {}", e))
    }
}
