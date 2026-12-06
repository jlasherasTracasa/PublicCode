//! Módulos JavaScript de Studio embebidos en el binario y servidos en `/studio/<nombre>`.

/// Tipo MIME de los módulos de Studio.
pub const JS_MIME: &str = "text/javascript; charset=utf-8";

/// Módulos de Studio embebidos en el binario: (nombre, contenido). Una línea por módulo:
/// `("difusa.js", include_str!("../web/studio/difusa.js")),`
pub const ASSETS: &[(&str, &str)] = &[
    ("difusa.js", include_str!("../web/studio/difusa.js")),
    ("tablero.js", include_str!("../web/studio/tablero.js")),
    (
        "multicursor.js",
        include_str!("../web/studio/multicursor.js"),
    ),
];

/// Comprueba que `name` es un nombre de módulo válido: acaba en `.js` y lo anterior son
/// minúsculas, cifras o `_` (sin barras, `..`, mayúsculas ni cadena vacía).
fn nombre_valido(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".js") else {
        return false;
    };
    !stem.is_empty()
        && stem
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Busca `name` en `table`. `None` si el nombre no es válido o no está.
pub fn find(
    table: &[(&'static str, &'static str)],
    name: &str,
) -> Option<(&'static str, &'static str)> {
    if !nombre_valido(name) {
        return None;
    }
    table
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, contenido)| (JS_MIME, *contenido))
}

/// Módulo de Studio por su nombre (lo que va detrás de `/studio/`): (mime, contenido).
pub fn asset(name: &str) -> Option<(&'static str, &'static str)> {
    find(ASSETS, name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLA: &[(&str, &str)] = &[("a_b.js", "export const X = 1;")];

    #[test]
    fn find_devuelve_mime_y_contenido() {
        assert_eq!(
            find(TABLA, "a_b.js"),
            Some((JS_MIME, "export const X = 1;"))
        );
    }

    #[test]
    fn find_rechaza_nombres_no_validos() {
        let tabla: &[(&str, &str)] = &[
            ("a_b.js", "x"),
            ("../a_b.js", "x"),
            ("a/b.js", "x"),
            ("A.js", "x"),
            ("a.css", "x"),
            (".js", "x"),
            ("", "x"),
        ];
        for nombre in ["../a_b.js", "a/b.js", "A.js", "a.css", ".js", ""] {
            assert_eq!(find(tabla, nombre), None, "nombre: {nombre:?}");
        }
    }

    #[test]
    fn find_desconocido_es_none() {
        assert_eq!(find(TABLA, "otro.js"), None);
    }

    #[test]
    fn index_solo_importa_modulos_registrados() {
        let html = include_str!("../web/index.html");
        // Las líneas de comentario (`//`) no importan nada: se saltan.
        for linea in html.lines().filter(|l| !l.trim_start().starts_with("//")) {
            for parte in linea.split("\"/studio/").skip(1) {
                let nombre = parte.split('"').next().unwrap_or("");
                assert!(
                    asset(nombre).is_some(),
                    "index.html importa /studio/{nombre} sin registrarlo en ASSETS"
                );
            }
        }
    }

    #[tokio::test]
    async fn la_ruta_sirve_difusa_con_tipo_javascript() {
        use axum::body::Body;
        use axum::http::{Request, StatusCode, header};
        use http_body_util::BodyExt;
        use tower::ServiceExt;

        let st = crate::AppState::new(std::env::temp_dir(), "/bin/true".into(), None);
        let r = crate::router(st)
            .oneshot(
                Request::get("/studio/difusa.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        let tipo = r
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(tipo.starts_with("text/javascript"), "tipo: {tipo}");
        let cuerpo = r.into_body().collect().await.unwrap().to_bytes();
        assert!(String::from_utf8_lossy(&cuerpo).contains("export function score"));
    }
}
