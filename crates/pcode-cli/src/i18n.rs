//! Textos de la CLI en español e inglés: ningún literal visible fuera de estas tablas.

use pcode_tui::i18n::Lang;

const ES: &[(&str, &str)] = &[
    (
        "chat.help",
        "Comandos:\n  /ayuda          esta ayuda\n  /nuevo          empieza otra conversación (olvida el historial)\n  /modelo [m]     muestra o cambia el modelo\n  /uso            tokens gastados en esta sesión\n  /coste          coste en dólares de esta sesión y presupuesto\n  /compactar      resume la conversación para liberar contexto\n  /deshacer       revierte los archivos del último turno del agente (/rehacer lo reaplica)\n  /recuerda <t>   guarda una decisión en la memoria del proyecto (/memoria la muestra, /olvida <n> borra)\n  /plan           modo plan: solo lee y propone (/construir vuelve)\n  @archivo        adjunta un archivo al mensaje\n  !orden          ejecuta una orden y adjunta su salida al próximo mensaje\n  /salir          termina (también Ctrl-D)\nUna línea que acaba en \\ continúa en la siguiente. Ctrl-C interrumpe al agente.",
    ),
    ("studio.close_hint", "(Ctrl+C para cerrar)"),
    (
        "daemon.no_tls",
        "aviso: escuchando fuera de loopback sin TLS; úsalo solo en una red de confianza o tras un túnel (WireGuard, Tailscale)",
    ),
];

const EN: &[(&str, &str)] = &[
    (
        "chat.help",
        "Commands:\n  /ayuda          this help\n  /nuevo          start a new conversation (forgets the history)\n  /modelo [m]     show or change the model\n  /uso            tokens spent in this session\n  /coste          cost in dollars of this session and the budget\n  /compactar      summarise the conversation to free up context\n  /deshacer       reverts the files of the agent's last turn (/rehacer reapplies them)\n  /recuerda <t>   saves a decision in the project memory (/memoria shows it, /olvida <n> deletes)\n  /plan           plan mode: read-only, only proposes (/construir goes back)\n  @archivo        attaches a file to the message\n  !orden          runs a command and attaches its output to the next message\n  /salir          quits (also Ctrl-D)\nA line ending in \\ continues on the next line. Ctrl-C interrupts the agent.",
    ),
    ("studio.close_hint", "(Ctrl+C to close)"),
    (
        "daemon.no_tls",
        "warning: listening beyond loopback without TLS; use it only on a trusted network or behind a tunnel (WireGuard, Tailscale)",
    ),
];

/// Texto de `key` en `lang` (`"??"` si falta, para que se note en las pruebas).
pub fn t(lang: Lang, key: &str) -> &'static str {
    let table = match lang {
        Lang::Es => ES,
        Lang::En => EN,
    };
    table
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
        .unwrap_or("??")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_dos_tablas_tienen_las_mismas_claves() {
        fn ks(t: &[(&'static str, &'static str)]) -> Vec<&'static str> {
            t.iter().map(|(k, _)| *k).collect()
        }
        assert_eq!(ks(ES), ks(EN));
    }

    #[test]
    fn clave_desconocida_devuelve_interrogaciones() {
        assert_eq!(t(Lang::En, "no.existe"), "??");
    }

    #[test]
    fn la_ayuda_en_ingles_conserva_los_comandos() {
        let ayuda = t(Lang::En, "chat.help");
        for cmd in ["/ayuda", "/nuevo", "/modelo", "/salir"] {
            assert!(ayuda.contains(cmd), "falta {cmd}");
        }
        assert!(!ayuda.contains("Comandos"));
    }

    #[test]
    fn ningun_texto_esta_vacio() {
        for (_, v) in ES.iter().chain(EN.iter()) {
            assert!(!v.is_empty());
        }
    }
}
