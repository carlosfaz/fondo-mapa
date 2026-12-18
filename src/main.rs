//! fondo-mapa: fondo de escritorio X11 que vuela por el mapamundi: en cada cambio de área de
//! trabajo viaja con un zoom suave a un lugar elegido al azar. Los datos salen de mapa-mundial
//! (ver herramientas/generar.py).
//!
//! Uso: fondo-mapa [-d assets] [-t milisegundos] [-s semilla] [-v]
//!      fondo-mapa --captura salida.ppm [-c lat,lon,grados] [-r ANCHOxALTO] [--sin-letras]
//!      fondo-mapa --serie prefijo --de lat,lon,grados --a lat,lon,grados [-n cuadros] [-r ANCHOxALTO]
//!      fondo-mapa --medir [-n vuelos] [-r ANCHOxALTO]
//! Las tres últimas dibujan sin ventana (en un pbuffer) y no tocan el escritorio.
mod captura;
mod datos;
mod ffi;
mod letras;
mod mapa;
mod vuelo;
mod x11;

use datos::Ajustes;
use ffi::*;
use letras::Colocadas;
use mapa::{Bufs, Escena, Vista};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use vuelo::{destino, desde_grados, limitar, Azar, Cam, Vuelo};
use x11::{elegir_visual, Monitor, X};

const EXPOSE: i32 = 12;
const PROPERTY_NOTIFY: i32 = 28;
const UNMAP_NOTIFY: i32 = 18;
const FUNDIDO_SALIDA_MS: f64 = 100.0; // las letras se apagan nada más salir...
const FUNDIDO_ESPERA_MS: f64 = 40.0; // ...y reaparecen casi al llegar
const FUNDIDO_ENTRADA_MS: f64 = 300.0;

static SALIR: AtomicBool = AtomicBool::new(false);
extern "C" fn terminar(_: i32) {
    SALIR.store(true, Ordering::SeqCst);
}

fn carpeta_datos() -> PathBuf {
    // en el proyecto (target/release) o instalado (bin -> share/fondo-mapa)
    let exe = std::env::current_exe().unwrap_or_default();
    let candidatas = ["../../assets", "../share/fondo-mapa", "assets"];
    let base = exe.parent().map(PathBuf::from).unwrap_or_default();
    candidatas.iter().map(|c| base.join(c)).find(|p| p.join("mapa.bin.gz").exists()).unwrap_or_else(|| "assets".into())
}

fn numeros<const N: usize>(s: &str) -> Option<[f64; N]> {
    let v: Vec<f64> = s.split(',').filter_map(|t| t.trim().parse::<f64>().ok().filter(|x| x.is_finite())).collect();
    v.try_into().ok()
}

fn vista_arg(s: &str) -> Result<Cam, String> {
    let [lat, lon, g] = numeros::<3>(s).ok_or_else(|| format!("vista no válida «{s}»: usa lat,lon,grados"))?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) || !(0.5..=360.0).contains(&g) {
        return Err(format!("vista fuera de rango: {s}"));
    }
    Ok(desde_grados(lat, lon, g))
}

/// Minutos desde la época Unix (en UTC) y milisegundos que faltan para el siguiente minuto.
fn minutos_utc() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| (d.as_secs() / 60) as i64)
}

fn ms_al_minuto() -> i32 {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    (60_000 - ms % 60_000 + 30) as i32 // un poco después del cambio, por si el reloj se adelanta
}

struct Args {
    dir: Option<PathBuf>,
    duracion: Option<f64>,
    semilla: Option<u64>,
    hablar: bool,
    captura: Option<String>,
    serie: Option<String>,
    medir: bool,
    cam: Option<Cam>,
    de: Option<Cam>,
    n: Option<usize>,
    res: (i32, i32),
    letras: bool,
    hora: Option<i64>,
}

fn args() -> Result<Args, String> {
    let uso = "uso: fondo-mapa [-d assets] [-t milisegundos] [-s semilla] [-v]  |  --captura f.ppm  |  --serie prefijo  |  --medir";
    let mut a = Args { dir: None, duracion: None, semilla: None, hablar: false, captura: None, serie: None, medir: false, cam: None, de: None, n: None, res: (1600, 900), letras: true, hora: None };
    let mut it = std::env::args().skip(1);
    while let Some(o) = it.next() {
        let mut val = || it.next().ok_or_else(|| uso.to_string());
        match o.as_str() {
            "-d" => a.dir = Some(PathBuf::from(val()?)),
            "-t" => a.duracion = Some(val()?.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or(uso)?),
            "-s" => a.semilla = Some(val()?.parse().map_err(|_| uso.to_string())?),
            "-v" => a.hablar = true,
            "--captura" => a.captura = Some(val()?),
            "--serie" => a.serie = Some(val()?),
            "--medir" => a.medir = true,
            "-c" | "--a" => a.cam = Some(vista_arg(&val()?)?),
            "--de" => a.de = Some(vista_arg(&val()?)?),
            "-n" => a.n = Some(val()?.parse().map_err(|_| uso.to_string())?),
            "--sin-letras" => a.letras = false,
            "--hora" => {
                // hora UTC que enseña el reloj en las capturas (HH:MM)
                let v = val()?;
                let (h, m) = v.split_once(':').ok_or(uso)?;
                let (h, m) = (h.parse::<i64>().map_err(|_| uso)?, m.parse::<i64>().map_err(|_| uso)?);
                if !(0..24).contains(&h) || !(0..60).contains(&m) {
                    return Err("--hora: HH:MM entre 00:00 y 23:59".into());
                }
                a.hora = Some(h * 60 + m);
            }
            "-r" => {
                let v = val()?;
                let (w, h) = v.split_once('x').ok_or(uso)?;
                let (w, h) = (w.parse::<i32>().map_err(|_| uso)?, h.parse::<i32>().map_err(|_| uso)?);
                if !(64..=8192).contains(&w) || !(64..=8192).contains(&h) {
                    return Err("tamaño fuera de rango (64 a 8192)".into());
                }
                a.res = (w, h);
            }
            _ => return Err(uso.into()),
        }
    }
    Ok(a)
}

struct Cargado {
    mapa: datos::Mapa,
    aj: Ajustes,
    relieve: datos::Imagen,
    letras: datos::Imagen,
}

fn cargar(dir: &std::path::Path, duracion: Option<f64>) -> Result<Cargado, String> {
    let mut aj = datos::ajustes(dir)?;
    if let Some(t) = duracion {
        aj.duracion = t.max(16.0);
    }
    let mapa = datos::mapa(dir)?;
    let relieve = datos::imagen(&dir.join("relieve.pgm.gz"))?;
    let letras = datos::imagen(&dir.join("letras.pgm.gz"))?;
    if letras.w != mapa.atlas_w || letras.h != 2 * mapa.atlas_h {
        return Err("el atlas de letras no coincide con mapa.bin.gz: vuelve a ejecutar herramientas/generar.py".into());
    }
    Ok(Cargado { mapa, aj, relieve, letras })
}

/// Una pantalla (monitor) con su propia vista y su propio vuelo.
struct Pantalla {
    win: Window,
    m: Monitor,
    cam: Cam,
    vuelo: Option<Vuelo>,
    col: Colocadas,
    recientes: Vec<Cam>,
    t_ini: Instant, // cuándo empezó el último vuelo
    t_fin: Instant, // cuándo terminó
    alfa0: f32,     // opacidad de las letras al empezar el vuelo
    alfa: f32,      // opacidad actual
    dibujada: f32,  // opacidad con que se dibujó por última vez (< 0: nunca)
    cuadros: u32,   // cuadros dibujados en el vuelo en curso
}

impl Pantalla {
    fn dim(&self) -> (f64, f64) {
        (self.m.w as f64, self.m.h as f64)
    }

    fn nueva(win: Window, m: Monitor, c: &Cargado, az: &mut Azar, ahora: Instant) -> Pantalla {
        let (vw, vh) = (m.w as f64, m.h as f64);
        let cam = destino(az, &c.mapa, &c.aj, vw, vh, &[]);
        let col = letras::colocar(&c.mapa, cam, vw, vh, &c.aj);
        Pantalla { win, m, cam, vuelo: None, col, recientes: vec![cam], t_ini: ahora, t_fin: ahora, alfa0: 1.0, alfa: 0.0, dibujada: -1.0, cuadros: 0 }
    }

    /// Empieza un vuelo a un lugar nuevo al azar desde donde esté la vista ahora.
    fn volar(&mut self, c: &Cargado, az: &mut Azar, ahora: Instant) {
        let (vw, vh) = self.dim();
        let d = destino(az, &c.mapa, &c.aj, vw, vh, &self.recientes);
        self.recientes.push(d);
        if self.recientes.len() > 6 {
            self.recientes.remove(0);
        }
        self.vuelo = Some(Vuelo::nuevo(self.cam, d, c.aj.duracion, c.aj.curva, ahora));
        self.t_ini = ahora;
        self.alfa0 = self.alfa;
        self.cuadros = 0;
    }

    /// Avanza hasta `ahora`. Devuelve true mientras haga falta seguir dibujando cuadros.
    fn paso(&mut self, c: &Cargado, ahora: Instant, hablar: bool) -> bool {
        let (vw, vh) = self.dim();
        let ms = |t: Instant| ahora.saturating_duration_since(t).as_secs_f64() * 1000.0;
        if let Some(v) = &self.vuelo {
            let (cam, fin) = v.en(ahora);
            self.cam = limitar(cam, vw, vh);
            self.cuadros += 1;
            if fin {
                if hablar {
                    eprintln!("vuelo a {:.1}° de ancho: {} cuadros en {:.0} ms", self.cam.w / datos::GRADO, self.cuadros, ms(self.t_ini));
                }
                self.vuelo = None;
                self.t_fin = ahora;
                self.col = letras::colocar(&c.mapa, self.cam, vw, vh, &c.aj);
            }
        }
        let suave = |k: f64| { let k = k.clamp(0.0, 1.0); k * k * (3.0 - 2.0 * k) };
        self.alfa = if self.vuelo.is_some() {
            self.alfa0 * (1.0 - suave(ms(self.t_ini) / FUNDIDO_SALIDA_MS)) as f32
        } else {
            suave((ms(self.t_fin) - FUNDIDO_ESPERA_MS) / FUNDIDO_ENTRADA_MS) as f32
        };
        self.vuelo.is_some() || self.alfa < 1.0
    }
}

struct Motor {
    x: X,
    esc: Escena,
    c: Cargado,
    pantallas: Vec<Pantalla>,
    bufs: Bufs,
}

impl Motor {
    fn dibujar(&mut self, forzar: bool) {
        for p in &mut self.pantallas {
            if !forzar && p.vuelo.is_none() && (p.alfa - p.dibujada).abs() < 1e-4 {
                continue;
            }
            let (vw, vh) = p.dim();
            let v = Vista { cam: p.cam, vw, vh, col: Some(&p.col), alfa: p.alfa, redondear: p.vuelo.is_none(), min_utc: if self.c.aj.reloj { Some(minutos_utc()) } else { None } };
            // SAFETY: contexto y ventana válidos.
            unsafe {
                glXMakeCurrent(self.x.dpy, p.win, self.x.ctx);
                mapa::dibujar(&self.esc, &self.c.mapa, &self.c.aj, &v, &mut self.bufs);
                glXSwapBuffers(self.x.dpy, p.win);
            }
            p.dibujada = p.alfa;
        }
    }

    fn crear_pantallas(&mut self, az: &mut Azar) {
        let ahora = Instant::now();
        self.pantallas = self.x.ventanas.iter().map(|&(w, m)| Pantalla::nueva(w, m, &self.c, az, ahora)).collect();
    }
}

fn ejecutar() -> Result<(), String> {
    let a = args()?;
    let dir = a.dir.clone().unwrap_or_else(carpeta_datos);
    let c = cargar(&dir, a.duracion)?;
    if a.captura.is_some() || a.serie.is_some() || a.medir {
        return sin_ventana(&a, c);
    }

    // SAFETY: inicialización estándar de Xlib y GLX, comprobando cada puntero.
    let (mut x, muestras) = unsafe {
        let dpy = XOpenDisplay(std::ptr::null());
        if dpy.is_null() {
            return Err("no hay sesión X11".into());
        }
        let root = XDefaultRootWindow(dpy);
        let (visual, muestras) = elegir_visual(dpy, c.aj.suavizado);
        if visual.is_null() {
            return Err("no hay OpenGL con plantilla (stencil)".into());
        }
        if a.hablar {
            eprintln!("suavizado: {muestras} muestras");
        }
        let mapa = XCreateColormap(dpy, root, (*visual).visual, 0);
        let ctx = glXCreateContext(dpy, visual, null_mut(), 1);
        if ctx.is_null() {
            return Err("no se pudo crear el contexto OpenGL".into());
        }
        (X { dpy, root, visual, mapa, ctx, ventanas: Vec::new() }, muestras)
    };
    // una sola instancia por pantalla: la selección se libera sola al morir el proceso
    let unica = x.atomo("_FONDO_MAPA_S0");
    // SAFETY: con el servidor tomado, consultar y reclamar es indivisible.
    let ocupada = unsafe {
        XGrabServer(x.dpy);
        let ocupada = XGetSelectionOwner(x.dpy, unica) != 0;
        if !ocupada {
            x.crear_ventanas();
            XSetSelectionOwner(x.dpy, unica, x.ventanas[0].0, 0);
        }
        XUngrabServer(x.dpy);
        XSync(x.dpy, 0);
        ocupada
    };
    if ocupada {
        return Err("ya está en marcha".into());
    }

    let mut c = c;
    let rel = datos::Imagen { w: c.relieve.w, h: c.relieve.h, pix: std::mem::take(&mut c.relieve.pix) };
    let mut esc = mapa::crear_escena(rel, &c.letras, &c.mapa)?;
    esc.muestras = muestras;
    let semilla = a.semilla.unwrap_or_else(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) ^ std::process::id() as u64
    });
    let mut az = Azar::nuevo(semilla);
    let mut mo = Motor { x, esc, c, pantallas: Vec::new(), bufs: Bufs::default() };
    mo.c.letras.pix = Vec::new(); // ya están en la gráfica
    mo.crear_pantallas(&mut az);
    devolver_memoria();

    let (mut rr, mut rr_err) = (0, 0);
    // SAFETY: registro de eventos y señales.
    unsafe {
        if XRRQueryExtension(mo.x.dpy, &mut rr, &mut rr_err) != 0 {
            XRRSelectInput(mo.x.dpy, mo.x.root, 1 | 2 | 4); // pantalla, CRTC y salidas
        } else {
            rr = -1000;
        }
        XSelectInput(mo.x.dpy, mo.x.root, 1 << 22); // PropertyChange
        signal(2, terminar);
        signal(15, terminar);
    }
    let escritorio = mo.x.atomo("_NET_CURRENT_DESKTOP");
    let clientes = mo.x.atomo("_NET_CLIENT_LIST");
    let volar = mo.x.atomo("_FONDO_MAPA_VOLAR");
    let mut actual = mo.x.propiedad("_NET_CURRENT_DESKTOP", 0);
    let mut sucio = true;
    let mut animando = true; // los primeros cuadros: las letras entran con un fundido
    let reloj = mo.c.aj.horas && mo.c.aj.reloj;
    let mut minuto = minutos_utc();
    let mut remapeada = Instant::now().checked_sub(Duration::from_secs(1)).unwrap_or_else(Instant::now);

    while !SALIR.load(Ordering::SeqCst) {
        // SAFETY: XEvent es una unión; solo se lee la variante que indica `tipo`.
        unsafe {
            // en reposo el proceso duerme hasta que X tenga algo que decir
            if !animando && !sucio && XPending(mo.x.dpy) == 0 {
                let mut p = PollFd { fd: XConnectionNumber(mo.x.dpy), events: 1, revents: 0 };
                // con el reloj de la regla, despierta al empezar cada minuto para cambiar la hora
                poll(&mut p, 1, if reloj { ms_al_minuto() } else { -1 });
            }
            while XPending(mo.x.dpy) > 0 {
                let mut e: XEvent = std::mem::zeroed();
                XNextEvent(mo.x.dpy, &mut e);
                if e.tipo == EXPOSE {
                    sucio = true;
                } else if e.tipo == UNMAP_NOTIFY {
                    // el gestor de ventanas la minimizó (p. ej. «mostrar escritorio»): un fondo no se esconde
                    let w = e.unmap.window;
                    if mo.x.ventanas.iter().any(|v| v.0 == w) && remapeada.elapsed() > Duration::from_millis(300) {
                        remapeada = Instant::now();
                        XMapWindow(mo.x.dpy, w);
                        sucio = true;
                    }
                } else if e.tipo == rr || e.tipo == rr + 1 {
                    XRRUpdateConfiguration(&mut e);
                    if mo.x.monitores() != mo.x.ventanas.iter().map(|v| v.1).collect::<Vec<_>>() {
                        mo.x.crear_ventanas();
                        XSetSelectionOwner(mo.x.dpy, unica, mo.x.ventanas[0].0, 0);
                        mo.crear_pantallas(&mut az);
                    }
                    sucio = true;
                } else if e.tipo == PROPERTY_NOTIFY && e.property.atom == clientes {
                    // si el escritorio se reinicia, volver a quedar por encima de él
                    for &(w, _) in &mo.x.ventanas {
                        XRaiseWindow(mo.x.dpy, w);
                    }
                } else if e.tipo == PROPERTY_NOTIFY && (e.property.atom == escritorio || e.property.atom == volar) {
                    // volar: disparador manual (xprop -root -f _FONDO_MAPA_VOLAR 32c -set _FONDO_MAPA_VOLAR 1)
                    if e.property.atom == escritorio {
                        let nuevo = mo.x.propiedad("_NET_CURRENT_DESKTOP", actual);
                        if nuevo == actual {
                            continue;
                        }
                        actual = nuevo;
                    }
                    let ahora = Instant::now();
                    for p in &mut mo.pantallas {
                        p.volar(&mo.c, &mut az, ahora);
                    }
                }
            }
        }
        if reloj && minutos_utc() != minuto {
            minuto = minutos_utc();
            sucio = true;
        }
        let ahora = Instant::now();
        animando = false;
        for p in &mut mo.pantallas {
            animando |= p.paso(&mo.c, ahora, a.hablar);
        }
        mo.dibujar(sucio);
        if a.hablar && !animando && sucio {
            eprintln!("listo: {} pantalla(s)", mo.pantallas.len());
        }
        sucio = false;
    }
    mapa::liberar_escena(&mo.esc);
    unsafe { XCloseDisplay(mo.x.dpy) };
    Ok(())
}

fn sin_ventana(a: &Args, c: Cargado) -> Result<(), String> {
    let pb = captura::abrir(a.res.0, a.res.1, c.aj.suavizado)?;
    let mut esc = mapa::crear_escena(datos::Imagen { w: c.relieve.w, h: c.relieve.h, pix: c.relieve.pix.clone() }, &c.letras, &c.mapa)?;
    esc.muestras = pb.muestras;
    let t = captura::Trabajo { mapa: &c.mapa, aj: &c.aj, esc: &esc, min_utc: a.hora.unwrap_or(12 * 60) };
    let cam = a.cam.unwrap_or(desde_grados(40.0, 10.0, 60.0));
    if let Some(f) = &a.captura {
        captura::captura(&t, &pb, cam, a.letras, f)?;
    } else if let Some(p) = &a.serie {
        let de = a.de.unwrap_or(desde_grados(20.0, 0.0, 300.0));
        captura::serie(&t, &pb, de, cam, a.n.unwrap_or(30).clamp(2, 600), p)?;
    } else {
        captura::medir(&t, &pb, a.n.unwrap_or(6).clamp(1, 200), a.semilla.unwrap_or(1));
    }
    Ok(())
}

fn devolver_memoria() {
    #[cfg(target_env = "gnu")]
    unsafe {
        malloc_trim(0);
    }
}

fn main() {
    if let Err(e) = ejecutar() {
        eprintln!("fondo-mapa: {e}");
        std::process::exit(1);
    }
}
