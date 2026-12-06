//! Cierre con cambios sin guardar: qué pestañas hay que guardar antes de cerrar una pestaña o la ventana.
use crate::state::Tabs;

/// Lo que el usuario quiere cerrar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloseTarget {
    /// Una pestaña, por su ruta.
    Tab(String),
    /// La ventana entera.
    Window,
}

/// Índices de las pestañas con cambios sin guardar a las que afecta el cierre.
pub fn dirty_indexes(tabs: &Tabs, target: &CloseTarget) -> Vec<usize> {
    match target {
        CloseTarget::Tab(path) => tabs
            .list
            .iter()
            .enumerate()
            .find(|(_, tab)| tab.path == *path)
            .filter(|(_, tab)| tab.dirty())
            .map(|(index, _)| index)
            .into_iter()
            .collect(),
        CloseTarget::Window => tabs
            .list
            .iter()
            .enumerate()
            .filter(|(_, tab)| tab.dirty())
            .map(|(index, _)| index)
            .collect(),
    }
}

/// Nombres cortos de esas pestañas (vacío = se puede cerrar sin preguntar).
pub fn dirty_titles(tabs: &Tabs, target: &CloseTarget) -> Vec<String> {
    dirty_indexes(tabs, target)
        .into_iter()
        .map(|index| tabs.list[index].title().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modified_tabs() -> Tabs {
        let mut tabs = Tabs::default();
        tabs.open("src/a.rs", "uno".to_string());
        tabs.open("b.md", "dos".to_string());
        tabs.open("c.py", "tres".to_string());
        tabs.list[0].text.push('!');
        tabs.list[2].text.push('!');
        tabs
    }

    #[test]
    fn ventana_lista_todas_las_modificadas() {
        let tabs = modified_tabs();
        let target = CloseTarget::Window;
        assert_eq!(dirty_indexes(&tabs, &target), [0, 2]);
        assert_eq!(dirty_titles(&tabs, &target), ["a.rs", "c.py"]);
    }

    #[test]
    fn pestana_sin_cambios_no_pregunta() {
        let tabs = modified_tabs();
        let target = CloseTarget::Tab("b.md".to_string());
        assert!(dirty_indexes(&tabs, &target).is_empty());
        assert!(dirty_titles(&tabs, &target).is_empty());
    }

    #[test]
    fn pestana_con_cambios_pregunta_solo_por_ella() {
        let tabs = modified_tabs();
        let target = CloseTarget::Tab("src/a.rs".to_string());
        assert_eq!(dirty_indexes(&tabs, &target), [0]);
        assert_eq!(dirty_titles(&tabs, &target), ["a.rs"]);
    }

    #[test]
    fn ruta_que_no_esta_abierta() {
        let tabs = modified_tabs();
        let target = CloseTarget::Tab("no-abierta".to_string());
        assert!(dirty_indexes(&tabs, &target).is_empty());
        assert!(dirty_titles(&tabs, &target).is_empty());
        assert!(dirty_indexes(&Tabs::default(), &CloseTarget::Window).is_empty());
    }
}
