# Kuntur

## Rust

Antes de dar por terminada cualquier tarea en Rust, ejecutar y corregir todo lo que falle:

```sh
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```

- Nada de `unwrap()` / `expect()` fuera de tests, salvo invariantes justificadas con un comentario.
- Todo bloque `unsafe` lleva un comentario `// SAFETY:` que explique por qué es seguro.
- Errores: `thiserror` en las librerías, `anyhow` en la aplicación.
- Lints: `[workspace.lints]` en `Cargo.toml` y `clippy.toml` (de BeautifulRust); cada crate los toma con
  `[lints] workspace = true`. Silenciar uno solo con `#[expect(..., reason = "...")]`. Los lints
  pensados para librerías (`missing_docs`, `unreachable_pub`, `exhaustive_enums`,
  `missing_errors_doc`, `missing_panics_doc`) están apagados: Kuntur es una aplicación.
- Pendiente (2026-11-30): al adoptar estos lints quedaron 1657 advertencias en el código existente;
  se corrigen por partes. Hasta entonces, `-D warnings` aplica a lo nuevo: no sumar advertencias en
  los archivos que se tocan.
- Referencia de estilo: Microsoft Pragmatic Rust Guidelines,
  <https://microsoft.github.io/rust-guidelines/agents/all.txt>
