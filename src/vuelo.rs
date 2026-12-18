//! Cámara, vuelos suaves entre dos vistas (van Wijk y Nuij, «Smooth and efficient zooming
//! and panning») y elección de destinos aleatorios.
use crate::datos::{Ajustes, Mapa, GRADO, H, W};
use std::time::Instant;

/// Vista: centro en unidades del lienzo y ancho visible en unidades (el alto sale de la pantalla).
#[derive(Clone, Copy, Debug)]
pub struct Cam {
    pub x: f64,
    pub y: f64,
    pub w: f64,
}

/// Píxeles por unidad del lienzo con que se ve `cam` en una pantalla de ancho `vw`.
pub fn escala(cam: Cam, vw: f64) -> f64 {
    vw / cam.w
}

/// Nivel de zoom «de mapa web» (el mismo que usa mapa-mundial para decidir qué etiquetas salen).
pub fn nivel(cam: Cam, vw: f64) -> f64 {
    (escala(cam, vw) * W / 256.0).log2()
}

/// Zoom máximo permitido (nivel de mapa web): ~10° de ancho a 1280 px. Los datos llegarían a 8,5,
/// pero un fondo de escritorio tan cerca se ve borroso y marea; se dejó en la mitad de aumento.
pub const NIVEL_MAX: f64 = 7.5;

/// Ancho más cercano permitido (el de `NIVEL_MAX`).
pub fn ancho_min(vw: f64) -> f64 {
    vw / (256.0 * 2f64.powf(NIVEL_MAX) / W)
}

/// Ancho más lejano permitido: el mapa llena la pantalla sin dejar bordes vacíos.
pub fn ancho_max(vw: f64, vh: f64) -> f64 {
    W.min(H * vw / vh)
}

/// Ajusta la vista para que quede dentro de lo permitido y dentro del mapa.
pub fn limitar(c: Cam, vw: f64, vh: f64) -> Cam {
    let w = c.w.clamp(ancho_min(vw), ancho_max(vw, vh).max(ancho_min(vw)));
    let h = w * vh / vw;
    let acotar = |v: f64, mitad: f64, total: f64| if 2.0 * mitad >= total { total / 2.0 } else { v.clamp(mitad, total - mitad) };
    Cam { x: acotar(c.x, w / 2.0, W), y: acotar(c.y, h / 2.0, H), w }
}

pub fn desde_grados(lat: f64, lon: f64, ancho_grados: f64) -> Cam {
    Cam { x: (lon + 180.0) * GRADO, y: (90.0 - lat) * GRADO, w: ancho_grados * GRADO }
}

pub struct Vuelo {
    de: Cam,
    a: Cam,
    t0: Instant,
    dur: f64, // ms
    curva: f64,
    // parámetros de la curva
    d: f64,
    s_total: f64,
    r0: f64,
}

const RHO: f64 = std::f64::consts::SQRT_2;

/// La misma frenada que fondo-giro: sale a toda velocidad y va frenando hasta llegar (`curva` = 4).
fn frenada(k: f64, curva: f64) -> f64 {
    1.0 - (1.0 - k).powf(curva)
}

impl Vuelo {
    pub fn nuevo(de: Cam, a: Cam, dur_ms: f64, curva: f64, t0: Instant) -> Vuelo {
        let (dx, dy) = (a.x - de.x, a.y - de.y);
        let d = dx.hypot(dy);
        let (w0, w1) = (de.w, a.w);
        let (rho2, rho4) = (RHO * RHO, RHO.powi(4));
        let (s_total, r0) = if d < 1e-6 * w0.max(w1) {
            ((w1 / w0).ln().abs() / RHO, 0.0) // solo cambia el zoom
        } else {
            let b0 = (w1 * w1 - w0 * w0 + rho4 * d * d) / (2.0 * w0 * rho2 * d);
            let b1 = (w1 * w1 - w0 * w0 - rho4 * d * d) / (2.0 * w1 * rho2 * d);
            let (r0, r1) = (-b0.asinh(), -b1.asinh()); // = ln(-b + sqrt(b² + 1)), estable con b grande
            ((r1 - r0) / RHO, r0)
        };
        Vuelo { de, a, t0, dur: dur_ms, curva, d, s_total, r0 } // todos los vuelos duran lo mismo, como en fondo-giro
    }

    pub fn duracion(&self) -> f64 {
        self.dur
    }

    /// Vista en el instante `ahora` y si el vuelo ya terminó.
    pub fn en(&self, ahora: Instant) -> (Cam, bool) {
        let ms = ahora.saturating_duration_since(self.t0).as_secs_f64() * 1000.0;
        let k = (ms / self.dur).clamp(0.0, 1.0);
        if k >= 1.0 {
            return (self.a, true);
        }
        let s = self.s_total * frenada(k, self.curva);
        let (w, u) = if self.d < 1e-6 * self.de.w.max(self.a.w) {
            (self.de.w * (self.a.w / self.de.w).powf(s / self.s_total.max(1e-12)), 0.0)
        } else {
            let (rho2, r0) = (RHO * RHO, self.r0);
            let q = RHO * s + r0;
            let w = self.de.w * r0.cosh() / q.cosh();
            let u = self.de.w / rho2 * r0.cosh() * q.tanh() - self.de.w / rho2 * r0.sinh();
            (w, u / self.d)
        };
        (Cam { x: self.de.x + (self.a.x - self.de.x) * u, y: self.de.y + (self.a.y - self.de.y) * u, w }, false)
    }
}

/// Generador pseudoaleatorio xorshift64* (sin dependencias).
pub struct Azar(u64);

impl Azar {
    pub fn nuevo(semilla: u64) -> Azar {
        Azar(semilla.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn siguiente(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn f64(&mut self) -> f64 {
        (self.siguiente() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.f64()
    }
}

/// Fracción mínima de tierra que debe tener una vista de `grados` de ancho: las muy amplias
/// abarcan mucho mar (la Tierra entera tiene ~30 % de tierra), así que se les pide menos.
pub fn umbral_tierra(grados: f64) -> f64 {
    0.3 - 0.18 * ((grados - 80.0) / 240.0).clamp(0.0, 1.0)
}

/// Elige una vista al azar: algo de tierra a la vista, lejos de los polos y de lo visto hace poco.
pub fn destino(az: &mut Azar, m: &Mapa, aj: &Ajustes, vw: f64, vh: f64, recientes: &[Cam]) -> Cam {
    let (wmin, wmax) = (ancho_min(vw), ancho_max(vw, vh));
    let (gmin, gmax) = ((aj.zoom_min * GRADO).max(wmin), (aj.zoom_max * GRADO).min(wmax).max(wmin));
    let mut mejor: Option<(f64, Cam)> = None;
    for _ in 0..400 {
        let w = (az.entre(gmin.ln(), gmax.max(gmin * 1.0001).ln())).exp();
        let h = w * vh / vw;
        let c = limitar(Cam { x: az.entre(0.0, W), y: az.entre(0.0, H), w }, vw, vh);
        let lat = 90.0 - c.y / GRADO;
        if !(-62.0..=78.0).contains(&lat) {
            continue;
        }
        let tierra = m.tierra.tierra(c.x - w / 2.0, c.y - h / 2.0, c.x + w / 2.0, c.y + h / 2.0);
        // "repetido": junto al destino anterior (con el ancho mayor de los dos) o encima de uno de
        // los otros recientes (con el menor: una vista amplia que contiene un lugar visto no lo repite)
        let cerca = recientes.iter().rev().enumerate().any(|(i, r)| {
            let lim = 0.6 * if i == 0 { w.max(r.w) } else { w.min(r.w) };
            (r.x - c.x).hypot(r.y - c.y) < lim
        });
        let puntos = tierra - if cerca { 1.0 } else { 0.0 };
        if mejor.map_or(true, |(p, _)| puntos > p) {
            mejor = Some((puntos, c));
        }
        if tierra >= umbral_tierra(w / GRADO) && !cerca {
            return c;
        }
    }
    mejor.map(|(_, c)| c).unwrap_or(limitar(Cam { x: W / 2.0, y: H / 2.0, w: gmax }, vw, vh))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::time::Duration;

    fn en(v: &Vuelo, t0: Instant, ms: f64) -> Cam {
        v.en(t0 + Duration::from_secs_f64(ms / 1000.0)).0
    }

    fn mapa() -> Mapa {
        crate::datos::mapa(std::path::Path::new("assets")).expect("assets/mapa.bin.gz (ejecuta herramientas/generar.py)")
    }

    #[test]
    fn el_vuelo_empieza_y_termina_donde_debe() {
        let t0 = Instant::now();
        let (de, a) = (desde_grados(40.0, -3.0, 20.0), desde_grados(35.0, 135.0, 15.0));
        let v = Vuelo::nuevo(de, a, 450.0, 4.0, t0);
        let (c0, c1) = (en(&v, t0, 0.0), v.en(t0 + Duration::from_secs(60)));
        assert!((c0.x - de.x).abs() < 1e-6 && (c0.y - de.y).abs() < 1e-6 && (c0.w - de.w).abs() < 1e-6);
        assert!(c1.1 && c1.0.x == a.x && c1.0.y == a.y && c1.0.w == a.w);
    }

    #[test]
    fn el_vuelo_es_continuo_sin_saltos() {
        let t0 = Instant::now();
        for (de, a) in [
            (desde_grados(40.0, -3.0, 20.0), desde_grados(35.0, 135.0, 20.0)),
            (desde_grados(0.0, 0.0, 10.0), desde_grados(0.5, 0.5, 60.0)),
            (desde_grados(10.0, 10.0, 30.0), desde_grados(10.0, 10.0, 12.0)), // solo zoom
            (desde_grados(10.0, 10.0, 30.0), desde_grados(10.0, 10.0, 30.0)), // no se mueve
        ] {
            let v = Vuelo::nuevo(de, a, 450.0, 4.0, t0);
            let mut ant = en(&v, t0, 0.0);
            for i in 1..=900 {
                let c = en(&v, t0, v.duracion() * i as f64 / 900.0);
                assert!(c.x.is_finite() && c.y.is_finite() && c.w.is_finite() && c.w > 0.0);
                // entre cuadros, la vista cambia poco respecto a su propio tamaño
                assert!((c.x - ant.x).abs() < 0.1 * ant.w && (c.y - ant.y).abs() < 0.1 * ant.w, "salto de posición");
                assert!((c.w / ant.w).ln().abs() < 0.1, "salto de zoom");
                ant = c;
            }
        }
    }

    #[test]
    fn los_vuelos_largos_se_alejan_y_los_cortos_no() {
        let t0 = Instant::now();
        let largo = Vuelo::nuevo(desde_grados(40.0, -3.0, 20.0), desde_grados(35.0, 135.0, 20.0), 450.0, 4.0, t0);
        let max = (0..=100).map(|i| en(&largo, t0, largo.duracion() * i as f64 / 100.0).w).fold(0.0, f64::max);
        assert!(max > 3.0 * 20.0 * GRADO, "un vuelo largo debe alejarse para ganar perspectiva");
        let corto = Vuelo::nuevo(desde_grados(40.0, -3.0, 20.0), desde_grados(40.5, -2.5, 20.0), 450.0, 4.0, t0);
        let max = (0..=100).map(|i| en(&corto, t0, corto.duracion() * i as f64 / 100.0).w).fold(0.0, f64::max);
        assert!(max < 1.5 * 20.0 * GRADO);
        assert!(largo.duracion() == 450.0 && corto.duracion() == 450.0, "todos los vuelos duran lo mismo, como en fondo-giro");
    }

    #[test]
    fn el_zoom_maximo_es_de_unos_10_grados_a_1280_px() {
        let g = ancho_min(1280.0) / GRADO;
        assert!((9.5..10.5).contains(&g), "{g}");
        // a pantallas más anchas, el mismo aumento (mismos píxeles por grado)
        assert!((ancho_min(2560.0) / ancho_min(1280.0) - 2.0).abs() < 1e-9);
        let c = limitar(desde_grados(35.0, 135.0, 1.0), 1280.0, 720.0);
        assert!((c.w / GRADO - g).abs() < 1e-9, "nada se acerca más que el tope");
    }

    #[test]
    fn limitar_deja_la_vista_dentro_del_mapa() {
        let mut az = Azar::nuevo(7);
        for (vw, vh) in [(1280.0, 720.0), (1920.0, 1080.0), (3440.0, 1440.0), (1080.0, 1920.0), (640.0, 480.0)] {
            for _ in 0..2000 {
                let c = limitar(Cam { x: az.entre(-5000.0, 20000.0), y: az.entre(-5000.0, 12000.0), w: az.entre(1.0, 40000.0) }, vw, vh);
                let h = c.w * vh / vw;
                assert!(c.w >= ancho_min(vw) - 1e-9 && c.w <= ancho_max(vw, vh).max(ancho_min(vw)) + 1e-9);
                assert!(c.x - c.w / 2.0 >= -1e-6 && c.x + c.w / 2.0 <= W + 1e-6 && c.y - h / 2.0 >= -1e-6 && c.y + h / 2.0 <= H + 1e-6);
                let d = limitar(c, vw, vh);
                assert!((d.x - c.x).abs() < 1e-6 && (d.y - c.y).abs() < 1e-6 && (d.w - c.w).abs() < 1e-6, "limitar debe ser idempotente");
            }
        }
    }

    #[test]
    fn los_destinos_son_validos_y_con_tierra() {
        let (m, aj) = (mapa(), Ajustes { duracion: 450.0, curva: 4.0, zoom_min: 30.0, zoom_max: 320.0, etiquetas: true, estados: true, relieve: true, lineas: 1.0, suavizado: 0, husos: true, horas: true, reloj: true });
        for (vw, vh) in [(1280.0, 720.0), (1920.0, 1080.0), (3440.0, 1440.0), (1080.0, 1920.0)] {
            let mut az = Azar::nuevo(vw as u64);
            let (mut recientes, mut con_tierra, n) = (Vec::new(), 0, 300);
            for _ in 0..n {
                let c = destino(&mut az, &m, &aj, vw, vh, &recientes);
                assert_eq!(limitar(c, vw, vh).w, c.w, "el destino ya está limitado");
                let lat = 90.0 - c.y / GRADO;
                assert!((-62.5..=78.5).contains(&lat), "lejos de los polos: {lat}");
                let h = c.w * vh / vw;
                con_tierra += (m.tierra.tierra(c.x - c.w / 2.0, c.y - h / 2.0, c.x + c.w / 2.0, c.y + h / 2.0) >= umbral_tierra(c.w / GRADO)) as usize;
                recientes.push(c);
                if recientes.len() > 6 {
                    recientes.remove(0);
                }
            }
            assert!(con_tierra * 100 >= n * 95, "casi todos los destinos deben tener tierra ({con_tierra}/{n})");
        }
    }

    #[test]
    fn los_destinos_respetan_el_rango_de_zoom_y_llegan_a_vistas_amplias() {
        let (m, aj) = (mapa(), Ajustes { duracion: 450.0, curva: 4.0, zoom_min: 30.0, zoom_max: 320.0, etiquetas: true, estados: true, relieve: true, lineas: 1.0, suavizado: 0, husos: true, horas: true, reloj: true });
        let (vw, vh) = (1280.0, 720.0);
        let mut az = Azar::nuevo(21);
        let mut recientes: Vec<Cam> = Vec::new();
        let anchos: Vec<f64> = (0..400)
            .map(|_| {
                let c = destino(&mut az, &m, &aj, vw, vh, &recientes);
                recientes.push(c);
                if recientes.len() > 6 {
                    recientes.remove(0);
                }
                c.w / GRADO
            })
            .collect();
        assert!(anchos.iter().all(|&w| w >= 29.9), "nunca más cerca que zoom_min: {:?}", anchos.iter().cloned().fold(f64::MAX, f64::min));
        assert!(anchos.iter().filter(|&&w| w >= 100.0).count() * 100 >= 400 * 25, "al menos una cuarta parte de vistas amplias (≥ 100°)");
        assert!(anchos.iter().cloned().fold(0.0, f64::max) >= 200.0, "alguna vista de medio mundo o más");
        assert!(anchos.iter().filter(|&&w| w < 50.0).count() * 100 >= 400 * 5, "y de vez en cuando una cercana");
    }

    #[test]
    fn los_destinos_no_se_repiten_seguidos() {
        let (m, aj) = (mapa(), Ajustes { duracion: 450.0, curva: 4.0, zoom_min: 30.0, zoom_max: 320.0, etiquetas: true, estados: true, relieve: true, lineas: 1.0, suavizado: 0, husos: true, horas: true, reloj: true });
        let mut az = Azar::nuevo(3);
        let mut recientes: Vec<Cam> = Vec::new();
        let (mut tras_el_anterior, mut sobre_otros) = (0, 0);
        for _ in 0..400 {
            let c = destino(&mut az, &m, &aj, 1280.0, 720.0, &recientes);
            let d = |r: &Cam| (r.x - c.x).hypot(r.y - c.y);
            tras_el_anterior += recientes.last().map_or(false, |r| d(r) < 0.6 * c.w.max(r.w)) as usize;
            let n = recientes.len();
            sobre_otros += recientes.iter().take(n.saturating_sub(1)).any(|r| d(r) < 0.6 * c.w.min(r.w)) as usize;
            recientes.push(c);
            if recientes.len() > 6 {
                recientes.remove(0);
            }
        }
        assert!(tras_el_anterior < 8, "vistas que se solapan con la anterior: {tras_el_anterior}");
        assert!(sobre_otros < 8, "vistas encima de un lugar visto hace poco: {sobre_otros}");
    }

    #[test]
    fn el_generador_aleatorio_cubre_el_rango() {
        let mut az = Azar::nuevo(1);
        let v: Vec<f64> = (0..10000).map(|_| az.f64()).collect();
        assert!(v.iter().all(|x| (0.0..1.0).contains(x)));
        let media = v.iter().sum::<f64>() / v.len() as f64;
        assert!((media - 0.5).abs() < 0.02);
    }
}
