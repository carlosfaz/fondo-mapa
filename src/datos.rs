//! Lee lo que produce herramientas/generar.py (mapa.bin.gz, relieve.pgm.gz, letras.pgm.gz)
//! y los ajustes (fondo-mapa.conf). Todo dato dañado da un error, nunca un aborto.
use crate::ffi::*;
use std::collections::HashMap;
use std::ffi::CString;
use std::path::Path;

pub const W: f64 = 14400.0;
pub const H: f64 = 7200.0;
pub const GRADO: f64 = 40.0; // unidades del lienzo por grado

const MAX_BYTES: usize = 512 << 20;

/// Contenido completo de un .gz.
pub fn leer_gz(ruta: &Path) -> Result<Vec<u8>, String> {
    let c = CString::new(ruta.as_os_str().as_encoded_bytes()).map_err(|_| format!("ruta no válida: {}", ruta.display()))?;
    // SAFETY: cadenas terminadas en nulo; cada lectura se limita al tamaño del búfer.
    unsafe {
        let f = gzopen(c.as_ptr(), b"rb\0".as_ptr().cast());
        if f.is_null() {
            return Err(format!("no se puede abrir {}", ruta.display()));
        }
        let mut sal = Vec::new();
        let mut buf = vec![0u8; 1 << 20];
        let r = loop {
            let n = gzread(f, buf.as_mut_ptr().cast(), buf.len() as u32);
            if n < 0 {
                break Err(format!("archivo dañado: {}", ruta.display()));
            }
            if n == 0 {
                break Ok(());
            }
            sal.extend_from_slice(&buf[..n as usize]);
            if sal.len() > MAX_BYTES {
                break Err(format!("archivo enorme: {}", ruta.display()));
            }
        };
        gzclose(f);
        r.map(|_| sal)
    }
}

pub struct Imagen {
    pub w: usize,
    pub h: usize,
    pub pix: Vec<u8>,
}

/// PGM (P5) comprimido con gzip.
pub fn imagen(ruta: &Path) -> Result<Imagen, String> {
    let mal = || format!("imagen no válida: {}", ruta.display());
    let d = leer_gz(ruta)?;
    let (mut saltos, mut fin) = (0, 0);
    while saltos < 3 {
        if fin >= d.len().min(64) {
            return Err(mal());
        }
        saltos += (d[fin] == b'\n') as u32;
        fin += 1;
    }
    let cab = std::str::from_utf8(&d[..fin]).map_err(|_| mal())?;
    let p: Vec<&str> = cab.split_whitespace().collect();
    let dim = |i: usize| p.get(i).and_then(|v| v.parse::<usize>().ok()).filter(|v| (2..=16384).contains(v)).ok_or_else(mal);
    if p.first() != Some(&"P5") {
        return Err(mal());
    }
    let (w, h) = (dim(1)?, dim(2)?);
    if d.len() - fin < w * h {
        return Err(mal());
    }
    Ok(Imagen { w, h, pix: d[fin..fin + w * h].to_vec() })
}

// ---------------------------------------------------------------- ajustes
#[derive(Clone)]
pub struct Ajustes {
    pub duracion: f64,
    pub curva: f64,
    pub zoom_min: f64,
    pub zoom_max: f64,
    pub etiquetas: bool,
    pub estados: bool,
    pub relieve: bool,
    pub lineas: f64,
    pub suavizado: i32,
    pub husos: bool,
    pub horas: bool,
    pub reloj: bool,
}

pub fn ajustes(dir: &Path) -> Result<Ajustes, String> {
    let mut a = Ajustes { duracion: 450.0, curva: 4.0, zoom_min: 80.0, zoom_max: 100.0, etiquetas: true, estados: true, relieve: true, lineas: 1.0, suavizado: 0, husos: true, horas: true, reloj: true };
    let ruta = dir.join("fondo-mapa.conf");
    let texto = match std::fs::read_to_string(&ruta) {
        Ok(t) => t,
        Err(_) => return Ok(a), // sin archivo: valores por defecto
    };
    for linea in texto.lines() {
        let linea = linea.split('#').next().unwrap_or("");
        let p: Vec<&str> = linea.split_whitespace().collect();
        let n = || p.get(1).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).ok_or_else(|| format!("{}: línea no válida: {linea}", ruta.display()));
        match p.first().copied() {
            Some("duracion") => a.duracion = n()?.clamp(16.0, 60000.0),
            Some("curva") => a.curva = n()?.clamp(0.1, 20.0),
            Some("zoom_min") => a.zoom_min = n()?.clamp(5.0, 360.0),
            Some("zoom_max") => a.zoom_max = n()?.clamp(2.0, 360.0),
            Some("etiquetas") => a.etiquetas = n()? != 0.0,
            Some("estados") => a.estados = n()? != 0.0,
            Some("relieve") => a.relieve = n()? != 0.0,
            Some("lineas") => a.lineas = n()?.clamp(0.3, 6.0),
            Some("suavizado") => a.suavizado = n()?.clamp(0.0, 16.0) as i32,
            Some("husos") => a.husos = n()? != 0.0,
            Some("horas") => a.horas = n()? != 0.0,
            Some("reloj") => a.reloj = n()? != 0.0,
            _ => {}
        }
    }
    if a.zoom_max < a.zoom_min {
        std::mem::swap(&mut a.zoom_max, &mut a.zoom_min);
    }
    Ok(a)
}

// ---------------------------------------------------------------- mapa.bin
pub struct Anillo {
    pub ini: i32,
    pub n: i32,
    pub caja: [f32; 4], // x0, y0, x1, y1
}

pub struct Grupo {
    pub color: [u8; 3],
    pub minz: f32,
    pub anillos: Vec<Anillo>,
    pub caja: [f32; 4],
}

pub struct Capa {
    pub v: Vec<f32>, // x, y, x, y...
    pub grupos: Vec<Grupo>,
}

pub struct Glifo {
    pub u: u16,
    pub v: u16,
    pub w: u16,
    pub h: u16,
    pub dx: i16,
    pub dy: i16,
    pub av: f32,
}

pub struct Estilo {
    pub px: f32,
    pub esp: f32,
    pub mayus: bool,
    pub color: [u8; 3],
    pub halo: u8,
    pub glifos: HashMap<u32, Glifo>,
}

pub struct Etiqueta {
    pub x: f32,
    pub y: f32,
    pub tipo: u8,
    pub estilo: u8,
    pub k: u8,
    pub mn: f32,
    pub mx: f32,
    pub texto: u32,
}

pub struct Mascara {
    pub w: usize,
    pub h: usize,
    pub suma: Vec<u32>, // tabla de sumas acumuladas (w+1)*(h+1): tierra en [0, 255] por celda
}

pub struct Mapa {
    pub capas: [Capa; 5], // países, estados, lagos, ríos, husos horarios
    pub tierra: Mascara,
    pub nombres: Vec<String>,
    pub etiquetas: Vec<Etiqueta>,
    pub estilos: Vec<Estilo>,
    pub estilo_hora: usize, // el estilo de las etiquetas de la regla de husos (UTC, +1...)
    pub atlas_w: usize,
    pub atlas_h: usize,
}

struct Lector<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Lector<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let fin = self.p.checked_add(n).filter(|&f| f <= self.d.len()).ok_or("mapa.bin dañado: termina antes de lo esperado")?;
        let s = &self.d[self.p..fin];
        self.p = fin;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.bytes(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }
    fn i16(&mut self) -> Result<i16, String> {
        Ok(i16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, String> {
        let v = f32::from_le_bytes(self.bytes(4)?.try_into().unwrap());
        if v.is_finite() { Ok(v) } else { Err("mapa.bin dañado: número no válido".into()) }
    }
    /// Cuenta de elementos que cabe en lo que queda (evita reservar memoria por una cuenta falsa).
    fn cuenta(&mut self, tam: usize) -> Result<usize, String> {
        let n = self.u32()? as usize;
        if n.checked_mul(tam).map_or(true, |b| b > self.d.len() - self.p) {
            return Err("mapa.bin dañado: cuenta imposible".into());
        }
        Ok(n)
    }
}

fn capa(l: &mut Lector) -> Result<Capa, String> {
    let nv = l.cuenta(4)?;
    let crudo = l.bytes(nv * 4)?;
    let v: Vec<f32> = crudo.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as f32).collect();
    let ng = l.cuenta(12)?;
    let mut grupos = Vec::with_capacity(ng);
    for _ in 0..ng {
        let color = [l.u8()?, l.u8()?, l.u8()?];
        l.u8()?;
        let minz = l.f32()?;
        let na = l.cuenta(8)?;
        let mut anillos = Vec::with_capacity(na);
        let mut caja_g = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for _ in 0..na {
            let (ini, n) = (l.u32()? as usize, l.u32()? as usize);
            if n == 0 || ini.checked_add(n).map_or(true, |f| f > nv) {
                return Err("mapa.bin dañado: anillo fuera de rango".into());
            }
            let mut c = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for p in v[2 * ini..2 * (ini + n)].chunks_exact(2) {
                (c[0], c[1], c[2], c[3]) = (c[0].min(p[0]), c[1].min(p[1]), c[2].max(p[0]), c[3].max(p[1]));
            }
            (caja_g[0], caja_g[1], caja_g[2], caja_g[3]) = (caja_g[0].min(c[0]), caja_g[1].min(c[1]), caja_g[2].max(c[2]), caja_g[3].max(c[3]));
            anillos.push(Anillo { ini: ini as i32, n: n as i32, caja: c });
        }
        grupos.push(Grupo { color, minz, anillos, caja: caja_g });
    }
    Ok(Capa { v, grupos })
}

pub fn mapa(dir: &Path) -> Result<Mapa, String> {
    let d = leer_gz(&dir.join("mapa.bin.gz"))?;
    let mut l = Lector { d: &d, p: 0 };
    if l.bytes(4)? != b"FMAP" || l.u32()? != 2 {
        return Err("mapa.bin.gz no es de esta versión: vuelve a ejecutar herramientas/generar.py".into());
    }
    let capas = [capa(&mut l)?, capa(&mut l)?, capa(&mut l)?, capa(&mut l)?, capa(&mut l)?];
    let (mw, mh) = (l.u32()? as usize, l.u32()? as usize);
    if mw == 0 || mh == 0 || mw > 4096 || mh > 4096 {
        return Err("mapa.bin dañado: máscara".into());
    }
    let celdas = l.bytes(mw * mh)?;
    let mut suma = vec![0u32; (mw + 1) * (mh + 1)];
    for y in 0..mh {
        let mut fila = 0u32;
        for x in 0..mw {
            fila += celdas[y * mw + x] as u32;
            suma[(y + 1) * (mw + 1) + x + 1] = suma[y * (mw + 1) + x + 1] + fila;
        }
    }
    let nn = l.cuenta(2)?;
    let mut nombres = Vec::with_capacity(nn);
    for _ in 0..nn {
        let n = l.u16()? as usize;
        nombres.push(String::from_utf8(l.bytes(n)?.to_vec()).map_err(|_| "mapa.bin dañado: texto")?);
    }
    let ne = l.cuenta(20)?;
    let mut etiquetas = Vec::with_capacity(ne);
    for _ in 0..ne {
        let (x, y) = (l.u16()? as f32, l.u16()? as f32);
        let (tipo, estilo, k, _) = (l.u8()?, l.u8()?, l.u8()?, l.u8()?);
        let (mn, mx, texto) = (l.f32()?, l.f32()?, l.u32()?);
        if texto as usize >= nombres.len() || tipo > 5 {
            return Err("mapa.bin dañado: etiqueta".into());
        }
        etiquetas.push(Etiqueta { x, y, tipo, estilo, k, mn, mx, texto });
    }
    let (n_est, aw, ah) = (l.cuenta(28)?, l.u32()? as usize, l.u32()? as usize);
    let mut estilos = Vec::with_capacity(n_est);
    for _ in 0..n_est {
        let (px, _asc, _desc, esp) = (l.f32()?, l.f32()?, l.f32()?, l.f32()?);
        let mayus = l.u8()? != 0;
        l.bytes(3)?;
        let color = [l.u8()?, l.u8()?, l.u8()?];
        let halo = l.u8()?;
        let ng = l.cuenta(20)?;
        let mut glifos = HashMap::with_capacity(ng);
        for _ in 0..ng {
            let cp = l.u32()?;
            let g = Glifo { u: l.u16()?, v: l.u16()?, w: l.u16()?, h: l.u16()?, dx: l.i16()?, dy: l.i16()?, av: l.f32()? };
            if g.u as usize + g.w as usize > aw || g.v as usize + g.h as usize > ah {
                return Err("mapa.bin dañado: glifo fuera del atlas".into());
            }
            glifos.insert(cp, g);
        }
        estilos.push(Estilo { px, esp, mayus, color, halo, glifos });
    }
    if etiquetas.iter().any(|e| e.estilo as usize >= estilos.len()) {
        return Err("mapa.bin dañado: estilo de etiqueta".into());
    }
    let estilo_hora = l.u32()? as usize;
    if estilo_hora >= estilos.len() {
        return Err("mapa.bin dañado: estilo de la regla de husos".into());
    }
    Ok(Mapa { capas, tierra: Mascara { w: mw, h: mh, suma }, nombres, etiquetas, estilos, estilo_hora, atlas_w: aw, atlas_h: ah })
}

impl Mascara {
    /// Fracción de tierra (0 a 1) en el rectángulo x0,y0,x1,y1 (unidades del lienzo).
    pub fn tierra(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
        let (fx, fy) = (self.w as f64 / W, self.h as f64 / H);
        let c = |v: f64, f: f64, max: usize| ((v * f).round().max(0.0) as usize).min(max);
        let (a, b, c2, d) = (c(x0, fx, self.w), c(y0, fy, self.h), c(x1, fx, self.w), c(y1, fy, self.h));
        if c2 <= a || d <= b {
            return 0.0;
        }
        let s = |x: usize, y: usize| self.suma[y * (self.w + 1) + x] as f64;
        (s(c2, d) - s(a, d) - s(c2, b) + s(a, b)) / (255.0 * ((c2 - a) * (d - b)) as f64)
    }
}
