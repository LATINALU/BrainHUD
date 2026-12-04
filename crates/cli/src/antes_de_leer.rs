//! Hook PreToolUse de Read, Grep y Glob: el adaptador de [`brainhud_aplicacion::lectura`].
//!
//! Corre antes de CADA lectura o búsqueda de Claude, así que el camino común tiene que ser casi
//! gratis: lee la config y el JSON de rachas (microsegundos) y solo abre la base (~200 ms) cuando
//! hay algo que ofrecer: el mapa de un archivo grande o lo que el índice sabe en una racha.

use brainhud_dominio::puertos::RepositorioAportes;
use serde_json::Value;

use brainhud_aplicacion::lectura::{del_indice, mapa_de, AntesDeLeer, Llamada, Necesita};
use brainhud_aplicacion::proyecto_de_carpeta;
use brainhud_dominio::metricas::{Aporte, TipoAporte};
use brainhud_dominio::puertos::{Reloj, RepositorioProyectos};
use brainhud_infraestructura::config::{carpeta_datos, Config};
use brainhud_infraestructura::rachas::RachasArchivo;
use brainhud_infraestructura::RelojSistema;

use crate::app::App;
use crate::formato;

/// Si el evento es de una herramienta que este hook atiende.
pub fn es_de_lectura(evento: &Value) -> bool {
    matches!(evento.get("tool_name").and_then(Value::as_str), Some("Read" | "Grep" | "Glob"))
}

fn texto<'a>(v: &'a Value, puntero: &str) -> Option<&'a str> {
    v.pointer(puntero).and_then(Value::as_str)
}

/// La llamada tal como la ve el caso de uso (con el tamaño real del archivo, si es Read).
fn llamada(e: &Value) -> Llamada {
    let herramienta = texto(e, "/tool_name").unwrap_or("").to_string();
    let ruta = texto(e, "/tool_input/file_path").map(str::to_string);
    let tamano = ruta.as_deref().and_then(|r| std::fs::metadata(r).ok()).filter(|m| m.is_file()).map(|m| m.len());
    let con_rango = ["/tool_input/offset", "/tool_input/limit"].iter().any(|p| e.pointer(p).is_some_and(|v| !v.is_null()));
    Llamada {
        sesion: texto(e, "/session_id").unwrap_or("sin-sesion").to_string(),
        herramienta,
        ruta,
        tamano,
        con_rango,
        patron: texto(e, "/tool_input/pattern").map(str::to_string),
    }
}

/// Lo que se le dice a Claude antes de que la herramienta corra, si hay algo que valga la pena.
pub fn antes(e: &Value) -> Option<String> {
    let datos = carpeta_datos();
    let config = Config::cargar(&datos);
    if !config.contexto_automatico || !config.permiso().concedido {
        return None;
    }
    let ll = llamada(e);
    let estado = RachasArchivo::en(&datos);
    let necesita = AntesDeLeer { estado: &estado }.decidir(&ll, RelojSistema.ahora()).ok()?;
    if necesita == Necesita::Nada {
        return None;
    }
    // Recién aquí se abre la base.
    let app = App::abrir().ok()?;
    let (t, rutas) = match necesita {
        Necesita::Nada => return None,
        Necesita::Mapa(ruta) => {
            let v = mapa_de(&app.almacen, &ruta).ok()?;
            if v.is_empty() {
                return None;
            }
            (formato::mapa_lectura(&ruta, ll.tamano.unwrap_or(0), &v), vec![ruta])
        }
        Necesita::Indice(consulta) => {
            let proyectos = app.almacen.proyectos().unwrap_or_default();
            let actual = proyecto_de_carpeta(&proyectos, texto(e, "/cwd"));
            let v = del_indice(&app.almacen, &consulta, actual.as_deref()).ok()?;
            if v.is_empty() {
                return None;
            }
            let rutas = v.iter().map(|s| s.ubicado.ruta.clone()).collect();
            (formato::indice_lectura(&consulta, &v), rutas)
        }
    };
    let _ = app.almacen.registrar_aporte(&Aporte {
        sesion: ll.sesion,
        cuando: app.ahora(),
        tipo: TipoAporte::Lectura,
        detalle: ll.herramienta,
        caracteres: t.len(),
        rutas,
    });
    Some(t)
}

/// Tras una herramienta que no es leer ni buscar: se corta la racha de la sesión.
pub fn cortar_racha(app: &App, e: &Value) {
    let (Some(sesion), Some(h)) = (texto(e, "/session_id"), texto(e, "/tool_name")) else { return };
    let _ = AntesDeLeer { estado: &RachasArchivo::en(&app.datos) }.cortar(sesion, h, app.ahora());
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    #[test]
    fn solo_atiende_lecturas_y_busquedas() {
        assert!(es_de_lectura(&json!({"tool_name": "Read"})));
        assert!(es_de_lectura(&json!({"tool_name": "Glob"})));
        assert!(!es_de_lectura(&json!({"tool_name": "Skill"})));
        assert!(!es_de_lectura(&json!({})));
    }

    #[test]
    fn arma_la_llamada_con_rango_y_patron() {
        let e = json!({"session_id": "s", "tool_name": "Read", "tool_input": {"file_path": "C:/no/existe.rs", "offset": 10}});
        let ll = llamada(&e);
        assert!(ll.con_rango);
        assert_eq!(ll.tamano, None, "un archivo que no existe no tiene tamaño");
        let e = json!({"session_id": "s", "tool_name": "Grep", "tool_input": {"pattern": "fn guardar", "offset": null}});
        let ll = llamada(&e);
        assert!(!ll.con_rango);
        assert_eq!(ll.patron.as_deref(), Some("fn guardar"));
    }
}
