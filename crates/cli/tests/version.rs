//! La versión del plugin (lo que ven Claude Code y los demás agentes) tiene que ser la del
//! workspace: antes se desincronizaron (plugin 0.5.0, binario 0.7.1).

use std::path::Path;

fn version_en(archivo: &str) -> Vec<String> {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let texto = std::fs::read_to_string(raiz.join(archivo)).expect("no se pudo leer el manifiesto");
    let json: serde_json::Value = serde_json::from_str(&texto).expect("manifiesto inválido");
    let mut out = Vec::new();
    fn buscar(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, x) in m {
                    if k == "version" {
                        if let Some(s) = x.as_str() {
                            out.push(s.to_string());
                        }
                    }
                    buscar(x, out);
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| buscar(x, out)),
            _ => {}
        }
    }
    buscar(&json, &mut out);
    out
}

#[test]
fn el_plugin_y_el_marketplace_dicen_la_version_del_workspace() {
    let esperada = env!("CARGO_PKG_VERSION");
    for archivo in [
        ".claude-plugin/plugin.json",
        ".claude-plugin/marketplace.json",
    ] {
        for v in version_en(archivo) {
            assert_eq!(v, esperada, "{archivo} dice {v} y el workspace {esperada}");
        }
    }
}
