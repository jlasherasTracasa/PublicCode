//! Dibujo de la TUI: transcripción, entrada, barra de estado y ventana de aprobación.
use crate::app::{App, Entry, ToolState};
use crate::diff::diff_lines;
use crate::i18n::t;
use crate::markdown::{render_markdown_lines, wrap};
use crate::side::{SIDE_WIDTH, side_lines, side_visible};
use crate::status::{StatusData, cost_usd, status_text};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

const SPINNER: [&str; 4] = ["◐", "◓", "◑", "◒"];
/// Líneas de salida de una tool que se muestran plegadas.
const FOLDED_LINES: usize = 3;
/// Líneas de salida de una tool que se muestran desplegadas.
const EXPANDED_LINES: usize = 40;

/// Líneas de la transcripción, ya ajustadas a `width`.
pub fn transcript_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    transcript_owned(app, width)
        .into_iter()
        .map(|x| x.1)
        .collect()
}

/// Líneas de la transcripción con el índice de la entrada de cada una (la línea en blanco tras una
/// entrada también lleva su índice).
fn transcript_owned(app: &App, width: u16) -> Vec<(usize, Line<'static>)> {
    let th = &app.theme;
    let mut owned: Vec<(usize, Line<'static>)> = vec![];
    for (idx, e) in app.entries.iter().enumerate() {
        let mut out: Vec<Line<'static>> = vec![];
        match e {
            Entry::User(text) => {
                // Tarjeta: fondo a todo el ancho, una línea de margen arriba y abajo y una barra
                // de acento a la izquierda.
                let card = th.bubble();
                let pad = |l: Line<'static>| -> Line<'static> {
                    let used = l.width() as u16;
                    let mut l = l;
                    l.spans.push(Span::styled(
                        " ".repeat(width.saturating_sub(used) as usize),
                        card,
                    ));
                    l
                };
                let bar = Span::styled(
                    "▌",
                    card.patch(th.strong()).bg(if th.use_color {
                        th.bubble_bg
                    } else {
                        ratatui::style::Color::Reset
                    }),
                );
                out.push(pad(Line::from(vec![bar.clone()])));
                for l in text.lines() {
                    for w in wrap(
                        Line::from(Span::styled(l.to_string(), card)),
                        width.saturating_sub(3).max(1),
                    ) {
                        let mut spans = vec![bar.clone(), Span::styled(" ", card)];
                        spans.extend(w.spans);
                        out.push(pad(Line::from(spans)));
                    }
                }
                out.push(pad(Line::from(vec![bar])));
            }
            Entry::Assistant { text, .. } => out.extend(render_markdown_lines(text, width, th)),
            Entry::Tool {
                name,
                brief,
                state,
                output,
            } => {
                let (sym, st) = match state {
                    ToolState::Running => (SPINNER[app.spinner % 4], th.warning()),
                    ToolState::Ok => ("✓", th.good()),
                    ToolState::Err => ("✗", th.bad()),
                };
                out.extend(wrap(
                    Line::from(vec![
                        Span::styled(format!("{sym} {name} "), st),
                        Span::styled(brief.clone(), th.dimmed()),
                    ]),
                    width,
                ));
                if *state != ToolState::Running {
                    let lines: Vec<&str> = output.lines().collect();
                    let max = if app.expand_tools
                        || app.expanded.contains(&idx)
                        || *state == ToolState::Err
                    {
                        EXPANDED_LINES
                    } else {
                        FOLDED_LINES
                    };
                    let style = if *state == ToolState::Err {
                        th.bad()
                    } else {
                        th.dimmed()
                    };
                    if lines.is_empty() {
                        out.push(Line::from(Span::styled(
                            format!("  ⎿ {}", t(app.lang, "no_output")),
                            th.dimmed(),
                        )));
                    }
                    for (i, l) in lines.iter().take(max).enumerate() {
                        let p = if i == 0 { "  ⎿ " } else { "    " };
                        out.extend(wrap(
                            Line::from(Span::styled(format!("{p}{l}"), style)),
                            width,
                        ));
                    }
                    if lines.len() > max {
                        out.push(Line::from(Span::styled(
                            format!("    … +{} {}", lines.len() - max, t(app.lang, "lines")),
                            th.dimmed(),
                        )));
                    }
                }
            }
            Entry::Welcome => {
                // Tarjeta con borde redondeado: logo, nombre, modelo y consejos.
                let w = width.clamp(20, 72) as usize;
                let inner = w.saturating_sub(4);
                let border = th.strong();
                let row = |spans: Vec<Span<'static>>| -> Line<'static> {
                    let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
                    let mut v = vec![Span::styled("│ ", border)];
                    v.extend(spans);
                    v.push(Span::raw(" ".repeat(inner.saturating_sub(used))));
                    v.push(Span::styled(" │", border));
                    Line::from(v)
                };
                out.push(Line::from(Span::styled(
                    format!("╭{}╮", "─".repeat(w - 2)),
                    border,
                )));
                out.push(row(vec![
                    Span::styled(
                        " >_ ",
                        th.bar().add_modifier(ratatui::style::Modifier::BOLD),
                    ),
                    Span::styled("  PublicCode", th.strong()),
                    Span::styled(
                        format!("  ·  {}", app.model)
                            .chars()
                            .take(inner.saturating_sub(16))
                            .collect::<String>(),
                        th.dimmed(),
                    ),
                ]));
                out.push(row(vec![]));
                for l in t(app.lang, "welcome")
                    .lines()
                    .chain(t(app.lang, "tips").lines())
                {
                    let cut: String = l.chars().take(inner).collect();
                    out.push(row(vec![Span::styled(cut, th.text())]));
                }
                out.push(Line::from(Span::styled(
                    format!("╰{}╯", "─".repeat(w - 2)),
                    border,
                )));
            }
            Entry::Info(text) => {
                for l in text.lines() {
                    out.extend(wrap(
                        Line::from(Span::styled(l.to_string(), th.dimmed())),
                        width,
                    ));
                }
            }
            Entry::Error(text) => {
                out.extend(wrap(
                    Line::from(Span::styled(text.clone(), th.bad())),
                    width,
                ));
            }
        }
        out.push(Line::default());
        owned.extend(out.into_iter().map(|l| (idx, l)));
    }
    owned
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

/// Altura de la caja de entrada: una fila por línea de texto (de 1 a 6) más el marco.
fn input_height(app: &App, width: u16) -> u16 {
    let inner_w = width.saturating_sub(2).max(1);
    let lineas = app
        .input
        .split('\n')
        .flat_map(|l| wrap(Line::from(l.to_string()), inner_w))
        .count();
    (lineas as u16).clamp(1, 6) + 2
}

/// Reparte la pantalla en cabecera, cuerpo, entrada y barra de estado.
fn layout_rows(app: &App, area: Rect) -> [Rect; 4] {
    Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(input_height(app, area.width)),
        Constraint::Length(1),
    ])
    .areas(area)
}

/// Parte el cuerpo en transcripción y barra lateral a la derecha, si está pedida y cabe.
fn split_side(show: bool, width: u16, body: Rect) -> (Rect, Option<Rect>) {
    if side_visible(show, width) {
        let [b, s] =
            Layout::horizontal([Constraint::Min(1), Constraint::Length(SIDE_WIDTH)]).areas(body);
        (b, Some(s))
    } else {
        (body, None)
    }
}

/// Zona de la pantalla donde se dibuja la transcripción.
pub fn body_area(app: &App, area: Rect) -> Rect {
    let [_, body, _, _] = layout_rows(app, area);
    split_side(app.show_side, area.width, body).0
}

/// Índice de la entrada dibujada en esa celda (`None` fuera de la transcripción).
pub fn entry_at(app: &App, area: Rect, col: u16, row: u16) -> Option<usize> {
    let body = body_area(app, area);
    let dentro = col >= body.x && col < body.right() && row >= body.y && row < body.bottom();
    if !dentro {
        return None;
    }
    let lines = transcript_owned(app, body.width.max(1));
    let total = lines.len() as u16;
    let max_scroll = total.saturating_sub(body.height);
    let offset = max_scroll.saturating_sub(app.scroll.min(max_scroll));
    lines
        .get(offset as usize + (row - body.y) as usize)
        .map(|x| x.0)
}

/// Dibuja toda la TUI. No tiene efectos fuera del `Frame`.
pub fn render(app: &App, f: &mut Frame) {
    let th = &app.theme;
    let area = f.area();
    let inner_w = area.width.saturating_sub(2).max(1);
    // Con la búsqueda del historial abierta, la caja muestra la entrada encontrada (o nada).
    let texto: &str = match &app.search {
        Some((_, Some(i))) => app.history[*i].as_str(),
        Some(_) => "",
        None => app.input.as_str(),
    };
    let input_lines: Vec<Line> = texto
        .split('\n')
        .flat_map(|l| wrap(Line::from(l.to_string()), inner_w))
        .collect();
    let [header, body, input_area, status] = layout_rows(app, area);
    let (body, side) = split_side(app.show_side, area.width, body);
    if let Some(side) = side {
        f.render_widget(
            Paragraph::new(side_lines(app, SIDE_WIDTH - 1)).block(
                Block::new()
                    .borders(Borders::LEFT)
                    .border_style(th.dimmed()),
            ),
            side,
        );
    }

    // Barra superior: logo, nombre y modelo a la izquierda; estado a la derecha.
    let state = if app.busy {
        format!("{} {}", SPINNER[app.spinner % 4], t(app.lang, "working"))
    } else {
        t(app.lang, "ready").to_string()
    };
    let mut left = format!(" >_ PublicCode  ·  {}", app.model);
    let mode = if app.plan {
        format!(" ◆ {} ", t(app.lang, "plan"))
    } else {
        String::new()
    };
    let right = format!("{state} ");
    // Título de la sesión, si cabe: "  ·  <título>" recortado al ancho libre.
    let fijo = left.chars().count() + mode.chars().count() + 1 + right.chars().count();
    let libre = (header.width as usize).saturating_sub(fijo + 5);
    if !app.title.is_empty() && libre > 0 {
        let titulo: String = app.title.chars().take(libre).collect();
        left.push_str(&format!("  ·  {titulo}"));
    }
    let gap = (header.width as usize)
        .saturating_sub(left.chars().count() + mode.chars().count() + 1 + right.chars().count());
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(left, th.bar().add_modifier(ratatui::style::Modifier::BOLD)),
            Span::styled(" ", th.bar()),
            Span::styled(
                mode,
                if th.use_color {
                    ratatui::style::Style::new()
                        .bg(th.warn)
                        .fg(ratatui::style::Color::Black)
                        .add_modifier(ratatui::style::Modifier::BOLD)
                } else {
                    th.bar().add_modifier(ratatui::style::Modifier::BOLD)
                },
            ),
            Span::styled(" ".repeat(gap), th.bar()),
            Span::styled(right, th.bar()),
        ]))
        .style(th.bar()),
        header,
    );

    // Transcripción: se pinta desde el final, desplazada `scroll` líneas hacia arriba.
    let lines = transcript_lines(app, body.width.max(1));
    let total = lines.len() as u16;
    let max_scroll = total.saturating_sub(body.height);
    let offset = max_scroll.saturating_sub(app.scroll.min(max_scroll));
    f.render_widget(Paragraph::new(lines).scroll((offset, 0)), body);

    // Entrada.
    let title = if let Some((query, _)) = &app.search {
        format!("{}«{}» ", t(app.lang, "search"), query)
    } else if app.busy {
        format!(
            " {} {}",
            SPINNER[app.spinner % 4],
            t(app.lang, "busy").trim_start_matches(" ⏳ ")
        )
    } else {
        t(app.lang, "input").to_string()
    };
    let accent = if app.busy { th.warning() } else { th.strong() };
    let (modo, estilo_modo) = if app.plan {
        (t(app.lang, "mode_plan"), th.warning())
    } else {
        (t(app.lang, "mode_build"), th.dimmed())
    };
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .title(Span::styled(title, accent))
        .title_bottom(Span::styled(modo, estilo_modo))
        .border_style(accent);
    if let Some(vi) = &app.vi {
        let (clave, estilo) = match vi.mode {
            crate::vi::ViMode::Normal => ("vi_normal", th.warning()),
            crate::vi::ViMode::Insert => ("vi_insert", th.dimmed()),
        };
        block =
            block.title_top(Line::from(Span::styled(t(app.lang, clave), estilo)).right_aligned());
    }
    if !app.queue.is_empty() {
        block = block.title_bottom(
            Line::from(Span::styled(
                format!(" ⧗ {} {} ", app.queue.len(), t(app.lang, "queued")),
                th.warning(),
            ))
            .right_aligned(),
        );
    }
    let visible = (input_area.height - 2) as usize;
    let skip = input_lines.len().saturating_sub(visible);
    // Líneas ajustadas del texto antes del cursor; con la búsqueda abierta, el cursor va al final.
    let mut pos = if app.search.is_some() {
        texto.len()
    } else {
        app.cursor.min(texto.len())
    };
    while !texto.is_char_boundary(pos) {
        pos -= 1;
    }
    let antes: Vec<Line> = texto[..pos]
        .split('\n')
        .flat_map(|l| wrap(Line::from(l.to_string()), inner_w))
        .collect();
    let shown: Vec<Line> = input_lines.into_iter().skip(skip).collect();
    let (cx, cy) = (
        antes.last().map(|l| l.width() as u16).unwrap_or(0),
        antes.len().saturating_sub(1).saturating_sub(skip) as u16,
    );
    f.render_widget(Paragraph::new(shown).block(block), input_area);
    if app.approval.is_none() {
        f.set_cursor_position((
            (input_area.x + 1 + cx).min(input_area.right().saturating_sub(2)),
            input_area.y + 1 + cy,
        ));
    }

    // Sugerencias de `@archivo`, encima de la entrada.
    if !app.suggestions.is_empty() && app.approval.is_none() {
        let n = app.suggestions.len() as u16;
        let h = (n + 2).min(input_area.y.saturating_sub(body.y));
        let w = body.width.saturating_sub(2).clamp(10, 70);
        if h >= 3 {
            let r = Rect::new(input_area.x + 1, input_area.y - h, w, h);
            let orden = app.suggestions[0].starts_with('/');
            let inner = r.width.saturating_sub(2) as usize;
            let items: Vec<Line> = app
                .suggestions
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let st = if i == app.suggestion {
                        th.bubble()
                    } else {
                        th.text()
                    };
                    let sym = if i == app.suggestion { "› " } else { "  " };
                    if orden {
                        let ayuda = crate::commands::find(f.trim_start_matches('/'))
                            .map(|spec| crate::commands::help(spec, app.lang))
                            .unwrap_or("");
                        let fila = format!("{sym}{f}  {ayuda}");
                        let fila: String = fila.chars().take(inner).collect();
                        return Line::from(Span::styled(fila, st));
                    }
                    Line::from(Span::styled(format!("{sym}{f}"), st))
                })
                .collect();
            let titulo = if orden { " / " } else { " @ " };
            f.render_widget(Clear, r);
            f.render_widget(
                Paragraph::new(items).block(
                    Block::bordered()
                        .border_type(BorderType::Rounded)
                        .title(Span::styled(titulo, th.strong()))
                        .border_style(th.strong()),
                ),
                r,
            );
        }
    }

    // Barra de estado: tokens, medidor de contexto y atajos.
    // Con `status_items` configurados, la parte izquierda la dibuja la línea de estado.
    let configured = !app.status_items.is_empty();
    let left = if configured {
        let datos = StatusData {
            model: &app.model,
            usage: app.usage,
            context_percent: (app.context_limit > 0).then(|| app.context_percent()),
            cost: app.prices.map(|(i, o)| cost_usd(&app.usage, i, o)),
            branch: app.branch.as_deref(),
            plan: app.plan,
        };
        format!(" {} ", status_text(&app.status_items, &datos, app.lang))
    } else {
        format!(
            " ↑{} ↓{} {} ",
            app.usage.input_tokens,
            app.usage.output_tokens,
            t(app.lang, "tokens")
        )
    };
    let mut spans = vec![Span::styled(left.clone(), th.dimmed())];
    let mut used = left.chars().count();
    if app.context_limit > 0 && !configured {
        // ▰▰▱▱▱▱▱▱ 23 %: se avisa en amarillo a partir del 75 % (al 100 % se compacta sola).
        let pct = app.context_percent();
        let filled = ((pct.min(100) as usize) * 8).div_ceil(100);
        let gauge = format!("{}{}", "▰".repeat(filled), "▱".repeat(8 - filled));
        let label = format!(" {} {pct} % ", t(app.lang, "context"));
        let style = if pct >= 75 { th.warning() } else { th.strong() };
        used += 3 + gauge.chars().count() + label.chars().count();
        spans.push(Span::styled("·  ", th.dimmed()));
        spans.push(Span::styled(gauge, style));
        spans.push(Span::styled(label, th.dimmed()));
    }
    let width = status.width as usize;
    let right = [t(app.lang, "hint"), t(app.lang, "hint_short")]
        .into_iter()
        .find(|h| used + h.chars().count() + 2 <= width)
        .unwrap_or("");
    let pad = width.saturating_sub(used + right.chars().count() + 1);
    if pad > 0 {
        spans.push(Span::styled(
            format!("{}{right} ", " ".repeat(pad)),
            th.dimmed(),
        ));
    }
    if app.leader {
        // Con el líder pulsado, la barra solo muestra las teclas que se pueden pulsar.
        f.render_widget(
            Paragraph::new(Line::from(Span::styled(
                t(app.lang, "leader_hint"),
                th.warning(),
            ))),
            status,
        );
    } else {
        f.render_widget(Paragraph::new(Line::from(spans)), status);
    }

    // Aprobación.
    if let Some((action, reason)) = &app.approval {
        let w = body.width.saturating_sub(4).clamp(20, 76);
        let text_w = w.saturating_sub(2);
        let mut lines = vec![Line::from(Span::styled(reason.clone(), th.warning()))];
        lines.extend(wrap(Line::from(action.clone()), text_w).into_iter().take(6));
        lines.push(Line::default());
        lines.push(Line::from(Span::styled(
            t(app.lang, "approval_keys"),
            th.strong(),
        )));
        let h = lines.len() as u16 + 2;
        let r = centered(body, w, h);
        f.render_widget(Clear, r);
        f.render_widget(
            Paragraph::new(lines)
                .block(
                    Block::bordered()
                        .border_type(BorderType::Rounded)
                        .title(Span::styled(t(app.lang, "approval"), th.warning()))
                        .border_style(th.warning()),
                )
                .style(if th.use_color {
                    ratatui::style::Style::new()
                        .bg(th.bubble_bg)
                        .fg(th.bubble_fg)
                } else {
                    ratatui::style::Style::new()
                }),
            r,
        );
    }

    // Ayuda de atajos (F1).
    if app.help_open {
        let filas: Vec<Line> = app
            .keymap
            .bindings()
            .into_iter()
            .map(|(accion, atajo)| {
                Line::from(format!(
                    "{:<12} {}",
                    atajo,
                    t(app.lang, &format!("act_{}", accion.name()))
                ))
            })
            .collect();
        let w = body.width.saturating_sub(2).min(60);
        let h = filas.len() as u16 + 2;
        let r = centered(body, w, h);
        f.render_widget(Clear, r);
        f.render_widget(
            Paragraph::new(filas).block(
                Block::bordered()
                    .border_type(BorderType::Rounded)
                    .title(Span::styled(t(app.lang, "help_title"), th.strong()))
                    .border_style(th.strong()),
            ),
            r,
        );
    }

    // Selector abierto (/sesiones, /modelos): query, filas y título.
    if let Some((_, picker)) = &app.picker {
        let w = body.width.saturating_sub(2).min(70);
        let h = (picker.filtered().len() as u16 + 3).min(body.height);
        let r = centered(body, w, h);
        f.render_widget(Clear, r);
        let mut lineas = vec![Line::from(format!("> {}", picker.query))];
        for (texto, sel) in picker.rows(w.saturating_sub(2), h.saturating_sub(3) as usize) {
            let estilo = if sel { th.bubble() } else { th.text() };
            lineas.push(Line::from(Span::styled(texto, estilo)));
        }
        f.render_widget(
            Paragraph::new(lineas).block(
                Block::bordered()
                    .border_type(BorderType::Rounded)
                    .title(Span::styled(picker.title.clone(), th.strong()))
                    .border_style(th.strong()),
            ),
            r,
        );
    }

    // Revisión de los cambios del turno (`/cambios`): archivos arriba y el diff debajo.
    if let Some(v) = &app.diff {
        f.render_widget(Clear, body);
        let bloque = Block::bordered()
            .border_type(BorderType::Rounded)
            .title(Span::styled(t(app.lang, "diff_title"), th.strong()))
            .border_style(th.strong());
        let dentro = bloque.inner(body);
        f.render_widget(bloque, body);
        let filas = v.file_rows(dentro.width);
        let alto_filas = filas.len().min(6) as u16;
        let [lista, _, detalle] = Layout::vertical([
            Constraint::Length(alto_filas),
            Constraint::Length(1),
            Constraint::Min(1),
        ])
        .areas(dentro);
        let lineas: Vec<Line> = filas
            .into_iter()
            .take(6)
            .map(|(texto, sel)| {
                let estilo = if sel { th.bubble() } else { th.text() };
                Line::from(Span::styled(texto, estilo))
            })
            .collect();
        f.render_widget(Paragraph::new(lineas), lista);
        f.render_widget(
            Paragraph::new(diff_lines(&v.diff, dentro.width, th, app.lang)).scroll((v.scroll, 0)),
            detalle,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Event;
    use crate::i18n::Lang;
    use crate::theme::Theme;
    use pcode_core::AgentEvent;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn screen(app: &App, w: u16, h: u16) -> Vec<String> {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| render(app, f)).unwrap();
        let buf = term.backend().buffer().clone();
        (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn cola_render_80x24_muestra_cuantos_hay() {
        let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
        a.busy = true;
        a.queue = vec!["a".into(), "b".into()];
        let pantalla = screen(&a, 80, 24);
        assert!(pantalla[22].contains("⧗ 2 en cola"), "{pantalla:#?}");
        a.queue.clear();
        let pantalla = screen(&a, 80, 24);
        assert!(!pantalla[22].contains('⧗'), "{pantalla:#?}");
    }

    fn sample() -> App {
        let mut a = App::new(
            Lang::Es,
            Theme::by_name("oscuro", true).unwrap(),
            "claude-x",
        );
        a.entries.clear();
        a.entries.push(Entry::User("arregla el test".into()));
        a.update(Event::Agent(AgentEvent::TextDelta(
            "Miro **el** test.".into(),
        )));
        a.update(Event::Agent(AgentEvent::ToolCall {
            name: "bash".into(),
            arguments: serde_json::json!({"command": "cargo test"}),
        }));
        a.update(Event::Agent(AgentEvent::ToolResult {
            name: "bash".into(),
            is_error: false,
            content: "l1\nl2\nl3\nl4\nl5".into(),
        }));
        a
    }

    #[test]
    fn render_80x24_transcripcion_entrada_y_estado() {
        let s = screen(&sample(), 80, 24);
        assert!(
            s[0].starts_with(" >_ PublicCode  ·  claude-x") && s[0].ends_with("✓ listo"),
            "{}",
            s[0]
        );
        assert_eq!(s[1], "▌", "la tarjeta del usuario tiene margen arriba");
        assert_eq!(s[2], "▌ arregla el test");
        assert_eq!(s[3], "▌");
        assert_eq!(s[5], "Miro el test.");
        assert_eq!(s[7], "✓ bash cargo test");
        assert_eq!(s[8], "  ⎿ l1");
        assert_eq!(s[10], "    l3");
        assert_eq!(s[11], "    … +2 líneas");
        assert!(s[20].starts_with("╭ Mensaje"), "{}", s[20]);
        assert!(s[22].starts_with("╰"), "{}", s[22]);
        assert!(s[23].starts_with(" ↑0 ↓0 tokens"), "{}", s[23]);
    }

    #[test]
    fn lateral_render_80x24_y_120x40() {
        for (w, h) in [(80u16, 24u16), (120, 40)] {
            let mut a = sample();
            a.show_side = true;
            let s = screen(&a, w, h);
            assert!(s.iter().any(|f| f.contains("Cambios (0)")), "{w}x{h}");
            if w == 80 {
                assert_eq!(s[1].chars().nth(50), Some('│'), "{}", s[1]);
            }
            a.show_side = false;
            let s = screen(&a, w, h);
            assert!(!s.iter().any(|f| f.contains("Cambios (0)")), "{w}x{h}");
        }
    }

    #[test]
    fn lateral_no_se_dibuja_en_60_columnas() {
        let mut a = sample();
        a.show_side = true;
        let s = screen(&a, 60, 24);
        assert!(!s.iter().any(|f| f.contains("Cambios (0)")));
    }

    #[test]
    fn lateral_cabecera_muestra_el_titulo() {
        let mut a = sample();
        a.title = "arregla el test".into();
        let s = screen(&a, 80, 24);
        assert!(s[0].contains("·  arregla el test"), "{}", s[0]);
        assert!(s[0].ends_with("✓ listo"), "{}", s[0]);
    }

    #[test]
    fn lider_render_80x24_muestra_las_teclas() {
        let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
        a.leader = true;
        let s = screen(&a, 80, 24);
        assert!(s[23].starts_with(" Ctrl+X ▸ n nueva"), "{}", s[23]);
    }

    #[test]
    fn modo_tab_se_ve_en_el_borde_80x24() {
        let a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
        let s = screen(&a, 80, 24);
        assert!(s[22].starts_with("╰ ▶ Construir"), "{}", s[22]);
        let mut p = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
        p.plan = true;
        let s = screen(&p, 80, 24);
        assert!(s[22].starts_with("╰ ◆ Plan"), "{}", s[22]);
    }

    #[test]
    fn medidor_de_contexto_en_la_barra_80x24_y_120x40() {
        for (w, h) in [(80u16, 24u16), (120, 40)] {
            let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
            a.context_limit = 160_000;
            a.context_used = 40_000;
            let s = screen(&a, w, h);
            let bar = &s[h as usize - 1];
            assert!(bar.contains("▰▰▱▱▱▱▱▱ contexto 25 %"), "{bar}");
            assert!(
                bar.trim_end().ends_with("Ctrl+C sale"),
                "atajos al final: {bar}"
            );
            a.context_used = 150_000;
            let s = screen(&a, w, h);
            assert!(s[h as usize - 1].contains("▰▰▰▰▰▰▰▰ contexto 93 %"));
        }
        let a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
        assert!(
            !screen(&a, 80, 24)[23].contains("contexto"),
            "sin límite no hay medidor"
        );
    }

    #[test]
    fn status_linea_configurada_80x24() {
        use crate::status::StatusItem;
        let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "glm-4");
        a.status_items = vec![StatusItem::Model, StatusItem::Branch, StatusItem::Context];
        a.branch = Some("main".into());
        a.context_limit = 160_000;
        a.context_used = 40_000;
        let s = screen(&a, 80, 24);
        let bar = &s[23];
        assert!(bar.starts_with(" glm-4 · ⎇ main · contexto 25 % "), "{bar}");
        assert!(bar.ends_with("Ctrl+C sale"), "{bar}");
    }

    #[test]
    fn status_linea_configurada_120x40() {
        use crate::status::StatusItem;
        let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "glm-4");
        a.status_items = vec![StatusItem::Model, StatusItem::Branch, StatusItem::Context];
        a.branch = Some("main".into());
        a.context_limit = 160_000;
        a.context_used = 40_000;
        let s = screen(&a, 120, 40);
        let bar = &s[39];
        assert!(bar.starts_with(" glm-4 · ⎇ main · contexto 25 % "), "{bar}");
        assert!(bar.ends_with("Ctrl+C sale"), "{bar}");
    }

    #[test]
    fn status_linea_con_coste() {
        use crate::status::StatusItem;
        let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "glm-4");
        a.status_items = vec![StatusItem::Cost];
        a.prices = Some((3.0, 15.0));
        a.usage = pcode_models::Usage {
            input_tokens: 1_000_000,
            output_tokens: 500_000,
            ..Default::default()
        };
        let s = screen(&a, 80, 24);
        assert!(s[23].starts_with(" $10.50 "), "{}", s[23]);
    }

    #[test]
    fn status_linea_por_defecto_no_cambia() {
        let a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "glm-4");
        assert!(a.status_items.is_empty());
        let s = screen(&a, 80, 24);
        assert!(s[23].starts_with(" ↑0 ↓0 tokens"), "{}", s[23]);
    }

    #[test]
    fn render_120x40_despliega_salidas_y_muestra_aprobacion() {
        let mut a = sample();
        a.expand_tools = true;
        a.update(Event::Approval {
            action: "bash git push --force".into(),
            reason: "acción irreversible".into(),
        });
        let s = screen(&a, 120, 40);
        assert_eq!(s[12], "    l5", "con Ctrl+O se ve toda la salida");
        let all = s.join("\n");
        assert!(all.contains("⚠ Requiere aprobación"));
        assert!(all.contains("bash git push --force"));
        assert!(all.contains("[s] sí"));
        assert!(
            s[39].contains("PgUp/PgDn"),
            "a 120 columnas cabe la ayuda: {}",
            s[39]
        );
    }

    #[test]
    fn ayuda_f1_render_80x24_lista_los_atajos() {
        let mut a = sample();
        a.help_open = true;
        let all = screen(&a, 80, 24).join("\n");
        assert!(all.contains("Atajos · cualquier tecla cierra"));
        assert!(all.contains("ctrl+c       interrumpe al agente"));
    }

    #[test]
    fn ayuda_f1_muestra_el_atajo_remapeado() {
        let mut a = sample();
        a.keymap = crate::keys::KeyMap::from_toml("[atajos]\nsalir = \"ctrl+q\"\n").unwrap();
        a.help_open = true;
        let all = screen(&a, 80, 24).join("\n");
        assert!(all.contains("ctrl+q       sale"));
    }

    #[test]
    fn ayuda_f1_cabe_en_120x40() {
        let mut a = sample();
        a.help_open = true;
        let all = screen(&a, 120, 40).join("\n");
        assert!(all.contains("f1"));
        assert!(all.contains("esta ayuda"));
    }

    #[test]
    fn render_sigue_el_final_y_scroll_sube() {
        let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
        a.entries.clear();
        for i in 0..50 {
            a.entries.push(Entry::Info(format!("linea {i}")));
        }
        let s = screen(&a, 80, 24);
        assert_eq!(s[19], "", "tras cada entrada hay una línea en blanco");
        assert_eq!(s[18], "linea 49");
        a.scroll = 10;
        let s = screen(&a, 80, 24);
        assert_eq!(s[18], "linea 44");
    }

    #[test]
    fn cursor_render_80x24_en_su_sitio() {
        let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
        a.input = "hola".into();
        a.cursor = 2;
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| render(&a, f)).unwrap();
        let p = term.get_cursor_position().unwrap();
        assert_eq!((p.x, p.y), (3, 21));
    }

    #[test]
    fn render_entrada_multilinea_crece() {
        let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
        a.input = "uno\ndos\ntres".into();
        let s = screen(&a, 80, 24);
        assert!(s[18].starts_with("╭"), "{}", s[18]);
        assert!(
            s[19].starts_with("│uno  ") && s[19].ends_with('│'),
            "{}",
            s[19]
        );
        assert!(s[21].starts_with("│tres "), "{}", s[21]);
    }

    fn css(c: ratatui::style::Color, default: &str) -> String {
        use ratatui::style::Color as C;
        match c {
            C::Rgb(r, g, b) => format!("rgb({r},{g},{b})"),
            C::Reset => default.into(),
            C::Black => "#000".into(),
            C::White => "#fff".into(),
            C::Red | C::LightRed => "#ff6b6b".into(),
            C::Green | C::LightGreen => "#6dd58c".into(),
            C::Yellow | C::LightYellow => "#f5c451".into(),
            C::Blue => "#0b57d0".into(),
            C::Cyan => "#5fd7ff".into(),
            C::DarkGray => "#777".into(),
            C::Gray => "#aaa".into(),
            _ => default.into(),
        }
    }

    /// Vuelca la pantalla a HTML con sus colores (para ver la TUI sin terminal).
    fn to_html(app: &App, w: u16, h: u16, bg: &str, fg: &str) -> String {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| render(app, f)).unwrap();
        let buf = term.backend().buffer().clone();
        let mut out = format!(
            "<pre style=\"margin:0;padding:12px;background:{bg};color:{fg};font:15px/1.35 'DejaVu Sans Mono',monospace\">"
        );
        for y in 0..h {
            for x in 0..w {
                let c = &buf[(x, y)];
                let st = c.style();
                let bold = if st.add_modifier.contains(ratatui::style::Modifier::BOLD) {
                    "font-weight:bold;"
                } else {
                    ""
                };
                let sym = c.symbol().replace('&', "&amp;").replace('<', "&lt;");
                out.push_str(&format!(
                    "<span style=\"background:{};color:{};{bold}\">{sym}</span>",
                    css(st.bg.unwrap_or(ratatui::style::Color::Reset), "transparent"),
                    css(st.fg.unwrap_or(ratatui::style::Color::Reset), fg)
                ));
            }
            out.push('\n');
        }
        out.push_str("</pre>");
        out
    }

    #[test]
    fn render_bienvenida_en_tarjeta() {
        let a = App::new(Lang::Es, Theme::by_name("azul", false).unwrap(), "claude-x");
        let s = screen(&a, 80, 24);
        assert!(s[1].starts_with("╭──") && s[1].ends_with('╮'), "{}", s[1]);
        assert!(
            s[2].contains(">_") && s[2].contains("PublicCode") && s[2].contains("claude-x"),
            "{}",
            s[2]
        );
        assert!(s.iter().any(|l| l.contains("@archivo adjunta")));
        let w = s[1].chars().count();
        assert!(
            s[1..8]
                .iter()
                .filter(|l| l.starts_with('│'))
                .all(|l| l.chars().count() == w),
            "bordes alineados"
        );
    }

    #[test]
    fn render_modo_plan_y_sugerencias() {
        let mut a = App::new(Lang::Es, Theme::by_name("azul", false).unwrap(), "m");
        a.plan = true;
        a.files = vec!["src/main.rs".into(), "src/lib.rs".into()];
        a.input = "mira @ma".into();
        a.suggestions = vec!["src/main.rs".into()];
        let s = screen(&a, 80, 24);
        assert!(s[0].contains("◆ PLAN"), "{}", s[0]);
        let all = s.join("\n");
        assert!(all.contains("› src/main.rs"), "{all}");
        assert!(all.contains("╭ @ "));
    }

    #[test]
    fn paleta_render_80x24_muestra_ayuda() {
        let mut a = App::new(Lang::Es, Theme::by_name("azul", false).unwrap(), "m");
        a.input = "/desh".into();
        a.suggestions = vec!["/deshacer".into()];
        let s = screen(&a, 80, 24);
        let all = s.join("\n");
        assert!(s.iter().any(|fila| fila.contains("› /deshacer")), "{all}");
        assert!(all.contains("╭ / "), "{all}");
    }

    #[test]
    fn render_vista_previa_html() {
        let mut a = sample();
        a.theme = Theme::by_name("azul", false).unwrap();
        a.model = "claude-sonnet-5-5".into();
        a.update(Event::Agent(AgentEvent::TextDelta(
            "Listo: he corregido `parse()` y el test pasa.\n\n- **1 archivo** cambiado\n- `cargo test` en verde".into(),
        )));
        a.usage.input_tokens = 3120;
        a.usage.output_tokens = 410;
        a.context_used = 41_200;
        a.context_limit = 160_000;
        a.input = "ahora documenta el módulo".into();
        let html = to_html(&a, 100, 30, "#0b1626", "#e3ecfb");
        assert!(
            html.contains("rgb(11,87,208)"),
            "la barra usa el azul del tema"
        );
        let mut b = a.clone();
        b.update(Event::Approval {
            action: "bash {\"command\":\"git push origin main\"}".into(),
            reason: "orden con efectos difíciles de deshacer: git push origin main".into(),
        });
        let mut c = a.clone();
        c.theme = Theme::by_name("claro", false).unwrap();
        let mut ini = App::new(
            Lang::Es,
            Theme::by_name("azul", false).unwrap(),
            "claude-sonnet-5-5",
        );
        ini.input = "explica @src/main.rs".into();
        ini.files = vec!["src/main.rs".into(), "src/lib.rs".into()];
        if let Ok(dir) = std::env::var("PCODE_TUI_PREVIEW") {
            for (name, app, bg, fg) in [
                ("azul", &a, "#0b1626", "#e3ecfb"),
                ("aprobacion", &b, "#0b1626", "#e3ecfb"),
                ("claro", &c, "#f7faff", "#0b1b33"),
                ("inicio", &ini, "#0b1626", "#e3ecfb"),
            ] {
                std::fs::write(
                    format!("{dir}/tui-{name}.html"),
                    format!("<!doctype html><meta charset=utf-8><body style=\"margin:0;background:{bg}\">{}", to_html(app, 100, 30, bg, fg)),
                )
                .unwrap();
            }
        }
    }

    #[test]
    fn selector_render_80x24_y_120x40() {
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let mut a = sample();
        a.sessions = vec![crate::tree::SessionItem {
            id: 7,
            title: "arregla el test".into(),
            messages: 6,
            current: false,
        }];
        a.input = "/sesiones".into();
        a.update(Event::Key(KeyEvent::new(
            KeyCode::Enter,
            KeyModifiers::NONE,
        )));
        for (w, h) in [(80, 24), (120, 40)] {
            let all = screen(&a, w, h).join("\n");
            assert!(all.contains("Sesiones · escribe para filtrar"), "{w}x{h}");
            assert!(all.contains("› arregla el test  6 mensajes"), "{w}x{h}");
        }
    }

    fn revision() -> App {
        use pcode_core::FileChange;
        let mut a = sample();
        let files = vec![
            FileChange {
                path: "a.rs".into(),
                added: 3,
                removed: 1,
                created: false,
                deleted: false,
            },
            FileChange {
                path: "b.rs".into(),
                added: 2,
                removed: 0,
                created: true,
                deleted: false,
            },
        ];
        let mut v = crate::diff::DiffView::new(1, files);
        v.diff = "--- a/a.rs\n+++ b/a.rs\n@@ -1 +1,3 @@\n-uno\n+dos\n".into();
        a.diff = Some(v);
        a
    }

    #[test]
    fn diff_render_80x24() {
        let a = revision();
        let all = screen(&a, 80, 24).join("\n");
        assert!(all.contains("Cambios del turno"), "{all}");
        assert!(all.contains("› M a.rs +3 −1"), "{all}");
        assert!(all.contains("+dos"), "{all}");
    }

    #[test]
    fn diff_render_120x40() {
        let a = revision();
        let all = screen(&a, 120, 40).join("\n");
        assert!(all.contains("Cambios del turno"), "{all}");
        assert!(all.contains("› M a.rs +3 −1"), "{all}");
        assert!(all.contains("+dos"), "{all}");
    }

    #[test]
    fn raton_clic_en_tool_despliega() {
        let mut a = sample();
        a.update(Event::ToggleEntry(2));
        let s = screen(&a, 80, 24);
        assert!(s.iter().any(|f| f == "    l5"), "{}", s.join("\n"));
        a.update(Event::ToggleEntry(2));
        let s = screen(&a, 80, 24);
        assert!(s.iter().any(|f| f == "    … +2 líneas"), "{}", s.join("\n"));
    }

    #[test]
    fn raton_clic_fuera_de_tools_no_hace_nada() {
        let mut a = sample();
        a.update(Event::ToggleEntry(0));
        a.update(Event::ToggleEntry(99));
        assert!(a.expanded.is_empty());
    }

    #[test]
    fn raton_entry_at_localiza_la_entrada() {
        let a = sample();
        let area = Rect::new(0, 0, 80, 24);
        assert_eq!(entry_at(&a, area, 5, 7), Some(2));
        assert_eq!(entry_at(&a, area, 5, 2), Some(0));
        assert_eq!(entry_at(&a, area, 5, 0), None);
        assert_eq!(entry_at(&a, area, 5, 23), None);
    }

    #[test]
    fn raton_entry_at_con_scroll() {
        let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
        a.entries.clear();
        for i in 0..50 {
            a.entries.push(Entry::Info(format!("linea {i}")));
        }
        a.scroll = 10;
        assert_eq!(entry_at(&a, Rect::new(0, 0, 80, 24), 5, 18), Some(44));
    }

    #[test]
    fn raton_transcripcion_no_cambia() {
        assert_eq!(transcript_lines(&sample(), 80).len(), 12);
    }

    #[test]
    fn historial_render_80x24_muestra_la_busqueda() {
        let mut a = sample();
        a.history = vec!["cargo test".to_string(), "git status".to_string()];
        a.search = Some(("git".to_string(), Some(1)));
        let s = screen(&a, 80, 24);
        assert!(s[20].contains("Historial"), "fila 20: {:?}", s[20]);
        assert!(s[20].contains("«git»"), "fila 20: {:?}", s[20]);
        assert!(s[21].contains("git status"), "fila 21: {:?}", s[21]);
    }
}

#[cfg(test)]
mod vi_entrada_render_tests {
    use super::*;
    use crate::app::Event;
    use crate::i18n::Lang;
    use crate::theme::Theme;
    use crate::vi::Vi;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn screen(app: &App, w: u16, h: u16) -> Vec<String> {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| render(app, f)).unwrap();
        let buf = term.backend().buffer().clone();
        (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn vi_entrada_render_muestra_el_modo_80x24() {
        let mut a = App::new(Lang::Es, Theme::by_name("oscuro", true).unwrap(), "m");
        a.vi = Some(Vi::new());
        let esc = Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        // Modo inserción al empezar.
        let s = screen(&a, 80, 24);
        assert!(s[20].contains("-- INSERT --"), "{}", s[20]);
        assert!(!s[20].contains("-- NORMAL --"), "{}", s[20]);
        // Modo normal tras Esc.
        a.update(esc);
        let s = screen(&a, 80, 24);
        assert!(s[20].contains("-- NORMAL --"), "{}", s[20]);
        assert!(s[20].trim_end().ends_with('╮'), "{}", s[20]);
        // Sin vi, ninguno de los dos.
        a.vi = None;
        let s = screen(&a, 80, 24);
        assert!(
            !s.iter()
                .any(|l| l.contains("-- NORMAL --") || l.contains("-- INSERT --"))
        );
    }
}
