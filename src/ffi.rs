//! Declaraciones mínimas de Xlib, XRandR, XShape, GLX, OpenGL 1.x, zlib y libc (basado en fondo-giro).
#![allow(non_snake_case, dead_code)]
use std::ffi::{c_char, c_double, c_float, c_int, c_long, c_short, c_uchar, c_uint, c_ulong, c_void};

pub type Display = c_void;
pub type Window = c_ulong;
pub type Atom = c_ulong;
pub type GlxContext = *mut c_void;

#[repr(C)]
pub struct XVisualInfo {
    pub visual: *mut c_void,
    pub visualid: c_ulong,
    pub screen: c_int,
    pub depth: c_int,
    pub class: c_int,
    pub red_mask: c_ulong,
    pub green_mask: c_ulong,
    pub blue_mask: c_ulong,
    pub colormap_size: c_int,
    pub bits_per_rgb: c_int,
}

#[repr(C)]
pub struct XSetWindowAttributes {
    pub background_pixmap: c_ulong,
    pub background_pixel: c_ulong,
    pub border_pixmap: c_ulong,
    pub border_pixel: c_ulong,
    pub bit_gravity: c_int,
    pub win_gravity: c_int,
    pub backing_store: c_int,
    pub backing_planes: c_ulong,
    pub backing_pixel: c_ulong,
    pub save_under: c_int,
    pub event_mask: c_long,
    pub do_not_propagate_mask: c_long,
    pub override_redirect: c_int,
    pub colormap: c_ulong,
    pub cursor: c_ulong,
}

#[repr(C)]
pub struct XSizeHints {
    pub flags: c_long,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub resto: [c_int; 13],
}

#[repr(C)]
pub struct XRRMonitorInfo {
    pub name: Atom,
    pub primary: c_int,
    pub automatic: c_int,
    pub noutput: c_int,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    pub mwidth: c_int,
    pub mheight: c_int,
    pub outputs: *mut c_ulong,
}

#[repr(C)]
pub struct XPropertyEvent {
    pub tipo: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub window: Window,
    pub atom: Atom,
}

#[repr(C)]
pub struct XUnmapEvent {
    pub tipo: c_int,
    pub serial: c_ulong,
    pub send_event: c_int,
    pub display: *mut Display,
    pub event: Window,
    pub window: Window,
    pub from_configure: c_int,
}

#[repr(C)]
pub union XEvent {
    pub tipo: c_int,
    pub property: std::mem::ManuallyDrop<XPropertyEvent>,
    pub unmap: std::mem::ManuallyDrop<XUnmapEvent>,
    pub relleno: [c_long; 24],
}

#[repr(C)]
pub struct PollFd {
    pub fd: c_int,
    pub events: c_short,
    pub revents: c_short,
}

#[link(name = "X11")]
extern "C" {
    pub fn XOpenDisplay(n: *const c_char) -> *mut Display;
    pub fn XCloseDisplay(d: *mut Display) -> c_int;
    pub fn XDefaultRootWindow(d: *mut Display) -> Window;
    pub fn XDefaultScreen(d: *mut Display) -> c_int;
    pub fn XDisplayWidth(d: *mut Display, s: c_int) -> c_int;
    pub fn XDisplayHeight(d: *mut Display, s: c_int) -> c_int;
    pub fn XInternAtom(d: *mut Display, n: *const c_char, solo: c_int) -> Atom;
    pub fn XGetWindowProperty(d: *mut Display, w: Window, p: Atom, off: c_long, len: c_long, del: c_int, req: Atom,
        tipo: *mut Atom, fmt: *mut c_int, n: *mut c_ulong, resto: *mut c_ulong, datos: *mut *mut c_uchar) -> c_int;
    pub fn XChangeProperty(d: *mut Display, w: Window, p: Atom, tipo: Atom, fmt: c_int, modo: c_int, datos: *const c_uchar, n: c_int) -> c_int;
    pub fn XFree(p: *mut c_void) -> c_int;
    pub fn XCreateColormap(d: *mut Display, w: Window, visual: *mut c_void, alloc: c_int) -> c_ulong;
    pub fn XCreateWindow(d: *mut Display, padre: Window, x: c_int, y: c_int, w: c_uint, h: c_uint, borde: c_uint,
        depth: c_int, clase: c_uint, visual: *mut c_void, mascara: c_ulong, a: *mut XSetWindowAttributes) -> Window;
    pub fn XDestroyWindow(d: *mut Display, w: Window) -> c_int;
    pub fn XStoreName(d: *mut Display, w: Window, n: *const c_char) -> c_int;
    pub fn XSetWMNormalHints(d: *mut Display, w: Window, h: *mut XSizeHints);
    pub fn XMapWindow(d: *mut Display, w: Window) -> c_int;
    pub fn XMoveWindow(d: *mut Display, w: Window, x: c_int, y: c_int) -> c_int;
    pub fn XRaiseWindow(d: *mut Display, w: Window) -> c_int;
    pub fn XSelectInput(d: *mut Display, w: Window, m: c_long) -> c_int;
    pub fn XPending(d: *mut Display) -> c_int;
    pub fn XNextEvent(d: *mut Display, e: *mut XEvent) -> c_int;
    pub fn XGetSelectionOwner(d: *mut Display, s: Atom) -> Window;
    pub fn XSetSelectionOwner(d: *mut Display, s: Atom, w: Window, hora: c_ulong) -> c_int;
    pub fn XGrabServer(d: *mut Display) -> c_int;
    pub fn XUngrabServer(d: *mut Display) -> c_int;
    pub fn XSync(d: *mut Display, descartar: c_int) -> c_int;
    pub fn XConnectionNumber(d: *mut Display) -> c_int;
}
#[link(name = "Xrandr")]
extern "C" {
    pub fn XRRGetMonitors(d: *mut Display, w: Window, activos: c_int, n: *mut c_int) -> *mut XRRMonitorInfo;
    pub fn XRRFreeMonitors(m: *mut XRRMonitorInfo);
    pub fn XRRQueryExtension(d: *mut Display, ev: *mut c_int, err: *mut c_int) -> c_int;
    pub fn XRRSelectInput(d: *mut Display, w: Window, m: c_int);
    pub fn XRRUpdateConfiguration(e: *mut XEvent) -> c_int;
}
#[link(name = "Xext")]
extern "C" {
    pub fn XShapeCombineRectangles(d: *mut Display, w: Window, clase: c_int, x: c_int, y: c_int, r: *const c_void, n: c_int, op: c_int, orden: c_int);
}
#[link(name = "GL")]
extern "C" {
    pub fn glXChooseVisual(d: *mut Display, s: c_int, attr: *const c_int) -> *mut XVisualInfo;
    pub fn glXCreateContext(d: *mut Display, v: *mut XVisualInfo, comparte: GlxContext, directo: c_int) -> GlxContext;
    pub fn glXMakeCurrent(d: *mut Display, w: Window, c: GlxContext) -> c_int;
    pub fn glXSwapBuffers(d: *mut Display, w: Window);
    pub fn glXChooseFBConfig(d: *mut Display, s: c_int, attr: *const c_int, n: *mut c_int) -> *mut *mut c_void;
    pub fn glXCreatePbuffer(d: *mut Display, cfg: *mut c_void, attr: *const c_int) -> c_ulong;
    pub fn glXDestroyPbuffer(d: *mut Display, p: c_ulong);
    pub fn glXDestroyContext(d: *mut Display, c: GlxContext);
    pub fn glXCreateNewContext(d: *mut Display, cfg: *mut c_void, tipo: c_int, comparte: GlxContext, directo: c_int) -> GlxContext;
    pub fn glXMakeContextCurrent(d: *mut Display, dibujo: c_ulong, lectura: c_ulong, c: GlxContext) -> c_int;
    pub fn glEnableClientState(c: c_uint);
    pub fn glDisableClientState(c: c_uint);
    pub fn glVertexPointer(n: c_int, tipo: c_uint, paso: c_int, p: *const c_void);
    pub fn glMultiDrawArrays(modo: c_uint, primero: *const c_int, cuenta: *const c_int, n: c_int);
    pub fn glStencilFunc(f: c_uint, r: c_int, m: c_uint);
    pub fn glStencilOp(a: c_uint, b: c_uint, c: c_uint);
    pub fn glStencilMask(m: c_uint);
    pub fn glColorMask(r: u8, g: u8, b: u8, a: u8);
    pub fn glLineWidth(a: c_float);
    pub fn glPointSize(a: c_float);
    pub fn glColor4ub(r: u8, g: u8, b: u8, a: u8);
    pub fn glColor4f(r: c_float, g: c_float, b: c_float, a: c_float);
    pub fn glTranslated(x: c_double, y: c_double, z: c_double);
    pub fn glScaled(x: c_double, y: c_double, z: c_double);
    pub fn glReadPixels(x: c_int, y: c_int, w: c_int, h: c_int, formato: c_uint, tipo: c_uint, p: *mut c_void);
    pub fn glFinish();
    pub fn glHint(objetivo: c_uint, modo: c_uint);
    pub fn glLineStipple(factor: c_int, patron: u16);
    pub fn glGetString(n: c_uint) -> *const c_uchar;
    pub fn glVertex2f(x: c_float, y: c_float);
    pub fn glGenTextures(n: c_int, t: *mut c_uint);
    pub fn glDeleteTextures(n: c_int, t: *const c_uint);
    pub fn glBindTexture(destino: c_uint, t: c_uint);
    pub fn glPixelStorei(p: c_uint, v: c_int);
    pub fn glTexParameteri(destino: c_uint, p: c_uint, v: c_int);
    pub fn glTexEnvf(destino: c_uint, p: c_uint, v: c_float);
    pub fn glTexImage2D(destino: c_uint, nivel: c_int, interno: c_int, w: c_int, h: c_int, borde: c_int, formato: c_uint, tipo: c_uint, p: *const c_void);
    pub fn glGetIntegerv(p: c_uint, v: *mut c_int);
    pub fn glViewport(x: c_int, y: c_int, w: c_int, h: c_int);
    pub fn glMatrixMode(m: c_uint);
    pub fn glLoadIdentity();
    pub fn glOrtho(l: c_double, r: c_double, b: c_double, t: c_double, n: c_double, f: c_double);
    pub fn glClearColor(r: c_float, g: c_float, b: c_float, a: c_float);
    pub fn glClear(m: c_uint);
    pub fn glEnable(c: c_uint);
    pub fn glDisable(c: c_uint);
    pub fn glBlendFunc(s: c_uint, d: c_uint);
    pub fn glColor3ub(r: u8, g: u8, b: u8);
    pub fn glBegin(m: c_uint);
    pub fn glEnd();
    pub fn glTexCoord2f(s: c_float, t: c_float);
    pub fn glVertex2d(x: c_double, y: c_double);
}
#[link(name = "z")]
extern "C" {
    pub fn gzopen(ruta: *const c_char, modo: *const c_char) -> *mut c_void;
    pub fn gzread(f: *mut c_void, buf: *mut c_void, n: c_uint) -> c_int;
    pub fn gzclose(f: *mut c_void) -> c_int;
}
extern "C" {
    pub fn poll(fds: *mut PollFd, n: c_ulong, ms: c_int) -> c_int;
    pub fn signal(s: c_int, f: extern "C" fn(c_int)) -> usize;
    #[cfg(target_env = "gnu")]
    pub fn malloc_trim(pad: usize) -> c_int;
}
