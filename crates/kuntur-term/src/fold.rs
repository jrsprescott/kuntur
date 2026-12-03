//! Comandos plegados: la salida de un bloque plegado no se muestra (queda solo su encabezado, la
//! línea del prompt con el comando). La cuadrícula del emulador no cambia: aquí solo se decide qué
//! línea absoluta (ver [`crate::shell::AbsPoint`]) va en cada fila de la pantalla.
//!
//! - **Siguiendo la salida** (historial sin desplazar): la pantalla termina en la última línea y
//!   las filas que libera lo plegado se llenan con historial de arriba.
//! - **Leyendo el historial** (desplazado): la pantalla empieza en la línea de arriba y sigue hacia
//!   abajo saltando lo plegado; si se llega al final, se vuelve al primer caso.
//! - Si no alcanza el historial, la pantalla empieza en la primera línea y sobran filas abajo.

/// Líneas ocultas: rangos `(primera, última)` inclusivos, ordenados y sin solaparse.
pub type Hidden = [(i64, i64)];

/// Si `line` está oculta, el rango que la oculta.
fn hiding(hidden: &Hidden, line: i64) -> Option<(i64, i64)> {
    hidden.iter().copied().find(|&(a, b)| (a..=b).contains(&line))
}

/// La línea visible siguiente a `line` (hacia abajo con `down`), o `None` si se sale de `0..=last`.
fn next_visible(hidden: &Hidden, line: i64, down: bool, last: i64) -> Option<i64> {
    let mut l = if down { line + 1 } else { line - 1 };
    while let Some((a, b)) = hiding(hidden, l) {
        l = if down { b + 1 } else { a - 1 };
    }
    (0..=last).contains(&l).then_some(l)
}

/// La primera línea visible desde `line` (ella misma si no está oculta), en la dirección dada.
fn visible_from(hidden: &Hidden, line: i64, down: bool, last: i64) -> Option<i64> {
    match hiding(hidden, line) {
        None => (0..=last).contains(&line).then_some(line),
        Some(_) => next_visible(hidden, line, down, last),
    }
}

/// Qué línea absoluta va en cada una de las `rows` filas (`None`: fila vacía, después del final).
/// `last` es la última línea que existe; `top` es la línea de arriba si se está leyendo el
/// historial (`None` si se sigue la salida).
pub fn view_lines(hidden: &Hidden, last: i64, rows: usize, top: Option<i64>) -> Vec<Option<i64>> {
    if let Some(top) = top
        && let Some(first) = visible_from(hidden, top, true, last)
    {
        let mut out = vec![Some(first)];
        let mut line = first;
        while out.len() < rows {
            match next_visible(hidden, line, true, last) {
                Some(l) => {
                    out.push(Some(l));
                    line = l;
                }
                // Se llegó al final: la pantalla termina en la última línea.
                None => return view_lines(hidden, last, rows, None),
            }
        }
        return out;
    }
    let mut out = Vec::with_capacity(rows);
    let mut line = visible_from(hidden, last, false, last);
    while out.len() < rows {
        match line {
            Some(l) => {
                out.push(Some(l));
                line = next_visible(hidden, l, false, last);
            }
            None => break,
        }
    }
    out.reverse();
    // No alcanzó el historial: arriba la primera línea, abajo filas vacías.
    out.resize(rows, None);
    out
}

/// La línea a la que se llega moviéndose `n` líneas visibles desde `from` (negativo: hacia
/// arriba), sin salir de `0..=last`.
pub fn step(hidden: &Hidden, from: i64, n: i64, last: i64) -> i64 {
    let down = n > 0;
    let mut line = from;
    for _ in 0..n.unsigned_abs() {
        match next_visible(hidden, line, down, last) {
            Some(l) => line = l,
            None => break,
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::{step, view_lines};

    fn lines(v: &[Option<i64>]) -> Vec<i64> {
        v.iter().map(|l| l.unwrap_or(-1)).collect()
    }

    #[test]
    fn sin_pliegues_es_la_pantalla_de_siempre() {
        assert_eq!(lines(&view_lines(&[], 9, 4, None)), vec![6, 7, 8, 9]);
        assert_eq!(lines(&view_lines(&[], 9, 4, Some(2))), vec![2, 3, 4, 5]);
    }

    #[test]
    fn siguiendo_la_salida_lo_plegado_trae_historial_de_arriba() {
        // Líneas 0..=19; plegadas 14..=17 (la salida de un comando que empieza en 13).
        let v = view_lines(&[(14, 17)], 19, 6, None);
        assert_eq!(lines(&v), vec![10, 11, 12, 13, 18, 19]);
        // Sigue funcionando con la última línea plegada.
        assert_eq!(lines(&view_lines(&[(17, 19)], 19, 3, None)), vec![14, 15, 16]);
    }

    #[test]
    fn leyendo_el_historial_salta_lo_plegado_hacia_abajo() {
        let v = view_lines(&[(4, 7), (10, 11)], 30, 6, Some(2));
        assert_eq!(lines(&v), vec![2, 3, 8, 9, 12, 13]);
        // Arriba dentro de lo plegado: empieza en la siguiente visible.
        assert_eq!(lines(&view_lines(&[(4, 7)], 30, 2, Some(5))), vec![8, 9]);
    }

    #[test]
    fn al_llegar_al_final_se_pega_a_la_ultima_linea() {
        let v = view_lines(&[(4, 7)], 12, 5, Some(9));
        assert_eq!(lines(&v), vec![8, 9, 10, 11, 12]);
    }

    #[test]
    fn sin_historial_suficiente_sobran_filas_abajo() {
        // 12 líneas, 4 plegadas, 10 filas: 8 líneas y 2 filas vacías.
        let v = view_lines(&[(1, 4)], 11, 10, None);
        assert_eq!(lines(&v), vec![0, 5, 6, 7, 8, 9, 10, 11, -1, -1]);
    }

    #[test]
    fn desplazarse_salta_lo_plegado() {
        let hidden = [(4, 7)];
        assert_eq!(step(&hidden, 3, 1, 20), 8);
        assert_eq!(step(&hidden, 8, -1, 20), 3);
        assert_eq!(step(&hidden, 9, -3, 20), 2);
        // Sin salir de los extremos.
        assert_eq!(step(&hidden, 1, -5, 20), 0);
        assert_eq!(step(&hidden, 18, 5, 20), 20);
    }
}
