//! Ventanas de escritorio de X11 (una por monitor), transparentes a los clics.
//! Basado en fondo-giro.
use crate::ffi::*;
use std::ffi::CString;
use std::ptr::{null, null_mut};

#[derive(Clone, Copy, PartialEq)]
pub struct Monitor {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub struct X {
    pub dpy: *mut Display,
    pub root: Window,
    pub visual: *mut XVisualInfo,
    pub mapa: u64,
    pub ctx: GlxContext,
    pub ventanas: Vec<(Window, Monitor)>,
}

/// Elige un visual con plantilla (stencil) y, si se puede, suavizado multimuestra.
/// Devuelve el visual y las muestras que consiguió.
pub fn elegir_visual(dpy: *mut Display, muestras: i32) -> (*mut XVisualInfo, i32) {
    let mut m = muestras;
    loop {
        let mut attr = vec![4, 5, 8, 8, 9, 8, 10, 8, 13, 8];
        if m > 0 {
            attr.extend([100000, 1, 100001, m]);
        }
        attr.push(0);
        // SAFETY: lista terminada en 0 y conexión válida.
        let v = unsafe { glXChooseVisual(dpy, XDefaultScreen(dpy), attr.as_ptr()) };
        if !v.is_null() || m == 0 {
            return (v, if v.is_null() { 0 } else { m });
        }
        m = if m > 2 { m / 2 } else { 0 };
    }
}

impl X {
    pub fn atomo(&self, n: &str) -> Atom {
        let c = CString::new(n).expect("nombre de átomo");
        unsafe { XInternAtom(self.dpy, c.as_ptr(), 0) }
    }

    pub fn propiedad(&self, nombre: &str, def: i64) -> i64 {
        let (mut tipo, mut fmt, mut n, mut resto, mut d) = (0, 0, 0, 0, null_mut());
        // SAFETY: se piden como mucho 4 bytes de un CARDINAL y se libera la memoria.
        unsafe {
            let ok = XGetWindowProperty(self.dpy, self.root, self.atomo(nombre), 0, 1, 0, 6, &mut tipo, &mut fmt, &mut n, &mut resto, &mut d);
            let mut v = def;
            if ok == 0 && !d.is_null() {
                if n > 0 && fmt == 32 {
                    v = *(d as *const std::ffi::c_long) as i64;
                }
                XFree(d.cast());
            }
            v
        }
    }

    pub fn monitores(&self) -> Vec<Monitor> {
        let mut lista: Vec<Monitor> = Vec::new();
        // SAFETY: XRandR devuelve `n` elementos contiguos.
        unsafe {
            let mut n = 0;
            let r = XRRGetMonitors(self.dpy, self.root, 1, &mut n);
            if !r.is_null() {
                for i in 0..n.max(0) as usize {
                    let m = &*r.add(i);
                    let m = Monitor { x: m.x, y: m.y, w: m.width, h: m.height };
                    if m.w > 0 && m.h > 0 && !lista.contains(&m) {
                        lista.push(m);
                    }
                }
                XRRFreeMonitors(r);
            }
            if lista.is_empty() {
                let s = XDefaultScreen(self.dpy);
                lista.push(Monitor { x: 0, y: 0, w: XDisplayWidth(self.dpy, s), h: XDisplayHeight(self.dpy, s) });
            }
        }
        lista
    }

    pub fn crear_ventanas(&mut self) {
        // SAFETY: llamadas Xlib con una conexión y un visual válidos.
        unsafe {
            glXMakeCurrent(self.dpy, 0, null_mut());
            for (w, _) in self.ventanas.drain(..) {
                XDestroyWindow(self.dpy, w);
            }
            for m in self.monitores() {
                let mut a: XSetWindowAttributes = std::mem::zeroed();
                a.colormap = self.mapa;
                a.event_mask = (1 << 15) | (1 << 17); // Exposure y StructureNotify (para saber si el gestor la oculta)
                let v = &*self.visual;
                let mascara = (1 << 1) | (1 << 3) | (1 << 11) | (1 << 13);
                let w = XCreateWindow(self.dpy, self.root, m.x, m.y, m.w as u32, m.h as u32, 0, v.depth, 1, v.visual, mascara, &mut a);
                XStoreName(self.dpy, w, b"fondo-mapa\0".as_ptr().cast());
                let poner = |prop: &str, tipo: Atom, vals: &[u64]| {
                    XChangeProperty(self.dpy, w, self.atomo(prop), tipo, 32, 0, vals.as_ptr().cast(), vals.len() as i32);
                };
                poner("_NET_WM_WINDOW_TYPE", 4, &[self.atomo("_NET_WM_WINDOW_TYPE_DESKTOP")]);
                let estados = ["_NET_WM_STATE_BELOW", "_NET_WM_STATE_STICKY", "_NET_WM_STATE_SKIP_TASKBAR", "_NET_WM_STATE_SKIP_PAGER"];
                poner("_NET_WM_STATE", 4, &estados.map(|e| self.atomo(e)));
                poner("_NET_WM_DESKTOP", 6, &[0xFFFF_FFFF]);
                let mut h: XSizeHints = std::mem::zeroed();
                (h.flags, h.x, h.y, h.width, h.height) = (3, m.x, m.y, m.w, m.h);
                XSetWMNormalHints(self.dpy, w, &mut h);
                // zona de entrada vacía: los clics llegan al escritorio
                XShapeCombineRectangles(self.dpy, w, 2, 0, 0, null(), 0, 0, 0);
                XMapWindow(self.dpy, w);
                XMoveWindow(self.dpy, w, m.x, m.y);
                self.ventanas.push((w, m));
            }
            glXMakeCurrent(self.dpy, self.ventanas[0].0, self.ctx);
        }
    }
}
