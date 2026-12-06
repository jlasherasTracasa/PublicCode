//! Enlace de un solo uso y cookies de sesión de Studio. Lógica pura: no hace E/S ni genera
//! aleatoriedad; el valor de la cookie nueva lo pasa quien llama.

/// Sesiones de navegador que se guardan como mucho.
pub const MAX_WEB_SESSIONS: usize = 16;

/// Compara dos cadenas sin que el tiempo dependa de dónde difieren.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut acumulado: u8 = 0;
    for (x, y) in a.bytes().zip(b.bytes()) {
        acumulado |= x ^ y;
    }
    acumulado == 0
}

/// Resultado de canjear el token de la URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Redeem {
    /// Modo antiguo: el token vale siempre y la cookie es el propio token.
    Legacy,
    /// Canje correcto: valor de la cookie de sesión nueva.
    Session(String),
    /// El enlace ya se usó.
    AlreadyUsed,
    /// El token no es el del demonio.
    Wrong,
}

/// Estado del canje del enlace y cookies de sesión válidas.
#[derive(Debug, Default)]
pub struct WebSessions {
    single_use: bool,
    used: bool,
    cookies: Vec<String>,
}

impl WebSessions {
    /// Activa o desactiva el enlace de un solo uso.
    pub fn set_single_use(&mut self, on: bool) {
        self.single_use = on;
    }

    /// Indica si está activo el enlace de un solo uso.
    pub fn single_use(&self) -> bool {
        self.single_use
    }

    /// Canjea el token presentado en la URL.
    pub fn redeem(&mut self, presented: &str, token: &str, fresh: String) -> Redeem {
        if !constant_time_eq(presented, token) {
            return Redeem::Wrong;
        }
        if !self.single_use {
            return Redeem::Legacy;
        }
        if self.used {
            return Redeem::AlreadyUsed;
        }
        self.used = true;
        self.remember(fresh.clone());
        Redeem::Session(fresh)
    }

    /// Indica si la cookie de sesión es válida.
    pub fn is_valid(&self, cookie: &str) -> bool {
        self.cookies.iter().any(|c| constant_time_eq(c, cookie))
    }

    /// Guarda una cookie de sesión y descarta la más antigua si se supera el límite.
    fn remember(&mut self, cookie: String) {
        self.cookies.push(cookie);
        while self.cookies.len() > MAX_WEB_SESSIONS {
            self.cookies.remove(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparacion_en_tiempo_constante() {
        assert!(constant_time_eq("abc", "abc"));
        assert!(constant_time_eq("", ""));
        assert!(!constant_time_eq("abc", "abcd"));
        assert!(!constant_time_eq("abc", "abd"));
    }

    #[test]
    fn modo_antiguo_no_gasta_el_enlace() {
        let mut w = WebSessions::default();
        assert_eq!(w.redeem("tk", "tk", "c1".into()), Redeem::Legacy);
        assert_eq!(w.redeem("tk", "tk", "c1".into()), Redeem::Legacy);
    }

    #[test]
    fn un_solo_uso_canjea_una_vez() {
        let mut w = WebSessions::default();
        w.set_single_use(true);
        assert!(w.single_use());
        assert_eq!(
            w.redeem("tk", "tk", "c1".into()),
            Redeem::Session("c1".into())
        );
        assert_eq!(w.redeem("tk", "tk", "c2".into()), Redeem::AlreadyUsed);
    }

    #[test]
    fn token_incorrecto_no_gasta_el_enlace() {
        let mut w = WebSessions::default();
        w.set_single_use(true);
        assert_eq!(w.redeem("mal", "tk", "c1".into()), Redeem::Wrong);
        assert_eq!(
            w.redeem("tk", "tk", "c1".into()),
            Redeem::Session("c1".into())
        );
    }

    #[test]
    fn la_cookie_canjeada_es_valida() {
        let mut w = WebSessions::default();
        w.set_single_use(true);
        w.redeem("tk", "tk", "c1".into());
        assert!(w.is_valid("c1"));
        assert!(!w.is_valid("tk"));
    }

    #[test]
    fn se_guardan_como_mucho_dieciseis() {
        let mut w = WebSessions::default();
        for i in 0..17 {
            w.remember(format!("c{i}"));
        }
        assert!(!w.is_valid("c0"));
        assert!(w.is_valid("c16"));
        assert_eq!(w.cookies.len(), MAX_WEB_SESSIONS);
    }
}
