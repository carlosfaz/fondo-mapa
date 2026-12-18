//! Etiquetas: qué nombres salen según el zoom, colocación sin solapamientos (el mismo
//! criterio que mapa-mundial, con el ancho real de las letras) y dibujo con el atlas.
use crate::datos::{Ajustes, Etiqueta, Mapa, GRADO};
use crate::ffi::*;
use crate::mapa::{Escena, Vista, TEXTURE_2D};
use crate::vuelo::{escala, nivel, Cam};
use std::collections::HashMap;

pub struct Quad {
    dx: f32, // posición del rectángulo respecto al ancla, en píxeles
    dy: f32,
    w: f32,
    h: f32,
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
}

pub struct Item {
    x: f32, // ancla en unidades del lienzo
    y: f32,
    estilo: u8,
    q0: u32,
    q1: u32,
}

pub struct Punto {
    x: f32,
    y: f32,
    cap: u8,
    r: f32,
}

#[derive(Default)]
pub struct Colocadas {
    items: Vec<Item>,
    quads: Vec<Quad>,
    puntos: Vec<Punto>,
}

struct Col<'a> {
    m: &'a Mapa,
    s: f64,
    x0: f64,
    y0: f64,
    vw: f32,
    vh: f32,
    celdas: HashMap<(i32, i32), Vec<[i32; 4]>>,
    sal: Colocadas,
}

impl<'a> Col<'a> {
    fn libre(&self, b: [i32; 4]) -> bool {
        for gx in (b[0] >> 6)..=(b[2] >> 6) {
            for gy in (b[1] >> 6)..=(b[3] >> 6) {
                if let Some(l) = self.celdas.get(&(gx, gy)) {
                    if l.iter().any(|p| b[0] < p[2] && b[2] > p[0] && b[1] < p[3] && b[3] > p[1]) {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn ocupar(&mut self, b: [i32; 4]) {
        for gx in (b[0] >> 6)..=(b[2] >> 6) {
            for gy in (b[1] >> 6)..=(b[3] >> 6) {
                self.celdas.entry((gx, gy)).or_default().push(b);
            }
        }
    }

    fn texto(&self, e: &Etiqueta) -> String {
        let t = &self.m.nombres[e.texto as usize];
        if self.m.estilos[e.estilo as usize].mayus { t.to_uppercase() } else { t.clone() }
    }

    fn ancho(&self, e: &Etiqueta, t: &str) -> f32 {
        let st = &self.m.estilos[e.estilo as usize];
        let n = t.chars().count() as f32;
        t.chars().map(|c| st.glifos.get(&(c as u32)).map_or(st.px * 0.5, |g| g.av)).sum::<f32>() + (n - 1.0).max(0.0) * st.esp
    }

    /// Añade los rectángulos del texto con el origen del primero en (pen, base) respecto al ancla.
    fn tramo(&mut self, e: &Etiqueta, t: &str, mut pen: f32, base: f32) -> (u32, u32) {
        let st = &self.m.estilos[e.estilo as usize];
        let (aw, ah) = (self.m.atlas_w as f32, self.m.atlas_h as f32);
        let q0 = self.sal.quads.len() as u32;
        for c in t.chars() {
            match st.glifos.get(&(c as u32)) {
                Some(g) => {
                    if g.w > 0 {
                        self.sal.quads.push(Quad {
                            dx: pen + g.dx as f32,
                            dy: base + g.dy as f32,
                            w: g.w as f32,
                            h: g.h as f32,
                            u0: g.u as f32 / aw,
                            v0: g.v as f32 / ah,
                            u1: (g.u + g.w) as f32 / aw,
                            v1: (g.v + g.h) as f32 / ah,
                        });
                    }
                    pen += g.av + st.esp;
                }
                None => pen += st.px * 0.5 + st.esp,
            }
        }
        (q0, self.sal.quads.len() as u32)
    }

    fn ancla(&self, e: &Etiqueta) -> (f32, f32) {
        (((e.x as f64 - self.x0) * self.s) as f32, ((e.y as f64 - self.y0) * self.s) as f32)
    }

    /// Texto centrado sobre el punto; si choca, prueba los desplazamientos verticales `desp` (en alturas de letra).
    fn centrada(&mut self, e: &Etiqueta, desp: &[f32]) {
        let t = self.texto(e);
        let (tw, fs) = (self.ancho(e, &t), self.m.estilos[e.estilo as usize].px);
        let (sx, sy) = self.ancla(e);
        for &d in desp {
            let (cy, a) = (sy + d * fs, fs * 0.62);
            let b = [(sx - tw / 2.0).floor() as i32, (cy - a).floor() as i32, (sx + tw / 2.0).ceil() as i32, (cy + a).ceil() as i32];
            if (b[2] as f32) < -20.0 || b[0] as f32 > self.vw + 20.0 || (b[3] as f32) < -20.0 || b[1] as f32 > self.vh + 20.0 || !self.libre(b) {
                continue;
            }
            self.ocupar(b);
            let (q0, q1) = self.tramo(e, &t, -tw / 2.0, d * fs + fs * 0.33);
            self.sal.items.push(Item { x: e.x, y: e.y, estilo: e.estilo, q0, q1 });
            return;
        }
    }

    /// Ciudad: punto y nombre a su derecha.
    fn ciudad(&mut self, e: &Etiqueta) {
        let t = self.texto(e);
        let (tw, fs) = (self.ancho(e, &t), self.m.estilos[e.estilo as usize].px);
        let (sx, sy) = self.ancla(e);
        let b = [(sx - 4.0).floor() as i32, (sy - fs * 0.62).floor() as i32, (sx + 7.0 + tw).ceil() as i32, (sy + fs * 0.62).ceil() as i32];
        if !self.libre(b) {
            return;
        }
        self.ocupar(b);
        let (q0, q1) = self.tramo(e, &t, 7.0, fs * 0.33);
        self.sal.items.push(Item { x: e.x, y: e.y, estilo: e.estilo, q0, q1 });
        self.sal.puntos.push(Punto { x: e.x, y: e.y, cap: e.k, r: fs * if e.k == 2 { 0.283 } else { 0.229 } });
    }
}

/// Decide qué etiquetas salen para la vista `cam` y dónde van.
pub fn colocar(m: &Mapa, cam: Cam, vw: f64, vh: f64, aj: &Ajustes) -> Colocadas {
    let (s, z) = (escala(cam, vw), nivel(cam, vw) as f32);
    let (x0, y0) = (cam.x - vw / 2.0 / s, cam.y - vh / 2.0 / s);
    let mrg = 40.0 / s;
    let mut c = Col { m, s, x0, y0, vw: vw as f32, vh: vh as f32, celdas: HashMap::new(), sal: Colocadas::default() };
    if aj.horas {
        // la regla de husos manda: los nombres no se ponen encima de sus cifras
        for b in regla(m, cam, vw, vh, false, if aj.reloj { Some(0) } else { None }).cajas {
            c.ocupar(b);
        }
    }
    for e in &m.etiquetas {
        let (ex, ey) = (e.x as f64, e.y as f64);
        if ex <= x0 - mrg || ex >= x0 + vw / s + mrg || ey <= y0 - mrg || ey >= y0 + vh / s + mrg {
            continue;
        }
        match e.tipo {
            0 if e.mn <= z + 0.15 => c.centrada(e, &[0.0, -1.5, 1.5, -3.0, 3.0]),
            1 if e.mn <= z + 0.2 && z <= e.mx + 1.0 => c.centrada(e, &[0.0]),
            2 if e.mn <= z + if e.k == 2 { 1.6 } else { 1.3 } => c.ciudad(e),
            3 if e.mn <= z + 0.2 => c.centrada(e, &[0.0]),
            4 if e.mn <= z + 0.1 => c.centrada(e, &[0.0]),
            5 if e.mn <= z => c.centrada(e, &[0.0]),
            _ => {}
        }
    }
    c.sal
}

/// Dibuja las etiquetas colocadas con el zoom actual (matriz identidad: coordenadas en píxeles).
pub fn dibujar(m: &Mapa, esc: &Escena, col: &Colocadas, v: &Vista, s: f64, grosor: f32) {
    if v.alfa <= 0.003 || (col.items.is_empty() && col.puntos.is_empty()) {
        return;
    }
    let (x0, y0) = (v.cam.x - v.vw / 2.0 / s, v.cam.y - v.vh / 2.0 / s);
    let pos = |x: f32, y: f32| {
        let (px, py) = (((x as f64 - x0) * s) as f32, ((y as f64 - y0) * s) as f32);
        if v.redondear { (px.round(), py.round()) } else { (px, py) }
    };
    let (vw, vh) = (v.vw as f32, v.vh as f32);
    let dentro = |px: f32, py: f32| px > -400.0 && px < vw + 400.0 && py > -200.0 && py < vh + 200.0;
    let a = v.alfa.min(1.0);
    // SAFETY: contexto activo; las texturas pertenecen a él.
    unsafe {
        for p in &col.puntos {
            let (px, py) = pos(p.x, p.y);
            if !dentro(px, py) {
                continue;
            }
            let (relleno, borde) = match p.cap {
                2 => ([215, 25, 28], [58, 10, 10]),
                1 => ([242, 169, 0], [21, 17, 14]),
                _ => ([255, 255, 255], [21, 17, 14]),
            };
            let (r, bw) = (p.r * grosor.max(1.0), 0.4 * p.r * grosor.max(1.0));
            let al = (a * 255.0) as u8;
            disco(px, py, r + bw, [borde[0], borde[1], borde[2], al]);
            disco(px, py, r, [relleno[0], relleno[1], relleno[2], al]);
        }
        glEnable(TEXTURE_2D);
        for pase in 0..2 {
            glBindTexture(TEXTURE_2D, if pase == 0 { esc.halo } else { esc.relleno });
            glBegin(7);
            for it in &col.items {
                let (px, py) = pos(it.x, it.y);
                if !dentro(px, py) {
                    continue;
                }
                let st = &m.estilos[it.estilo as usize];
                let (c, h) = (st.color, st.halo);
                if pase == 0 {
                    glColor4f(1.0, 1.0, 1.0, h as f32 / 255.0 * a);
                } else {
                    glColor4f(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, a);
                }
                for q in &col.quads[it.q0 as usize..it.q1 as usize] {
                    let (mut x, mut y) = (px + q.dx, py + q.dy);
                    if v.redondear {
                        (x, y) = (x.round(), y.round());
                    }
                    for (cx, cy, tu, tv) in [(0.0, 0.0, q.u0, q.v0), (q.w, 0.0, q.u1, q.v0), (q.w, q.h, q.u1, q.v1), (0.0, q.h, q.u0, q.v1)] {
                        glTexCoord2f(tu, tv);
                        glVertex2f(x + cx, y + cy);
                    }
                }
            }
            glEnd();
        }
        glDisable(TEXTURE_2D);
    }
}

/// Hora de pared (HH:MM) en el huso UTC`z` cuando en UTC son `min_utc` minutos desde la época.
pub fn hora_huso(min_utc: i64, z: i32) -> String {
    let t = (min_utc + 60 * z as i64).rem_euclid(1440);
    format!("{:02}:{:02}", t / 60, t % 60)
}

/// Añade al final de `quads` el texto centrado en `cx` con la línea base en `base`.
/// Devuelve sus extremos horizontales, o None (sin añadir nada) si se saldría de la pantalla.
fn poner(m: &Mapa, texto: &str, cx: f32, base: f32, vw: f32, redondear: bool, quads: &mut Vec<Quad>) -> Option<(f32, f32)> {
    let st = &m.estilos[m.estilo_hora];
    let (aw, ah) = (m.atlas_w as f32, m.atlas_h as f32);
    let ancho = texto.chars().map(|c| st.glifos.get(&(c as u32)).map_or(st.px * 0.5, |g| g.av)).sum::<f32>() + (texto.chars().count() as f32 - 1.0) * st.esp;
    if cx - ancho / 2.0 < 0.0 || cx + ancho / 2.0 > vw {
        return None;
    }
    let mut pen = cx - ancho / 2.0;
    if redondear {
        pen = pen.round();
    }
    for c in texto.chars() {
        match st.glifos.get(&(c as u32)) {
            Some(g) => {
                if g.w > 0 {
                    quads.push(Quad {
                        dx: pen + g.dx as f32,
                        dy: base + g.dy as f32,
                        w: g.w as f32,
                        h: g.h as f32,
                        u0: g.u as f32 / aw,
                        v0: g.v as f32 / ah,
                        u1: (g.u + g.w) as f32 / aw,
                        v1: (g.v + g.h) as f32 / ah,
                    });
                }
                pen += g.av + st.esp;
            }
            None => pen += st.px * 0.5 + st.esp,
        }
    }
    Some((cx - ancho / 2.0, cx + ancho / 2.0))
}

/// La regla de husos ya colocada: los rectángulos de sus letras, cuántas etiquetas lleva y el recuadro de
/// cada una (que también reservan los nombres del mapa).
struct Regla {
    quads: Vec<Quad>,
    n: usize,
    cajas: Vec<[i32; 4]>,
}

/// Rectángulos (en píxeles de pantalla) de la regla de husos y cuántas etiquetas lleva: «UTC», «+1»,
/// «−3»... sobre cada meridiano de 15°, en el borde superior de la vista (debajo del panel) y, si se
/// da `min_utc`, la hora de cada huso en una segunda línea.
/// Cada etiqueta lleva un recuadro, así que hace falta más sitio que en mapa-mundial: con los husos a
/// menos de 44 px se quitan los impares y a menos de 22 px, todos; la hora solo cabe con 56 px o más.
fn regla(m: &Mapa, cam: Cam, vw: f64, vh: f64, redondear: bool, min_utc: Option<i64>) -> Regla {
    let (st, s) = (&m.estilos[m.estilo_hora], escala(cam, vw));
    let sp = 15.0 * GRADO * s; // píxeles entre un huso y el siguiente
    let mut r = Regla { quads: Vec::new(), n: 0, cajas: Vec::new() };
    if sp < 22.0 {
        return r;
    }
    let base = (32.0 * (vh / 1080.0).max(1.0)) as f32 + st.px;
    let base_hora = base + st.px * 1.15;
    let x0 = cam.x - vw / 2.0 / s;
    for z in -12..=12i32 {
        if sp < 44.0 && z % 2 != 0 {
            continue;
        }
        let signo = if z < 0 { '−' } else { '+' };
        let texto = match (z, sp >= 70.0) {
            (0, _) => "UTC".to_string(),
            (_, true) => format!("UTC{signo}{}", z.abs()),
            _ => format!("{signo}{}", z.abs()),
        };
        let cx = (((z * 15 + 180) as f64 * GRADO - x0) * s) as f32;
        let Some((mut izq, mut der)) = poner(m, &texto, cx, base, vw as f32, redondear, &mut r.quads) else {
            continue; // cortada por el borde de la pantalla
        };
        let mut fondo = base;
        if let (Some(min), true) = (min_utc, sp >= 56.0) {
            if let Some((i, d)) = poner(m, &hora_huso(min, z), cx, base_hora, vw as f32, redondear, &mut r.quads) {
                (izq, der, fondo) = (izq.min(i), der.max(d), base_hora);
            }
        }
        let (pad_x, pad_y) = (5.0, 4.0);
        r.cajas.push([(izq - pad_x).floor() as i32, (base - st.px * 0.75 - pad_y).floor() as i32, (der + pad_x).ceil() as i32, (fondo + st.px * 0.25 + pad_y).ceil() as i32]);
        r.n += 1;
    }
    r
}

/// Dibuja la regla de husos (siempre visible, también durante los vuelos: se desliza con el mapa).
pub fn dibujar_horas(m: &Mapa, esc: &Escena, v: &Vista) {
    let Regla { quads, cajas, .. } = regla(m, v.cam, v.vw, v.vh, v.redondear, v.min_utc);
    if quads.is_empty() {
        return;
    }
    let k = (v.vh / 1080.0).max(1.0) as f32;
    let st = &m.estilos[m.estilo_hora];
    // SAFETY: contexto activo; las texturas pertenecen a él.
    unsafe {
        glDisable(TEXTURE_2D);
        for c in &cajas {
            recuadro(*c, 5.0 * k, k.max(1.0), [255, 255, 255, 220], [st.color[0], st.color[1], st.color[2], 235]);
        }
        glEnable(TEXTURE_2D);
        for pase in 0..2 {
            glBindTexture(TEXTURE_2D, if pase == 0 { esc.halo } else { esc.relleno });
            if pase == 0 {
                glColor4f(1.0, 1.0, 1.0, st.halo as f32 / 255.0);
            } else {
                glColor4f(st.color[0] as f32 / 255.0, st.color[1] as f32 / 255.0, st.color[2] as f32 / 255.0, 1.0);
            }
            glBegin(7);
            for q in &quads {
                for (cx, cy, tu, tv) in [(0.0, 0.0, q.u0, q.v0), (q.w, 0.0, q.u1, q.v0), (q.w, q.h, q.u1, q.v1), (0.0, q.h, q.u0, q.v1)] {
                    glTexCoord2f(tu, tv);
                    glVertex2f(q.dx + cx, q.dy + cy);
                }
            }
            glEnd();
        }
        glDisable(TEXTURE_2D);
    }
}

/// Rectángulo de esquinas redondeadas (radio `r`) con relleno y un borde de `ancho` píxeles.
unsafe fn recuadro(c: [i32; 4], r: f32, ancho: f32, relleno: [u8; 4], borde: [u8; 4]) {
    let (x0, y0, x1, y1) = (c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32);
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
    let mut pts = Vec::with_capacity(32);
    for (cx, cy, a0) in [(x1 - r, y0 + r, -90.0f32), (x1 - r, y1 - r, 0.0), (x0 + r, y1 - r, 90.0), (x0 + r, y0 + r, 180.0)] {
        for i in 0..=6 {
            let a = (a0 + 15.0 * i as f32).to_radians();
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    glColor4ub(relleno[0], relleno[1], relleno[2], relleno[3]);
    glBegin(9); // polígono convexo
    for p in &pts {
        glVertex2f(p.0, p.1);
    }
    glEnd();
    glLineWidth(ancho);
    glColor4ub(borde[0], borde[1], borde[2], borde[3]);
    glBegin(2); // contorno
    for p in &pts {
        glVertex2f(p.0, p.1);
    }
    glEnd();
}

/// Círculo de radio `r` píxeles con el borde alisado (un anillo de medio píxel que se desvanece).
unsafe fn disco(x: f32, y: f32, r: f32, c: [u8; 4]) {
    const N: usize = 24;
    let (dentro, fuera) = ((r - 0.5).max(0.0), r + 0.5);
    let punto = |i: usize, rad: f32| {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        glVertex2f(x + rad * a.cos(), y + rad * a.sin());
    };
    glColor4ub(c[0], c[1], c[2], c[3]);
    glBegin(6);
    glVertex2f(x, y);
    for i in 0..=N {
        punto(i, dentro);
    }
    glEnd();
    glBegin(5);
    for i in 0..=N {
        glColor4ub(c[0], c[1], c[2], c[3]);
        punto(i, dentro);
        glColor4ub(c[0], c[1], c[2], 0);
        punto(i, fuera);
    }
    glEnd();
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::vuelo::{desde_grados, limitar, Azar};

    fn mapa() -> Mapa {
        crate::datos::mapa(std::path::Path::new("assets")).expect("assets/mapa.bin.gz (ejecuta herramientas/generar.py)")
    }

    fn ajustes() -> Ajustes {
        Ajustes { duracion: 450.0, curva: 4.0, zoom_min: 30.0, zoom_max: 320.0, etiquetas: true, estados: true, relieve: true, lineas: 1.0, suavizado: 0, husos: true, horas: true, reloj: true }
    }

    #[test]
    fn hay_mas_nombres_al_acercarse_y_ninguno_cae_fuera_de_su_tabla() {
        let m = mapa();
        let (vw, vh) = (1280.0, 720.0);
        let lejos = colocar(&m, limitar(desde_grados(20.0, 10.0, 300.0), vw, vh), vw, vh, &ajustes());
        let cerca = colocar(&m, limitar(desde_grados(48.0, 2.0, 12.0), vw, vh), vw, vh, &ajustes());
        assert!(!lejos.items.is_empty() && cerca.items.len() > lejos.items.len() / 2);
        assert!(cerca.puntos.len() > 20, "ciudades a la vista de Francia");
        for c in [&lejos, &cerca] {
            for it in &c.items {
                assert!(it.q1 as usize <= c.quads.len() && it.q0 <= it.q1 && (it.estilo as usize) < m.estilos.len());
            }
        }
    }

    #[test]
    fn los_husos_horarios_estan_en_el_mapa() {
        let m = mapa();
        assert!(m.capas[4].grupos.len() >= 100, "los 119 husos de mapa-mundial");
        assert!(m.estilos[m.estilo_hora].glifos.contains_key(&('−' as u32)) && m.estilos[m.estilo_hora].glifos.contains_key(&('U' as u32)));
    }

    #[test]
    fn la_regla_de_husos_se_adapta_al_zoom() {
        let m = mapa();
        let (vw, vh) = (1280.0, 720.0);
        let Regla { quads: q100, n: n100, .. } = regla(&m, limitar(desde_grados(40.0, 10.0, 100.0), vw, vh), vw, vh, true, None);
        let Regla { quads: q320, n: n320, .. } = regla(&m, limitar(desde_grados(20.0, 0.0, 320.0), vw, vh), vw, vh, true, None);
        assert!((5..=8).contains(&n100), "a 100°: {n100} etiquetas");
        assert!(n320 >= 19, "a 320° caben casi todos los husos: {n320}");
        assert!(q100.len() > 3 * n100 && q320.len() > n320, "cada etiqueta lleva varias letras");
        for q in q100.iter().chain(&q320) {
            assert!(q.dx >= -1.0 && q.dx + q.w <= vw as f32 + 1.0, "dentro de la pantalla");
            assert!(q.dy > 26.0 && q.dy + q.h < 70.0, "bajo el panel, en el borde superior");
        }
        // con los husos casi pegados no se dibuja nada
        assert_eq!(regla(&m, Cam { x: 7200.0, y: 3600.0, w: 14400.0 }, 200.0, 100.0, true, None).n, 0);
        // y con menos de 44 px entre husos solo quedan los pares
        let Regla { quads: _, n: n, .. } = regla(&m, Cam { x: 7200.0, y: 3600.0, w: 14400.0 }, 640.0, 360.0, true, None);
        assert!((10..=14).contains(&n), "solo los pares: {n}");
    }

    #[test]
    fn los_recuadros_de_la_regla_no_se_pisan_y_quedan_bajo_el_panel() {
        let m = mapa();
        // 100° y 320° a 1280 px, un huso cada 192 y 60 px; 640 px con el mundo entero: 26 px (solo pares)
        for (cam, vw, vh) in [
            (limitar(desde_grados(40.0, 10.0, 100.0), 1280.0, 720.0), 1280.0, 720.0),
            (limitar(desde_grados(20.0, 0.0, 320.0), 1280.0, 720.0), 1280.0, 720.0),
            (Cam { x: 7200.0, y: 3600.0, w: 14400.0 }, 640.0, 360.0),
            (limitar(desde_grados(30.0, 20.0, 200.0), 1920.0, 1080.0), 1920.0, 1080.0),
        ] {
            for reloj in [None, Some(0)] {
                let mut cajas = regla(&m, cam, vw, vh, false, reloj).cajas;
                assert!(!cajas.is_empty());
                cajas.sort_by_key(|c| c[0]);
                for c in &cajas {
                    assert!(c[0] >= 0 && c[2] <= vw as i32 + 1, "dentro de la pantalla: {c:?}");
                    assert!(c[1] >= 26 && c[3] < 110, "bajo el panel y sin bajar demasiado: {c:?}");
                }
                for par in cajas.windows(2) {
                    assert!(par[0][2] <= par[1][0], "recuadros que se pisan: {:?} y {:?} (vw {vw})", par[0], par[1]);
                }
            }
        }
    }

    #[test]
    fn la_hora_de_cada_huso_se_calcula_con_vuelta_al_dia() {
        let ahora = 14 * 60 + 5; // 14:05 UTC
        assert_eq!(hora_huso(ahora, 0), "14:05");
        assert_eq!(hora_huso(ahora, 10), "00:05");
        assert_eq!(hora_huso(ahora, 12), "02:05");
        assert_eq!(hora_huso(ahora, -5), "09:05");
        assert_eq!(hora_huso(ahora, -12), "02:05");
        assert_eq!(hora_huso(5, -8), "16:05", "00:05 UTC menos 8 h: la tarde del día anterior");
        assert_eq!(hora_huso(-1, 0), "23:59", "también con minutos negativos");
        assert_eq!(hora_huso(24 * 60 * 20_000 + 59, 1), "01:59", "cualquier día");
    }

    #[test]
    fn el_reloj_solo_aparece_si_caben_las_horas() {
        let m = mapa();
        let (vw, vh) = (1280.0, 720.0);
        let ancho = limitar(desde_grados(20.0, 0.0, 320.0), vw, vh); // 60 px entre husos
        let Regla { quads: sin, n: n1, .. } = regla(&m, ancho, vw, vh, true, None);
        let Regla { quads: con, n: n2, .. } = regla(&m, ancho, vw, vh, true, Some(12 * 60));
        assert_eq!(n1, n2);
        assert!(con.len() > sin.len() + 3 * n2, "cada huso suma sus cifras: {} frente a {}", con.len(), sin.len());
        for q in &con {
            assert!(q.dx >= -1.0 && q.dx + q.w <= vw as f32 + 1.0 && q.dy > 26.0 && q.dy + q.h < 100.0);
        }
        // con los husos más juntos que 56 px no cabe y no se dibuja
        let c = Cam { x: 7200.0, y: 3600.0, w: 14400.0 };
        assert_eq!(regla(&m, c, 1100.0, 600.0, true, Some(0)).quads.len(), regla(&m, c, 1100.0, 600.0, true, None).quads.len());
        // el reloj cambia al cambiar el minuto (las cifras llevan otros rectángulos)
        let Regla { quads: a, n: _, .. } = regla(&m, ancho, vw, vh, true, Some(12 * 60));
        let Regla { quads: b, n: _, .. } = regla(&m, ancho, vw, vh, true, Some(12 * 60 + 1));
        assert_eq!(a.len(), b.len());
        assert!(a.iter().zip(&b).any(|(x, y)| x.u0 != y.u0), "otra cifra, otro glifo");
    }

    #[test]
    fn los_nombres_no_se_ponen_encima_de_la_regla_de_husos() {
        let m = mapa();
        let (vw, vh) = (1280.0, 720.0);
        for (lat, lon, ancho) in [(48.0, 10.0, 90.0), (64.0, 25.0, 80.0), (20.0, 0.0, 320.0), (35.0, 100.0, 100.0)] {
            let cam = limitar(desde_grados(lat, lon, ancho), vw, vh);
            let cajas = regla(&m, cam, vw, vh, false, Some(0)).cajas;
            assert!(!cajas.is_empty());
            let (s, col) = (escala(cam, vw), colocar(&m, cam, vw, vh, &ajustes()));
            let (x0, y0) = (cam.x - vw / 2.0 / s, cam.y - vh / 2.0 / s);
            assert!(!col.items.is_empty());
            for it in &col.items {
                let (ax, ay) = (((it.x as f64 - x0) * s) as f32, ((it.y as f64 - y0) * s) as f32);
                let qs = &col.quads[it.q0 as usize..it.q1 as usize];
                let (l, r) = (qs.iter().map(|q| ax + q.dx).fold(f32::MAX, f32::min), qs.iter().map(|q| ax + q.dx + q.w).fold(f32::MIN, f32::max));
                let (a, b) = (qs.iter().map(|q| ay + q.dy).fold(f32::MAX, f32::min), qs.iter().map(|q| ay + q.dy + q.h).fold(f32::MIN, f32::max));
                for c in &cajas {
                    // un par de píxeles de tolerancia: las cajas de colocación son algo más justas que las letras con halo
                    let choca = l < c[2] as f32 - 3.0 && r > c[0] as f32 + 3.0 && a < c[3] as f32 - 3.0 && b > c[1] as f32 + 3.0;
                    assert!(!choca, "un nombre cae sobre la regla en {lat},{lon},{ancho}");
                }
            }
        }
    }

    #[test]
    fn colocar_no_falla_en_ningun_lugar_ni_tamano() {
        let m = mapa();
        let mut az = Azar::nuevo(11);
        for (vw, vh) in [(1280.0, 720.0), (3840.0, 2160.0), (800.0, 600.0), (1080.0, 1920.0)] {
            for _ in 0..60 {
                let c = limitar(desde_grados(az.entre(-85.0, 85.0), az.entre(-180.0, 180.0), az.entre(8.0, 360.0)), vw, vh);
                let col = colocar(&m, c, vw, vh, &ajustes());
                assert!(col.items.len() < 4000);
            }
        }
    }
}
