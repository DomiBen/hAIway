use crate::state::{AppState, Instance};
use ratatui::{
    backend::CrosstermBackend,
    crossterm::{
        event::{self, Event, KeyCode, KeyEventKind},
        execute,
        terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    },
    layout::Constraint,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame, Terminal,
};
use std::{
    collections::BTreeMap,
    io,
    sync::{atomic::Ordering, Arc},
    time::Duration,
};

// ─── View state ──────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
enum View {
    Overview {
        show_models: bool,
    },
    /// All unique models across every instance, with which instances carry them.
    AllModels {
        scroll: usize,
    },
    /// Detailed view of one instance (index into state.instances).
    InstanceModels {
        index: usize,
        scroll: usize,
    },
}

// ─── Entry point ─────────────────────────────────────────────────────────────

pub fn run(state: Arc<AppState>) -> io::Result<()> {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stderr(), LeaveAlternateScreen);
        hook(info);
    }));

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;

    let result = event_loop(&mut terminal, &state);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    result
}

// ─── Event loop ──────────────────────────────────────────────────────────────

fn event_loop<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
    state: &AppState,
) -> io::Result<()> {
    let mut view = View::Overview { show_models: true };

    loop {
        terminal.draw(|f| draw(f, state, view))?;

        if !event::poll(Duration::from_millis(250))? {
            continue;
        }
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }

        view = match view {
            View::Overview { show_models } => match key.code {
                KeyCode::Char('q') => return Ok(()),
                KeyCode::Char('m') => View::Overview {
                    show_models: !show_models,
                },
                KeyCode::Char('a') => View::AllModels { scroll: 0 },
                KeyCode::Char(c @ '1'..='9') => {
                    let i = (c as usize) - ('1' as usize);
                    if i < state.instances.len() {
                        View::InstanceModels {
                            index: i,
                            scroll: 0,
                        }
                    } else {
                        view
                    }
                }
                _ => view,
            },
            View::AllModels { scroll } => match key.code {
                KeyCode::Char('q') => return Ok(()),
                KeyCode::Esc | KeyCode::Char('a') => View::Overview { show_models: true },
                KeyCode::Up | KeyCode::Char('k') => View::AllModels {
                    scroll: scroll.saturating_sub(1),
                },
                KeyCode::Down | KeyCode::Char('j') => View::AllModels { scroll: scroll + 1 },
                _ => view,
            },
            View::InstanceModels { index, scroll } => match key.code {
                KeyCode::Char('q') => return Ok(()),
                KeyCode::Esc => View::Overview { show_models: true },
                KeyCode::Up | KeyCode::Char('k') => View::InstanceModels {
                    index,
                    scroll: scroll.saturating_sub(1),
                },
                KeyCode::Down | KeyCode::Char('j') => View::InstanceModels {
                    index,
                    scroll: scroll + 1,
                },
                _ => view,
            },
        };
    }
}

// ─── Top-level draw dispatch ─────────────────────────────────────────────────

fn draw(f: &mut Frame, state: &AppState, view: View) {
    // Bar scale: saturates at 8 requests or at the current cluster peak, whichever is higher.
    let max_active = state
        .instances
        .iter()
        .map(|i| i.active_requests.load(Ordering::Relaxed))
        .max()
        .unwrap_or(0)
        .max(8);

    match view {
        View::Overview { show_models } => draw_overview(f, state, show_models, max_active),
        View::AllModels { scroll } => draw_all_models(f, state, scroll),
        View::InstanceModels { index, scroll } => {
            if let Some(inst) = state.instances.get(index) {
                draw_instance_detail(f, inst, scroll, max_active);
            }
        }
    }
}

// ─── Overview ────────────────────────────────────────────────────────────────

fn draw_overview(f: &mut Frame, state: &AppState, show_models: bool, max_active: usize) {
    let n = state.instances.len();
    // Increased height to accommodate GPU/load average line (was 5/4, now 6/5)
    let inst_height = if show_models { 6u16 } else { 5u16 };

    let mut constraints = vec![Constraint::Length(1)]; // header
    constraints.extend(vec![Constraint::Length(inst_height); n]);
    constraints.push(Constraint::Min(0)); // filler
    constraints.push(Constraint::Length(1)); // footer

    let chunks = ratatui::layout::Layout::vertical(constraints).split(f.area());

    // Header
    let total_active: usize = state
        .instances
        .iter()
        .map(|i| i.active_requests.load(Ordering::Relaxed))
        .sum();
    f.render_widget(
        Paragraph::new(format!(
            " AI Tobahn  │  {} instance(s)  │  {} active",
            n, total_active
        ))
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        chunks[0],
    );

    // Instance blocks
    for (i, inst) in state.instances.iter().enumerate() {
        render_instance_block(f, inst, show_models, chunks[i + 1], max_active);
    }

    // Footer
    let model_hint = if show_models {
        "[m] hide models"
    } else {
        "[m] show models"
    };
    let inst_hints: String = state
        .instances
        .iter()
        .enumerate()
        .map(|(i, inst)| format!("[{}] {}", i + 1, inst.name))
        .collect::<Vec<_>>()
        .join("  ");
    let footer = format!(" {model_hint}  [a] all models  {inst_hints}  [q] quit");

    f.render_widget(
        Paragraph::new(footer).style(Style::default().fg(Color::DarkGray)),
        *chunks.last().unwrap(),
    );
}

fn render_instance_block(
    f: &mut Frame,
    inst: &Instance,
    show_models: bool,
    area: ratatui::layout::Rect,
    max_active: usize,
) {
    let active = inst.active_requests.load(Ordering::Relaxed);
    let metrics = inst.metrics.lock().unwrap().clone();

    let mut lines = vec![
        Line::from(Span::styled(
            format!("  {}", inst.url),
            Style::default().fg(Color::DarkGray),
        )),
        Line::from(status_spans(active, metrics.as_ref(), max_active)),
    ];

    // Add GPU and load average line if metrics are available
    if let Some(ref m) = metrics {
        lines.push(Line::from(gpu_load_spans(m)));
    }

    if show_models {
        let models = inst.models.blocking_read();
        let text = if models.is_empty() {
            "  (no models loaded)".to_string()
        } else {
            format!(
                "  {}",
                models
                    .iter()
                    .map(|m| m.id.as_str())
                    .collect::<Vec<_>>()
                    .join("  ·  ")
            )
        };
        lines.push(Line::from(Span::styled(
            text,
            Style::default().fg(Color::White),
        )));
    }

    let block = Block::default()
        .title(Span::styled(
            format!(" {} ", inst.name),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if active > 0 {
            Color::Yellow
        } else {
            Color::DarkGray
        }));

    f.render_widget(Paragraph::new(lines).block(block), area);
}

// ─── All models view ─────────────────────────────────────────────────────────

fn draw_all_models(f: &mut Frame, state: &AppState, scroll: usize) {
    let chunks = ratatui::layout::Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(f.area());

    // Collect: model_id → [instance names]
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for inst in &state.instances {
        for model in inst.models.blocking_read().iter() {
            map.entry(model.id.clone())
                .or_default()
                .push(inst.name.clone());
        }
    }
    let models: Vec<(String, Vec<String>)> = map.into_iter().collect();

    // Header
    f.render_widget(
        Paragraph::new(format!(
            " All Models  │  {} model(s) across {} instance(s)",
            models.len(),
            state.instances.len()
        ))
        .style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        chunks[0],
    );

    // Body — two pseudo-columns: model name + instance list
    let col_width = (chunks[1].width as usize).saturating_sub(4) * 6 / 10; // ~60% for model name
    let mut lines: Vec<Line> = vec![
        Line::from(vec![
            Span::styled(
                format!("  {:<width$}", "Model", width = col_width),
                Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "Instances",
                Style::default()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(Span::styled(
            "  ".to_string() + &"─".repeat(chunks[1].width.saturating_sub(4) as usize),
            Style::default().fg(Color::DarkGray),
        )),
    ];

    for (model_id, inst_names) in &models {
        lines.push(Line::from(vec![
            Span::styled(
                format!("  {:<width$}", model_id, width = col_width),
                Style::default().fg(Color::White),
            ),
            Span::styled(
                inst_names.join("  ·  "),
                Style::default().fg(Color::DarkGray),
            ),
        ]));
    }

    f.render_widget(Paragraph::new(lines).scroll((scroll as u16, 0)), chunks[1]);

    // Footer
    f.render_widget(
        Paragraph::new(" [↑↓/jk] scroll  [esc] back  [q] quit")
            .style(Style::default().fg(Color::DarkGray)),
        chunks[2],
    );
}

// ─── Instance detail view ────────────────────────────────────────────────────

fn draw_instance_detail(f: &mut Frame, inst: &Instance, scroll: usize, max_active: usize) {
    let chunks = ratatui::layout::Layout::vertical([
        Constraint::Length(1), // header
        Constraint::Length(5), // status block (increased from 3 to 5)
        Constraint::Min(0),    // models list
        Constraint::Length(1), // footer
    ])
    .split(f.area());

    let active = inst.active_requests.load(Ordering::Relaxed);
    let metrics = inst.metrics.lock().unwrap().clone();

    // Header
    f.render_widget(
        Paragraph::new(format!(" {}  │  {}", inst.name, inst.url)).style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        chunks[0],
    );

    // Status block - now with two lines for metrics
    let mut status_lines = vec![Line::from(status_spans(
        active,
        metrics.as_ref(),
        max_active,
    ))];
    if let Some(ref m) = metrics {
        status_lines.push(Line::from(gpu_load_spans(m)));
    }

    let status_block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(if active > 0 {
            Color::Yellow
        } else {
            Color::DarkGray
        }));
    f.render_widget(Paragraph::new(status_lines).block(status_block), chunks[1]);

    // Models list
    let models = inst.models.blocking_read();
    let mut lines: Vec<Line> = vec![
        Line::from(Span::styled(
            format!(" Models ({})", models.len()),
            Style::default()
                .fg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            " ".to_string() + &"─".repeat(chunks[2].width.saturating_sub(2) as usize),
            Style::default().fg(Color::DarkGray),
        )),
    ];
    if models.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (no models loaded)",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        for model in models.iter() {
            lines.push(Line::from(Span::styled(
                format!("  {}", model.id),
                Style::default().fg(Color::White),
            )));
        }
    }

    f.render_widget(Paragraph::new(lines).scroll((scroll as u16, 0)), chunks[2]);

    // Footer
    f.render_widget(
        Paragraph::new(" [↑↓/jk] scroll  [esc] back  [q] quit")
            .style(Style::default().fg(Color::DarkGray)),
        chunks[3],
    );
}

// ─── Shared helpers ──────────────────────────────────────────────────────────

fn active_bar(active: usize, max: usize) -> (String, Color) {
    const WIDTH: usize = 8;
    let filled = if max == 0 {
        0
    } else {
        (active * WIDTH / max).min(WIDTH)
    };
    let bar = "█".repeat(filled) + &"░".repeat(WIDTH - filled);
    let color = match active {
        0 => Color::Green,
        1..=3 => Color::Yellow,
        _ => Color::Red,
    };
    (bar, color)
}

fn status_spans(
    active: usize,
    metrics: Option<&crate::state::InstanceMetrics>,
    max_active: usize,
) -> Vec<Span<'static>> {
    let (bar, bar_color) = active_bar(active, max_active);
    let mut spans = vec![
        Span::raw("  Active: "),
        Span::styled(bar, Style::default().fg(bar_color)),
    ];

    match metrics {
        Some(m) => {
            let ram_used_gb = (m.ram_total_mb - m.ram_free_mb) as f32 / 1024.0;
            let ram_total_gb = m.ram_total_mb as f32 / 1024.0;
            let ram_pct = (m.ram_total_mb - m.ram_free_mb) as f32 / m.ram_total_mb as f32 * 100.0;
            spans.extend([
                Span::raw("   CPU: "),
                Span::styled(
                    format!("{:.0}%", m.cpu_pct),
                    Style::default().fg(pct_color(m.cpu_pct)),
                ),
                Span::raw("   RAM: "),
                Span::styled(
                    format!("{:.1} / {:.1} GB", ram_used_gb, ram_total_gb),
                    Style::default().fg(pct_color(ram_pct)),
                ),
            ]);
        }
        None => spans.push(Span::styled(
            "   no metrics",
            Style::default().fg(Color::DarkGray),
        )),
    }

    spans
}

fn gpu_load_spans(metrics: &crate::state::InstanceMetrics) -> Vec<Span<'static>> {
    vec![
        Span::raw("  GPU: "),
        Span::styled(
            format!("{:.0}%", metrics.gpu_utilization_pct),
            Style::default().fg(pct_color(metrics.gpu_utilization_pct)),
        ),
        Span::styled(
            format!(" ({})", metrics.gpu_model_name),
            Style::default().fg(Color::DarkGray),
        ),
        Span::raw("   Load Avg: "),
        Span::styled(
            format!(
                "{:.2}, {:.2}, {:.2}",
                metrics.load_average_1m, metrics.load_average_5m, metrics.load_average_15m
            ),
            Style::default().fg(load_avg_color(metrics.load_average_1m)),
        ),
    ]
}

fn pct_color(pct: f32) -> Color {
    if pct >= 80.0 {
        Color::Red
    } else if pct >= 50.0 {
        Color::Yellow
    } else {
        Color::Green
    }
}

fn load_avg_color(load_1m: f32) -> Color {
    // Color based on 1-minute load average
    // For a typical system, consider load > 4 as high
    if load_1m >= 8.0 {
        Color::Red
    } else if load_1m >= 4.0 {
        Color::Yellow
    } else {
        Color::Green
    }
}
