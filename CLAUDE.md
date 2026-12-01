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
  También apagados, por las convenciones de GPUI o por decisión del proyecto (cada uno con su motivo
  en `Cargo.toml` / `clippy.toml`): `wildcard_imports`, `elided_lifetimes_in_paths`,
  `as_conversions`, `cast_precision_loss`, `assert_is_empty` y `used_underscore_binding`;
  `max-fn-params-bools = 1` y `too-many-lines-threshold = 150`.
- Desde 2026-12-01 el workspace pasa `clippy -- -D warnings` con 0 advertencias: mantenerlo así.
- Decimal → entero en `kuntur-app`: usar `crate::num` (`round_u64`, `floor_usize`, `to_f32`…), no `as`.
- Referencia de estilo: Microsoft Pragmatic Rust Guidelines,
  <https://microsoft.github.io/rust-guidelines/agents/all.txt>
