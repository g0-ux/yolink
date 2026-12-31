// Icono de Yolink en la bandeja (al lado del reloj), para cerrarlo sin cmd.
// Clic derecho: "Abrir yolink.log" y "Salir".
// Corre en su propio hilo con su ventana oculta: el hilo principal queda libre
// para el gancho del teclado y el mouse (que bloquea en el anfitrion).

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
    use std::sync::{Mutex, OnceLock};

    type Hwnd = isize;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 2;

    const WM_DESTROY: u32 = 0x0002;
    const WM_COMMAND: u32 = 0x0111;
    const WM_NULL: u32 = 0x0000;
    const WM_APP: u32 = 0x8000;
    const WM_TRAY: u32 = WM_APP + 1;
    const WM_LBUTTONUP: usize = 0x0202;
    const WM_RBUTTONUP: usize = 0x0205;
    const WM_CONTEXTMENU: usize = 0x007B;
    const MF_STRING: u32 = 0x0000;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const NIM_ADD: u32 = 0;
    const NIM_MODIFY: u32 = 1;
    const NIM_DELETE: u32 = 2;
    const NIF_MESSAGE: u32 = 1;
    const NIF_ICON: u32 = 2;
    const NIF_TIP: u32 = 4;
    const NIF_INFO: u32 = 0x10;
    const SW_SHOWNORMAL: i32 = 1;
    const IDI_APPLICATION: usize = 32512;

    #[repr(C)]
    struct Punto {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Punto,
        private: u32,
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        wndproc: isize,
        class_extra: i32,
        window_extra: i32,
        instance: isize,
        icon: isize,
        cursor: isize,
        background: isize,
        menu_name: *const u16,
        class_name: *const u16,
    }

    #[repr(C)]
    struct NotifyIconDataW {
        size: u32,
        hwnd: Hwnd,
        id: u32,
        flags: u32,
        callback: u32,
        icon: isize,
        tip: [u16; 128],
        state: u32,
        state_mask: u32,
        info: [u16; 256],
        version: u32,
        info_title: [u16; 64],
        info_flags: u32,
        guid: [u8; 16],
        balloon_icon: isize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(nombre: *const u16) -> isize;
        fn GlobalAlloc(flags: u32, bytes: usize) -> isize;
        fn GlobalLock(mem: isize) -> *mut c_void;
        fn GlobalUnlock(mem: isize) -> i32;
        fn GlobalFree(mem: isize) -> isize;
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(clase: *const WndClassW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            clase: *const u16,
            titulo: *const u16,
            estilo: u32,
            x: i32,
            y: i32,
            ancho: i32,
            alto: i32,
            padre: Hwnd,
            menu: isize,
            instancia: isize,
            param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
        fn RegisterWindowMessageW(nombre: *const u16) -> u32;
        fn LoadIconW(instancia: isize, nombre: *const u16) -> isize;
        fn CreatePopupMenu() -> isize;
        fn AppendMenuW(menu: isize, opciones: u32, id: usize, texto: *const u16) -> i32;
        fn TrackPopupMenu(
            menu: isize,
            opciones: u32,
            x: i32,
            y: i32,
            reservado: i32,
            hwnd: Hwnd,
            rect: *const c_void,
        ) -> i32;
        fn DestroyMenu(menu: isize) -> i32;
        fn GetCursorPos(p: *mut Punto) -> i32;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn OpenClipboard(hwnd: Hwnd) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(format: u32, mem: isize) -> isize;
        fn CloseClipboard() -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(accion: u32, datos: *const NotifyIconDataW) -> i32;
        fn ShellExecuteW(
            hwnd: Hwnd,
            verbo: *const u16,
            archivo: *const u16,
            params: *const u16,
            carpeta: *const u16,
            mostrar: i32,
        ) -> isize;
    }

    static TAREA_CREADA: AtomicU32 = AtomicU32::new(0);
    static VENTANA: AtomicIsize = AtomicIsize::new(0);
    static TIP: OnceLock<Vec<u16>> = OnceLock::new();
    static IP: OnceLock<Vec<u16>> = OnceLock::new();
    static UPD_URL: OnceLock<String> = OnceLock::new();
    // Aviso que llego antes de que el icono estuviera listo: se muestra despues.
    static PENDIENTE: Mutex<Option<(String, String)>> = Mutex::new(None);

    pub fn configurar_actualizacion(url: &str) {
        let _ = UPD_URL.set(url.to_string());
    }

    // Cartelito de notificacion en la bandeja.
    pub fn avisar(titulo: &str, texto: &str) {
        let hwnd = VENTANA.load(Ordering::Relaxed);
        if hwnd == 0 {
            if let Ok(mut g) = PENDIENTE.lock() {
                *g = Some((titulo.to_string(), texto.to_string()));
            }
            return;
        }
        let mut d = datos_icono(hwnd);
        d.flags |= NIF_INFO;
        let t: Vec<u16> = titulo.encode_utf16().collect();
        let n = t.len().min(d.info_title.len() - 1);
        d.info_title[..n].copy_from_slice(&t[..n]);
        let m: Vec<u16> = texto.encode_utf16().collect();
        let n = m.len().min(d.info.len() - 1);
        d.info[..n].copy_from_slice(&m[..n]);
        // NIIF_INFO = 1
        d.info_flags = 1;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    fn ancho(texto: &str) -> Vec<u16> {
        texto.encode_utf16().chain(std::iter::once(0)).collect()
    }

    // Icono propio, metido en el .exe como recurso 1; si por algun motivo no
    // esta, usa el generico de Windows para no quedar sin icono.
    fn icono(instancia: isize) -> isize {
        let h = unsafe { LoadIconW(instancia, 1 as *const u16) };
        if h != 0 {
            h
        } else {
            unsafe { LoadIconW(0, IDI_APPLICATION as *const u16) }
        }
    }

    fn datos_icono(hwnd: Hwnd) -> NotifyIconDataW {
        let mut d: NotifyIconDataW = unsafe { std::mem::zeroed() };
        d.size = std::mem::size_of::<NotifyIconDataW>() as u32;
        d.hwnd = hwnd;
        d.id = 1;
        d.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.callback = WM_TRAY;
        d.icon = icono(unsafe { GetModuleHandleW(ptr::null()) });
        if let Some(tip) = TIP.get() {
            let n = tip.len().min(d.tip.len());
            d.tip[..n].copy_from_slice(&tip[..n]);
        }
        d
    }

    fn agregar_icono(hwnd: Hwnd) {
        let d = datos_icono(hwnd);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &d);
        }
    }

    fn quitar_icono(hwnd: Hwnd) {
        let d = datos_icono(hwnd);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &d);
        }
    }

    fn abrir_log() {
        let ruta = ancho(&crate::registro::ruta().to_string_lossy());
        let verbo = ancho("open");
        unsafe {
            let _ = ShellExecuteW(0, verbo.as_ptr(), ruta.as_ptr(), ptr::null(), ptr::null(), SW_SHOWNORMAL);
        }
    }

    // Copia texto al portapapeles de Windows.
    fn copiar(texto: &[u16]) {
        unsafe {
            let bytes = texto.len() * std::mem::size_of::<u16>();
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if mem == 0 {
                return;
            }
            let p = GlobalLock(mem);
            if p.is_null() {
                let _ = GlobalFree(mem);
                return;
            }
            ptr::copy_nonoverlapping(texto.as_ptr(), p as *mut u16, texto.len());
            let _ = GlobalUnlock(mem);
            if OpenClipboard(0) != 0 {
                let _ = EmptyClipboard();
                if SetClipboardData(CF_UNICODETEXT, mem) == 0 {
                    let _ = GlobalFree(mem);
                }
                let _ = CloseClipboard();
            } else {
                let _ = GlobalFree(mem);
            }
        }
    }

    fn mostrar_menu(hwnd: Hwnd) {
        unsafe {
            let menu = CreatePopupMenu();
            if menu == 0 {
                return;
            }
            let abrir_ventana = ancho("Abrir");
            AppendMenuW(menu, MF_STRING, 5, abrir_ventana.as_ptr());
            if crate::registro::habilitado() {
                let abrir = ancho("Abrir yolink.log");
                AppendMenuW(menu, MF_STRING, 1, abrir.as_ptr());
            }
            if IP.get().is_some() {
                let copiar_ip = ancho("Copiar IP");
                AppendMenuW(menu, MF_STRING, 3, copiar_ip.as_ptr());
            }
            if UPD_URL.get().is_some() {
                let buscar = ancho("Buscar actualizacion");
                AppendMenuW(menu, MF_STRING, 4, buscar.as_ptr());
            }
            let salir = ancho("Salir");
            AppendMenuW(menu, MF_STRING, 2, salir.as_ptr());
            let mut p = Punto { x: 0, y: 0 };
            let _ = GetCursorPos(&mut p);
            let _ = SetForegroundWindow(hwnd);
            TrackPopupMenu(menu, TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, ptr::null());
            let _ = PostMessageW(hwnd, WM_NULL, 0, 0);
            let _ = DestroyMenu(menu);
        }
    }

    unsafe extern "system" fn ventana(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
        let tarea = TAREA_CREADA.load(Ordering::Relaxed);
        if tarea != 0 && msg == tarea {
            agregar_icono(hwnd);
            return 0;
        }
        match msg {
            WM_TRAY => {
                let evento = (lparam as usize) & 0xFFFF;
                if evento == WM_RBUTTONUP || evento == WM_CONTEXTMENU {
                    mostrar_menu(hwnd);
                } else if evento == WM_LBUTTONUP {
                    crate::interfaz::mostrar();
                }
                0
            }
            WM_COMMAND => {
                match wparam & 0xFFFF {
                    1 => abrir_log(),
                    3 => {
                        if let Some(ip) = IP.get() {
                            copiar(ip);
                        }
                    }
                    4 => {
                        if let Some(url) = UPD_URL.get() {
                            let url = url.clone();
                            std::thread::spawn(move || crate::actualizar::revisar(&url, true));
                        }
                    }
                    5 => crate::interfaz::mostrar(),
                    2 => salir(),
                    _ => {}
                }
                0
            }
            WM_DESTROY => {
                quitar_icono(hwnd);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn salir() {
        let hwnd = VENTANA.load(Ordering::Relaxed);
        if hwnd != 0 {
            quitar_icono(hwnd);
        }
        std::process::exit(0);
    }

    pub fn iniciar(modo: &str, ip: Option<&str>) {
        crate::estado::marcar_tray(true);
        let modo = modo.to_string();
        let texto = match ip {
            Some(ip) => format!("Yolink: {}  IP {}", modo, ip),
            None => format!("Yolink: {}", modo),
        };
        let _ = TIP.get_or_init(|| ancho(&texto));
        if let Some(ip) = ip {
            let _ = IP.get_or_init(|| ancho(ip));
        }
        std::thread::spawn(move || unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            let clase = ancho("YolinkBandeja");
            let wc = WndClassW {
                style: 0,
                wndproc: ventana as *const () as isize,
                class_extra: 0,
                window_extra: 0,
                instance: hinst,
                icon: icono(hinst),
                cursor: 0,
                background: 0,
                menu_name: ptr::null(),
                class_name: clase.as_ptr(),
            };
            RegisterClassW(&wc);
            let nombre = ancho(&format!("Yolink ({})", modo));
            let hwnd = CreateWindowExW(
                0,
                clase.as_ptr(),
                nombre.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                hinst,
                ptr::null_mut(),
            );
            if hwnd == 0 {
                return;
            }
            VENTANA.store(hwnd, Ordering::Relaxed);
            TAREA_CREADA.store(RegisterWindowMessageW(ancho("TaskbarCreated").as_ptr()), Ordering::Relaxed);
            agregar_icono(hwnd);
            let pendiente = PENDIENTE.lock().ok().and_then(|mut g| g.take());
            if let Some((titulo, texto)) = pendiente {
                avisar(&titulo, &texto);
            }
            let mut msg: Msg = std::mem::zeroed();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    }
}

#[cfg(windows)]
pub use win::{avisar, configurar_actualizacion, iniciar, salir};

#[cfg(not(windows))]
pub fn iniciar(_modo: &str, _ip: Option<&str>) {}

#[cfg(not(windows))]
pub fn avisar(_titulo: &str, _texto: &str) {}

#[cfg(not(windows))]
pub fn configurar_actualizacion(_url: &str) {}

#[cfg(not(windows))]
pub fn salir() {
    std::process::exit(0);
}
