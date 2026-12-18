#!/usr/bin/python3
"""Pruebas de robustez de fondo-mapa. No tocan el escritorio: los datos dañados se prueban sin
pantalla y los dibujos usan un pbuffer (sin ventana) de la sesión actual.
Antes: cargo build --release   (y cargo test --release para la lógica de vuelos y etiquetas)."""
import gzip, hashlib, os, random, shutil, struct, subprocess, sys, tempfile
from pathlib import Path

P = Path(__file__).resolve().parent.parent
B = str(P / "target/release/fondo-mapa")
T = Path(tempfile.mkdtemp(prefix="fondo-mapa-pruebas-"))
ok = bad = 0
SIN_X = {**os.environ, "DISPLAY": ":97"}      # una pantalla que no existe: nunca debe abortar


def check(nombre, cond, extra=""):
    global ok, bad
    ok += bool(cond); bad += not cond
    print(("OK   " if cond else "FALLA"), nombre, "" if cond else extra)


def run(args, env=SIN_X, timeout=60):
    return subprocess.run([B, *args], env=env, capture_output=True, timeout=timeout)


def copia(nombre):
    d = T / nombre
    shutil.rmtree(d, ignore_errors=True)
    shutil.copytree(P / "assets", d)
    return d


def limpio(r):
    return r.returncode == 1 and b"panicked" not in r.stderr and r.stderr.startswith(b"fondo-mapa:")


# ---------------------------------------------------------------- datos dañados (sin pantalla)
if not Path(B).exists():
    sys.exit("Falta compilar: cargo build --release")
r = run(["-d", str(P / "assets")])
check("datos buenos: solo falla por no haber pantalla", limpio(r) and b"X11" in r.stderr, r.stderr)

crudo = gzip.decompress((P / "assets/mapa.bin.gz").read_bytes())
random.seed(5)
codigos, panicos = set(), 0
for i in range(300):
    d = copia("dm")
    b = bytearray(crudo)
    modo = i % 4
    if modo == 0:
        b = b[:random.randrange(len(b))]                            # cortado
    elif modo == 1:
        for _ in range(random.randint(1, 20)):
            b[random.randrange(len(b))] = random.randrange(256)       # bytes al azar
    elif modo == 2:
        for _ in range(8):
            p = random.randrange(min(len(b), 200)); b[p] = random.randrange(256)   # cabecera y cuentas
    else:
        p = random.randrange(len(b) - 4); b[p:p + 4] = struct.pack("<I", random.choice([0, 1, 0xFFFFFFFF, 0x7FFFFFFF, 1 << 20]))
    (d / "mapa.bin.gz").write_bytes(gzip.compress(bytes(b), 1))
    r = run(["-d", str(d)])
    codigos.add(r.returncode)
    panicos += b"panicked" in r.stderr or r.returncode < 0
check("300 mapa.bin dañados: error limpio, nunca un aborto", codigos <= {1} and not panicos, (codigos, panicos))

for nombre, contenido in {"relieve.pgm.gz": {
        "basura": os.urandom(900), "truncado": (P / "assets/relieve.pgm.gz").read_bytes()[:1000],
        "1x1": gzip.compress(b"P5\n1 1\n255\n\0"), "enorme": gzip.compress(b"P5\n99999 9\n255\n"), "no es pgm": gzip.compress(b"hola"),
        "corto": gzip.compress(b"P5\n100 100\n255\n" + bytes(50))},
        "letras.pgm.gz": {"basura": os.urandom(900), "otra medida": gzip.compress(b"P5\n8 8\n255\n" + bytes(64))}}.items():
    for caso, datos in contenido.items():
        d = copia("dr")
        (d / nombre).write_bytes(datos)
        r = run(["-d", str(d)])
        check(f"{nombre} {caso}: error limpio", limpio(r) and b"X11" not in r.stderr, r.stderr)

for conf, esperado in [("duracion abc\n", True), ("curva abc\n", True), ("husos abc\n", True), ("zoom_min nan\n", True), ("relieve\n", True), ("lineas 1e999\n", True),
                       ("\xff\xfe", False), ("", False), ("duracion 500 # comentario\nzoom_max 90\n", False), ("cosa 1\n", False),
                       ("zoom_min 90\nzoom_max 10\n", False), ("husos 0\nhoras 0\n", False), ("curva 0\nduracion 1\n", False), ("suavizado 99\nlineas -5\n", False)]:
    d = copia("dc")
    (d / "fondo-mapa.conf").write_bytes(conf.encode("latin-1"))
    r = run(["-d", str(d)])
    check(f"ajustes {conf[:30]!r}: {'rechaza' if esperado else 'acepta'}", limpio(r) and (b"X11" not in r.stderr) == esperado, r.stderr)

for args in (["-t", "abc"], ["-r", "10x10"], ["-r", "9000x9000"], ["-c", "100,0,10"], ["-c", "1,2"], ["-n"], ["--captura"], ["--nada"], ["-d"]):
    r = run(args)
    check(f"argumentos {args}: uso o error limpio", limpio(r), r.stderr)

# un mapa.bin de la versión anterior (sin husos) debe pedir regenerarlo, no fallar de otra forma
d = copia("dv")
viejo = bytearray(crudo); viejo[4:8] = struct.pack("<I", 1)
(d / "mapa.bin.gz").write_bytes(gzip.compress(bytes(viejo), 1))
r = run(["-d", str(d)])
check("mapa.bin de versión antigua: pide regenerar", limpio(r) and b"generar.py" in r.stderr, r.stderr)

# ---------------------------------------------------------------- dibujo sin ventana (pbuffer)
if os.environ.get("DISPLAY"):
    env = dict(os.environ)
    def cap(nombre, *args):
        f = T / nombre
        r = run([*args, "--captura", str(f)], env=env)
        return r, (f.read_bytes() if f.exists() else b"")
    r, a = cap("a.ppm", "-c", "35,135,25", "-r", "640x360")
    if r.returncode == 1 and b"X11" in r.stderr:
        print("---  sin pantalla X: se omiten las pruebas de dibujo")
    else:
        check("captura: imagen PPM del tamaño pedido", r.returncode == 0 and a.startswith(b"P6\n640 360\n255\n") and len(a) == 15 + 640 * 360 * 3, r.stderr)
        r, b2 = cap("b.ppm", "-c", "35,135,25", "-r", "640x360")
        check("captura: determinista (misma vista, mismos píxeles)", a == b2)
        r, sl = cap("c.ppm", "-c", "35,135,25", "-r", "640x360", "--sin-letras")
        check("--sin-letras quita las etiquetas", sl != a and len(sl) == len(a))
        px = a[15:]
        colores = len(set(px[i:i + 3] for i in range(0, len(px), 3 * 37)))
        check("la imagen tiene el mar, la tierra y las letras (muchos colores)", colores > 40, colores)
        oceano = bytes([168, 211, 238])
        check("el mar tiene el color de mapa-mundial", px[:3] == oceano or px.count(oceano) > len(px) // 6)
        for vista, res in [("0,0,360", "1280x720"), ("-62,0,10", "640x360"), ("78,0,10", "640x360"), ("90,180,0.5", "320x240"), ("-90,-180,360", "1080x1920"), ("19.4,-99.1,8", "1920x1080")]:
            r, x = cap("v.ppm", "-c", vista, "-r", res)
            check(f"captura en {vista} ({res}) sin fallos", r.returncode == 0 and len(x) > 100, r.stderr)
        d = copia("dr2")
        (d / "fondo-mapa.conf").write_text("etiquetas 0\nestados 0\nrelieve 0\nsuavizado 4\nlineas 3\nhusos 0\nhoras 0\n")
        r = run(["-d", str(d), "--captura", str(T / "d.ppm"), "-c", "40,10,30"], env=env)
        check("con todo apagado y suavizado 4 también dibuja", r.returncode == 0 and (T / "d.ppm").exists(), r.stderr)
        r = run(["--serie", str(T / "s"), "--de", "40,-3,20", "--a", "35,135,20", "-n", "12", "-r", "320x180"], env=env)
        check("serie de 12 cuadros de un vuelo", r.returncode == 0 and len(list(T.glob("s0*.ppm"))) == 12, r.stderr)
        distintos = len({hashlib.md5(f.read_bytes()).hexdigest() for f in T.glob("s0*.ppm")})
        check("los cuadros del vuelo son distintos entre sí", distintos >= 11, distintos)
        r = run(["--medir", "-n", "2", "-r", "640x360"], env=env, timeout=120)
        check("--medir informa de los tiempos", r.returncode == 0 and b"en vuelo" in r.stdout, r.stderr)
else:
    print("---  sin DISPLAY: se omiten las pruebas de dibujo")

# ---------------------------------------------------------------- generador
g = str(P / "herramientas/generar.py")
for caso, args in {"carpeta inexistente": [str(T / "nada")], "--texto sin valor": ["--texto"], "--texto absurdo": ["--texto", "99"]}.items():
    r = subprocess.run([g, *args], capture_output=True, text=True)
    check(f"generar.py {caso}: error limpio", r.returncode == 1 and r.stderr.startswith("Error:") and "Traceback" not in r.stderr, r.stderr[-200:])
fal = T / "mm"; fal.mkdir(); (fal / "index.html").write_text("<html>nada</html>"); (fal / "relieve.webp").write_bytes(b"x")
r = subprocess.run([g, str(fal)], capture_output=True, text=True)
check("generar.py con un index.html ajeno: error limpio", r.returncode == 1 and r.stderr.startswith("Error:") and "Traceback" not in r.stderr, r.stderr[-200:])

# ---------------------------------------------------------------- instalar y desinstalar (HOME vacío, sin pantalla)
H = T / "home"; H.mkdir()
e = {k: v for k, v in os.environ.items() if k != "DISPLAY"}
e.update(HOME=str(H), CARGO_HOME=os.environ.get("CARGO_HOME", str(Path.home() / ".cargo")), RUSTUP_HOME=os.environ.get("RUSTUP_HOME", str(Path.home() / ".rustup")))
stub = T / "bin"; stub.mkdir()
for n in ("pkill",):
    (stub / n).write_text("#!/bin/sh\nexit 0\n"); (stub / n).chmod(0o755)   # no cerrar nada de la sesión real
e["PATH"] = f"{stub}:" + e["PATH"]
r = subprocess.run([str(P / "instalar.sh"), "--autoarranque"], env=e, capture_output=True, text=True, timeout=600)
archivos = [".local/bin/fondo-mapa", ".local/share/fondo-mapa/mapa.bin.gz", ".local/share/fondo-mapa/relieve.pgm.gz",
            ".local/share/fondo-mapa/letras.pgm.gz", ".local/share/fondo-mapa/fondo-mapa.conf", ".config/autostart/fondo-mapa.desktop"]
check("instalar en un HOME vacío", r.returncode == 0 and all((H / x).exists() for x in archivos), r.stderr[-400:])
(H / ".local/share/fondo-mapa/fondo-mapa.conf").write_text("duracion 999\n")
subprocess.run([str(P / "instalar.sh")], env=e, capture_output=True, text=True, timeout=600)
check("reinstalar no pisa tus ajustes", (H / ".local/share/fondo-mapa/fondo-mapa.conf").read_text() == "duracion 999\n")
r = subprocess.run([str(H / ".local/bin/fondo-mapa")], env={**e, "DISPLAY": ":97"}, capture_output=True, text=True)
check("el programa instalado encuentra sus datos (llega a pedir la pantalla)", "X11" in r.stderr, r.stderr)
r = subprocess.run([str(P / "desinstalar.sh")], env=e, capture_output=True, text=True)
check("desinstalar no deja nada", r.returncode == 0 and not [f for f in H.rglob("*") if f.is_file() and "fondo-mapa" in str(f)])

shutil.rmtree(T, ignore_errors=True)
print(f"\n{ok} bien, {bad} mal")
sys.exit(1 if bad else 0)
