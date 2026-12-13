//! El repositorio privado de contexto: lo que BrainHUD sabe (notas de memoria, fichas de los
//! proyectos propios y de terceros, skills propias) en un repo privado de GitHub, para que una PC
//! nueva tenga el contexto sin copiar el código ni el índice.
//!
//! Aquí solo se decide **qué** viaja y **a dónde**: cada archivo candidato va a una ruta del repo
//! (`memoria/<origen>/…`, `skills/<nombre>/…`), o queda fuera con su motivo:
//! - archivos de secretos (llaves, `.env`, credenciales), como en el acceso remoto;
//! - lo que coincide con la lista de exclusión (en la ruta o en el texto). De fábrica excluye lo
//!   de las notas de voz (grabaciones de personas), que no deberían salir de la PC.
//!
//! A lo que viaja se le tapan los secretos reconocibles del texto ([`Redactor`]).

use crate::remoto::{es_archivo_secreto, Redactor};

/// Exclusión de fábrica: las notas de voz (grabaciones de personas). No el nombre de la app de
/// mensajería sola, que aparece en proyectos sin nada privado (stickers, pedidos por teléfono).
/// Lo propio de cada persona se suma en su `config.json` (`contexto.excluir`).
/// Se comparan normalizadas (ver [`normalizar`]): «Notas_de-Vóz» y «**notas** de voz» también cuentan.
pub const EXCLUIR_DE_FABRICA: &[&str] = &["nota de voz", "notas de voz", "mensaje de voz", "mensajes de voz", "voice note", "voice notes", "voice message"];

/// Nombres que Windows reserva para dispositivos: no se escriben como archivo ni carpeta.
const RESERVADOS: &[&str] = &["con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9"];

/// Texto para comparar: minúsculas, sin acentos y con todo lo que no es letra ni número (guiones,
/// `_`, markdown, saltos de línea, espacios repetidos) hecho un solo espacio.
pub fn normalizar(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut espacio = true;
    for ch in s.chars().flat_map(char::to_lowercase) {
        let ch = match ch {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        };
        if ch.is_alphanumeric() {
            out.push(ch);
            espacio = false;
        } else if !espacio {
            out.push(' ');
            espacio = true;
        }
    }
    out.trim_end().to_string()
}

/// Los índices de memoria: si solo su texto coincide, se quitan esas líneas y el resto viaja.
const INDICES: &[&str] = &["MEMORY.md"];

fn es_indice(destino: &str) -> bool {
    INDICES.iter().any(|i| destino.rsplit('/').next() == Some(*i))
}

/// De dónde sale un archivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origen {
    /// La memoria de BrainHUD (`<datos>/memory`), con las fichas de los proyectos.
    Brainhud,
    /// Una carpeta de memoria de Claude Code (`~/.claude/projects/<carpeta>/memory`).
    Claude(String),
    /// Una skill propia (`~/.claude/skills/<nombre>`).
    Skill(String),
}

/// Un archivo que podría viajar: su ruta relativa dentro de su origen y su texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidato {
    pub origen: Origen,
    pub rel: String,
    pub texto: String,
}

/// Lo que se escribe en el repo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archivo {
    pub destino: String,
    pub contenido: String,
}

/// Lo que se quedó fuera y por qué (para mostrarlo antes de subir).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excluido {
    pub destino: String,
    pub motivo: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub archivos: Vec<Archivo>,
    pub excluidos: Vec<Excluido>,
}

/// Un tramo de ruta que se puede escribir sin salir de la carpeta del repo.
fn tramo_valido(t: &str) -> bool {
    let base = t.split('.').next().unwrap_or("").to_ascii_lowercase();
    !t.is_empty()
        && !t.ends_with(['.', ' '])
        && !t.contains([':', '\\', '\0', '<', '>', '"', '|', '?', '*'])
        && !t.to_ascii_lowercase().starts_with(".git")
        && !RESERVADOS.contains(&base.as_str())
}

/// Ruta del repo para un archivo, con `/`. `None` si la ruta no es segura (absoluta, con `..`…).
pub fn destino(origen: &Origen, rel: &str) -> Option<String> {
    let rel = rel.replace('\\', "/");
    let tramos: Vec<&str> = rel.split('/').collect();
    if rel.starts_with('/') || !tramos.iter().all(|t| tramo_valido(t)) {
        return None;
    }
    let base = match origen {
        Origen::Brainhud => "memoria/brainhud".to_string(),
        Origen::Claude(c) if tramo_valido(c) => format!("memoria/claude/{c}"),
        Origen::Skill(n) if tramo_valido(n) => format!("skills/{n}"),
        Origen::Claude(_) | Origen::Skill(_) => return None,
    };
    Some(format!("{base}/{}", tramos.join("/")))
}

/// Lo inverso de [`destino`], para bajar el repo en otra PC: de qué origen es y su ruta dentro
/// de él. `None` para el README, lo desconocido y cualquier ruta que saldría de su carpeta.
pub fn origen_de(destino_repo: &str) -> Option<(Origen, String)> {
    let partes: Vec<&str> = destino_repo.split('/').collect();
    let (origen, resto) = match partes.as_slice() {
        ["memoria", "brainhud", resto @ ..] => (Origen::Brainhud, resto),
        ["memoria", "claude", c, resto @ ..] => (Origen::Claude((*c).to_string()), resto),
        ["skills", n, resto @ ..] => (Origen::Skill((*n).to_string()), resto),
        _ => return None,
    };
    let rel = resto.join("/");
    // Misma validación que al subir: si `destino` no la acepta, no se escribe.
    (destino(&origen, &rel).as_deref() == Some(destino_repo)).then_some((origen, rel))
}

/// La lista de exclusión ya normalizada (se prepara una vez por plan).
struct Exclusion {
    patrones: Vec<(String, String)>,
}

impl Exclusion {
    fn nueva(excluir: &[String]) -> Self {
        Self { patrones: excluir.iter().map(|p| (p.clone(), normalizar(p))).filter(|(_, n)| !n.is_empty()).collect() }
    }

    /// La primera palabra de la lista que aparece en `texto`, comparando ambos normalizados y por
    /// palabras completas en sus bordes (así «nota de voz» no salta con «anota de vozarrón»).
    fn coincide(&self, texto: &str) -> Option<&str> {
        let t = format!(" {} ", normalizar(texto));
        self.patrones.iter().find(|(_, n)| t.contains(&format!(" {n} "))).map(|(p, _)| p.as_str())
    }
}

/// Destinos a los que apunta una línea de índice (`[título](archivo.md)`), relativos a su carpeta.
fn enlaces(linea: &str, carpeta: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut resto = linea;
    while let Some(i) = resto.find("](") {
        resto = &resto[i + 2..];
        let Some(f) = resto.find(')') else { break };
        let objetivo = resto[..f].trim().trim_start_matches("./");
        if !objetivo.is_empty() && !objetivo.contains("://") {
            v.push(format!("{carpeta}/{objetivo}"));
        }
        resto = &resto[f..];
    }
    v
}

/// Un índice sin las líneas que coinciden con la lista o que enlazan a una nota excluida.
fn sin_lineas(excl: &Exclusion, fuera: &std::collections::HashSet<String>, destino: &str, texto: &str) -> (String, usize) {
    let carpeta = destino.rsplit_once('/').map_or("", |(c, _)| c);
    let (mut n, mut s) = (0, String::with_capacity(texto.len()));
    for l in texto.split_inclusive('\n') {
        if excl.coincide(l).is_some() || enlaces(l, carpeta).iter().any(|e| fuera.contains(e)) {
            n += 1;
        } else {
            s.push_str(l);
        }
    }
    (s, n)
}

/// El nombre propio de un candidato (su ruta y, si tiene, el nombre de su carpeta de origen), sin
/// los prefijos fijos del repo: excluir «memoria» o «skills» no debe sacarlo todo.
fn nombre(c: &Candidato) -> String {
    match &c.origen {
        Origen::Brainhud => c.rel.clone(),
        Origen::Claude(x) | Origen::Skill(x) => format!("{x}/{}", c.rel),
    }
}

/// Qué viaja y qué no, ordenado por ruta.
///
/// Dos pasadas: primero se decide qué notas quedan fuera; después, a los índices se les quitan las
/// líneas que coinciden con la lista **o** que enlazan a una nota que quedó fuera (su título y
/// descripción también hablan de ella).
pub fn planear(candidatos: Vec<Candidato>, excluir: &[String], redactor: &Redactor) -> Plan {
    let excl = Exclusion::nueva(excluir);
    let mut plan = Plan::default();
    let mut indices = Vec::new();
    for c in candidatos {
        let Some(destino) = destino(&c.origen, &c.rel) else {
            plan.excluidos.push(Excluido { destino: c.rel, motivo: "ruta no válida".into() });
            continue;
        };
        if es_archivo_secreto(&destino) {
            plan.excluidos.push(Excluido { destino, motivo: "archivo de secretos".into() });
        } else if let Some(p) = excl.coincide(&nombre(&c)) {
            plan.excluidos.push(Excluido { destino, motivo: format!("lista de exclusión: «{p}» en el nombre") });
        } else if es_indice(&destino) {
            indices.push((destino, c.texto));
        } else if let Some(p) = excl.coincide(&c.texto) {
            plan.excluidos.push(Excluido { destino, motivo: format!("lista de exclusión: «{p}» en el texto") });
        } else {
            plan.archivos.push(Archivo { destino, contenido: redactor.redactar(&c.texto) });
        }
    }
    let fuera: std::collections::HashSet<String> = plan.excluidos.iter().map(|e| e.destino.clone()).collect();
    for (destino, texto) in indices {
        let (limpio, n) = sin_lineas(&excl, &fuera, &destino, &texto);
        if n > 0 {
            plan.excluidos.push(Excluido { destino: destino.clone(), motivo: format!("viaja sin {n} línea(s) de lo excluido") });
        }
        plan.archivos.push(Archivo { destino, contenido: redactor.redactar(&limpio) });
    }
    plan.archivos.sort_by(|a, b| a.destino.cmp(&b.destino));
    plan.archivos.dedup_by(|a, b| a.destino == b.destino);
    plan.excluidos.sort_by(|a, b| a.destino.cmp(&b.destino));
    plan
}

/// El README del repo: qué es y cuánto trae de cada cosa.
pub fn readme(plan: &Plan) -> String {
    let cuenta = |prefijo: &str| plan.archivos.iter().filter(|a| a.destino.starts_with(prefijo)).count();
    format!(
        "# BrainHUD Context Vault\n\n\
         Repositorio **privado**: lo que BrainHUD sabe, sin código ni índice. En una PC nueva:\n\n\
         ```\nbrainhud contexto bajar <dueño>/<este-repo>\n```\n\n\
         | Qué | Archivos |\n|---|---|\n\
         | Notas y fichas de proyectos (`memoria/brainhud`) | {} |\n\
         | Memoria de Claude Code (`memoria/claude`) | {} |\n\
         | Skills propias (`skills`) | {} |\n\n\
         Lo genera `brainhud contexto subir` (también al cerrar cada sesión). No lo edites a mano: se reescribe.\n\
         Quedaron fuera o recortados {} archivo(s) por la lista de exclusión o por ser secretos.\n",
        cuenta("memoria/brainhud/"),
        cuenta("memoria/claude/"),
        cuenta("skills/"),
        plan.excluidos.len()
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn c(origen: Origen, rel: &str, texto: &str) -> Candidato {
        Candidato { origen, rel: rel.into(), texto: texto.into() }
    }

    fn de_fabrica() -> Vec<String> {
        EXCLUIR_DE_FABRICA.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn cada_origen_va_a_su_carpeta_del_repo() {
        assert_eq!(destino(&Origen::Brainhud, "proyectos/tienda.md").unwrap(), "memoria/brainhud/proyectos/tienda.md");
        assert_eq!(destino(&Origen::Claude("C--Users-ana".into()), "MEMORY.md").unwrap(), "memoria/claude/C--Users-ana/MEMORY.md");
        assert_eq!(destino(&Origen::Skill("mi-skill".into()), r"refs\api.md").unwrap(), "skills/mi-skill/refs/api.md");
    }

    #[test]
    fn no_escribe_fuera_del_repo_ni_dentro_de_git() {
        for malo in ["../fuera.md", "/abs.md", "a/../../b.md", "C:/x.md", ".git/config", "a//b.md"] {
            assert_eq!(destino(&Origen::Brainhud, malo), None, "{malo}");
        }
        assert_eq!(destino(&Origen::Skill("..".into()), "SKILL.md"), None);
    }

    #[test]
    fn al_bajar_cada_archivo_vuelve_a_su_origen_y_nada_sale_de_su_carpeta() {
        for (o, rel) in [(Origen::Brainhud, "proyectos/tienda.md"), (Origen::Claude("C--x".into()), "MEMORY.md"), (Origen::Skill("s".into()), "a/b.md")] {
            let d = destino(&o, rel).unwrap();
            assert_eq!(origen_de(&d), Some((o, rel.to_string())));
        }
        for malo in ["README.md", "memoria/brainhud/../x.md", "memoria/claude/../x.md", "skills/../../x.md", "skills/s", "memoria/brainhud/", "otra/x.md"] {
            assert_eq!(origen_de(malo), None, "{malo}");
        }
    }

    #[test]
    fn de_fabrica_deja_fuera_las_notas_de_voz_y_los_secretos() {
        let plan = planear(
            vec![
                c(Origen::Brainhud, "notas_de_voz_referencia.md", "referencia"),
                c(Origen::Brainhud, "personajes.md", "Salen de las Notas de Voz del usuario"),
                c(Origen::Brainhud, "stickers.md", "Stickers de WhatsApp con sonido"),
                c(Origen::Brainhud, "tienda.md", "Tienda en Rust"),
                c(Origen::Skill("x".into()), ".env", "CLAVE=1"),
            ],
            &de_fabrica(),
            &Redactor::nuevo(),
        );
        let van: Vec<&str> = plan.archivos.iter().map(|a| a.destino.as_str()).collect();
        assert_eq!(van, vec!["memoria/brainhud/stickers.md", "memoria/brainhud/tienda.md"], "el nombre de la app solo no es privado");
        assert_eq!(plan.excluidos.len(), 3);
        assert!(plan.excluidos.iter().any(|e| e.destino.ends_with("personajes.md") && e.motivo.contains("notas de voz")), "{:?}", plan.excluidos);
        assert!(plan.excluidos.iter().any(|e| e.motivo == "archivo de secretos"));
    }

    #[test]
    fn el_indice_viaja_sin_las_lineas_de_lo_excluido() {
        let indice = "- [Tienda](tienda.md) — ventas\n- [Voces](voces.md) — notas de voz de la familia\n- [Blog](blog.md)\n";
        let plan = planear(vec![c(Origen::Brainhud, "MEMORY.md", indice)], &de_fabrica(), &Redactor::nuevo());
        assert_eq!(plan.archivos[0].contenido, "- [Tienda](tienda.md) — ventas\n- [Blog](blog.md)\n");
        assert!(plan.excluidos[0].motivo.contains("1 línea"), "{:?}", plan.excluidos);
    }

    #[test]
    fn la_exclusion_no_se_escapa_con_acentos_guiones_markdown_ni_saltos_de_linea() {
        for texto in ["Las **Notas** de Vóz de mamá", "notas-de-voz", "NOTAS_DE_VOZ", "una nota\nde voz", "un Mensaje  de voz"] {
            let plan = planear(vec![c(Origen::Brainhud, "x.md", texto)], &de_fabrica(), &Redactor::nuevo());
            assert!(plan.archivos.is_empty(), "se escapó: {texto:?}");
        }
        let plan = planear(vec![c(Origen::Brainhud, "x.md", "anota de vozarrón")], &de_fabrica(), &Redactor::nuevo());
        assert_eq!(plan.archivos.len(), 1, "solo palabras completas");
    }

    #[test]
    fn el_indice_pierde_tambien_la_linea_que_enlaza_a_una_nota_excluida_por_su_texto() {
        let indice = "- [Familia](familia.md) — grabaciones de Ana\n- [Blog](blog.md)\n";
        let plan = planear(
            vec![c(Origen::Brainhud, "familia.md", "audios: notas de voz"), c(Origen::Brainhud, "MEMORY.md", indice), c(Origen::Brainhud, "blog.md", "x")],
            &de_fabrica(),
            &Redactor::nuevo(),
        );
        let idx = plan.archivos.iter().find(|a| a.destino.ends_with("MEMORY.md")).unwrap();
        assert_eq!(idx.contenido, "- [Blog](blog.md)\n");
    }

    #[test]
    fn excluir_una_palabra_de_la_estructura_no_saca_todo() {
        let plan = planear(vec![c(Origen::Brainhud, "a.md", "x"), c(Origen::Skill("s".into()), "SKILL.md", "y")], &["memoria".into(), "skills".into()], &Redactor::nuevo());
        assert_eq!(plan.archivos.len(), 2);
    }

    #[test]
    fn no_acepta_nombres_reservados_de_windows_ni_puntos_finales() {
        for malo in ["con.md", "NUL", "a/aux.txt", "x.md.", "a /b.md", ".GIT/config", "a?.md"] {
            assert_eq!(destino(&Origen::Brainhud, malo), None, "{malo}");
        }
    }

    #[test]
    fn tapa_los_secretos_del_texto_que_viaja() {
        let texto = "token de prueba:\nGITHUB_TOKEN=ghp_abcdefghijklmnopqrstuvwxyz0123456789\n";
        let plan = planear(vec![c(Origen::Brainhud, "nota.md", texto)], &[], &Redactor::nuevo());
        assert!(!plan.archivos[0].contenido.contains("ghp_abcdefghijklmnopqrstuvwxyz0123456789"), "{}", plan.archivos[0].contenido);
    }

    #[test]
    fn el_readme_cuenta_lo_que_trae() {
        let plan = planear(
            vec![c(Origen::Brainhud, "a.md", "x"), c(Origen::Skill("s".into()), "SKILL.md", "y"), c(Origen::Brainhud, "notas_de_voz.md", "z")],
            &de_fabrica(),
            &Redactor::nuevo(),
        );
        let r = readme(&plan);
        assert!(r.contains("(`memoria/brainhud`) | 1 |") && r.contains("(`skills`) | 1 |"), "{r}");
        assert!(r.contains("Quedaron fuera o recortados 1 archivo"));
    }
}
