//! Fuente de conocimiento para el acceso remoto: la misma fuente de siempre, recortada a
//! los proyectos permitidos, sin archivos secretos y con los secretos del texto tapados.
//! Con ella se arma un índice aparte (`<datos>/remoto`): lo que no está ahí no existe para
//! un cliente remoto, ni en conteos.

use brainhud_dominio::habilidad::Habilidad;
use brainhud_dominio::proyecto::Proyecto;
use brainhud_dominio::puertos::{ArchivoFuente, DocumentoCrudo, FuenteConocimiento};
use brainhud_dominio::remoto::{es_archivo_secreto, nota_visible, ListaProyectos, Redactor};
use brainhud_dominio::Resultado;

/// (id, nombre) de cada proyecto.
type Nombres = Vec<(String, String)>;

pub struct FuenteRemota<'a, F: FuenteConocimiento + ?Sized> {
    pub fuente: &'a F,
    pub permitidos: ListaProyectos,
    /// Notas generales de la memoria del usuario (solo las que nombran proyectos permitidos y ninguno oculto).
    pub incluir_memoria: bool,
    redactor: Redactor,
}

impl<'a, F: FuenteConocimiento + ?Sized> FuenteRemota<'a, F> {
    pub fn new(fuente: &'a F, permitidos: ListaProyectos, incluir_memoria: bool) -> Self {
        Self { fuente, permitidos, incluir_memoria, redactor: Redactor::nuevo() }
    }

    /// (id, nombre) de los proyectos permitidos y de los ocultos.
    fn partir(&self) -> Resultado<(Nombres, Nombres)> {
        let (si, no): (Vec<Proyecto>, Vec<Proyecto>) =
            self.fuente.proyectos()?.into_iter().partition(|p| self.permitidos.permite(&p.id, &p.nombre));
        let par = |p: Proyecto| (p.id, p.nombre);
        Ok((si.into_iter().map(par).collect(), no.into_iter().map(par).collect()))
    }
}

impl<F: FuenteConocimiento + ?Sized> FuenteConocimiento for FuenteRemota<'_, F> {
    fn documentos(&self) -> Resultado<Vec<DocumentoCrudo>> {
        let (permitidos, ocultos) = self.partir()?;
        Ok(self
            .fuente
            .documentos()?
            .into_iter()
            .filter(|d| !es_archivo_secreto(&d.ruta))
            .filter(|d| nota_visible(d.proyecto.as_deref(), &d.texto, &permitidos, &ocultos, self.incluir_memoria))
            .map(|d| DocumentoCrudo { texto: self.redactor.redactar(&d.texto), ..d })
            .collect())
    }

    fn proyectos(&self) -> Resultado<Vec<Proyecto>> {
        Ok(self.fuente.proyectos()?.into_iter().filter(|p| self.permitidos.permite(&p.id, &p.nombre)).collect())
    }

    fn archivos_de_codigo(&self, proyecto: &Proyecto) -> Resultado<Vec<ArchivoFuente>> {
        if !self.permitidos.permite(&proyecto.id, &proyecto.nombre) {
            return Ok(Vec::new());
        }
        Ok(self.fuente.archivos_de_codigo(proyecto)?.into_iter().filter(|a| !es_archivo_secreto(&a.ruta)).collect())
    }

    fn leer(&self, ruta: &str) -> Resultado<String> {
        if es_archivo_secreto(ruta) {
            return Err(brainhud_dominio::ErrorDominio::Invalido(format!("{ruta}: archivo secreto")));
        }
        Ok(self.redactor.redactar(&self.fuente.leer(ruta)?))
    }

    fn habilidades(&self) -> Resultado<Vec<Habilidad>> {
        // Las skills de un proyecto oculto no se comparten; las generales sí.
        let (_, ocultos) = self.partir()?;
        Ok(self
            .fuente
            .habilidades()?
            .into_iter()
            .filter(|h| !ocultos.iter().any(|(id, _)| h.origen.eq_ignore_ascii_case(&format!("proyecto:{id}"))))
            .collect())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use brainhud_dominio::simbolo::Lenguaje;

    struct Falsa;

    fn proyecto(id: &str) -> Proyecto {
        Proyecto {
            id: id.into(),
            nombre: id.into(),
            raiz: format!("/p/{id}"),
            descripcion: String::new(),
            lenguajes: vec![],
            remoto: None,
        }
    }

    fn doc(ruta: &str, texto: &str, proyecto: Option<&str>) -> DocumentoCrudo {
        DocumentoCrudo { ruta: ruta.into(), texto: texto.into(), modificada: 0, tipo: None, proyecto: proyecto.map(Into::into) }
    }

    impl FuenteConocimiento for Falsa {
        fn documentos(&self) -> Resultado<Vec<DocumentoCrudo>> {
            Ok(vec![
                doc("/p/brainhud/README.md", "BrainHUD. TOKEN=\"abcdef123456\"", Some("brainhud")),
                doc("/p/tienda/README.md", "La tienda cobra con Stripe", Some("tienda")),
                doc("/m/memory/cobros.md", "En brainhud los cobros van aparte", None),
                doc("/m/memory/mezcla.md", "brainhud y tienda", None),
                doc("/p/brainhud/.env", "CLAVE=x", Some("brainhud")),
            ])
        }
        fn proyectos(&self) -> Resultado<Vec<Proyecto>> {
            Ok(vec![proyecto("brainhud"), proyecto("tienda")])
        }
        fn archivos_de_codigo(&self, p: &Proyecto) -> Resultado<Vec<ArchivoFuente>> {
            let a = |r: &str| ArchivoFuente { ruta: format!("{}/{r}", p.raiz), lenguaje: Lenguaje::Rust, modificado: 0, tamano: 0 };
            Ok(vec![a("src/main.rs"), a("certs/llave.pem")])
        }
        fn leer(&self, _ruta: &str) -> Resultado<String> {
            Ok("const API_KEY: &str = \"sk-ant-abcdefghijklmnopqrstuvwx\";".into())
        }
        fn habilidades(&self) -> Resultado<Vec<Habilidad>> {
            Ok(vec![])
        }
    }

    fn remota(memoria: bool) -> FuenteRemota<'static, Falsa> {
        FuenteRemota::new(&Falsa, ListaProyectos(vec!["brainhud".into()]), memoria)
    }

    #[test]
    fn solo_quedan_los_proyectos_permitidos() {
        let r = remota(true);
        let ids: Vec<String> = r.proyectos().unwrap().into_iter().map(|p| p.id).collect();
        assert_eq!(ids, vec!["brainhud"]);
        assert!(r.archivos_de_codigo(&proyecto("tienda")).unwrap().is_empty());
    }

    #[test]
    fn los_documentos_ocultos_y_secretos_no_salen_y_el_resto_va_tapado() {
        let docs = remota(true).documentos().unwrap();
        let rutas: Vec<&str> = docs.iter().map(|d| d.ruta.as_str()).collect();
        assert_eq!(rutas, vec!["/p/brainhud/README.md", "/m/memory/cobros.md"]);
        assert!(!docs[0].texto.contains("abcdef123456"));
        let sin_memoria = remota(false).documentos().unwrap();
        assert_eq!(sin_memoria.len(), 1);
    }

    #[test]
    fn el_codigo_secreto_no_se_indexa_y_lo_leido_va_tapado() {
        let r = remota(true);
        let archivos = r.archivos_de_codigo(&proyecto("brainhud")).unwrap();
        assert_eq!(archivos.len(), 1);
        assert!(r.leer("/p/brainhud/certs/llave.pem").is_err());
        assert!(!r.leer("/p/brainhud/src/main.rs").unwrap().contains("sk-ant-"));
    }
}
