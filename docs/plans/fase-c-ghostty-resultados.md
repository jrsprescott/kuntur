# Fase C · prueba de `libghostty-vt` (2026-12-20)

Rama `fase/c-ghostty`, código en `spikes/ghostty-vt/` (fuera del workspace). Compara `libghostty-vt` 0.2.2 (Ghostty
1.1.0) con `alacritty_terminal` 0.26, el motor actual de Kuntur.

## Cómo compilar
- Necesita **Zig 0.15.2 exacto** en el PATH (`%LOCALAPPDATA%\Programs\zig-x86_64-windows-0.15.2`). La 0.17.1 no
  sirve con la 0.2.2 publicada (Ghostty usa `@cImport`, que la 0.17 quitó); el README de la rama principal del
  crate pide 0.17, pero eso aún no está publicado. La 0.2.2 **no lee la variable `ZIG`**: solo el PATH.
- En la compilación clona Ghostty con git (commit fijado `a887df4`). Para la CI: instalar Zig 0.15.2 y cachear, o
  usar `GHOSTTY_SOURCE_DIR` con las fuentes guardadas.
- Compila con MSVC (`x86_64-pc-windows-msvc`) sin parches.

```sh
PATH="$LOCALAPPDATA/Programs/zig-x86_64-windows-0.15.2:$PATH" cargo build --release
spike-ghostty-vt alacritty 40
GHOSTTY_SCROLLBACK_BYTES=170000000 spike-ghostty-vt ghostty 40
```

## Resultados (40 MB de salida sintética de agente, 200×50, release, 3 corridas)

| | alacritty_terminal | libghostty-vt |
|---|---|---|
| Parseo | 56–68 MB/s | **209–326 MB/s** (≈3,5×) |
| Memoria con ~100 000 filas de historial | +475 MB | **+163 MB** (≈2,9× menos) |
| Leer todas las celdas visibles (un cuadro) | 0,02 ms | 0,24–0,32 ms (FFI celda a celda) |
| Pantalla final | — | idéntica (solo cambia cómo se entrega la mitad derecha de un carácter ancho) |

- El cuadro de Ghostty es más caro por celda, pero sigue muy por debajo de 1 ms y trae **filas sucias**
  (`RenderState`, `row.dirty()`), así que un cuadro normal solo lee lo que cambió.
- `compress()` devuelve `Unsupported` en esta compilación: los 163 MB son sin comprimir.

## Advertencias
- **API 0.x, sin 1.0** ("breaking changes are expected").
- Tipos **`!Send` y `!Sync`**: el terminal tiene que vivir en un hilo propio. Hoy Kuntur comparte el emulador
  entre el lector del PTY y el render con un `Mutex`; con Ghostty, el lector sería dueño del terminal y el render
  recibiría instantáneas (`RenderState`), que es justo el diseño de la idea 17.
- `TerminalOptions::max_scrollback` cuenta **bytes**, aunque la documentación dice líneas (con 100 000 guardaba 188
  filas). Unos 1,7 KB por fila de 200 columnas.
- No hay callback genérico de OSC. No afecta a Kuntur: `kuntur-term/src/osc.rs` lee OSC 7 / 133 / 7501 antes del
  emulador.
- Gráficos kitty: la función viene activada por defecto, pero no se probó todavía.

## Recomendación
Ghostty gana claro en memoria y en velocidad de parseo, que es lo que más pesa con muchos agentes abiertos. Pero
cambiar de motor es un trabajo grande (todo `kuntur-term`: selección, búsqueda, enlaces, marcas, ratón,
modo alternativo) sobre una API que todavía cambia. Propuesta:
1. Ahora: la **17** (filas sucias y menos tiempo con el candado) y la **20** sobre el motor actual, detrás de una
   interfaz `Engine` en `kuntur-term` que no dependa de alacritty; la **18** (`conpty.dll`) es independiente.
2. Cuando salga `libghostty-vt` 1.0: implementar `Engine` con Ghostty detrás de una función de compilación
   `ghostty` (alacritty de respaldo), medir en Kuntur real y decidir.
