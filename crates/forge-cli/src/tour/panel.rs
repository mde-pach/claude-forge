//! The step in focus: what it is about, its choices, the reason being typed.

use forge_app::port::StepKind;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

use super::Screen;
use super::look::{ACCENT, Look, short};
use super::sidebar::Row;

/// A pack's or a rule's answers, in their order on screen.
const BINDS: [&str; 3] = ["Project (default)", "Me", "Off"];
/// What each of [`BINDS`] writes.
const WRITES: [&str; 3] = [
    "Written to forge.yaml and committed: these rules bind everyone's sessions here.",
    "Written to forge.yaml as personal: they bind the sessions of each person who takes them.",
    "Written to forge.yaml with your reason: nobody's sessions get these rules.",
];
const DIM: Style = Style::new().fg(Color::DarkGray);
const BOLD: Style = Style::new().bold();
const NEW: Style = Style::new().fg(Color::Yellow);

impl Screen {
    pub(super) fn panel(&self, f: &mut Frame<'_>, area: Rect) {
        let (title, mut lines) = match self.focus {
            Row::Pack(i) => self.pack_panel(i),
            Row::Rule(i, j) => self.rule_panel(i, j),
            Row::File(k) => self.file_panel(k),
            _ => self.tools_panel(),
        };
        if let Some(reason) = &self.reason {
            let ask = if matches!(self.focus, Row::File(_)) { "Why skip it? " } else { "Why off? " };
            lines.push(Line::raw(""));
            lines.push(Line::from(vec![
                Span::styled(ask, Style::new().fg(Color::Yellow)),
                Span::styled(format!("{reason}▍"), BOLD),
            ]));
            lines.push(Line::styled("kept in forge.yaml beside the decision · empty keeps the default reason", DIM));
        }
        let block = Block::bordered().title(format!(" {title} ")).border_style(Style::new().fg(ACCENT));
        f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
    }

    fn pack_panel(&self, i: usize) -> (String, Vec<Line<'static>>) {
        let p = &self.rules.packs()[i];
        let title = if p.id.is_empty() { "This project".to_owned() } else { p.id.replace('/', " › ") };
        let mut lines = vec![Line::raw(p.description.clone()), Line::raw("")];
        if !p.why.is_empty() {
            lines.push(Line::from(vec![Span::styled("Here because  ", DIM), Span::raw(p.why.join("; "))]));
        }
        let n = p.rules.len();
        let new = p.rules.iter().filter(|r| r.new).count();
        let shows = if self.open.contains(&i) { "space hides them" } else { "space shows them under the pack" };
        lines.push(Line::from(vec![Span::styled("Rules         ", DIM), Span::raw(format!("{n} · {shows}"))]));
        if new > 0 {
            lines.push(Line::styled(format!("              {new} new since the last apply"), NEW));
        }
        lines.push(Line::raw(""));
        lines.push(Line::styled("Who should these rules bind?", BOLD));
        lines.extend(self.choices(&BINDS));
        (title, lines)
    }

    fn rule_panel(&self, i: usize, j: usize) -> (String, Vec<Line<'static>>) {
        let p = &self.rules.packs()[i];
        let r = &p.rules[j];
        let mut lines = vec![Line::raw(r.description.clone()), Line::raw("")];
        lines.push(Line::from(vec![
            Span::styled("More   ", DIM),
            Span::raw(format!("{} explain {}", forge_core::PROGRAM, r.id)),
        ]));
        if r.new {
            lines.push(Line::styled("New since the last apply", NEW));
        }
        lines.push(Line::raw(""));
        lines.push(Line::styled("Who should this rule bind?", BOLD));
        lines.extend(self.choices(&BINDS));
        let pack = if p.id.is_empty() { "the project" } else { &p.id };
        let says = short(self.rules.pack(i));
        let follows = if self.rules.sets_rule(i, j) {
            format!("Set on this rule; {pack} says {says}.")
        } else {
            format!("Follows {pack} ({says}).")
        };
        lines.push(Line::styled(follows, DIM));
        (r.id.clone(), lines)
    }

    fn file_panel(&self, k: usize) -> (String, Vec<Line<'static>>) {
        let step = &self.files[k].0;
        let mut lines = vec![Line::raw(step.what.clone()), Line::raw("")];
        lines.extend(step.body.iter().map(|l| Line::styled(format!("  {l}"), diff_style(l))));
        lines.push(Line::raw(""));
        lines.extend(self.choices(match step.kind {
            StepKind::Write => &["Write them", "Cancel"],
            StepKind::Proposal | StepKind::Setup => &["Accept", "Skip"],
        }));
        (step.title.clone(), lines)
    }

    fn tools_panel(&self) -> (String, Vec<Line<'static>>) {
        let mut lines = vec![
            Line::styled("Forge's checks run these copies; your project's own tools are not touched.", DIM),
            Line::raw(""),
            Line::styled(format!("{} of {} ready", self.tools_done(), self.tools.len()), BOLD),
            Line::raw(""),
        ];
        let width = self.tools.iter().map(|(n, _)| n.chars().count()).max().unwrap_or(0);
        lines.extend(self.tools.iter().map(|(name, now)| {
            let look = Look::of_tool(*now);
            Line::from(vec![
                Span::styled(format!("{} ", look.mark), look.colour),
                Span::raw(format!("{name:<width$}  ")),
                Span::styled(look.word, look.word_colour),
            ])
        }));
        ("Forge's own tools".to_owned(), lines)
    }

    fn choices(&self, labels: &[&str]) -> Vec<Line<'static>> {
        let mut spans = Vec::new();
        for (k, l) in labels.iter().enumerate() {
            let style = if k == self.choice {
                Style::new().bg(ACCENT).fg(Color::Black).bold()
            } else {
                Style::new().bg(Color::Rgb(42, 39, 37))
            };
            spans.push(Span::styled(format!(" {l} "), style));
            spans.push(Span::raw("  "));
        }
        let mut lines = vec![Line::from(spans), Line::raw("")];
        if labels.len() == 3 && self.reason.is_none() {
            lines.push(Line::styled(WRITES[self.choice.min(2)], Style::new().fg(Color::DarkGray)));
        }
        lines
    }
}

/// The style of a line of a diff: added, removed, or neither.
fn diff_style(line: &str) -> Style {
    if line.starts_with('+') && !line.starts_with("+++") {
        Style::new().fg(Color::Green)
    } else if line.starts_with('-') && !line.starts_with("---") {
        Style::new().fg(Color::Red)
    } else {
        Style::new()
    }
}
