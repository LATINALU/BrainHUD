//! Sincronía de la bóveda de contexto entre varias PCs: qué hacer con cada archivo al subir.
//!
//! Cada PC recuerda la **base**: la huella de cada archivo tal como quedó en el repo la última vez
//! que esa PC subió o bajó. Con ella se sabe quién cambió desde entonces:
//! - solo esta PC → se sube lo local;
//! - solo el repo (otra PC) → el repo gana, no se pisa, y se trae a esta PC;
//! - los dos, o no hay base → conflicto: los índices (`MEMORY.md`) se combinan línea por línea;
//!   el resto lo gana la versión más nueva por fecha y la otra se respalda.
//!
//! Las diferencias de saltos de línea (CRLF/LF) y de espacios al final de línea no cuentan como
//! cambio: así dos PCs con el mismo texto no se pisan una a la otra en cada subida.

use std::collections::HashSet;

/// Qué hacer con un archivo del plan de subida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// El repo ya tiene lo mismo.
    Igual,
    /// Se escribe lo local en el repo.
    Subir,
    /// El repo es más nuevo: se deja y se trae a esta PC.
    Traer,
    /// Los dos cambiaron (o no hay base) y gana lo local por ser más nuevo; lo del repo se respalda.
    GanaLocal,
    /// Los dos cambiaron (o no hay base) y gana el repo por ser más nuevo; lo local se respalda.
    GanaRepo,
    /// Índice con cambios de los dos lados: este texto va al repo y a esta PC.
    Combinar(String),
}

/// Una versión de un archivo: su texto y cuándo cambió (segundos Unix; 0 si no se sabe).
#[derive(Debug, Clone, Copy)]
pub struct Version<'a> {
    pub texto: &'a str,
    pub fecha: u64,
}

/// El texto sin diferencias que no importan: CRLF → LF, sin espacios al final de cada línea ni
/// líneas vacías al final.
pub fn canonico(texto: &str) -> String {
    let mut s: String = texto.lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
    s.truncate(s.trim_end().len());
    s
}

/// Huella estable del texto canónico (FNV-1a de 64 bits, en hexadecimal). No es criptográfica:
/// solo sirve para saber si un archivo cambió desde la base.
pub fn huella(texto: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in canonico(texto).bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// `MEMORY.md` en cualquier carpeta: un índice de una línea por nota, que se puede combinar.
pub fn es_indice(destino: &str) -> bool {
    destino.rsplit('/').next() == Some("MEMORY.md")
}

/// Decide qué hacer con un archivo. `repo` es `None` si el repo todavía no lo tiene; `base` es la
/// huella que esta PC anotó la última vez que sincronizó (o `None` si nunca).
pub fn decidir(destino: &str, local: Version<'_>, repo: Option<Version<'_>>, base: Option<&str>) -> Decision {
    let Some(repo) = repo else { return Decision::Subir };
    let (hl, hr) = (huella(local.texto), huella(repo.texto));
    if hl == hr {
        return Decision::Igual;
    }
    match base {
        Some(b) if b == hr => return Decision::Subir,
        Some(b) if b == hl => return Decision::Traer,
        _ => {}
    }
    let local_mas_nuevo = local.fecha >= repo.fecha;
    if es_indice(destino) {
        let (nuevo, viejo) = if local_mas_nuevo { (local.texto, repo.texto) } else { (repo.texto, local.texto) };
        return Decision::Combinar(combinar_indice(nuevo, viejo));
    }
    if local_mas_nuevo {
        Decision::GanaLocal
    } else {
        Decision::GanaRepo
    }
}

/// La clave de una línea de índice: el primer enlace (`[título](nota.md)`) si tiene; si no, la
/// línea normalizada. Así una misma nota con la descripción cambiada no sale dos veces.
fn clave(linea: &str) -> String {
    if let Some(i) = linea.find("](") {
        let resto = &linea[i + 2..];
        if let Some(f) = resto.find(')') {
            let objetivo = resto[..f].trim().trim_start_matches("./");
            if !objetivo.is_empty() {
                return format!("enlace:{objetivo}");
            }
        }
    }
    format!("linea:{}", crate::contexto::normalizar(linea))
}

/// Combina dos índices: todas las líneas del más nuevo, en su orden, y al final las del más viejo
/// cuyas notas el nuevo no menciona. No se pierde ninguna entrada de ninguna PC.
pub fn combinar_indice(nuevo: &str, viejo: &str) -> String {
    let nuevo = canonico(nuevo);
    let mut vistas: HashSet<String> = nuevo.lines().filter(|l| !l.trim().is_empty()).map(clave).collect();
    let mut s = nuevo;
    for l in canonico(viejo).lines().filter(|l| !l.trim().is_empty()) {
        if vistas.insert(clave(l)) {
            if !s.is_empty() {
                s.push('\n');
            }
            s.push_str(l);
        }
    }
    s.push('\n');
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn v(texto: &str, fecha: u64) -> Version<'_> {
        Version { texto, fecha }
    }

    #[test]
    fn los_saltos_de_linea_y_espacios_al_final_no_cuentan_como_cambio() {
        assert_eq!(huella("a  \r\nb\r\n\r\n"), huella("a\nb"));
        assert_ne!(huella("a\nb"), huella("a\nc"));
        assert_eq!(decidir("x.md", v("a \r\n", 9), Some(v("a\n", 1)), None), Decision::Igual);
    }

    #[test]
    fn si_el_repo_no_lo_tiene_se_sube() {
        assert_eq!(decidir("x.md", v("a", 0), None, None), Decision::Subir);
    }

    #[test]
    fn si_solo_cambio_esta_pc_se_sube() {
        let base = huella("viejo");
        assert_eq!(decidir("x.md", v("nuevo", 1), Some(v("viejo", 9)), Some(&base)), Decision::Subir);
    }

    #[test]
    fn si_solo_cambio_otra_pc_no_se_pisa_y_se_trae() {
        let base = huella("viejo");
        // Aunque lo local tenga fecha más nueva (se tocó sin cambiar), manda la base.
        assert_eq!(decidir("x.md", v("viejo", 99), Some(v("de otra pc", 1)), Some(&base)), Decision::Traer);
    }

    #[test]
    fn si_cambiaron_los_dos_gana_el_mas_nuevo() {
        let base = huella("viejo");
        assert_eq!(decidir("x.md", v("mio", 20), Some(v("suyo", 10)), Some(&base)), Decision::GanaLocal);
        assert_eq!(decidir("x.md", v("mio", 10), Some(v("suyo", 20)), Some(&base)), Decision::GanaRepo);
        assert_eq!(decidir("x.md", v("mio", 10), Some(v("suyo", 20)), None), Decision::GanaRepo);
    }

    #[test]
    fn los_indices_en_conflicto_se_combinan_sin_perder_entradas() {
        let pc_vieja = "# Índice\n- [A](a.md) — vieja\n- [B](b.md) — b\n";
        let repo = "# Índice\n- [A](a.md) — nueva\n- [C](c.md) — c\n";
        let d = decidir("memoria/brainhud/proyectos/MEMORY.md", v(pc_vieja, 1), Some(v(repo, 5)), None);
        assert_eq!(d, Decision::Combinar("# Índice\n- [A](a.md) — nueva\n- [C](c.md) — c\n- [B](b.md) — b\n".into()));
    }

    #[test]
    fn combinar_no_duplica_lo_que_ya_esta_aunque_cambien_los_espacios() {
        let r = combinar_indice("- [A](./a.md) x\n", "- [A](a.md) y  \r\n\r\n- suelta\n");
        assert_eq!(r, "- [A](./a.md) x\n- suelta\n");
    }

    #[test]
    fn solo_memory_md_es_indice() {
        assert!(es_indice("memoria/claude/C--x/MEMORY.md"));
        assert!(!es_indice("memoria/brainhud/nota.md"));
    }
}
