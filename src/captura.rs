//! Modo sin ventana: dibuja en un pbuffer de GLX (no se ve nada en pantalla) para guardar una
//! imagen, una serie de cuadros de un vuelo o medir cuánto tarda cada cuadro en esta gráfica.
use crate::datos::{Ajustes, Mapa};
use crate::ffi::*;
use crate::letras;
use crate::mapa::{self, Bufs, Escena, Vista};
use crate::vuelo::*;
use std::ffi::{c_uint, c_void, CStr};
use std::io::Write;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

pub struct Pb {
    dpy: *mut Display,
    ctx: GlxContext,
    pb: u64,
    pub w: i32,
    pub h: i32,
    pub muestras: i32,
}

impl Drop for Pb {
    fn drop(&mut self) {
        // SAFETY: recursos creados en `abrir`.
        unsafe {
            glXMakeContextCurrent(self.dpy, 0, 0, null_mut());
            glXDestroyContext(self.dpy, self.ctx);
            glXDestroyPbuffer(self.dpy, self.pb);
            XCloseDisplay(self.dpy);
        }
    }
}

pub fn abrir(w: i32, h: i32, muestras: i32) -> Result<Pb, String> {
    // SAFETY: inicialización estándar de Xlib y GLX, comprobando cada puntero.
    unsafe {
        let dpy = XOpenDisplay(null());
        if dpy.is_null() {
            return Err("no hay sesión X11".into());
        }
        let mut m = muestras;
        let cfg = loop {
            let mut attr = vec![0x8010, 4, 0x8011, 1, 8, 8, 9, 8, 10, 8, 13, 8];
            if m > 0 {
                attr.extend([100000, 1, 100001, m]);
            }
            attr.push(0);
            let mut n = 0;
            let l = glXChooseFBConfig(dpy, XDefaultScreen(dpy), attr.as_ptr(), &mut n);
            if !l.is_null() && n > 0 {
                let c = *l;
                XFree(l.cast());
                break c;
            }
            if m == 0 {
                XCloseDisplay(dpy);
                return Err("no hay un formato OpenGL con pbuffer y plantilla".into());
            }
            m = if m > 2 { m / 2 } else { 0 };
        };
        let pb = glXCreatePbuffer(dpy, cfg, [0x8041, w, 0x8040, h, 0].as_ptr());
        let ctx = glXCreateNewContext(dpy, cfg, 0x8014, null_mut(), 1);
        if pb == 0 || ctx.is_null() || glXMakeContextCurrent(dpy, pb, pb, ctx) == 0 {
            XCloseDisplay(dpy);
            return Err("no se pudo crear el pbuffer".into());
        }
        Ok(Pb { dpy, ctx, pb, w, h, muestras: m })
    }
}

pub fn gpu() -> String {
    // SAFETY: cadena terminada en nulo que devuelve el controlador.
    unsafe {
        let p = glGetString(0x1F01);
        if p.is_null() { "?".into() } else { CStr::from_ptr(p.cast()).to_string_lossy().into_owned() }
    }
}

fn guardar_ppm(ruta: &str, w: i32, h: i32) -> Result<(), String> {
    let mut px = vec![0u8; (w * h * 3) as usize];
    // SAFETY: el búfer mide w*h*3 y la alineación de empaquetado es de 1 byte.
    unsafe {
        glFinish();
        glPixelStorei(0x0D05, 1);
        glReadPixels(0, 0, w, h, 0x1907 as c_uint, 0x1401 as c_uint, px.as_mut_ptr().cast::<c_void>());
    }
    let mut f = std::fs::File::create(ruta).map_err(|e| format!("{ruta}: {e}"))?;
    let fila = (w * 3) as usize;
    f.write_all(format!("P6\n{w} {h}\n255\n").as_bytes()).map_err(|e| e.to_string())?;
    for y in (0..h as usize).rev() {
        f.write_all(&px[y * fila..(y + 1) * fila]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub struct Trabajo<'a> {
    pub mapa: &'a Mapa,
    pub aj: &'a Ajustes,
    pub esc: &'a Escena,
    pub min_utc: i64, // la hora que enseña el reloj de la regla (fija, para que las capturas se repitan)
}

fn una(t: &Trabajo, pb: &Pb, cam: Cam, con_letras: bool, b: &mut Bufs) {
    let (vw, vh) = (pb.w as f64, pb.h as f64);
    let col = letras::colocar(t.mapa, cam, vw, vh, t.aj);
    mapa::dibujar(t.esc, t.mapa, t.aj, &Vista { cam, vw, vh, col: if con_letras { Some(&col) } else { None }, alfa: 1.0, redondear: true, min_utc: if t.aj.reloj { Some(t.min_utc) } else { None } }, b);
}

/// Una imagen de la vista `cam`.
pub fn captura(t: &Trabajo, pb: &Pb, cam: Cam, con_letras: bool, salida: &str) -> Result<(), String> {
    let cam = limitar(cam, pb.w as f64, pb.h as f64);
    una(t, pb, cam, con_letras, &mut Bufs::default());
    guardar_ppm(salida, pb.w, pb.h)
}

/// `n` cuadros de un vuelo de `de` a `a` (sin letras salvo el último), con lo que tardó cada uno.
pub fn serie(t: &Trabajo, pb: &Pb, de: Cam, a: Cam, n: usize, prefijo: &str) -> Result<(), String> {
    let (vw, vh) = (pb.w as f64, pb.h as f64);
    let (de, a) = (limitar(de, vw, vh), limitar(a, vw, vh));
    let t0 = Instant::now();
    let v = Vuelo::nuevo(de, a, t.aj.duracion, t.aj.curva, t0);
    println!("vuelo de {:.0} ms", v.duracion());
    let mut b = Bufs::default();
    for i in 0..n {
        let ms = v.duracion() * i as f64 / (n.max(2) - 1) as f64;
        let (cam, _) = v.en(t0 + Duration::from_secs_f64(ms / 1000.0));
        let cam = limitar(cam, vw, vh);
        let ini = Instant::now();
        una(t, pb, cam, i == n - 1, &mut b);
        let ruta = format!("{prefijo}{i:03}.ppm");
        guardar_ppm(&ruta, pb.w, pb.h)?;
        println!("{ruta}: ancho {:.1}° nivel {:.2}  {:.1} ms", cam.w / 40.0, nivel(cam, vw), ini.elapsed().as_secs_f64() * 1000.0);
    }
    Ok(())
}

/// Vuela entre destinos aleatorios a 60 cuadros por segundo simulados y mide cada cuadro.
pub fn medir(t: &Trabajo, pb: &Pb, vuelos: usize, semilla: u64) {
    let (vw, vh) = (pb.w as f64, pb.h as f64);
    let mut az = Azar::nuevo(semilla);
    let mut cam = destino(&mut az, t.mapa, t.aj, vw, vh, &[]);
    let (mut b, mut todos, mut capas) = (Bufs::default(), Vec::new(), Vec::new());
    for _ in 0..vuelos {
        let a = destino(&mut az, t.mapa, t.aj, vw, vh, &[cam]);
        let t0 = Instant::now();
        let v = Vuelo::nuevo(cam, a, t.aj.duracion, t.aj.curva, t0);
        let mut ms = 0.0;
        while ms <= v.duracion() {
            let (c, _) = v.en(t0 + Duration::from_secs_f64(ms / 1000.0));
            let ini = Instant::now();
            una(t, pb, limitar(c, vw, vh), false, &mut b);
            // SAFETY: espera a que la gráfica termine el cuadro para medirlo de verdad.
            unsafe { glFinish() };
            todos.push(ini.elapsed().as_secs_f64() * 1000.0);
            ms += 1000.0 / 60.0;
        }
        let ini = Instant::now();
        una(t, pb, a, true, &mut b);
        unsafe { glFinish() };
        capas.push(ini.elapsed().as_secs_f64() * 1000.0);
        cam = a;
    }
    let est = |v: &mut Vec<f64>| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = v.len();
        format!("media {:.1} ms · mediana {:.1} · p95 {:.1} · máx {:.1}  ({} cuadros)", v.iter().sum::<f64>() / n as f64, v[n / 2], v[n * 95 / 100], v[n - 1], n)
    };
    println!("{}x{}, {} muestras, {}", pb.w, pb.h, pb.muestras, gpu());
    println!("en vuelo:        {}", est(&mut todos));
    println!("en reposo (+letras): {}", est(&mut capas));
}

