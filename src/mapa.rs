//! Dibujo del mapa con OpenGL 1.x: rellenos con la plantilla (stencil) en regla par-impar,
//! igual que `fill-rule: evenodd` del SVG, líneas de grosor fijo en píxeles y el relieve
//! multiplicado solo sobre la tierra.
use crate::datos::{Ajustes, Capa, Imagen, Mapa, H, W};
use crate::ffi::*;
use crate::letras::{self, Colocadas};
use crate::vuelo::{escala, nivel, Cam};

pub const TEXTURE_2D: u32 = 0x0DE1;
const BLEND: u32 = 0x0BE2;
const STENCIL_TEST: u32 = 0x0B90;
const VERTEX_ARRAY: u32 = 0x8074;
const PROJECTION: u32 = 0x1701;
const MODELVIEW: u32 = 0x1700;

pub const OCEANO: [u8; 3] = [168, 211, 238];

pub struct Escena {
    pub muestras: i32, // suavizado multimuestra que dio el visual (0 = ninguno: se alisan las líneas)
    pub relieve: u32,
    pub relleno: u32, // atlas de letras: relleno
    pub halo: u32,    // atlas de letras: halo
}

#[derive(Default)]
pub struct Bufs {
    primero: Vec<i32>,
    cuenta: Vec<i32>,
}

pub struct Vista<'a> {
    pub cam: Cam,
    pub vw: f64,
    pub vh: f64,
    pub col: Option<&'a Colocadas>,
    pub alfa: f32,        // opacidad de las etiquetas
    pub redondear: bool,  // letras sobre píxeles enteros (nítidas) cuando todo está quieto
    pub min_utc: Option<i64>, // hora UTC en minutos desde la época, para el reloj de la regla de husos
}

fn textura(id: &mut u32, w: usize, h: usize, interno: i32, formato: u32, pix: &[u8], mipmaps: bool) {
    // SAFETY: el búfer mide exactamente w*h bytes y la alineación es de 1 byte.
    unsafe {
        glGenTextures(1, id);
        glBindTexture(TEXTURE_2D, *id);
        glPixelStorei(0x0CF5, 1);
        glTexParameteri(TEXTURE_2D, 0x2802, 0x812F);
        glTexParameteri(TEXTURE_2D, 0x2803, 0x812F);
        glTexParameteri(TEXTURE_2D, 0x2800, 0x2601);
        glTexParameteri(TEXTURE_2D, 0x2801, if mipmaps { 0x2703 } else { 0x2601 });
        if mipmaps {
            glTexParameteri(TEXTURE_2D, 0x8191, 1); // GL_GENERATE_MIPMAP
        }
        glTexImage2D(TEXTURE_2D, 0, interno, w as i32, h as i32, 0, formato, 0x1401, pix.as_ptr().cast());
    }
}

/// Para gráficas antiguas: reduce la imagen a la mitad.
fn mitad(i: Imagen) -> Imagen {
    let (w, h) = (i.w / 2, i.h / 2);
    let pix = (0..w * h)
        .map(|n| {
            let o = (n / w) * 2 * i.w + (n % w) * 2;
            ((i.pix[o] as u32 + i.pix[o + 1] as u32 + i.pix[o + i.w] as u32 + i.pix[o + i.w + 1] as u32) / 4) as u8
        })
        .collect();
    Imagen { w, h, pix }
}

/// Sube a la memoria gráfica el relieve y las letras. Se llama con el contexto ya activo.
pub fn crear_escena(relieve: Imagen, letras: &Imagen, m: &Mapa) -> Result<Escena, String> {
    let mut max = 0;
    // SAFETY: consulta un entero.
    unsafe { glGetIntegerv(0x0D33, &mut max) };
    let mut rel = relieve;
    while max > 0 && (rel.w > max as usize || rel.h > max as usize) {
        rel = mitad(rel);
    }
    let (aw, ah) = (m.atlas_w, m.atlas_h);
    if letras.w != aw || letras.h != 2 * ah || aw as i32 > max.max(1024) || ah as i32 > max.max(1024) {
        return Err("el atlas de letras no coincide con mapa.bin.gz: vuelve a ejecutar herramientas/generar.py".into());
    }
    let mut e = Escena { muestras: 0, relieve: 0, relleno: 0, halo: 0 };
    textura(&mut e.relieve, rel.w, rel.h, 0x8040, 0x1909, &rel.pix, true);
    textura(&mut e.relleno, aw, ah, 0x803C, 0x1906, &letras.pix[..aw * ah], false);
    textura(&mut e.halo, aw, ah, 0x803C, 0x1906, &letras.pix[aw * ah..], false);
    Ok(e)
}

pub fn liberar_escena(e: &Escena) {
    // SAFETY: texturas creadas en este contexto.
    unsafe { glDeleteTextures(1, &e.relieve) };
    unsafe { glDeleteTextures(1, &e.relleno) };
    unsafe { glDeleteTextures(1, &e.halo) };
}

unsafe fn rect(x0: f32, y0: f32, x1: f32, y1: f32) {
    glBegin(7);
    glVertex2f(x0, y0);
    glVertex2f(x1, y0);
    glVertex2f(x1, y1);
    glVertex2f(x0, y1);
    glEnd();
}

/// Anillos del grupo que tocan la zona visible y miden al menos `min` unidades.
fn visibles(g: &crate::datos::Grupo, vis: [f32; 4], min: f32, b: &mut Bufs) {
    b.primero.clear();
    b.cuenta.clear();
    for a in &g.anillos {
        let c = a.caja;
        if c[2] < vis[0] || c[0] > vis[2] || c[3] < vis[1] || c[1] > vis[3] || (c[2] - c[0]).max(c[3] - c[1]) < min {
            continue;
        }
        b.primero.push(a.ini);
        b.cuenta.push(a.n);
    }
}

fn cruza(c: [f32; 4], vis: [f32; 4]) -> bool {
    !(c[2] < vis[0] || c[0] > vis[2] || c[3] < vis[1] || c[1] > vis[3])
}

/// Rellena los grupos de una capa: cada uno con la plantilla en par-impar y luego un
/// rectángulo de su color donde la plantilla quedó en 1. De paso marca la tierra (bit 2).
unsafe fn rellenar(c: &Capa, vis: [f32; 4], z: f64, min: f32, b: &mut Bufs, fijo: Option<[u8; 3]>) {
    glEnable(STENCIL_TEST);
    for g in &c.grupos {
        if g.minz as f64 > z || !cruza(g.caja, vis) {
            continue;
        }
        visibles(g, vis, min, b);
        if b.primero.is_empty() {
            continue;
        }
        glColorMask(0, 0, 0, 0);
        glStencilMask(1);
        glStencilFunc(0x207, 0, 1); // siempre
        glStencilOp(0x1E00, 0x1E00, 0x150A); // invertir
        glMultiDrawArrays(6, b.primero.as_ptr(), b.cuenta.as_ptr(), b.primero.len() as i32);
        glColorMask(1, 1, 1, 1);
        glStencilMask(3);
        glStencilFunc(0x205, 2, 1); // donde el bit 1 vale 1...
        glStencilOp(0x1E00, 0x1E00, 0x1E01); // ...poner 2: sin bit 1 y con la marca de tierra
        let col = fijo.unwrap_or(g.color);
        glColor3ub(col[0], col[1], col[2]);
        rect(g.caja[0].max(vis[0]), g.caja[1].max(vis[1]), g.caja[2].min(vis[2]), g.caja[3].min(vis[3]));
    }
    glStencilMask(0xFF);
    glDisable(STENCIL_TEST);
}

unsafe fn trazar(c: &Capa, vis: [f32; 4], z: f64, min: f32, modo: u32, ancho: f32, rgba: [u8; 4], b: &mut Bufs) {
    glLineWidth(ancho);
    glColor4ub(rgba[0], rgba[1], rgba[2], rgba[3]);
    for g in &c.grupos {
        if g.minz as f64 > z || !cruza(g.caja, vis) {
            continue;
        }
        visibles(g, vis, min, b);
        if !b.primero.is_empty() {
            glMultiDrawArrays(modo, b.primero.as_ptr(), b.cuenta.as_ptr(), b.primero.len() as i32);
        }
    }
}

pub fn dibujar(esc: &Escena, m: &Mapa, aj: &Ajustes, v: &Vista, b: &mut Bufs) {
    let (vw, vh) = (v.vw, v.vh);
    let s = escala(v.cam, vw);
    let z = nivel(v.cam, vw);
    let (mx, my) = (vw / 2.0 / s, vh / 2.0 / s);
    let px = (1.0 / s) as f32; // un píxel en unidades del lienzo
    let vis = [(v.cam.x - mx) as f32, (v.cam.y - my) as f32, (v.cam.x + mx) as f32, (v.cam.y + my) as f32];
    let vis_l = [vis[0] - 3.0 * px, vis[1] - 3.0 * px, vis[2] + 3.0 * px, vis[3] + 3.0 * px];
    let min = 0.5 * px; // por debajo de medio píxel no se dibuja el anillo
    let grosor = (aj.lineas * (vh / 1080.0).max(1.0)) as f32;
    // SAFETY: contexto activo y texturas creadas en él; los punteros salen de vectores vivos.
    unsafe {
        glViewport(0, 0, vw as i32, vh as i32);
        glMatrixMode(PROJECTION);
        glLoadIdentity();
        glOrtho(0.0, vw, vh, 0.0, -1.0, 1.0);
        glMatrixMode(MODELVIEW);
        glLoadIdentity();
        glDisable(TEXTURE_2D);
        glDisable(BLEND);
        glDisable(STENCIL_TEST);
        glColorMask(1, 1, 1, 1);
        glStencilMask(0xFF);
        let o = OCEANO.map(|c| c as f32 / 255.0);
        glClearColor(o[0], o[1], o[2], 1.0);
        glClear(0x4400);
        glTranslated(vw / 2.0, vh / 2.0, 0.0);
        glScaled(s, s, 1.0);
        glTranslated(-v.cam.x, -v.cam.y, 0.0);
        glEnableClientState(VERTEX_ARRAY);
        if esc.muestras == 0 {
            glEnable(0x0B20); // sin multimuestra, las líneas se alisan solas
            glHint(0x0C52, 0x1102);
        }

        rellenar_capa(&m.capas[0], vis, z, min, b, None);
        glEnable(BLEND);
        glBlendFunc(0x0302, 0x0303);
        if aj.estados && z >= m.capas[1].grupos.first().map_or(0.0, |g| g.minz as f64) {
            glDisable(BLEND);
            rellenar_capa(&m.capas[1], vis, z, min, b, None);
            glEnable(BLEND);
            glVertexPointer(2, 0x1406, 0, m.capas[1].v.as_ptr().cast());
            trazar(&m.capas[1], vis_l, z, min, 2, grosor, [58, 47, 40, 52], b);
        }
        if aj.relieve {
            glEnable(STENCIL_TEST);
            glStencilMask(0);
            glStencilFunc(0x202, 2, 2); // solo sobre la tierra
            glStencilOp(0x1E00, 0x1E00, 0x1E00);
            glEnable(TEXTURE_2D);
            glBindTexture(TEXTURE_2D, esc.relieve);
            glBlendFunc(0x0306, 0); // multiplicar
            glColor4ub(255, 255, 255, 255);
            glBegin(7);
            for (u, w) in [(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                glTexCoord2f(u, w);
                glVertex2f(u * W as f32, w * H as f32);
            }
            glEnd();
            glDisable(TEXTURE_2D);
            glStencilMask(0xFF);
            glDisable(STENCIL_TEST);
            glBlendFunc(0x0302, 0x0303);
        }
        // lagos: del color del mar con su orilla
        glDisable(BLEND);
        rellenar_capa(&m.capas[2], vis, z, min, b, Some(OCEANO));
        glEnable(BLEND);
        glVertexPointer(2, 0x1406, 0, m.capas[2].v.as_ptr().cast());
        trazar(&m.capas[2], vis_l, z, min, 2, grosor, [95, 155, 196, 150], b);
        glVertexPointer(2, 0x1406, 0, m.capas[3].v.as_ptr().cast());
        trazar(&m.capas[3], vis_l, z, min, 3, grosor, [79, 149, 200, 230], b);
        glVertexPointer(2, 0x1406, 0, m.capas[0].v.as_ptr().cast());
        trazar(&m.capas[0], vis_l, z, min, 2, grosor, [29, 26, 23, 217], b);
        if aj.husos {
            // husos horarios: contorno discontinuo (10 px de raya y 6 de hueco), como en mapa-mundial
            glVertexPointer(2, 0x1406, 0, m.capas[4].v.as_ptr().cast());
            glEnable(0x0B24);
            glLineStipple(grosor.round().max(1.0) as i32, 0x03FF);
            trazar(&m.capas[4], vis_l, z, min, 2, 1.8 * grosor, [150, 25, 25, 200], b); // más marcado que en mapa-mundial: aquí se ve de lejos
            glDisable(0x0B24);
        }
        glDisableClientState(VERTEX_ARRAY);

        if let (Some(col), true) = (v.col, aj.etiquetas) {
            glLoadIdentity();
            letras::dibujar(m, esc, col, v, s, grosor);
        }
        if aj.horas {
            glLoadIdentity();
            letras::dibujar_horas(m, esc, v);
        }
        glDisable(BLEND);
        glDisable(0x0B20);
    }
}

/// `rellenar` con el puntero de vértices de la capa ya puesto.
unsafe fn rellenar_capa(c: &Capa, vis: [f32; 4], z: f64, min: f32, b: &mut Bufs, fijo: Option<[u8; 3]>) {
    glVertexPointer(2, 0x1406, 0, c.v.as_ptr().cast());
    rellenar(c, vis, z, min, b, fijo);
}
