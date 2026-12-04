//! Estado de git de un proyecto, leído en vivo. Lo que git ya sabe (último commit, si hay
//! cambios sin guardar o sin subir) no se anota en la memoria: se pregunta, y nunca queda viejo.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Commit {
    pub hash: String,
    /// Segundos desde 1970.
    pub fecha: i64,
    pub mensaje: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EstadoGit {
    pub rama: String,
    pub ultimo: Option<Commit>,
    /// Archivos con cambios sin commit (rutas relativas; los sin seguimiento llevan `?`).
    pub sin_commit: Vec<String>,
    /// Rama remota que sigue (`origin/main`), si hay.
    pub upstream: Option<String>,
    /// Commits locales que no están en el remoto / del remoto que no están aquí.
    pub adelante: usize,
    pub atras: usize,
}

impl EstadoGit {
    /// Lee la salida de `git status --porcelain=v2 --branch`.
    pub fn desde_porcelana(salida: &str) -> Self {
        let mut e = EstadoGit::default();
        for l in salida.lines() {
            if let Some(r) = l.strip_prefix("# branch.head ") {
                e.rama = r.trim().to_string();
            } else if let Some(r) = l.strip_prefix("# branch.upstream ") {
                e.upstream = Some(r.trim().to_string());
            } else if let Some(r) = l.strip_prefix("# branch.ab ") {
                for p in r.split_whitespace() {
                    if let Some(n) = p.strip_prefix('+') {
                        e.adelante = n.parse().unwrap_or(0);
                    } else if let Some(n) = p.strip_prefix('-') {
                        e.atras = n.parse().unwrap_or(0);
                    }
                }
            } else if let Some(r) = l.strip_prefix("? ") {
                e.sin_commit.push(format!("? {r}"));
            } else if l.starts_with("1 ") || l.starts_with("u ") {
                // 1 XY sub mH mI mW hH hI ruta
                if let Some(ruta) = l.splitn(9, ' ').nth(8) {
                    e.sin_commit.push(ruta.to_string());
                }
            } else if l.starts_with("2 ") {
                // 2 XY sub mH mI mW hH hI Xscore ruta\torigen
                if let Some(ruta) = l.splitn(10, ' ').nth(9) {
                    e.sin_commit.push(ruta.split('\t').next().unwrap_or(ruta).to_string());
                }
            }
        }
        e
    }

    /// Lee la salida de `git log -1 --format=%h%x1f%ct%x1f%s`.
    pub fn con_ultimo(mut self, salida: &str) -> Self {
        let mut p = salida.trim().splitn(3, '\u{1f}');
        if let (Some(h), Some(f), Some(m)) = (p.next(), p.next(), p.next()) {
            self.ultimo = Some(Commit { hash: h.to_string(), fecha: f.parse().unwrap_or(0), mensaje: m.to_string() });
        }
        self
    }

    /// Una línea: rama, último commit con su edad, lo que falta guardar y subir.
    pub fn resumen(&self, ahora: i64) -> String {
        let mut partes = vec![format!("rama {}", if self.rama.is_empty() { "?" } else { &self.rama })];
        match &self.ultimo {
            Some(c) => partes.push(format!(
                "último commit {} «{}» {}",
                c.hash,
                crate::texto::recortar(&c.mensaje, 60),
                hace(ahora - c.fecha)
            )),
            None => partes.push("sin commits".into()),
        }
        let n = self.sin_commit.len();
        partes.push(match n {
            0 => "todo guardado".into(),
            1 => "1 archivo sin commit".into(),
            _ => format!("{n} archivos sin commit"),
        });
        match &self.upstream {
            None => partes.push("sin remoto (nada subido)".into()),
            Some(u) if self.adelante > 0 => partes.push(format!("{} commits sin push a {u}", self.adelante)),
            Some(u) => partes.push(format!("al día con {u}")),
        }
        if self.atras > 0 {
            partes.push(format!("{} commits del remoto por bajar", self.atras));
        }
        partes.join(" · ")
    }
}

/// «hace 3 h», «hace 2 días».
pub fn hace(segundos: i64) -> String {
    let s = segundos.max(0);
    match s {
        0..=89 => "hace un momento".into(),
        90..=5399 => format!("hace {} min", (s + 30) / 60),
        5400..=129_599 => format!("hace {} h", (s + 1800) / 3600),
        _ => format!("hace {} días", (s + 43_200) / 86_400),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_porcelana() {
        let salida = "# branch.oid abc\n# branch.head master\n# branch.upstream origin/master\n# branch.ab +2 -1\n\
1 .M N... 100644 100644 100644 aaa bbb crates/cli/src/hooks.rs\n\
2 R. N... 100644 100644 100644 aaa bbb R100 nuevo.rs\tviejo.rs\n\
? docs/nuevo.md\n";
        let e = EstadoGit::desde_porcelana(salida).con_ultimo("e17c112\u{1f}1000\u{1f}Contexto que se paga solo");
        assert_eq!(e.rama, "master");
        assert_eq!(e.sin_commit, vec!["crates/cli/src/hooks.rs", "nuevo.rs", "? docs/nuevo.md"]);
        assert_eq!((e.adelante, e.atras), (2, 1));
        let r = e.resumen(1000 + 7200);
        assert!(r.contains("e17c112") && r.contains("hace 2 h"), "{r}");
        assert!(r.contains("3 archivos sin commit") && r.contains("2 commits sin push") && r.contains("1 commits del remoto"), "{r}");
    }

    #[test]
    fn sin_remoto() {
        let e = EstadoGit::desde_porcelana("# branch.head main\n");
        assert!(e.resumen(0).contains("sin remoto"));
        assert!(e.resumen(0).contains("todo guardado"));
    }
}
