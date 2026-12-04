//! El médico de lo citado: cruza las notas con los repositorios reales. Avisa de commits que no
//! están en ningún repositorio, archivos de código que ya no existen, líneas fuera del archivo y
//! anclas corridas (el símbolo que la nota nombra cambió de línea). Un aviso por nota y por tipo.

use std::collections::{HashMap, HashSet};

use brainhud_dominio::citas::{self, Ancla};
use brainhud_dominio::nota::Nota;
use brainhud_dominio::proyecto::{mencionados, Proyecto};
use brainhud_dominio::puertos::{Almacen, LectorRepositorio};
use brainhud_dominio::salud::{Problema, Severidad};
use brainhud_dominio::Resultado;

/// Margen de líneas para no acusar un ancla que se movió apenas.
const MARGEN: u32 = 3;
/// Cuántos ejemplos se nombran en un aviso agrupado.
const EJEMPLOS: usize = 4;

pub struct RevisarCitas<'a, A: Almacen + ?Sized, L: LectorRepositorio + ?Sized> {
    pub almacen: &'a A,
    pub repos: &'a L,
}

/// Una nota con hashes: su índice, las raíces de sus repos y los hashes (línea, hash).
type Citados = (usize, Vec<String>, Vec<(u32, String)>);

/// Lo encontrado en una nota, para agrupar.
#[derive(Default)]
struct Hallazgos {
    commits: Vec<(u32, String)>,
    faltan: Vec<(u32, String)>,
    fuera: Vec<String>,
    corridas: Vec<String>,
}

impl<A: Almacen + ?Sized, L: LectorRepositorio + ?Sized> RevisarCitas<'_, A, L> {
    pub fn ejecutar(&self) -> Resultado<Vec<Problema>> {
        let proyectos: Vec<Proyecto> = self.almacen.proyectos()?.into_iter().map(|r| r.proyecto).collect();
        // Todos los archivos de código indexados, por nombre de archivo (para resolver rutas relativas).
        let mut por_nombre: HashMap<String, Vec<String>> = HashMap::new();
        for p in &proyectos {
            for ruta in self.almacen.archivos_guardados(&p.id)?.into_keys() {
                let nombre = ruta.rsplit('/').next().unwrap_or(&ruta).to_lowercase();
                por_nombre.entry(nombre).or_default().push(ruta);
            }
        }
        let notas = self.almacen.notas()?;
        let mut hallazgos: Vec<Hallazgos> = notas.iter().map(|_| Hallazgos::default()).collect();

        // 1. Commits: primero en los repos de los proyectos que la nota nombra; lo que no aparece ahí,
        //    en todos los repos. Una sola llamada a git por repo y por ronda.
        let mut pedidos: HashMap<String, HashSet<String>> = HashMap::new();
        let mut citados: Vec<Citados> = Vec::new();
        for (i, n) in notas.iter().enumerate() {
            let mut hs = citas::hashes(&n.cuerpo);
            // En la documentación de un proyecto, un hash solo es un commit si la línea lo dice.
            if !n.es_memoria() {
                let lineas: Vec<&str> = n.cuerpo.lines().collect();
                hs.retain(|(l, _)| lineas.get(*l as usize - 1).is_some_and(|t| t.to_lowercase().contains("commit")));
            }
            if hs.is_empty() {
                continue;
            }
            let raices: Vec<String> = self.suyos(n, &proyectos).into_iter().filter(|p| self.repos.es_repositorio(&p.raiz)).map(|p| p.raiz).collect();
            for r in &raices {
                pedidos.entry(r.clone()).or_default().extend(hs.iter().map(|(_, h)| h.clone()));
            }
            citados.push((i, raices, hs));
        }
        let mut existen: HashSet<String> = HashSet::new();
        for (raiz, hs) in &pedidos {
            existen.extend(self.repos.commits_existentes(raiz, &hs.iter().cloned().collect::<Vec<_>>()));
        }
        let pendientes: Vec<String> = citados.iter().flat_map(|(_, _, hs)| hs.iter().map(|(_, h)| h.clone())).filter(|h| !existen.contains(h)).collect::<HashSet<_>>().into_iter().collect();
        if !pendientes.is_empty() {
            for p in proyectos.iter().filter(|p| self.repos.es_repositorio(&p.raiz)) {
                existen.extend(self.repos.commits_existentes(&p.raiz, &pendientes));
            }
        }
        for (i, raices, hs) in citados {
            // Solo se juzga si la nota es de algún proyecto con git (si no, puede ser de otra máquina).
            if raices.is_empty() {
                continue;
            }
            hallazgos[i].commits.extend(hs.into_iter().filter(|(_, h)| !existen.contains(h)));
        }

        // 2. Anclas archivo:línea.
        for (i, n) in notas.iter().enumerate() {
            let suyos = self.suyos(n, &proyectos);
            for a in citas::anclas(&n.cuerpo) {
                if citas::es_ruta_dudosa(&a.ruta) {
                    continue;
                }
                self.revisar_ancla(&a, n.carpeta(), &suyos, &por_nombre, &mut hallazgos[i])?;
            }
        }

        // 3. Un aviso por nota y por tipo.
        let mut out = Vec::new();
        for (n, h) in notas.iter().zip(hallazgos) {
            let lista = |v: &[(u32, String)]| -> String {
                let mut s: Vec<String> = v.iter().take(EJEMPLOS).map(|(l, x)| format!("{x} (l. {l})")).collect();
                if v.len() > EJEMPLOS {
                    s.push(format!("y {} más", v.len() - EJEMPLOS));
                }
                s.join(", ")
            };
            let mut poner = |regla: &str, sev: Severidad, mensaje: String| {
                out.push(Problema { regla: regla.into(), severidad: sev, ruta: n.ruta.clone(), mensaje });
            };
            if !h.commits.is_empty() {
                poner("commit_inexistente", Severidad::Aviso, format!("{} commit(s) que no están en ningún repositorio: {} (¿rebase, otra máquina o mal anotado?)", h.commits.len(), lista(&h.commits)));
            }
            if !h.faltan.is_empty() {
                poner("archivo_inexistente", Severidad::Revisar, format!("cita {} archivo(s) de código que ya no existen: {}", h.faltan.len(), lista(&h.faltan)));
            }
            for f in h.fuera {
                poner("linea_fuera", Severidad::Revisar, f);
            }
            for c in h.corridas {
                poner("ancla_corrida", Severidad::Revisar, c);
            }
        }
        Ok(out)
    }

    /// Proyectos de los que habla la nota: el suyo (si salió de un proyecto) y los que nombra.
    fn suyos(&self, n: &Nota, proyectos: &[Proyecto]) -> Vec<Proyecto> {
        let mut v: Vec<Proyecto> = Vec::new();
        if let Some(p) = n.proyecto.as_ref().and_then(|id| proyectos.iter().find(|x| &x.id == id)) {
            v.push(p.clone());
        }
        for id in mencionados(&format!("{} {} {} {}", n.nombre, n.clave(), n.descripcion, n.cuerpo), proyectos) {
            if let Some(p) = proyectos.iter().find(|x| x.id == id) {
                if !v.iter().any(|s| s.id == p.id) {
                    v.push(p.clone());
                }
            }
        }
        v
    }

    fn revisar_ancla(&self, a: &Ancla, n_carpeta: &str, suyos: &[Proyecto], por_nombre: &HashMap<String, Vec<String>>, h: &mut Hallazgos) -> Resultado<()> {
        let absoluta = a.ruta.starts_with('/') || a.ruta.as_bytes().get(1) == Some(&b':');
        // Dónde está: en disco tal cual, relativa a un proyecto de la nota, o en el índice por nombre y carpetas.
        let mut candidatas: Vec<String> = if absoluta {
            vec![a.ruta.clone()]
        } else {
            suyos.iter().map(|p| format!("{}/{}", p.raiz, a.ruta.trim_start_matches("./"))).collect()
        };
        // Relativa a la carpeta del propio documento (`../lib/x.ts` desde docs/).
        if !absoluta {
            if let Some(c) = resolver_relativa(n_carpeta, &a.ruta) {
                candidatas.insert(0, c);
            }
        }
        let nombre = a.ruta.rsplit('/').next().unwrap_or(&a.ruta).to_lowercase();
        if let Some(rs) = por_nombre.get(&nombre) {
            let mut calzan: Vec<&String> = rs.iter().filter(|r| citas::calza(&a.ruta, r)).collect();
            // Las de los proyectos de la nota primero.
            calzan.sort_by_key(|r| !suyos.iter().any(|p| r.starts_with(&format!("{}/", p.raiz))));
            candidatas.extend(calzan.into_iter().cloned());
        }
        let Some((ruta, total)) = candidatas.iter().find_map(|c| self.repos.lineas(c).map(|t| (c.clone(), t))) else {
            // Solo se afirma que falta lo que el índice conoce y se nombró con carpeta, en una nota de un proyecto.
            // `../algo` que no se resolvió desde el documento sale del proyecto: no se juzga.
            let juzgable = !absoluta && !a.ruta.starts_with("..") && a.ruta.contains('/') && citas::es_codigo_indexable(&a.ruta) && !suyos.is_empty();
            if juzgable
                && !h.faltan.iter().any(|(_, r)| *r == a.ruta)
                // Último intento, en disco y fuera del índice (ejemplos, salidas, carpetas excluidas).
                && !suyos.iter().any(|p| self.repos.buscar(&p.raiz, &a.ruta).is_some())
            {
                h.faltan.push((a.linea_nota, a.ruta.clone()));
            }
            return Ok(());
        };
        if let Some(d) = a.desde {
            if d as usize > total {
                h.fuera.push(format!("línea {}: {}:{d} pero el archivo tiene {total} líneas", a.linea_nota, a.ruta));
                return Ok(());
            }
            // Ancla corrida: el símbolo nombrado está en otra parte del mismo archivo.
            if let Some(nombre) = &a.nombre {
                let mismos: Vec<u32> = self
                    .almacen
                    .simbolos_de_archivo(&ruta)?
                    .into_iter()
                    .filter(|s| &s.simbolo.nombre == nombre)
                    .map(|s| s.simbolo.linea)
                    .collect();
                let hasta = a.hasta.unwrap_or(d);
                if !mismos.is_empty() && !mismos.iter().any(|&l| l + MARGEN >= d && l <= hasta + MARGEN) {
                    let ahora = mismos.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(", ");
                    h.corridas.push(format!("línea {}: `{nombre}` ya no está en {}:{d}; ahora está en la línea {ahora}", a.linea_nota, a.ruta));
                }
            }
        }
        Ok(())
    }
}

/// `carpeta` + `rel` con los `..` y `.` resueltos (rutas con `/`).
fn resolver_relativa(carpeta: &str, rel: &str) -> Option<String> {
    if carpeta.is_empty() {
        return None;
    }
    let mut partes: Vec<&str> = carpeta.split('/').collect();
    for p in rel.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                partes.pop()?;
            }
            x => partes.push(x),
        }
    }
    Some(partes.join("/"))
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn relativas() {
        assert_eq!(super::resolver_relativa("C:/p/docs", "../lib/src/a.ts").as_deref(), Some("C:/p/lib/src/a.ts"));
        assert_eq!(super::resolver_relativa("C:/p/docs", "./b.rs").as_deref(), Some("C:/p/docs/b.rs"));
    }
}
