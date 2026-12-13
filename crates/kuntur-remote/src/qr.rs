//! Código QR de la URL de emparejamiento, como una matriz de módulos (la vista lo dibuja con
//! rectángulos). Usa `qrcodegen` (la implementación de referencia de Nayuki: un archivo, sin
//! dependencias): escribir un codificador propio (Reed-Solomon, máscaras, versiones) son cientos de
//! líneas sin ventaja.

use qrcodegen::{QrCode, QrCodeEcc};

/// Matriz cuadrada del código: `modules[y][x]` = módulo oscuro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrMatrix {
    pub size: usize,
    pub modules: Vec<Vec<bool>>,
}

impl QrMatrix {
    /// Tramos oscuros de cada fila: `(y, x inicial, largo)`. Dibujar tramos en vez de módulos
    /// sueltos reduce los rectángulos a la mitad o menos.
    pub fn runs(&self) -> Vec<(usize, usize, usize)> {
        let mut out = Vec::new();
        for (y, row) in self.modules.iter().enumerate() {
            let mut x = 0;
            while x < row.len() {
                if row[x] {
                    let start = x;
                    while x < row.len() && row[x] {
                        x += 1;
                    }
                    out.push((y, start, x - start));
                } else {
                    x += 1;
                }
            }
        }
        out
    }
}

/// Codifica `text` con corrección media (se lee bien en una pantalla). `None` si no entra.
pub fn encode(text: &str) -> Option<QrMatrix> {
    let qr = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let n = qr.size();
    let size = usize::try_from(n).ok()?;
    let modules = (0..n).map(|y| (0..n).map(|x| qr.get_module(x, y)).collect()).collect();
    Some(QrMatrix { size, modules })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codifica_la_url_de_emparejamiento() {
        let m = encode("http://192.168.100.200:8765/?t=0123456789abcdef0123456789abcdef").unwrap();
        // Versión 6 o menos (≤ 41 módulos): se dibuja chico y se escanea fácil.
        assert!(m.size >= 21 && m.size <= 41, "tamaño {}", m.size);
        assert_eq!(m.modules.len(), m.size);
        assert!(m.modules.iter().all(|r| r.len() == m.size));
        // Los tres patrones de posición: esquinas oscuras.
        assert!(m.modules[0][0] && m.modules[0][m.size - 1] && m.modules[m.size - 1][0]);
    }

    #[test]
    fn tramos_cubren_los_modulos_oscuros() {
        let m = encode("hola").unwrap();
        let dark: usize = m.modules.iter().flatten().filter(|&&d| d).count();
        let covered: usize = m.runs().iter().map(|r| r.2).sum();
        assert_eq!(dark, covered);
        assert!(m.runs().len() < dark);
    }

    #[test]
    fn texto_demasiado_largo_no_entra() {
        assert_eq!(encode(&"x".repeat(5000)), None);
    }
}
