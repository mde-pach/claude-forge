//! The sidebar: every step of the tour, its rules under a pack shown open, each with its answer.

use std::cmp::Ordering;

use forge_core::relpath::name_of;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::look::{ACCENT, Look, colour, fit};
use super::{Screen, Stage};

/// The width of a step's answer.
const ANSWER: usize = 9;

/// A row of the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Row {
    Head(Stage),
    Blank,
    Pack(usize),
    Rule(usize, usize),
    File(usize),
    Tool(usize),
}

impl Screen {
    fn depth(&self, i: usize) -> usize {
        let mut d = 0;
        let mut at = self.rules.packs()[i].parent;
        while let Some(p) = at {
            d += 1;
            at = self.rules.packs()[p].parent;
        }
        d
    }

    pub(super) fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if !self.rules.packs().is_empty() {
            rows.push(Row::Head(Stage::Rules));
            for i in 0..self.rules.packs().len() {
                rows.push(Row::Pack(i));
                if self.open.contains(&i) {
                    rows.extend((0..self.rules.packs()[i].rules.len()).map(|j| Row::Rule(i, j)));
                }
            }
            rows.push(Row::Blank);
        }
        if !self.files.is_empty() {
            rows.push(Row::Head(Stage::Files));
            rows.extend((0..self.files.len()).map(Row::File));
            rows.push(Row::Blank);
        }
        if !self.tools.is_empty() {
            rows.push(Row::Head(Stage::Tools));
            rows.extend((0..self.tools.len()).map(Row::Tool));
        }
        rows
    }

    pub(super) fn sidebar(&mut self, f: &mut Frame<'_>, area: Rect) {
        let block = Block::bordered().title(" Steps ").border_style(Style::new().fg(Color::DarkGray));
        let inner = block.inner(area);
        f.render_widget(block, area);
        let rows = self.rows();
        let h = usize::from(inner.height);
        let at = rows.iter().position(|r| *r == self.focus).unwrap_or(0);
        if at < self.top + 1 {
            self.top = at.saturating_sub(1);
        }
        if at + 2 > self.top + h {
            self.top = (at + 2).saturating_sub(h);
        }
        let shown: Vec<Line<'_>> = rows.iter().skip(self.top).take(h).map(|r| self.row_line(*r, inner.width)).collect();
        f.render_widget(Paragraph::new(shown), inner);
        let real = |r: &Row| !matches!(r, Row::Head(_) | Row::Blank);
        let above = rows[..self.top.min(rows.len())].iter().filter(|r| real(r)).count();
        let below = rows.iter().skip(self.top + h).filter(|r| real(r)).count();
        let dim = Style::new().fg(Color::DarkGray);
        if above > 0 {
            f.render_widget(Line::styled(format!("  ▲ {above} more"), dim), Rect { height: 1, ..inner });
        }
        if below > 0 && inner.height > 0 {
            let y = inner.y + inner.height - 1;
            f.render_widget(Line::styled(format!("  ▼ {below} more"), dim), Rect { y, height: 1, ..inner });
        }
    }

    fn row_line(&self, row: Row, width: u16) -> Line<'static> {
        let focus = row == self.focus;
        let base = if focus { Style::new().bg(Color::Rgb(58, 36, 22)).fg(Color::White) } else { Style::new() };
        let w = usize::from(width);
        let mut spans = match row {
            Row::Head(stage) => return self.head(stage),
            Row::Blank => return Line::raw(""),
            Row::Pack(i) => self.pack_row(i, w, base),
            Row::Rule(i, j) => self.rule_row(i, j, w, base),
            Row::File(k) => {
                let (step, answer) = &self.files[k];
                let front = self.stage == Stage::Files && k == self.files_front();
                step_row(&Look::of_file(step.kind, answer.as_ref(), front), (&step.title, base), w, base)
            }
            Row::Tool(t) => {
                let (name, now) = &self.tools[t];
                step_row(&Look::of_tool(*now), (name, base), w, base)
            }
        };
        let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        spans.push(Span::styled(" ".repeat(w.saturating_sub(used)), base));
        Line::from(spans)
    }

    /// A stage's title: done, in focus, or to come.
    fn head(&self, stage: Stage) -> Line<'static> {
        let name = match stage {
            Stage::Rules => "RULES",
            Stage::Files => "YOUR FILES",
            Stage::Tools => "FORGE'S TOOLS",
        };
        let style = match stage.cmp(&self.stage) {
            Ordering::Less => Style::new().fg(Color::Green),
            Ordering::Equal => Style::new().fg(ACCENT).bold(),
            Ordering::Greater => Style::new().fg(Color::DarkGray),
        };
        Line::styled(format!(" {name}"), style)
    }

    fn pack_row(&self, i: usize, w: usize, base: Style) -> Vec<Span<'static>> {
        let p = &self.rules.packs()[i];
        let answer = self.rules.answered(i).then(|| self.rules.pack(i));
        let front = self.stage == Stage::Rules && i == self.rules.front();
        let arrow = match (p.rules.is_empty(), self.open.contains(&i)) {
            (true, _) => "  ",
            (false, true) => "▾ ",
            (false, false) => "▸ ",
        };
        let name = match p.parent {
            _ if p.id.is_empty() => "This project",
            Some(_) => name_of(&p.id),
            None => &p.id,
        };
        let text = format!("{}{arrow}{name}", "  ".repeat(self.depth(i)));
        let style = if answer.is_some() || front { base } else { base.fg(Color::DarkGray) };
        step_row(&Look::of_pack(answer, front), (&text, style), w, base)
    }

    fn rule_row(&self, i: usize, j: usize, w: usize, base: Style) -> Vec<Span<'static>> {
        let r = &self.rules.packs()[i].rules[j];
        let indent = "  ".repeat(self.depth(i) + 2);
        let tag = if r.new { " new" } else { "" };
        let name = fit(name_of(&r.id), w.saturating_sub(indent.len() + 3 + tag.len()));
        vec![
            Span::styled(format!(" {indent}"), base),
            Span::styled("•", base.fg(colour(self.rules.rule(i, j))).bold()),
            Span::styled(format!(" {name}"), base),
            Span::styled(tag, base.fg(Color::Yellow)),
        ]
    }
}

/// A step's row, `w` wide: its mark, its name, its answer.
fn step_row(look: &Look, (name, style): (&str, Style), w: usize, base: Style) -> Vec<Span<'static>> {
    let room = w.saturating_sub(3 + ANSWER);
    vec![
        Span::styled(format!(" {} ", look.mark), base.fg(look.colour)),
        Span::styled(format!("{:<room$}", fit(name, room)), style),
        Span::styled(format!("{:>ANSWER$}", look.word), base.fg(look.word_colour)),
    ]
}
