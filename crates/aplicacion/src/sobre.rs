//! «Sobre»: todo lo que se sabe de un tema, para que Claude no lo vuelva a averiguar.

use std::collections::{HashMap, HashSet};

use brainhud_dominio::busqueda::{
    self, puntaje, InformeSobre, Motivo, NotaEncontrada,
};
use brainhud_dominio::nota::{clave_de_ruta, Nota, TipoNota};
use brainhud_dominio::puertos::{Almacen, FiltroCodigo};
use brainhud_dominio::texto::{self, ConsultaExpandida};
use brainhud_dominio::Resultado;

use crate::codigo::BuscarCodigo;

/// Cobertura mínima para que una nota generada por `brainhud analizar` aparezca en `sobre`
/// (antes entraban con 23 % por compartir la plantilla con todas).
const COBERTURA_MINIMA_GENERADA: f64 = 0.6;

#[derive(Debug, Clone)]
pub struct OpcionesSobre {
    pub leer_primero: usize,
    pub codigo: usize,
    pub decisiones: usize,
    pub habilidades: usize,
    /// Notas que ya se leyeron en esta charla y no hace falta repetir.
    pub ya_leidas: HashSet<String>,
    pub proyecto_actual: Option<String>,
}

impl Default for OpcionesSobre {
    fn default() -> Self {
        Self {
            leer_primero: 4,
            codigo: 5,
            decisiones: 3,
            habilidades: 2,
            ya_leidas: HashSet::new(),
            proyecto_actual: None,
        }
    }
}

pub struct Sobre<'a, A: Almacen + ?Sized> {
    pub almacen: &'a A,
    pub ahora: i64,
}

impl<'a, A: Almacen + ?Sized> Sobre<'a, A> {
    pub fn ejecutar(&self, tema: &str, op: &OpcionesSobre) -> Resultado<InformeSobre> {
        // Las palabras que están en casi todas las notas pesan poco.
        let c = crate::reglas::consulta_ponderada(self.almacen, tema);
        let mut inf = InformeSobre { tema: tema.to_string(), ..Default::default() };
        if c.vacia() {
            return Ok(inf);
        }
        let (notas, secciones) = self.rankear_notas(&c, op)?;
        // La confianza sale de la mejor sección (no del documento entero) de las primeras notas, y el
        // nombre y la descripción de la nota cuentan como parte de cada sección.
        let mejor_cob = notas
            .iter()
            .take(3)
            .map(|(_, n)| {
                let cabeza = format!("{} {}", n.nombre, n.descripcion);
                let sec = secciones.get(&n.ruta).copied().unwrap_or_else(|| busqueda::cobertura_seccion(&n.cuerpo, &c));
                let cab = texto::cobertura(&c, &texto::indexable(&cabeza));
                sec.max(cab)
            })
            .fold(0.0, f64::max);

        let mut citado: Vec<String> = Vec::new();
        for (enc, nota) in notas.into_iter().take(op.leer_primero) {
            let desfase = 0;
            for d in busqueda::decisiones(&nota.ruta, &nota.cuerpo, &c, desfase) {
                if inf.decisiones.len() < op.decisiones {
                    inf.decisiones.push(d);
                }
            }
            for r in busqueda::codigo_citado(&nota.cuerpo) {
                if citado.len() < 4 && !citado.contains(&r) {
                    citado.push(r);
                }
            }
            inf.leer_primero.push(con_tramo(enc, &nota, &c));
        }
        inf.codigo_citado = citado;

        let buscador = BuscarCodigo { almacen: self.almacen };
        inf.codigo_reusable = buscador
            .con_consulta(&c, &FiltroCodigo::default(), op.proyecto_actual.as_deref(), op.codigo)?
            .into_iter()
            .filter(|s| s.cobertura >= 0.5 || c.grupos == 1)
            .collect();

        inf.habilidades = crate::habilidades::BuscarHabilidades { almacen: self.almacen }.ejecutar(&c, op.habilidades, 0.5)?;

        let hay = !inf.leer_primero.is_empty() || !inf.codigo_reusable.is_empty();
        let mejor = mejor_cob.max(inf.codigo_reusable.first().map(|s| s.cobertura).unwrap_or(0.0));
        inf.relevancia = busqueda::relevancia(mejor, c.masa(), hay);
        inf.masa = c.masa();
        inf.pesos = c.originales().iter().enumerate().map(|(g, r)| (r.to_string(), (c.peso(g) * 100.0).round() / 100.0)).collect();
        Ok(inf)
    }

    /// Notas ordenadas, con los índices reemplazados por las notas que nombran
    /// y la nota que se suele leer junto con la primera.
    /// También devuelve la cobertura por sección ya calculada de cada nota (ruta → valor), para no repetirla.
    #[allow(clippy::type_complexity)]
    fn rankear_notas(&self, c: &ConsultaExpandida, op: &OpcionesSobre) -> Resultado<(Vec<(NotaEncontrada, Nota)>, HashMap<String, f64>)> {
        let candidatos = self.almacen.buscar_notas(c, 40)?;
        let mut por_ruta: HashMap<String, (NotaEncontrada, Nota)> = HashMap::new();
        let mut secciones: HashMap<String, f64> = HashMap::new();

        for cand in candidatos {
            let nota = cand.item;
            let cob = texto::cobertura(c, &cand.indexado);
            let mismo = match (&op.proyecto_actual, &nota.proyecto) {
                (Some(a), Some(b)) => Some(a == b),
                _ => None,
            };
            // Las palabras tienen que estar juntas en alguna parte (ventanas de líneas), no dispersas
            // por un documento largo; el nombre y la descripción también valen.
            // Sin ninguna palabra en la nota, la sección no puede cambiar nada (cob.min(..) = 0): no se mide.
            let cob = if cob > 0.0 {
                let sec = busqueda::cobertura_seccion(&nota.cuerpo, c);
                secciones.insert(nota.ruta.clone(), sec);
                let cerca = sec.max(texto::cobertura(c, &texto::indexable(&format!("{} {}", nota.nombre, nota.descripcion))));
                cob.min(cerca.max(cob * 0.5))
            } else {
                0.0
            };
            // Las notas generadas (análisis de proyecto) solo entran si de verdad hablan del tema.
            if nota.es_generada() && cob < COBERTURA_MINIMA_GENERADA {
                continue;
            }
            let p = puntaje(cand.bm25, cob, nota.tipo.peso(), 0.0, mismo);

            if nota.tipo == TipoNota::Indice {
                // El índice no se muestra: se muestran las notas que nombra en las líneas que coinciden.
                for (linea, destino) in lineas_de_indice(&nota.cuerpo) {
                    if texto::cobertura(c, &texto::indexable(linea)) <= 0.0 {
                        continue;
                    }
                    let ruta_destino = format!("{}/{}.md", nota.carpeta(), destino);
                    if let Some(n) = self.almacen.nota(&ruta_destino)? {
                        let cob_n = texto::cobertura(c, &texto::indexable(&format!("{} {} {}", linea, n.descripcion, n.cuerpo)));
                        let enc = encontrada(&n, p * 0.9, cob_n.max(cob), vec![Motivo::Indice(clave_de_ruta(&nota.ruta))]);
                        sumar(&mut por_ruta, enc, n);
                    }
                }
                continue;
            }
            let mut motivos = vec![Motivo::Palabras(cob)];
            if mismo == Some(true) {
                motivos.push(Motivo::ProyectoActual);
            }
            let enc = encontrada(&nota, p, cob, motivos);
            sumar(&mut por_ruta, enc, nota);
        }

        let mut lista: Vec<(NotaEncontrada, Nota)> = por_ruta
            .into_values()
            .filter(|(e, _)| !op.ya_leidas.contains(&e.ruta))
            .collect();
        lista.sort_by(|a, b| b.0.puntaje.total_cmp(&a.0.puntaje));

        // Aprendido: la nota que más se lee junto con la primera, si no está ya.
        if let Some((primera, _)) = lista.first() {
            let base = primera.puntaje;
            let ruta_primera = primera.ruta.clone();
            let presentes: HashSet<String> = lista.iter().take(op.leer_primero).map(|(e, _)| e.ruta.clone()).collect();
            for (vecina, peso) in self.almacen.vecinos(&ruta_primera, self.ahora, 10)? {
                if !vecina.ends_with(".md") || presentes.contains(&vecina) || op.ya_leidas.contains(&vecina) || peso < 0.5 {
                    continue;
                }
                if let Some(n) = self.almacen.nota(&vecina)? {
                    let p = base * 0.15 * (1.0 + peso.min(3.0));
                    let enc = encontrada(&n, p, 0.0, vec![Motivo::Aprendido(clave_de_ruta(&ruta_primera))]);
                    let pos = op.leer_primero.saturating_sub(1).min(lista.len());
                    lista.retain(|(e, _)| e.ruta != n.ruta);
                    lista.insert(pos.min(lista.len()), (enc, n));
                }
                break;
            }
        }
        // La misma nota copiada en dos carpetas de memoria (otro usuario, otra PC) se entrega una vez:
        // queda la de más puntaje.
        let mut vistas = HashSet::new();
        lista.retain(|(_, n)| vistas.insert(n.clave_de_copia()));
        Ok((lista, secciones))
    }
}

/// El tramo (qué líneas leer y la cita) es caro: pasa la nota entera a raíces. Se calcula después, solo para
/// las notas que se entregan (`con_tramo`), no para las ~40 candidatas.
fn encontrada(n: &Nota, puntaje: f64, cobertura: f64, motivos: Vec<Motivo>) -> NotaEncontrada {
    NotaEncontrada {
        ruta: n.ruta.clone(),
        nombre: n.nombre.clone(),
        descripcion: n.descripcion.clone(),
        tipo: n.tipo,
        proyecto: n.proyecto.clone(),
        puntaje,
        cobertura,
        motivos,
        tramo: None,
        cita: None,
    }
}

fn con_tramo(mut enc: NotaEncontrada, n: &Nota, c: &ConsultaExpandida) -> NotaEncontrada {
    if let Some(t) = busqueda::mejor_tramo(&n.cuerpo, c, 0) {
        enc.tramo = Some((t.0, t.1));
        enc.cita = Some(t.2);
    }
    enc
}

/// Si la misma nota llega por dos caminos, suma lo mejor de ambos.
fn sumar(mapa: &mut HashMap<String, (NotaEncontrada, Nota)>, enc: NotaEncontrada, nota: Nota) {
    match mapa.get_mut(&enc.ruta) {
        Some((ya, _)) => {
            ya.puntaje = ya.puntaje.max(enc.puntaje) + ya.puntaje.min(enc.puntaje) * 0.25;
            ya.cobertura = ya.cobertura.max(enc.cobertura);
            for m in enc.motivos {
                if !ya.motivos.iter().any(|x| x.letra() == m.letra()) {
                    ya.motivos.push(m);
                }
            }
        }
        None => {
            mapa.insert(enc.ruta.clone(), (enc, nota));
        }
    }
}

/// Líneas de un MEMORY.md con el destino de su enlace: `- [T](archivo.md) — gancho`.
pub fn lineas_de_indice(cuerpo: &str) -> Vec<(&str, String)> {
    let mut out = Vec::new();
    for l in cuerpo.lines() {
        let Some(i) = l.find("](") else { continue };
        let resto = &l[i + 2..];
        let Some(f) = resto.find(')') else { continue };
        let destino = &resto[..f];
        if destino.ends_with(".md") && !destino.contains("://") {
            out.push((l, clave_de_ruta(destino)));
        }
    }
    out
}

#[cfg(test)]
mod pruebas_copias {
    use super::*;
    use brainhud_dominio::puertos::DocumentoCrudo;

    fn nota(ruta: &str, texto: &str) -> Nota {
        Nota::desde_documento(&DocumentoCrudo { ruta: ruta.into(), texto: texto.into(), modificada: 0, tipo: None, proyecto: None })
    }

    #[test]
    fn la_misma_nota_en_dos_carpetas_es_una_copia() {
        let t = "---\nname: x\ndescription: CRM de prueba\n---\ncuerpo";
        let a = nota("C:/u/.claude/projects/C--Users-ana/memory/crm.md", t);
        let b = nota("C:/u/.claude/projects/C--Users-luis/memory/CRM.md", t);
        assert_eq!(a.clave_de_copia(), b.clave_de_copia());
        let otra = nota("C:/u/.claude/projects/C--Users-luis/memory/crm.md", "---\nname: x\ndescription: otra cosa\n---\n");
        assert_ne!(a.clave_de_copia(), otra.clave_de_copia(), "mismo archivo con otra descripción no es copia");
    }
}
