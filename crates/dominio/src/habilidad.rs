use serde::{Deserialize, Serialize};

/// Una skill de Claude (un `SKILL.md`): de BrainHUD, del usuario o de un plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Habilidad {
    pub nombre: String,
    pub descripcion: String,
    pub ruta: String,
    /// `brainhud`, `usuario`, `plugin:<nombre>` o `proyecto:<id>`.
    pub origen: String,
    pub cuerpo: String,
}
