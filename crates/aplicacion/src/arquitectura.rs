//! Casos de uso del guardián de arquitectura: auditar un proyecto entero o revisar lo que
//! acaba de cambiar una edición (para avisar solo de lo que la edición rompió).

use std::collections::{BTreeMap, HashMap};

use brainhud_dominio::arquitectura::{parece_raiz_composicion, ReglasArquitectura, Violacion};
use brainhud_dominio::proyecto::Proyecto;
use brainhud_dominio::puertos::Almacen;
use brainhud_dominio::referencias::familia;
use brainhud_dominio::simbolo::SimboloUbicado;
use brainhud_dominio::{ErrorDominio, Resultado};

use crate::proyectos::Proyectos;

/// Donde vive el archivo de reglas de un proyecto.
pub fn ruta_reglas(p: &Proyecto) -> String {
    format!("{}/.brainhud/arquitectura.json", p.raiz)
}

fn relativa<'a>(p: &Proyecto, ruta: &'a str) -> &'a str {
    ruta.strip_prefix(&p.raiz).map(|r| r.trim_start_matches('/')).unwrap_or(ruta)
}

/// Las reglas del proyecto: su archivo, o las DDD detectadas. `None` si no tiene capas.
pub fn reglas<'a>(
    p: &Proyecto,
    rutas: impl IntoIterator<Item = &'a str>,
    leer: &dyn Fn(&str) -> Option<String>,
) -> Resultado<Option<ReglasArquitectura>> {
    let archivo = ruta_reglas(p);
    if let Some(t) = leer(&archivo) {
        return ReglasArquitectura::desde_json(&t, ".brainhud/arquitectura.json")
            .map(Some)
            .map_err(|e| ErrorDominio::Almacen(format!("{archivo}: {e}")));
    }
    Ok(ReglasArquitectura::detectar(rutas.into_iter().map(|r| relativa(p, r))))
}

/// Nombre → archivos (relativos) que lo definen, separados por familia de lenguaje.
fn definiciones(p: &Proyecto, simbolos: &[SimboloUbicado]) -> HashMap<&'static str, HashMap<String, Vec<String>>> {
    let mut m: HashMap<&'static str, HashMap<String, Vec<String>>> = HashMap::new();
    // Las pruebas no definen nada que el resto use.
    for s in simbolos.iter().filter(|s| !brainhud_dominio::referencias::es_prueba(&s.ruta)) {
        let rel = relativa(p, &s.ruta).to_string();
        let v = m.entry(familia(&s.ruta)).or_default().entry(s.simbolo.nombre.clone()).or_default();
        if !v.contains(&rel) {
            v.push(rel);
        }
    }
    m
}

#[derive(Debug, Clone)]
pub struct InformeArquitectura {
    pub proyecto: Proyecto,
    pub reglas: Option<ReglasArquitectura>,
    /// Capa → cuántos archivos tiene.
    pub capas: BTreeMap<String, usize>,
    pub violaciones: Vec<Violacion>,
    /// Archivos con violaciones que parecen composition root (para proponer la excepción, no para aplicarla).
    pub parecen_raiz: Vec<String>,
}

pub fn auditar<A: Almacen + ?Sized>(almacen: &A, proyecto: &str, leer: &dyn Fn(&str) -> Option<String>) -> Resultado<InformeArquitectura> {
    let p = Proyectos { almacen }.resolver(proyecto)?.proyecto;
    let archivos: Vec<String> = almacen.usos_de_proyecto(&p.id)?.into_iter().map(|(r, _)| r).collect();
    let reglas = reglas(&p, archivos.iter().map(String::as_str), leer)?;
    let mut inf = InformeArquitectura { proyecto: p.clone(), reglas: None, capas: BTreeMap::new(), violaciones: Vec::new(), parecen_raiz: Vec::new() };
    let Some(r) = reglas else { return Ok(inf) };
    let defs = definiciones(&p, &almacen.simbolos_de_proyecto(&p.id)?);
    let vacio = HashMap::new();
    for a in &archivos {
        let rel = relativa(&p, a);
        if r.ignorado(rel) {
            continue;
        }
        let Some(capa) = r.capa_de(rel) else { continue };
        *inf.capas.entry(capa.to_string()).or_insert(0) += 1;
        if let Some(t) = leer(a) {
            let v = r.revisar(rel, &t, defs.get(familia(a)).unwrap_or(&vacio));
            if !v.is_empty() && parece_raiz_composicion(rel, &t) {
                inf.parecen_raiz.push(rel.to_string());
            }
            inf.violaciones.extend(v);
        }
    }
    inf.reglas = Some(r);
    Ok(inf)
}

/// Lo que rompe una edición: las violaciones del archivo cuya línea está en el texto nuevo
/// (`nuevo` = el `new_string` de la edición, o `None` si se escribió el archivo entero).
pub fn revisar_edicion<A: Almacen + ?Sized>(
    almacen: &A,
    proyecto: &str,
    ruta: &str,
    nuevo: Option<&str>,
    leer: &dyn Fn(&str) -> Option<String>,
) -> Resultado<Vec<Violacion>> {
    let p = Proyectos { almacen }.resolver(proyecto)?.proyecto;
    let archivos: Vec<String> = almacen.usos_de_proyecto(&p.id)?.into_iter().map(|(r, _)| r).collect();
    let Some(r) = reglas(&p, archivos.iter().map(String::as_str).chain([ruta]), leer)? else { return Ok(Vec::new()) };
    let rel = relativa(&p, ruta);
    // Si la capa del archivo no tiene prohibiciones ni textos, no hace falta cargar nada más.
    let Some(capa) = r.capa_de(rel) else { return Ok(Vec::new()) };
    if r.prohibidas_para(capa).is_empty() && !r.textos.iter().any(|t| t.en == capa) {
        return Ok(Vec::new());
    }
    let Some(texto) = leer(ruta) else { return Ok(Vec::new()) };
    let defs = definiciones(&p, &almacen.simbolos_de_proyecto(&p.id)?);
    let vacio = HashMap::new();
    let mut v = r.revisar(rel, &texto, defs.get(familia(ruta)).unwrap_or(&vacio));
    if let Some(n) = nuevo {
        let lineas: Vec<&str> = n.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        v.retain(|x| lineas.contains(&x.codigo.as_str()));
    }
    Ok(v)
}
