//! Mapa de atajos de la TUI y lectura de `keybindings.toml` (lógica pura, sin E/S de terminal).
//!
//! Cada [`Action`] tiene un nombre en el archivo y un atajo por defecto. [`KeyMap`] guarda qué
//! combinación dispara cada acción; [`load_keymap`] lo carga del primer archivo que exista.
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Acción de la TUI que se puede asignar a una tecla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Interrupt,
    Quit,
    ToggleOutputs,
    ClearInput,
    TogglePlan,
    ScrollUp,
    ScrollDown,
    NewLine,
    Leader,
    ToggleSide,
    Help,
}

impl Action {
    /// Todas, en el orden en que se listan.
    pub const ALL: [Action; 11] = [
        Action::Interrupt,
        Action::Quit,
        Action::ToggleOutputs,
        Action::ClearInput,
        Action::TogglePlan,
        Action::ScrollUp,
        Action::ScrollDown,
        Action::NewLine,
        Action::Leader,
        Action::ToggleSide,
        Action::Help,
    ];

    /// Nombre en `keybindings.toml` (`interrumpir`, `salir`…).
    pub fn name(self) -> &'static str {
        match self {
            Action::Interrupt => "interrumpir",
            Action::Quit => "salir",
            Action::ToggleOutputs => "salidas",
            Action::ClearInput => "borrar",
            Action::TogglePlan => "plan",
            Action::ScrollUp => "subir",
            Action::ScrollDown => "bajar",
            Action::NewLine => "nueva_linea",
            Action::Leader => "lider",
            Action::ToggleSide => "lateral",
            Action::Help => "ayuda",
        }
    }

    /// Acción con ese nombre de `keybindings.toml`, si existe.
    fn from_name(nombre: &str) -> Option<Action> {
        Action::ALL.iter().copied().find(|a| a.name() == nombre)
    }

    /// Atajo por defecto: el que `app.rs` usaba de forma fija.
    fn default_combo(self) -> KeyCombo {
        let (code, mods) = match self {
            Action::Interrupt => (KeyCode::Char('c'), KeyModifiers::CONTROL),
            Action::Quit => (KeyCode::Char('d'), KeyModifiers::CONTROL),
            Action::ToggleOutputs => (KeyCode::Char('o'), KeyModifiers::CONTROL),
            Action::ClearInput => (KeyCode::Char('u'), KeyModifiers::CONTROL),
            Action::TogglePlan => (KeyCode::BackTab, KeyModifiers::NONE),
            Action::ScrollUp => (KeyCode::PageUp, KeyModifiers::NONE),
            Action::ScrollDown => (KeyCode::PageDown, KeyModifiers::NONE),
            Action::NewLine => (KeyCode::Enter, KeyModifiers::ALT),
            Action::Leader => (KeyCode::Char('x'), KeyModifiers::CONTROL),
            Action::ToggleSide => (KeyCode::Char('b'), KeyModifiers::CONTROL),
            Action::Help => (KeyCode::F(1), KeyModifiers::NONE),
        };
        KeyCombo { code, mods }
    }
}

/// Una combinación de teclas normalizada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyCombo {
    pub code: KeyCode,
    pub mods: KeyModifiers,
}

/// Modificadores que cuentan para un atajo.
const MODS_VALIDOS: KeyModifiers = KeyModifiers::CONTROL
    .union(KeyModifiers::ALT)
    .union(KeyModifiers::SHIFT);

impl KeyCombo {
    /// De texto: `"ctrl+k"`, `"alt+enter"`, `"f1"`.
    pub fn parse(s: &str) -> Result<KeyCombo, String> {
        let error = || format!("atajo no válido «{s}»");
        let partes: Vec<&str> = s.split('+').collect();
        let (tecla, modificadores) = partes.split_last().ok_or_else(error)?;
        let mut mods = KeyModifiers::NONE;
        for m in modificadores {
            mods |= match *m {
                "ctrl" => KeyModifiers::CONTROL,
                "alt" => KeyModifiers::ALT,
                "shift" => KeyModifiers::SHIFT,
                _ => return Err(error()),
            };
        }
        let code = code_from_name(tecla).ok_or_else(error)?;
        Ok(KeyCombo { code, mods })
    }

    /// De una pulsación.
    pub fn from_event(ev: &KeyEvent) -> KeyCombo {
        let mods = ev.modifiers & MODS_VALIDOS;
        match ev.code {
            KeyCode::Char(c) => KeyCombo {
                code: KeyCode::Char(c.to_lowercase().next().unwrap_or(c)),
                mods: mods - KeyModifiers::SHIFT,
            },
            KeyCode::BackTab => KeyCombo {
                code: KeyCode::BackTab,
                mods: mods - KeyModifiers::SHIFT,
            },
            code => KeyCombo { code, mods },
        }
    }

    /// A texto (lo inverso de `parse`).
    pub fn text(&self) -> String {
        let mut partes: Vec<String> = Vec::new();
        if self.mods.contains(KeyModifiers::CONTROL) {
            partes.push("ctrl".to_string());
        }
        if self.mods.contains(KeyModifiers::ALT) {
            partes.push("alt".to_string());
        }
        if self.mods.contains(KeyModifiers::SHIFT) {
            partes.push("shift".to_string());
        }
        partes.push(name_from_code(self.code));
        partes.join("+")
    }
}

/// Tecla a partir de su nombre en el atajo (`enter`, `f1`, `k`…).
fn code_from_name(nombre: &str) -> Option<KeyCode> {
    let code = match nombre {
        "enter" => KeyCode::Enter,
        "tab" => KeyCode::Tab,
        "backtab" => KeyCode::BackTab,
        "esc" => KeyCode::Esc,
        "space" => KeyCode::Char(' '),
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        "delete" => KeyCode::Delete,
        _ => {
            if let Some(n) = nombre.strip_prefix('f').and_then(|n| n.parse::<u8>().ok())
                && (1..=12).contains(&n)
            {
                return Some(KeyCode::F(n));
            }
            let mut chars = nombre.chars();
            match (chars.next(), chars.next()) {
                // Solo minúsculas: `KeyCombo::from_event` normaliza a minúscula.
                (Some(c), None) if !c.is_uppercase() && !c.is_whitespace() => KeyCode::Char(c),
                _ => return None,
            }
        }
    };
    Some(code)
}

/// Nombre en el atajo de una tecla (lo inverso de [`code_from_name`]).
fn name_from_code(code: KeyCode) -> String {
    let nombre = match code {
        KeyCode::Enter => "enter",
        KeyCode::Tab => "tab",
        KeyCode::BackTab => "backtab",
        KeyCode::Esc => "esc",
        KeyCode::Char(' ') => "space",
        KeyCode::Up => "up",
        KeyCode::Down => "down",
        KeyCode::Left => "left",
        KeyCode::Right => "right",
        KeyCode::Home => "home",
        KeyCode::End => "end",
        KeyCode::PageUp => "pageup",
        KeyCode::PageDown => "pagedown",
        KeyCode::Delete => "delete",
        KeyCode::Char(c) => return c.to_string(),
        KeyCode::F(n) => return format!("f{n}"),
        otro => return format!("{otro:?}").to_lowercase(),
    };
    nombre.to_string()
}

/// Qué tecla dispara cada acción.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyMap(BTreeMap<Action, KeyCombo>);

impl KeyMap {
    /// Mapa con los atajos de siempre.
    pub fn default_map() -> KeyMap {
        KeyMap(
            Action::ALL
                .iter()
                .map(|a| (*a, a.default_combo()))
                .collect(),
        )
    }

    /// Mapa por defecto con los cambios de `keybindings.toml` (tabla `[atajos]`).
    pub fn from_toml(s: &str) -> Result<KeyMap, String> {
        let doc: BTreeMap<String, BTreeMap<String, String>> =
            toml::from_str(s).map_err(|e| format!("keybindings.toml: {e}"))?;
        let mut mapa = KeyMap::default_map();
        if let Some(atajos) = doc.get("atajos") {
            for (nombre, texto) in atajos {
                let accion = Action::from_name(nombre)
                    .ok_or_else(|| format!("acción desconocida «{nombre}»"))?;
                mapa.0.insert(accion, KeyCombo::parse(texto)?);
            }
        }
        for (i, a) in Action::ALL.iter().enumerate() {
            for b in &Action::ALL[i + 1..] {
                if let (Some(ca), Some(cb)) = (mapa.0.get(a), mapa.0.get(b))
                    && ca == cb
                {
                    return Err(format!(
                        "atajo repetido «{}»: {} y {}",
                        ca.text(),
                        a.name(),
                        b.name()
                    ));
                }
            }
        }
        Ok(mapa)
    }

    /// La acción cuyo atajo es la pulsación `ev`, si hay alguna.
    pub fn action(&self, ev: &KeyEvent) -> Option<Action> {
        let combo = KeyCombo::from_event(ev);
        self.0.iter().find(|(_, c)| **c == combo).map(|(a, _)| *a)
    }

    /// Pares `(acción, atajo)` en el orden de [`Action::ALL`].
    pub fn bindings(&self) -> Vec<(Action, String)> {
        Action::ALL
            .iter()
            .filter_map(|a| self.0.get(a).map(|c| (*a, c.text())))
            .collect()
    }
}

/// Mapa del primer archivo que exista; el de por defecto si no hay ninguno.
pub fn load_keymap(paths: &[PathBuf]) -> Result<KeyMap, String> {
    for ruta in paths {
        if ruta.exists() {
            let contenido =
                std::fs::read_to_string(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
            return KeyMap::from_toml(&contenido);
        }
    }
    Ok(KeyMap::default_map())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyEventKind;

    fn ev(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new_with_kind(code, mods, KeyEventKind::Press)
    }

    #[test]
    fn atajos_por_defecto() {
        let m = KeyMap::default_map();
        assert_eq!(
            m.action(&ev(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(Action::Interrupt)
        );
        assert_eq!(
            m.action(&ev(KeyCode::BackTab, KeyModifiers::SHIFT)),
            Some(Action::TogglePlan)
        );
        assert_eq!(
            m.action(&ev(KeyCode::F(1), KeyModifiers::NONE)),
            Some(Action::Help)
        );
        assert_eq!(m.action(&ev(KeyCode::Char('a'), KeyModifiers::NONE)), None);
    }

    #[test]
    fn toml_sobrescribe() {
        let m = KeyMap::from_toml("[atajos]\nsalir = \"ctrl+q\"\nayuda = \"f2\"\n").unwrap();
        assert_eq!(
            m.action(&ev(KeyCode::Char('q'), KeyModifiers::CONTROL)),
            Some(Action::Quit)
        );
        assert_eq!(
            m.action(&ev(KeyCode::Char('d'), KeyModifiers::CONTROL)),
            None
        );
        assert_eq!(
            m.action(&ev(KeyCode::F(2), KeyModifiers::NONE)),
            Some(Action::Help)
        );
    }

    #[test]
    fn conflicto_es_error() {
        let err = KeyMap::from_toml("[atajos]\nsalidas = \"ctrl+b\"\n").unwrap_err();
        assert_eq!(err, "atajo repetido «ctrl+b»: salidas y lateral");
    }

    #[test]
    fn accion_o_atajo_desconocidos_son_error() {
        let err = KeyMap::from_toml("[atajos]\nvolar = \"f3\"\n").unwrap_err();
        assert_eq!(err, "acción desconocida «volar»");
        let err = KeyMap::from_toml("[atajos]\nsalir = \"ctrl+\"\n").unwrap_err();
        assert!(err.contains("atajo no válido"), "{err}");
    }

    #[test]
    fn texto_y_parse_son_inversos() {
        for (_, texto) in KeyMap::default_map().bindings() {
            assert_eq!(KeyCombo::parse(&texto).unwrap().text(), texto);
        }
    }

    #[test]
    fn load_usa_el_primer_archivo_que_existe() {
        let dir = tempfile::tempdir().unwrap();
        let archivo = dir.path().join("keybindings.toml");
        std::fs::write(&archivo, "[atajos]\nsalir = \"ctrl+q\"\n").unwrap();
        let rutas = [dir.path().join("no-existe.toml"), archivo];
        let m = load_keymap(&rutas).unwrap();
        assert_eq!(
            m.action(&ev(KeyCode::Char('q'), KeyModifiers::CONTROL)),
            Some(Action::Quit)
        );
        assert_eq!(load_keymap(&[]).unwrap(), KeyMap::default_map());
    }
}
