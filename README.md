# fondo-mapa

Fondo de escritorio animado para XFCE (X11): el mapa político del mundo de
[mapa-mundial](../mapa-mundial) —países de colores, provincias, relieve, ríos, lagos, nombres y
**husos horarios**— y,
**cada vez que cambias de área de trabajo, la cámara vuela con un zoom fluido a un lugar al azar**
del mapa: se aleja, cruza y se acerca de nuevo, y los nombres reaparecen al llegar. El vuelo es tan
rápido como el de `fondo-giro` (450 ms, saliendo a toda velocidad y frenando al llegar).

Es nativo (Rust sin dependencias externas, OpenGL), no un navegador. En reposo no gasta CPU: solo
dibuja mientras dura el vuelo (~0,5 s). Nace de la unión de `fondo-giro` y `mapa-mundial`.

## Instalar

Paquetes (Debian/Ubuntu) y [Rust](https://rustup.rs):

```bash
sudo apt install build-essential libgl-dev libx11-dev libxrandr-dev libxext-dev zlib1g-dev
```

```bash
./instalar.sh                  # compila, instala en ~/.local y lo inicia
./instalar.sh --autoarranque   # además, arranca con tu sesión
./desinstalar.sh               # lo quita todo; tu fondo de XFCE nunca se toca
```

Si `fondo-giro` sigue en marcha, ambos son ventanas de escritorio y se verá la que quede encima:
`pkill -x fondo-giro` para dejar solo este.

## Uso

Cambia de área de trabajo (Ctrl+Alt+→/←, el selector del panel, la rueda sobre el escritorio…) y la
vista vuela a otro punto. Con varios monitores, cada uno vuela a su propio destino.

Los destinos se eligen al azar con tierra a la vista, sin polos ni vacíos de mar, evitando repetir
los 6 últimos. El ancho de la vista va de 80° a 100° (siempre un continente o varios; con `zoom_min 30` ves
regiones y con `zoom_max 320` casi todo el mundo), repartido de forma logarítmica entre ambos. Los vuelos largos se alejan para ganar perspectiva (zoom van Wijk–Nuij) y los cortos
apenas cambian de escala.

Para disparar un vuelo sin cambiar de área:

```bash
xprop -root -f _FONDO_MAPA_VOLAR 32c -set _FONDO_MAPA_VOLAR 1
```

## Ajustes

`~/.local/share/fondo-mapa/fondo-mapa.conf` (se lee al arrancar: `pkill -x fondo-mapa; fondo-mapa &`):

| ajuste | por defecto | qué hace |
|---|---|---|
| `duracion` | 450 | ms de cada vuelo, el mismo en todos (igual que fondo-giro) |
| `curva` | 4 | frenada: la vista sale a toda velocidad y va frenando (1 = constante, 0.1–20) |
| `zoom_min` / `zoom_max` | 80 / 100 | grados de ancho de la vista más cercana / más lejana a la que se llega (320 ≈ todo el mapa). Aunque pongas menos, nunca se acerca más de ~10° a 1280 px (nivel 7,5) |
| `etiquetas` | 1 | nombres de países, ciudades, mares… |
| `estados` | 1 | provincias y estados |
| `relieve` | 1 | montañas sombreadas |
| `lineas` | 1.0 | grosor de las líneas (1.5 en pantallas muy densas) |
| `husos` | 1 | contorno discontinuo de los husos horarios reales (los 119 de Natural Earth), en rojo |
| `horas` | 1 | regla UTC en el borde superior de la vista: «UTC», «+1», «−3»… sobre cada meridiano de 15° (a 70 px o más entre husos, «UTC+1») |
| `reloj` | 1 | la hora actual de cada huso, en una segunda línea bajo su etiqueta (solo con 56 px o más entre husos; se actualiza cada minuto) |
| `suavizado` | 0 | 0 = líneas alisadas (rápido); 2/4 = multimuestra (más fino, 2–3× más lento en gráficas Intel antiguas) |

Opciones de línea de órdenes: `-d carpeta` (datos), `-t ms` (duración), `-s semilla` (destinos
repetibles), `-v` (informa de cada vuelo).

## Husos horarios

Igual que en mapa-mundial: los límites de los husos van en rojo discontinuo (algo más marcados que
allí, para que se vean de lejos) y arriba, bajo el panel, una regla con la hora UTC de cada meridiano
de 15° y, debajo, la hora que es ahora en ese huso (`14:05`), cada etiqueta dentro de un recuadro
redondeado blanco con borde azul oscuro. La regla se desliza con el mapa durante el vuelo; si los husos
quedan a menos de 44 px se quitan los impares y a menos de 22 px, todos, y la hora solo aparece con
56 px o más entre husos. Los nombres del mapa se apartan de la regla. Cuesta
menos de 0,3 ms por cuadro; el reloj despierta al programa al empezar cada minuto (el resto del
tiempo sigue durmiendo, sin gastar CPU). La hora sale del reloj del sistema en UTC más el desfase
de cada meridiano; los husos con media hora (India, +5:30) no tienen etiqueta propia.

## Cómo está hecho

- `herramientas/generar.py` lee el `index.html` y el `relieve.webp` de mapa-mundial y escribe
  `assets/` (mapa vectorial binario, relieve y atlas de letras). Solo hace falta repetirlo si cambia
  mapa-mundial: `herramientas/generar.py [../mapa-mundial] [--texto 1.2]` (necesita `python3-pil` y
  `fonts-dejavu-core`). Los `assets/` ya están generados.
- El relleno de países es vectorial: relleno par/impar con el búfer de plantilla (sin triangular),
  con descarte por caja de cada anillo, así que se ve nítido a cualquier zoom y vuela con ~5 ms por
  cuadro a 1280×720 en una Intel HD 4000.
- Los nombres se colocan con el mismo algoritmo de mapa-mundial (rejilla de colisiones, capitales →
  países → mares → ciudades → regiones…) y se ocultan durante el vuelo con un fundido.
- Ventana tipo `_NET_WM_WINDOW_TYPE_DESKTOP` por monitor (XRandR), sin entrada (XShape), y se
  recrean si cambian los monitores. Una sola instancia a la vez.

## Pruebas

```bash
cargo test --release           # vuelos, destinos, límites de cámara y colocación de nombres
python3 -I pruebas/robustez.py # datos dañados, ajustes absurdos, dibujo sin ventana, instalador
```

Para ver el dibujo sin tocar el escritorio (usa un pbuffer):

```bash
target/release/fondo-mapa --captura mapa.ppm -c 35,135,25 -r 1600x900   # lat,lon,grados de ancho
target/release/fondo-mapa --serie vuelo --de 40,-3,20 --a 35,135,20 -n 24
target/release/fondo-mapa --medir -r 1920x1080                          # tiempos por cuadro
target/release/fondo-mapa --captura mapa.ppm -c 45,20,90 --hora 14:05   # reloj fijo a las 14:05 UTC (por defecto 12:00)
```

## Límites

- Solo X11 (no Wayland), con GLX y OpenGL 1.x/2.x; probado en XFCE con xfwm4.
- Los datos del mapa son los de mapa-mundial (Natural Earth, escala media): a zoom muy cercano no hay
  más detalle que ese.
- No cambia de destino por tiempo, solo al cambiar de área de trabajo.
