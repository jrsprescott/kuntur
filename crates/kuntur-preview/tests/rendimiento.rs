//! Límites de rendimiento de los colores (como los de rscode: una tecla debe responder en menos de
//! un cuadro, 16 ms). Medir en modo debug no dice nada, así que van ignoradas; se corren con
//!
//! ```sh
//! cargo test -p kuntur-preview --release --test rendimiento -- --ignored --nocapture
//! ```
//!
//! - Una tecla en el editor (coloreado incremental, archivo de 1 MB): debe caber en 16 ms.
//! - Colorear de una vez (vista previa, en segundo plano): se informa la velocidad (MB/s).

use std::path::Path;
use std::time::{Duration, Instant};

use kuntur_preview::{Lang, Progress};

/// Código Rust realista repetido hasta `bytes`.
fn rust_source(bytes: usize) -> String {
    let unit = include_str!("datos/ejemplo.rs");
    let mut s = String::with_capacity(bytes + unit.len());
    while s.len() < bytes {
        s.push_str(unit);
    }
    s
}

/// Mejor de 5 (quita el ruido de otros procesos).
fn best_of(text: &str, lang: Lang) -> Duration {
    let lines: Vec<&str> = text.split('\n').collect();
    (0..5)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(lang.highlight_lines(&lines));
            t.elapsed()
        })
        .min()
        .unwrap_or_default()
}

#[test]
#[ignore = "medición: correr en release con --ignored"]
fn una_tecla_cabe_en_un_cuadro() {
    // Lo que hace el editor en cada tecla: partir el texto en líneas y poner al día los colores.
    const BUDGET: Duration = Duration::from_millis(6);
    let lang = Lang::for_path(Path::new("a.rs"), "").unwrap();
    let text = rust_source(1024 * 1024);
    let mut h = lang.highlighter();
    let t = Instant::now();
    while h.update(&text.split('\n').collect::<Vec<_>>(), usize::MAX) == Progress::Partial {}
    println!("Abrir 1 MB de {} (en segundo plano): {:?}", lang.name(), t.elapsed());

    let mut lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let mut worst = Duration::ZERO;
    for i in 0..50 {
        let at = lines.len() * i / 50;
        lines[at].push('x');
        let t = Instant::now();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let progress = h.update_for(&refs, BUDGET);
        worst = worst.max(t.elapsed());
        assert_eq!(progress, Progress::Done);
    }
    println!("Peor tecla en 1 MB: {worst:?}");
    assert!(worst < Duration::from_millis(16), "{worst:?}");

    // Peor caso: abrir un comentario de bloque arriba (todo lo de abajo cambia de color): se corta
    // en el presupuesto y lo demás sigue en segundo plano.
    lines.insert(1, "/*".into());
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let t = Instant::now();
    assert_eq!(h.update_for(&refs, BUDGET), Progress::Partial);
    let took = t.elapsed();
    println!("Abrir /* arriba (tope {BUDGET:?} por tecla): {took:?}");
    assert!(took < Duration::from_millis(16), "{took:?}");
}

#[test]
#[ignore = "medición: correr en release con --ignored"]
fn velocidad_en_archivos_grandes() {
    for (name, first) in [("a.rs", ""), ("a.json", ""), ("a.md", "")] {
        let lang = Lang::for_path(Path::new(name), first).unwrap();
        let text = match name {
            "a.json" => {
                r#"{"clave": [1, 2.5, true, null, "texto \"con\" escapes"], "otro": {"a": 1}},"#.repeat(200 * 1024 / 70)
            }
            "a.md" => {
                "# Título\n\nTexto con **negrita**, `código` y [enlace](https://x).\n\n```rust\nlet a = 1;\n```\n"
                    .repeat(200 * 1024 / 80)
            }
            _ => rust_source(200 * 1024),
        };
        best_of("x", lang);
        // Velocidad de syntect sin tope (con el coloreador incremental).
        let lines: Vec<&str> = text.split('\n').collect();
        let t = Instant::now();
        while lang.highlighter().update(&lines, usize::MAX) == Progress::Partial {}
        let raw = t.elapsed();
        let mbs = text.len() as f64 / 1_048_576.0 / raw.as_secs_f64();
        // La vista previa: syntect con tope de tiempo o el tokenizador propio.
        let took = best_of(&text, lang);
        println!(
            "{} ({} KB): syntect {raw:?} ({mbs:.1} MB/s); vista previa {took:?}",
            lang.name(),
            text.len() / 1024
        );
        assert!(took < Duration::from_millis(600), "{took:?}");
    }
}
