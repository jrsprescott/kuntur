//! Resolver el conflicto «lo mío vs el disco» por bloques (como el editor de conflictos de VS Code o
//! Paradev): el texto se parte en tramos iguales en los dos lados y bloques distintos, y de cada bloque
//! distinto se elige mi versión, la del disco o las dos.

use similar::{DiffOp, TextDiff};

/// Un tramo del texto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// Igual en los dos lados.
    Same(String),
    /// Distinto: lo que tengo en el editor y lo que hay en el disco (con sus `\n`).
    Conflict { mine: String, disk: String },
}

/// Qué se toma de un bloque distinto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pick {
    #[default]
    Mine,
    Disk,
    /// Primero lo mío y después lo del disco.
    Both,
}

/// Parte los dos textos en tramos iguales y bloques distintos (por líneas; los bloques distintos
/// vecinos se unen en uno).
pub fn pieces(mine: &str, disk: &str) -> Vec<Piece> {
    let diff = TextDiff::from_lines(disk, mine);
    let (old, new) = (diff.old_slices(), diff.new_slices());
    let mut out: Vec<Piece> = Vec::new();
    for op in diff.ops() {
        if let DiffOp::Equal { old_index, len, .. } = *op {
            out.push(Piece::Same(old[old_index..old_index + len].concat()));
            continue;
        }
        let (o, n) = (op.old_range(), op.new_range());
        let (d, m) = (old[o].concat(), new[n].concat());
        if let Some(Piece::Conflict { mine, disk }) = out.last_mut() {
            mine.push_str(&m);
            disk.push_str(&d);
        } else {
            out.push(Piece::Conflict { mine: m, disk: d });
        }
    }
    out
}

/// Cuántos bloques distintos hay.
pub fn conflicts(pieces: &[Piece]) -> usize {
    pieces.iter().filter(|p| matches!(p, Piece::Conflict { .. })).count()
}

/// El texto con lo elegido en cada bloque distinto (`picks` en orden; si falta, lo mío).
pub fn assemble(pieces: &[Piece], picks: &[Pick]) -> String {
    let mut out = String::new();
    let mut k = 0;
    for p in pieces {
        match p {
            Piece::Same(t) => out.push_str(t),
            Piece::Conflict { mine, disk } => {
                match picks.get(k).copied().unwrap_or_default() {
                    Pick::Mine => out.push_str(mine),
                    Pick::Disk => out.push_str(disk),
                    Pick::Both => {
                        out.push_str(mine);
                        // Que lo del disco empiece en su propia línea.
                        if !mine.is_empty() && !mine.ends_with('\n') && !disk.is_empty() {
                            out.push('\n');
                        }
                        out.push_str(disk);
                    }
                }
                k += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISK: &str = "uno\ndos\ntres\ncuatro\ncinco\n";
    const MINE: &str = "uno\nDOS\ntres\ncuatro\ncinco\nseis\n";

    #[test]
    fn todo_mio_o_todo_del_disco_devuelve_cada_lado() {
        let p = pieces(MINE, DISK);
        assert_eq!(conflicts(&p), 2);
        assert_eq!(assemble(&p, &[]), MINE);
        assert_eq!(assemble(&p, &[Pick::Disk, Pick::Disk]), DISK);
    }

    #[test]
    fn se_elige_por_bloque() {
        let p = pieces(MINE, DISK);
        assert_eq!(
            assemble(&p, &[Pick::Disk, Pick::Mine]),
            "uno\ndos\ntres\ncuatro\ncinco\nseis\n"
        );
        assert_eq!(
            assemble(&p, &[Pick::Both, Pick::Disk]),
            "uno\nDOS\ndos\ntres\ncuatro\ncinco\n"
        );
    }

    #[test]
    fn sin_salto_final_y_textos_vacios() {
        let p = pieces("a\nb", "a\nc");
        assert_eq!(assemble(&p, &[Pick::Both]), "a\nb\nc");
        assert_eq!(conflicts(&pieces("igual", "igual")), 0);
        assert_eq!(assemble(&pieces("", "x\n"), &[Pick::Disk]), "x\n");
    }
}
