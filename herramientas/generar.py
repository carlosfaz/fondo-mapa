#!/usr/bin/python3
"""Genera assets/ para fondo-mapa a partir de la carpeta de mapa-mundial.

Uso: herramientas/generar.py [carpeta_mapa_mundial] [--texto 1.2]

Lee de mapa-mundial/index.html los países, provincias, lagos, ríos y etiquetas (ya
simplificados, en 1/40 de grado) y de relieve.webp el relieve sombreado. Escribe:
  assets/mapa.bin.gz       geometría, etiquetas, máscara de tierra y tabla de letras
  assets/relieve.pgm.gz    relieve en grises, ya mezclado a 0,9 de opacidad (se multiplica)
  assets/letras.pgm.gz     atlas de letras: arriba el relleno, abajo el halo blanco
  assets/fondo-mapa.conf   ajustes por defecto (solo si no existe)
--texto es el tamaño de las letras respecto al navegador (1.2 = un 20 % mayores).
"""
import colorsys, gzip, json, re, struct, sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

RAIZ = Path(__file__).resolve().parent.parent
ASSETS = RAIZ / "assets"
W, H = 14400, 7200            # lienzo de mapa-mundial (1 unidad = 1/40 de grado)
MASCARA = (720, 360)          # máscara de tierra: celdas de medio grado
OPACIDAD_RELIEVE = 0.9


def error(msg):
    sys.stderr.write(f"Error: {msg}\n")
    sys.exit(1)


# ---------------------------------------------------------------- lectura de mapa-mundial
TT = {c: i for i, c in enumerate("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdef")}
CC = {c: i for i, c in enumerate("ghijklmnopqrstuvwxyz0123456789-_")}


def anillos(s):
    """Decodifica una ruta de mapa-mundial (enteros de 5 bits, relativos) en listas de puntos."""
    i, px, py, out = 0, 0, 0, []

    def sig():
        nonlocal i
        v = sh = 0
        while True:
            c = s[i]; i += 1
            if c in TT:
                return ((v | TT[c] << sh) >> 1) ^ -((v | TT[c] << sh) & 1)
            v |= CC[c] << sh; sh += 5

    while i < len(s):
        px += sig(); py += sig(); n = sig(); x, y = px, py; r = [(x, y)]
        for _ in range(n - 1):
            x += sig(); y += sig(); r.append((x, y))
        out.append(r)
    return out


def hsl(texto):
    m = re.search(r"hsl\(([\d.]+) ([\d.]+)% ([\d.]+)%\)", texto)
    if not m:
        error(f"color no reconocido: {texto}")
    h, s, l = float(m[1]) % 360 / 360, float(m[2]) / 100, float(m[3]) / 100
    r, g, b = colorsys.hls_to_rgb(h, l, s)
    return tuple(round(v * 255) for v in (r, g, b))


def leer_mapa(carpeta):
    ruta = carpeta / "index.html"
    if not ruta.exists():
        error(f"no existe {ruta}: indica la carpeta de mapa-mundial")
    h = ruta.read_text(encoding="utf-8")

    def seccion(id_):
        m = re.search(r'<g id="%s"[^>]*>(.*?)</g>' % id_, h, re.S)
        if not m:
            error(f"index.html no tiene la sección «{id_}»: ¿es el de mapa-mundial?")
        return m.group(1)

    m = re.search(r"<defs>(.*?)</defs>", h, re.S)
    if not m:
        error("index.html no tiene el formato esperado: ¿es el de mapa-mundial?")
    defs = m.group(1)
    rutas = {m[0]: anillos(m[1]) for m in re.findall(r'<path id="(p\d+)" e="([^"]+)"', defs)}
    paises = [(hsl(c), rutas[i], 0.0) for i, c in re.findall(r'<use href="#(p\d+)" style="fill:([^"]+)"', seccion("fill"))]
    m = re.search(r'<g id="estados" data-minz="([\d.]+)"', h)
    if not m:
        error("index.html no tiene el formato esperado: ¿es el de mapa-mundial?")
    minz_estados = float(m.group(1))
    estados = [(hsl(c), anillos(e), minz_estados) for c, e in re.findall(r'<path style="fill:([^"]+)" e="([^"]+)"', seccion("estados"))]
    lagos = [((0, 0, 0), anillos(e), float(z)) for z, e in re.findall(r'<path class="lago" data-minz="([^"]+)" e="([^"]+)"', seccion("lagos"))]
    rios = [((0, 0, 0), anillos(o), float(z)) for z, o in re.findall(r'<path class="rio" data-minz="([^"]+)" o="([^"]+)"', seccion("rios"))]
    # husos horarios: un contorno por huso (se dibuja discontinuo, como en mapa-mundial)
    husos = [((122, 28, 28), anillos(e), 0.0) for e in re.findall(r'<path class="tz"[^>]*? e="([^"]+)"', seccion("tz"))]
    d = re.search(r"const D = (.*?);\n\(\(\) =>", h, re.S)
    if not (paises and estados and lagos and rios and husos and d):
        error("index.html no tiene el formato esperado")
    return paises, estados, lagos, rios, husos, json.loads(d.group(1))


# ---------------------------------------------------------------- letras
ESTILOS = {}          # (clave) -> índice
LISTA = []            # estilos en orden


def fuente(variante):
    for nombre in (f"DejaVuSansCondensed{variante}.ttf", f"DejaVuSans{variante}.ttf"):
        for carpeta in ("/usr/share/fonts/truetype/dejavu", "/usr/share/fonts/dejavu", "/usr/share/fonts/TTF"):
            if (Path(carpeta) / nombre).exists():
                return str(Path(carpeta) / nombre)
    error("falta la fuente DejaVu Sans (sudo apt install fonts-dejavu-core)")


def estilo(px, negrita=False, cursiva=False, mayus=False, espacio=0.0, color=(0, 0, 0), halo=0.85):
    clave = (round(px, 1), negrita, cursiva, mayus, round(espacio, 3), color, halo)
    if clave not in ESTILOS:
        ESTILOS[clave] = len(LISTA)
        LISTA.append({"px": px, "neg": negrita, "cur": cursiva, "may": mayus, "esp": espacio, "color": color, "halo": halo, "chars": set()})
    return ESTILOS[clave]


def construir_etiquetas(D, texto):
    """Devuelve (registros, cadenas): un registro por etiqueta con su estilo ya elegido."""
    nombres, idx, recs = [], {}, []

    def reg(tipo, x, y, est, k, mn, mx, t):
        if not t or not 0 <= x < 65536 or not 0 <= y < 65536:
            return
        if t not in idx:
            idx[t] = len(nombres); nombres.append(t)
        e = LISTA[est]
        e["chars"].update(t.upper() if e["may"] else t)
        recs.append((tipo, x, y, est, k, mn, mx, idx[t]))

    # mismo orden que el motor de mapa-mundial: capitales, países, mares, ciudades, regiones, estados, lagos
    cap = lambda x, y, t, mn, c: reg(2, x, y, estilo(12 * texto, negrita=True, color=(21, 17, 14)) if c == 2 else estilo(10.5 * texto, color=(21, 17, 14)), c, mn, 99, t)
    for x, y, t, mn, c in D["T"]:
        if c == 2:
            cap(x, y, t, mn, c)
    for x, y, t, mn, rk in D["C"]:
        px = max(9, 13.5 - (rk - 1)) * texto
        reg(0, x, y, estilo(px, negrita=True, color=(43, 29, 22)), rk, mn, 99, t)
    for x, y, t, mn, mx, rk in D["M"]:
        px = (17 if rk == 0 else 14 if rk < 3 else 11) * texto
        reg(1, x, y, estilo(px, cursiva=True, mayus=True, espacio=.14, color=(31, 95, 149), halo=.55), rk, mn, mx, t)
    for x, y, t, mn, c in D["T"]:
        if c != 2:
            cap(x, y, t, mn, c)
    for x, y, t, c, mn in D["R"]:
        if re.search("desert", c):
            e = estilo(13 * texto, cursiva=True, mayus=True, espacio=.12, color=(122, 74, 16))
        elif re.search("range|mtn", c):
            e = estilo(11 * texto, cursiva=True, color=(90, 58, 34))
        else:
            e = estilo(11 * texto, cursiva=True, color=(106, 74, 28))
        reg(3, x, y, e, 0, mn, 99, t)
    for x, y, t, mn, *_ in D["S"]:
        reg(4, x, y, estilo(10 * texto, cursiva=True, mayus=True, espacio=.04, color=(74, 58, 46), halo=.7), 0, mn, 99, t)
    for x, y, t, mn, *_ in D["L"]:
        reg(5, x, y, estilo(10 * texto, cursiva=True, color=(31, 95, 149), halo=.6), 0, mn, 99, t)
    return recs, nombres


def atlas(texto):
    """Rasteriza cada estilo y empaqueta los glifos: devuelve (imagen, tabla de estilos)."""
    ANCHO = 1024
    radio = max(1, round(1.3 * texto))
    cajas, x, y, fila = [], 0, 0, 0
    tabla = []
    pend = []
    for e in LISTA:
        var = ("Bold" if e["neg"] else "") + ("Oblique" if e["cur"] else "")
        f = ImageFont.truetype(fuente("-" + var if var else ""), e["px"])
        asc, desc = f.getmetrics()
        glifos = []
        for ch in sorted(e["chars"]):
            av = f.getlength(ch)
            bb = f.getbbox(ch, anchor="ls")
            if ch.isspace() or bb[2] <= bb[0] or bb[3] <= bb[1]:
                glifos.append((ord(ch), 0, 0, 0, 0, 0, 0, av)); continue
            pad = radio + 1
            w, h = bb[2] - bb[0] + 2 * pad, bb[3] - bb[1] + 2 * pad
            if x + w + 1 > ANCHO:
                x, y, fila = 0, y + fila + 1, 0
            fila = max(fila, h)
            pend.append((f, ch, x, y, w, h, pad - bb[0], pad - bb[1]))
            glifos.append((ord(ch), x, y, w, h, bb[0] - pad, bb[1] - pad, av))
            x += w + 1
        tabla.append((e, asc, desc, glifos))
    alto = y + fila + 1
    relleno, halo = Image.new("L", (ANCHO, alto), 0), Image.new("L", (ANCHO, alto), 0)
    dr, dh = ImageDraw.Draw(relleno), ImageDraw.Draw(halo)
    for f, ch, gx, gy, w, h, ox, oy in pend:
        dr.text((gx + ox, gy + oy), ch, font=f, fill=255, anchor="ls")
        dh.text((gx + ox, gy + oy), ch, font=f, fill=255, anchor="ls", stroke_width=radio, stroke_fill=255)
    img = Image.new("L", (ANCHO, alto * 2), 0)
    img.paste(relleno, (0, 0)); img.paste(halo, (0, alto))
    return img, tabla, alto


# ---------------------------------------------------------------- escritura
def capa(grupos):
    todos = [p for _, rs, _ in grupos for r in rs for p in r]
    if any(not (0 <= x < 65536 and 0 <= y < 65536) for x, y in todos):
        error("coordenadas fuera de rango")
    sal = [struct.pack("<I", len(todos)), b"".join(struct.pack("<HH", x, y) for x, y in todos)]
    sal.append(struct.pack("<I", len(grupos)))
    ini = 0
    for color, rs, minz in grupos:
        sal.append(struct.pack("<BBBBfI", *color, 0, minz, len(rs)))
        for r in rs:
            sal.append(struct.pack("<II", ini, len(r))); ini += len(r)
    return b"".join(sal)


def mascara_tierra(paises):
    ancho, alto = MASCARA
    img = Image.new("L", (ancho * 2, alto * 2), 0)
    d = ImageDraw.Draw(img)
    for _, rs, _ in paises:
        for r in rs:
            d.polygon([(x * ancho * 2 / W, y * alto * 2 / H) for x, y in r], fill=255)
    return img.resize(MASCARA, Image.BOX).tobytes()


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    texto = 1.2
    if "--texto" in sys.argv:
        try:
            texto = float(sys.argv[sys.argv.index("--texto") + 1])
            args = [a for a in args if a != sys.argv[sys.argv.index("--texto") + 1]]
        except (IndexError, ValueError):
            error("--texto necesita un número (por ejemplo 1.2)")
    if not 0.5 <= texto <= 4:
        error("--texto debe estar entre 0.5 y 4")
    carpeta = Path(args[0]) if args else RAIZ.parent / "mapa-mundial"
    paises, estados, lagos, rios, husos, D = leer_mapa(carpeta)
    webp = carpeta / "relieve.webp"
    if not webp.exists():
        error(f"no existe {webp}")
    ASSETS.mkdir(exist_ok=True)

    recs, nombres = construir_etiquetas(D, texto)
    # regla de husos (UTC, +1, −3...): negrita oscura con halo blanco, como en mapa-mundial
    hora = estilo(12 * texto, negrita=True, color=(15, 27, 42), halo=1.0)
    LISTA[hora]["chars"].update("UTC+−0123456789:")
    img, tabla, alto = atlas(texto)

    out = [b"FMAP", struct.pack("<I", 2)]
    for g in (paises, estados, lagos, rios, husos):
        out.append(capa(g))
    out.append(struct.pack("<II", *MASCARA)); out.append(mascara_tierra(paises))
    out.append(struct.pack("<I", len(nombres)))
    for n in nombres:
        b = n.encode("utf-8"); out.append(struct.pack("<H", len(b)) + b)
    out.append(struct.pack("<I", len(recs)))
    for tipo, x, y, est, k, mn, mx, t in recs:
        out.append(struct.pack("<HHBBBBffI", x, y, tipo, est, min(k, 255), 0, mn, mx, t))
    out.append(struct.pack("<III", len(tabla), img.size[0], alto))
    for e, asc, desc, glifos in tabla:
        out.append(struct.pack("<ffffBBBBBBBBI", e["px"], asc, desc, e["esp"] * e["px"], int(e["may"]), 0, 0, 0,
                               *e["color"], round(e["halo"] * 255), len(glifos)))
        for g in glifos:
            out.append(struct.pack("<IHHHHhhf", *g))
    out.append(struct.pack("<I", hora))
    with gzip.open(ASSETS / "mapa.bin.gz", "wb", 9) as f:
        f.write(b"".join(out))

    pgm = lambda im: b"P5\n%d %d\n255\n" % im.size + im.tobytes()
    with gzip.open(ASSETS / "letras.pgm.gz", "wb", 9) as f:
        f.write(pgm(img))
    rel = Image.open(webp).convert("L")
    if rel.size[0] < 2 or rel.size[1] < 2 or max(rel.size) > 16384:
        error("relieve.webp tiene un tamaño inesperado")
    rel = rel.point([255 - round(OPACIDAD_RELIEVE * (255 - v)) for v in range(256)])
    with gzip.open(ASSETS / "relieve.pgm.gz", "wb", 9) as f:
        f.write(pgm(rel))
    conf = ASSETS / "fondo-mapa.conf"
    if not conf.exists():
        conf.write_text(CONF)
    for n in ("mapa.bin.gz", "relieve.pgm.gz", "letras.pgm.gz"):
        print(f"{n:18} {(ASSETS / n).stat().st_size // 1024:6d} KB")
    print(f"{len(recs)} etiquetas, {len(LISTA)} estilos, atlas {img.size[0]}x{alto}x2")


CONF = """# Ajustes de fondo-mapa (se releen al arrancar). Líneas que empiezan por # se ignoran.
duracion 450         # ms de cada vuelo (como fondo-giro)
curva 4              # frenada del vuelo: sale a toda velocidad y va frenando (0.1 a 20)
zoom_min 80          # grados de ancho de la vista más cercana
zoom_max 100         # grados de ancho de la vista más lejana (hasta 320 = casi todo el mundo)
etiquetas 1          # 1 = nombres de países, ciudades, mares...; 0 = sin letras
estados 1            # 1 = provincias y estados con sus fronteras
relieve 1            # 1 = montañas sombreadas
lineas 1.0           # grosor de las líneas (1.0 = normal; 1.5 en pantallas muy densas)
husos 1              # 1 = contorno discontinuo de los husos horarios
horas 1              # 1 = regla UTC (+1, −3...) en el borde superior de la vista
reloj 1              # 1 = hora actual de cada huso bajo la regla (se actualiza cada minuto)
suavizado 0          # 0 = líneas alisadas (rápido); 4 = suavizado total de bordes (gráficas potentes)
"""

if __name__ == "__main__":
    main()
