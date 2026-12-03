# Retomar: Ronda 2 de mejoras visuales (nota temporal)

> Nota temporal del 2026-12-03 para seguir desde otra PC. Borrarla cuando se retome.
> Al retomar, decirle a Claude Code: "lee RETOMAR.md y sigamos con la Ronda 2", más los números elegidos.

## Dónde quedó
- **Kuntur 0.3.0 publicada** (rediseño estilo Mac): PR #22, #23 y #24 mergeados en `main`; release `v0.3.0` con
  `kuntur-0.3.0-x86_64.msi`, SHA-256 `A93F36D1FF71DCAA11BAF687364F8C127A0C374B3886BD2AD24A91221722F3D8`.
- **Maquetas de la Ronda 2** en el canvas "Kuntur — rediseño estilo Mac":
  <https://claude.ai/artifact/NCP5B8dxhJcozADvXZ2ZGb> (sección "Ronda 2", artboards `project/R2*.dc.html`).
- Falta **elegir qué propuestas programar**.

## Las 11 propuestas
1. Acciones al pasar el mouse por un comando (copiar, volver a ejecutar, plegar, enviar al agente; si falló,
   "Pedir ayuda a Claude").
2. Barra lateral tipo Finder (Sesiones, Agentes con su estado, Carpetas, Conexiones).
3. Colores de sintaxis en el vistazo rápido y la vista previa: los temas ya traen `[syntax]`, pero `kuntur-config`
   la ignora.
4. Línea de estado con chips (carpeta, rama de git con cambios, agente activo, sesión remota).
5. Menús con teclado (↑ ↓, → submenú, Enter, Esc, escribir para saltar). Hoy solo funcionan con el mouse.
6. "hace 2 min" en los comandos recientes de la paleta: hay que guardar la hora en cada bloque.
7. Animaciones: plegar suave, avisos que se van deslizándose.
8. Sombra del encabezado fijo: GPUI 0.3.14 no tiene `paint_shadows`; imitarla con un degradado.
9. Tema automático (claro/oscuro según Windows) y color de acento de Windows.
10. Bienvenida en una sesión nueva (carpetas recientes, abrir un agente, atajos).
11. Paneles lado a lado en una pestaña.

**Recomendación:** empezar por **1, 2, 3 y 5**. Tocan archivos distintos (`terminal_view/blocks.rs`,
`workspace/side_panel.rs`, `workspace/preview_view.rs` + `kuntur-config`, `menu.rs`) y se pueden repartir entre
agentes en paralelo (worktrees), como en la 0.3.0. Flujo: rama desde `main`, TDD, gate de `CLAUDE.md`, capturas con
`scripts\smoke.ps1`, PR sin mergear.

## Otros pendientes
- Que el job de macOS de la CI corra solo en `main` y en etiquetas: en cada PR se queda en cola por falta de máquinas
  de GitHub y se cancela a los 15 min (no bloquea: es `continue-on-error`).
