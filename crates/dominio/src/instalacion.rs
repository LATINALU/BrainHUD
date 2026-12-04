//! Cómo se agrega o se quita BrainHUD de la configuración de otro agente, sin romper nada suyo.
//!
//! Reglas (las mismas para todos los formatos):
//! - Se toca **solo** lo de BrainHUD: la entrada `brainhud` del servidor MCP, la tabla
//!   `[mcp_servers.brainhud]` o el bloque entre marcas de las instrucciones. Lo demás queda igual,
//!   en el mismo orden.
//! - Un archivo que no se entiende (JSON con comentarios, raíz que no es objeto) **no se toca**: es
//!   un error y la persona lo agrega a mano.
//! - Lo que devuelve ya está validado: el JSON sale de serializar un valor y el TOML se revisa.
//!
//! Todo es puro (texto → texto). Leer, respaldar y escribir de forma atómica es de la infraestructura.

use serde_json::{json, Map, Value};

use crate::{ErrorDominio, Resultado};

/// Nombre con el que BrainHUD se registra en todos los agentes.
pub const NOMBRE: &str = "brainhud";
pub const MARCA_INICIO: &str = "<!-- brainhud:inicio (lo escribe `brainhud instalar`; `brainhud desinstalar` lo saca) -->";
pub const MARCA_FIN: &str = "<!-- brainhud:fin -->";
/// Marca de inicio de versiones anteriores (se reconoce para poder quitarla).
const MARCA_INICIO_VIEJA: &str = "<!-- brainhud:inicio (lo escribe `brainhud instalar`; `brainhud instalar --quitar` lo saca) -->";

/// Cómo registra cada agente sus servidores MCP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    /// `{"mcpServers": {"brainhud": {"command", "args"}}}` (Gemini, Antigravity, Cursor, Devin, Cline, Roo).
    McpServers,
    /// Igual, con `"type": "stdio"` y `"tools": ["*"]` (GitHub Copilot).
    Copilot,
    /// TOML `[mcp_servers.brainhud]` (Codex).
    CodexToml,
    /// `{"mcp": {"brainhud": {"type": "local", "command": [..]}}}` (OpenCode, Kilo Code); respeta `mcp.servers`.
    McpLocal,
    /// `{"context_servers": {"brainhud": {...}}}` (Zed).
    Zed,
    /// `{"mcp": {"servers": {"brainhud": {"command", "args"}}}}` (NodeCode).
    McpServidores,
    /// Sin archivo que se pueda escribir con seguridad (YAML de Continue): solo se muestra el bloque.
    SoloMostrar,
}

/// Qué hay que hacer con el archivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fusion {
    /// Ya estaba como se pide.
    SinCambios,
    /// Escribir este texto.
    Escribir(String),
    /// El archivo solo tenía lo de BrainHUD: se puede borrar.
    Borrar,
}

/// La entrada del servidor en el formato del agente (`Null` si el formato no es JSON).
pub fn entrada(f: Formato, bin: &str) -> Value {
    match f {
        Formato::McpServers | Formato::Zed | Formato::McpServidores => json!({"command": bin, "args": ["mcp"]}),
        Formato::Copilot => json!({"type": "stdio", "command": bin, "args": ["mcp"], "tools": ["*"]}),
        Formato::McpLocal => json!({"type": "local", "command": [bin, "mcp"], "enabled": true}),
        Formato::CodexToml | Formato::SoloMostrar => Value::Null,
    }
}

fn objeto<'a>(v: &'a mut Value, clave: &str) -> Resultado<&'a mut Map<String, Value>> {
    v.as_object_mut().ok_or_else(|| ErrorDominio::Invalido(format!("`{clave}` no es un objeto")))
}

/// Agrega (o quita) la entrada `brainhud` de un archivo JSON de configuración.
/// `texto` vacío = el archivo no existe todavía.
pub fn fusionar_json(texto: &str, f: Formato, bin: &str, quitar: bool) -> Resultado<Fusion> {
    let limpio = texto.trim_start_matches('\u{feff}').trim();
    if limpio.is_empty() && quitar {
        return Ok(Fusion::SinCambios);
    }
    let mut v: Value = if limpio.is_empty() {
        json!({})
    } else {
        serde_json::from_str(limpio)
            .map_err(|e| ErrorDominio::Invalido(format!("no es JSON puro ({e}); quizá tiene comentarios")))?
    };
    let raiz = objeto(&mut v, "la raíz")?;
    let clave = match f {
        Formato::McpLocal | Formato::McpServidores => "mcp",
        Formato::Zed => "context_servers",
        Formato::McpServers | Formato::Copilot => "mcpServers",
        Formato::CodexToml | Formato::SoloMostrar => {
            return Err(ErrorDominio::Invalido("este agente no usa JSON".into()));
        }
    };
    if quitar && !raiz.contains_key(clave) {
        return Ok(Fusion::SinCambios);
    }
    // OpenCode V2 anida los servidores en `mcp.servers`: se respeta lo que ya tenga el archivo.
    let anidado = f == Formato::McpServidores
        || (f == Formato::McpLocal && raiz.get("mcp").and_then(|m| m.get("servers")).is_some());
    let mut contenedor = raiz.entry(clave).or_insert_with(|| json!({}));
    if anidado {
        contenedor = objeto(contenedor, clave)?.entry("servers").or_insert_with(|| json!({}));
    }
    let mapa = objeto(contenedor, clave)?;
    let e = entrada(f, bin);
    let cambio = if quitar {
        mapa.remove(NOMBRE).is_some()
    } else if mapa.get(NOMBRE) != Some(&e) {
        mapa.insert(NOMBRE.into(), e);
        true
    } else {
        false
    };
    let seccion_vacia = mapa.is_empty();
    if !cambio {
        return Ok(Fusion::SinCambios);
    }
    if quitar && seccion_vacia {
        // La sección quedó vacía: se va (y su padre `mcp`, si con eso también queda vacío).
        if anidado {
            if let Some(padre) = raiz.get_mut(clave).and_then(Value::as_object_mut) {
                padre.remove("servers");
                if padre.is_empty() {
                    raiz.remove(clave);
                }
            }
        } else {
            raiz.remove(clave);
        }
    }
    if quitar && sin_contenido(&v) {
        return Ok(Fusion::Borrar);
    }
    let salida = serde_json::to_string_pretty(&v).map_err(|e| ErrorDominio::Invalido(e.to_string()))?;
    Ok(Fusion::Escribir(salida + "\n"))
}

/// Si dos versiones de un archivo dicen lo mismo: JSON igual como valor (aunque cambie el formato) o
/// texto igual salvo `\r\n` y blancos al final. Sirve para devolver el original byte a byte.
pub fn equivalentes(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim_start_matches('\u{feff}'), b.trim_start_matches('\u{feff}'));
    match (serde_json::from_str::<Value>(a), serde_json::from_str::<Value>(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a.replace("\r\n", "\n").trim_end() == b.replace("\r\n", "\n").trim_end(),
    }
}

/// Si una configuración JSON quedó sin nada de nadie (`{}` o solo `{"version": 1}`, que agregó BrainHUD
/// para Cursor/Copilot): el archivo lo creó BrainHUD y se puede borrar.
pub fn sin_contenido(v: &Value) -> bool {
    v.as_object().is_some_and(|o| o.iter().all(|(k, x)| k == "version" && x == &json!(1)))
}

fn toml_texto(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Separa la tabla `[mcp_servers.brainhud]` (si está) del resto: (lo de antes, lo de después).
fn partir_toml(t: &str) -> (&str, &str) {
    const TABLA: &str = "[mcp_servers.brainhud]";
    // Solo cuenta como tabla al empezar una línea (no dentro de un texto o comentario).
    let ini = t.match_indices(TABLA).map(|(i, _)| i).find(|&i| i == 0 || t[..i].ends_with('\n'));
    let Some(ini) = ini else { return (t, "") };
    let resto = &t[ini + TABLA.len()..];
    let fin = resto.find("\n[").map(|i| ini + TABLA.len() + i + 1).unwrap_or(t.len());
    (&t[..ini], &t[fin..])
}

/// Agrega (o quita) la tabla `[mcp_servers.brainhud]` de un TOML (Codex).
pub fn fusionar_toml(texto: &str, bin: &str, quitar: bool) -> Fusion {
    let (antes, despues) = partir_toml(texto);
    let nuevo = if quitar {
        // Al final del archivo: la línea en blanco que se agregó al instalar también se va.
        if despues.is_empty() && !antes.trim().is_empty() {
            format!("{}
", antes.trim_end())
        } else {
            format!("{antes}{despues}")
        }
    } else {
        let bloque = format!("[mcp_servers.brainhud]\ncommand = {}\nargs = [\"mcp\"]\n", toml_texto(bin));
        let sep = if antes.is_empty() || antes.ends_with("\n\n") {
            ""
        } else if antes.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        format!("{antes}{sep}{bloque}{despues}")
    };
    if nuevo == texto {
        Fusion::SinCambios
    } else if quitar && nuevo.trim().is_empty() {
        Fusion::Borrar
    } else {
        Fusion::Escribir(nuevo)
    }
}

/// Pone (o quita) el bloque de BrainHUD entre marcas en un archivo de instrucciones (markdown).
pub fn fusionar_instrucciones(texto: &str, bloque: &str, quitar: bool) -> Fusion {
    let mut limpio = texto.to_string();
    for inicio in [MARCA_INICIO, MARCA_INICIO_VIEJA] {
        if let (Some(a), Some(b)) = (limpio.find(inicio), limpio.find(MARCA_FIN)) {
            if b > a {
                let resto = limpio[b + MARCA_FIN.len()..].trim_start_matches(['\r', '\n']).to_string();
                limpio = format!("{}{resto}", &limpio[..a]);
            }
        }
    }
    let nuevo = if quitar {
        let t = limpio.trim_end();
        if t.trim().is_empty() {
            String::new()
        } else {
            format!("{t}\n")
        }
    } else {
        let sep = if limpio.trim().is_empty() { "" } else { "\n\n" };
        format!("{}{sep}{MARCA_INICIO}\n{bloque}\n{MARCA_FIN}\n", limpio.trim_end())
    };
    if nuevo == texto {
        Fusion::SinCambios
    } else if quitar && nuevo.is_empty() {
        // Solo había lo de BrainHUD: el archivo era nuestro.
        if texto.trim().is_empty() {
            Fusion::SinCambios
        } else {
            Fusion::Borrar
        }
    } else {
        Fusion::Escribir(nuevo)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn escrito(f: Fusion) -> String {
        match f {
            Fusion::Escribir(t) => t,
            otra => panic!("se esperaba escribir, salió {otra:?}"),
        }
    }

    #[test]
    fn json_sin_romper_lo_que_hay_y_en_orden() {
        let t = r#"{"zeta": 1, "mcpServers": {"otro": {"command": "x"}}, "alfa": true}"#;
        let n = escrito(fusionar_json(t, Formato::McpServers, "/b/brainhud", false).unwrap());
        let v: Value = serde_json::from_str(&n).unwrap();
        assert_eq!(v["mcpServers"]["otro"]["command"], "x");
        assert_eq!(v["mcpServers"]["brainhud"]["args"][0], "mcp");
        assert!(n.find("zeta").unwrap() < n.find("alfa").unwrap(), "el orden de las claves se respeta");
        assert_eq!(fusionar_json(&n, Formato::McpServers, "/b/brainhud", false).unwrap(), Fusion::SinCambios);
        let q = escrito(fusionar_json(&n, Formato::McpServers, "", true).unwrap());
        let v: Value = serde_json::from_str(&q).unwrap();
        assert!(v["mcpServers"].get("brainhud").is_none() && v["mcpServers"].get("otro").is_some());
    }

    #[test]
    fn json_que_no_se_entiende_no_se_toca() {
        assert!(fusionar_json("{ // comentario\n}", Formato::McpServers, "/b", false).is_err());
        assert!(fusionar_json("[1, 2]", Formato::McpServers, "/b", false).is_err());
        assert!(fusionar_json(r#"{"mcpServers": 3}"#, Formato::McpServers, "/b", false).is_err());
    }

    #[test]
    fn quitar_de_lo_que_no_existe_no_crea_nada() {
        assert_eq!(fusionar_json("", Formato::McpServers, "", true).unwrap(), Fusion::SinCambios);
        assert_eq!(fusionar_json(r#"{"a": 1}"#, Formato::Zed, "", true).unwrap(), Fusion::SinCambios);
        assert_eq!(fusionar_instrucciones("", "x", true), Fusion::SinCambios);
        assert_eq!(fusionar_toml("model = 1\n", "", true), Fusion::SinCambios);
    }

    #[test]
    fn quitar_no_deja_secciones_vacias_ni_archivos_propios() {
        let puesto = escrito(fusionar_json(r#"{"theme": "dark"}"#, Formato::McpServers, "/b", false).unwrap());
        let q = escrito(fusionar_json(&puesto, Formato::McpServers, "", true).unwrap());
        assert!(equivalentes(&q, r#"{"theme":"dark"}"#), "{q}");
        // Creado por BrainHUD: se borra.
        let nuestro = escrito(fusionar_json("", Formato::McpServers, "/b", false).unwrap());
        assert_eq!(fusionar_json(&nuestro, Formato::McpServers, "", true).unwrap(), Fusion::Borrar);
        let nodecode = escrito(fusionar_json(r#"{"x": 1}"#, Formato::McpServidores, "/b", false).unwrap());
        let q = escrito(fusionar_json(&nodecode, Formato::McpServidores, "", true).unwrap());
        assert!(equivalentes(&q, r#"{"x": 1}"#), "{q}");
        // Lo que ya tenía la persona en la sección se queda.
        let otro = escrito(fusionar_json(r#"{"mcpServers": {"otro": {}}}"#, Formato::McpServers, "/b", false).unwrap());
        let q = escrito(fusionar_json(&otro, Formato::McpServers, "", true).unwrap());
        assert!(equivalentes(&q, r#"{"mcpServers": {"otro": {}}}"#), "{q}");
    }

    #[test]
    fn equivalencias() {
        assert!(equivalentes(r#"{"a":1,"b":2}"#, "{\n  \"a\": 1,\n  \"b\": 2\n}\n"));
        assert!(!equivalentes(r#"{"a":1}"#, r#"{"a":2}"#));
        assert!(equivalentes("model = 1\r\n", "model = 1\n\n"));
        assert!(!equivalentes("a", "b"));
    }

    #[test]
    fn config_sin_contenido() {
        assert!(sin_contenido(&json!({})));
        assert!(sin_contenido(&json!({"version": 1})));
        assert!(!sin_contenido(&json!({"version": 2})));
        assert!(!sin_contenido(&json!({"hooks": {}})));
        assert!(!sin_contenido(&json!([])));
    }

    #[test]
    fn opencode_v2_y_nodecode_anidan_en_servers() {
        let n = escrito(fusionar_json(r#"{"mcp":{"servers":{}}}"#, Formato::McpLocal, "/b", false).unwrap());
        let v: Value = serde_json::from_str(&n).unwrap();
        assert_eq!(v["mcp"]["servers"]["brainhud"]["command"][1], "mcp");
        let n = escrito(fusionar_json("{}", Formato::McpServidores, "/b", false).unwrap());
        let v: Value = serde_json::from_str(&n).unwrap();
        assert_eq!(v["mcp"]["servers"]["brainhud"]["command"], "/b");
    }

    #[test]
    fn codex_toml_solo_su_tabla() {
        let t = "model = \"x\"\n\n[mcp_servers.otro]\ncommand = \"y\"\n";
        let n = escrito(fusionar_toml(t, "C:\\b\\brainhud.exe", false));
        assert!(n.contains("[mcp_servers.otro]") && n.contains("command = \"C:\\\\b\\\\brainhud.exe\""), "{n}");
        assert_eq!(fusionar_toml(&n, "C:\\b\\brainhud.exe", false), Fusion::SinCambios);
        let q = escrito(fusionar_toml(&n, "", true));
        assert!(!q.contains("brainhud") && q.contains("[mcp_servers.otro]"), "{q}");
        // Una mención en un comentario no es la tabla.
        let c = "# ver [mcp_servers.brainhud] en la doc\nmodel = 1\n";
        assert_eq!(fusionar_toml(c, "", true), Fusion::SinCambios);
        // Instalar y desinstalar devuelve el archivo tal cual.
        for original in [t, "model = 1", "model = 1
", "a = 1


"] {
            let puesto = escrito(fusionar_toml(original, "/b", false));
            match fusionar_toml(&puesto, "", true) {
                Fusion::Escribir(v) => assert_eq!(v.trim_end(), original.trim_end(), "ida y vuelta de {original:?}"),
                otra => panic!("{otra:?}"),
            }
        }
        // Un archivo que solo tenía lo nuestro se borra.
        let solo = escrito(fusionar_toml("", "/b", false));
        assert_eq!(fusionar_toml(&solo, "", true), Fusion::Borrar);
    }

    #[test]
    fn instrucciones_entre_marcas_una_sola_vez() {
        let t = "# Mis reglas\nNo borrar nada.\n";
        let n = escrito(fusionar_instrucciones(t, "BLOQUE", false));
        assert_eq!(fusionar_instrucciones(&n, "BLOQUE", false), Fusion::SinCambios);
        assert_eq!(n.matches(MARCA_INICIO).count(), 1);
        assert!(n.starts_with("# Mis reglas"));
        assert_eq!(escrito(fusionar_instrucciones(&n, "", true)), t);
        // Bloque nuevo reemplaza al viejo.
        let n2 = escrito(fusionar_instrucciones(&n, "OTRO", false));
        assert!(n2.contains("OTRO") && !n2.contains("BLOQUE"));
    }

    #[test]
    fn la_marca_vieja_tambien_se_quita_y_el_archivo_propio_se_borra() {
        let viejo = format!("{MARCA_INICIO_VIEJA}\nX\n{MARCA_FIN}\n");
        assert_eq!(fusionar_instrucciones(&viejo, "", true), Fusion::Borrar);
        let mixto = format!("Mío\n\n{MARCA_INICIO_VIEJA}\nX\n{MARCA_FIN}\n");
        assert_eq!(escrito(fusionar_instrucciones(&mixto, "", true)), "Mío\n");
    }
}
