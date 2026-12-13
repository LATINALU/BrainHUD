//! Casos de uso del catálogo de arquitecturas: armarlo (las de fábrica más las de la persona),
//! registrar una nueva y aplicar una a un proyecto (carpetas, reglas del guardián y guía) sin
//! pisar nada de lo que ya existe.

use brainhud_dominio::patrones::{andamiaje, Catalogo, Patron};
use brainhud_dominio::{ErrorDominio, Resultado};

/// Dónde guarda la persona sus arquitecturas propias.
pub trait Repertorio {
    /// (origen, texto JSON) de cada arquitectura registrada.
    fn propias(&self) -> Vec<(String, String)>;
    /// Guarda una arquitectura (ya validada) con su id; devuelve dónde quedó.
    fn guardar(&self, id: &str, json: &str) -> Result<String, String>;
}

/// La carpeta de un proyecto donde se aplica una arquitectura. Las rutas son relativas a su raíz.
pub trait Obra {
    fn existe(&self, rel: &str) -> bool;
    fn crear_carpeta(&self, rel: &str) -> Result<(), String>;
    fn escribir(&self, rel: &str, contenido: &str) -> Result<(), String>;
}

/// El catálogo completo y los avisos de las propias que no se pudieron leer.
pub fn catalogo(repertorio: &dyn Repertorio) -> (Catalogo, Vec<String>) {
    let mut avisos = Vec::new();
    let propias = repertorio
        .propias()
        .into_iter()
        .filter_map(|(origen, texto)| match serde_json::from_str::<Patron>(&texto) {
            Ok(p) => Some((origen, p)),
            Err(e) => {
                avisos.push(format!("{origen}: {e}"));
                None
            }
        })
        .collect();
    let (c, mas) = Catalogo::de_fabrica().con_propias(propias);
    avisos.extend(mas);
    (c, avisos)
}

/// Valida y registra una arquitectura propia (una nueva, o una que reemplaza a la de fábrica con su id).
pub fn registrar(repertorio: &dyn Repertorio, json: &str) -> Resultado<(Patron, String)> {
    let p: Patron = serde_json::from_str(json).map_err(|e| ErrorDominio::Invalido(format!("no es una arquitectura: {e}")))?;
    let problemas = p.problemas();
    if !problemas.is_empty() {
        return Err(ErrorDominio::Invalido(problemas.join("; ")));
    }
    let bonito = serde_json::to_string_pretty(&p).map_err(|e| ErrorDominio::Invalido(e.to_string()))?;
    let donde = repertorio.guardar(&p.id, &bonito).map_err(ErrorDominio::Almacen)?;
    Ok((p, donde))
}

/// Qué pasó al aplicar una arquitectura.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Aplicacion {
    pub creadas: Vec<String>,
    pub escritos: Vec<String>,
    /// Lo que ya existía y se dejó como estaba.
    pub respetados: Vec<String>,
}

/// Crea las carpetas de las capas y escribe las reglas del guardián y `ARQUITECTURA.md`. Nunca pisa:
/// lo que ya existe se respeta y se informa.
pub fn aplicar(catalogo: &Catalogo, arquitectura: &str, base: &str, obra: &dyn Obra) -> Resultado<(Patron, Aplicacion)> {
    let p = catalogo
        .buscar(arquitectura)
        .ok_or_else(|| {
            let ids: Vec<&str> = catalogo.patrones.iter().map(|p| p.id.as_str()).collect();
            ErrorDominio::NoEncontrado(format!("arquitectura «{arquitectura}» (hay: {})", ids.join(", ")))
        })?
        .clone();
    let a = andamiaje(&p, base);
    let mut hecho = Aplicacion::default();
    for c in a.carpetas {
        if obra.existe(&c) {
            hecho.respetados.push(c);
        } else {
            obra.crear_carpeta(&c).map_err(ErrorDominio::Almacen)?;
            hecho.creadas.push(c);
        }
    }
    for (ruta, contenido) in a.archivos {
        if obra.existe(&ruta) {
            hecho.respetados.push(ruta);
        } else {
            obra.escribir(&ruta, &contenido).map_err(ErrorDominio::Almacen)?;
            hecho.escritos.push(ruta);
        }
    }
    Ok((p, hecho))
}

#[cfg(test)]
mod pruebas {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    #[derive(Default)]
    struct Memoria {
        propias: Vec<(String, String)>,
        guardadas: RefCell<BTreeMap<String, String>>,
        carpetas: RefCell<BTreeSet<String>>,
        archivos: RefCell<BTreeMap<String, String>>,
    }

    impl Repertorio for Memoria {
        fn propias(&self) -> Vec<(String, String)> {
            self.propias.clone()
        }
        fn guardar(&self, id: &str, json: &str) -> Result<String, String> {
            self.guardadas.borrow_mut().insert(id.into(), json.into());
            Ok(format!("arquitecturas/{id}.json"))
        }
    }

    impl Obra for Memoria {
        fn existe(&self, rel: &str) -> bool {
            self.carpetas.borrow().contains(rel) || self.archivos.borrow().contains_key(rel)
        }
        fn crear_carpeta(&self, rel: &str) -> Result<(), String> {
            self.carpetas.borrow_mut().insert(rel.into());
            Ok(())
        }
        fn escribir(&self, rel: &str, contenido: &str) -> Result<(), String> {
            self.archivos.borrow_mut().insert(rel.into(), contenido.into());
            Ok(())
        }
    }

    fn propia(id: &str) -> String {
        let mut p = Catalogo::de_fabrica().buscar("capas").unwrap().clone();
        p.id = id.into();
        serde_json::to_string(&p).unwrap()
    }

    #[test]
    fn el_catalogo_suma_las_propias_y_avisa_de_las_rotas() {
        let m = Memoria { propias: vec![("mia.json".into(), propia("mia")), ("rota.json".into(), "{".into())], ..Default::default() };
        let (c, avisos) = catalogo(&m);
        assert!(c.buscar("mia").is_some());
        assert_eq!(avisos.len(), 1);
        assert!(avisos[0].starts_with("rota.json:"));
    }

    #[test]
    fn registrar_valida_antes_de_guardar() {
        let m = Memoria::default();
        let (p, donde) = registrar(&m, &propia("nueva")).unwrap();
        assert_eq!(p.id, "nueva");
        assert_eq!(donde, "arquitecturas/nueva.json");
        assert!(registrar(&m, &propia("Con Espacios")).is_err());
        assert!(registrar(&m, "no es json").is_err());
        assert_eq!(m.guardadas.borrow().len(), 1);
    }

    #[test]
    fn aplicar_crea_lo_que_falta_y_respeta_lo_que_existe() {
        let m = Memoria::default();
        m.carpetas.borrow_mut().insert("src/core".into());
        m.archivos.borrow_mut().insert("ARQUITECTURA.md".into(), "mía".into());
        let (p, hecho) = aplicar(&Catalogo::de_fabrica(), "Ports and Adapters", "src", &m).unwrap();
        assert_eq!(p.id, "hexagonal");
        assert_eq!(hecho.creadas, vec!["src/adapters", "src/bootstrap"]);
        assert_eq!(hecho.escritos, vec![".brainhud/arquitectura.json"]);
        assert_eq!(hecho.respetados, vec!["src/core", "ARQUITECTURA.md"]);
        assert_eq!(m.archivos.borrow()["ARQUITECTURA.md"], "mía");
    }

    #[test]
    fn aplicar_una_que_no_existe_dice_cuales_hay() {
        let e = aplicar(&Catalogo::de_fabrica(), "inventada", "", &Memoria::default()).unwrap_err().to_string();
        assert!(e.contains("inventada") && e.contains("hexagonal"), "{e}");
    }
}
