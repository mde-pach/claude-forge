//! Apply's tour on the whole terminal (10.79–10.84): a progress bar, a sidebar of every step with its answer, the
//! step in focus. Drawn with ratatui on the alternate screen; the lines told meanwhile are held and printed when it
//! ends.

use std::collections::BTreeSet;
use std::io::Stderr;

use forge_app::port::{Bind, FileStep, Progress, RulesAnswers, StepAnswer, StepKind, Tour, TourPack};
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};
use ratatui::{Frame, Terminal};

use crate::terminal::{hold, release};

/// A pack's or a rule's answers, in their order on screen.
const BINDS: [&str; 3] = ["Project (default)", "Me", "Off"];
/// What each of [`BINDS`] writes.
const WRITES: [&str; 3] = [
    "Written to forge.yaml and committed: these rules bind everyone's sessions here.",
    "Written to forge.yaml as personal: they bind the sessions of each person who takes them.",
    "Written to forge.yaml with your reason: nobody's sessions get these rules.",
];
/// An off answer's reason when none is typed (10.80).
const OFF: &str = "off at forge apply";
/// The sidebar's width.
const SIDE: u16 = 36;

/// The stage in focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Rules,
    Files,
    Tools,
}

/// A row of the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Head(Stage),
    Blank,
    Pack(usize),
    Rule(usize, usize),
    File(usize),
    Tool(usize),
}

/// What a key did.
enum Step {
    /// Go on.
    Stay,
    /// The stage is answered.
    Done,
    /// The person ended apply.
    Quit,
}

/// The tour: the terminal it draws on and every stage's state.
pub(crate) struct Screen {
    term: Option<Terminal<CrosstermBackend<Stderr>>>,
    packs: Vec<TourPack>,
    /// Each pack's own answer (`None`: follows its parent) and whether it is answered.
    own: Vec<Option<Bind>>,
    answered: Vec<bool>,
    rule_own: Vec<Vec<Option<Bind>>>,
    open: BTreeSet<usize>,
    files: Vec<(FileStep, Option<StepAnswer>)>,
    /// The first file step of the current call.
    files_from: usize,
    tools: Vec<(String, Option<Progress>)>,
    stage: Stage,
    focus: Row,
    choice: usize,
    /// The reason being typed for an off or a skip.
    reason: Option<String>,
    top: usize,
}

impl Screen {
    /// Takes the terminal: raw mode, the alternate screen; told lines are held from now on.
    pub(crate) fn open() -> Screen {
        hold();
        let term = enable_raw_mode()
            .ok()
            .and_then(|()| execute!(std::io::stderr(), EnterAlternateScreen).ok())
            .and_then(|()| Terminal::new(CrosstermBackend::new(std::io::stderr())).ok());
        Screen {
            term,
            packs: Vec::new(),
            own: Vec::new(),
            answered: Vec::new(),
            rule_own: Vec::new(),
            open: BTreeSet::new(),
            files: Vec::new(),
            files_from: 0,
            tools: Vec::new(),
            stage: Stage::Rules,
            focus: Row::Blank,
            choice: 0,
            reason: None,
            top: 0,
        }
    }

    fn depth(&self, i: usize) -> usize {
        let mut d = 0;
        let mut at = self.packs[i].parent;
        while let Some(p) = at {
            d += 1;
            at = self.packs[p].parent;
        }
        d
    }

    /// A pack's answer: its own, else its parent's, else project.
    fn pack_bind(&self, i: usize) -> Bind {
        match (&self.own[i], self.packs[i].parent) {
            (Some(b), _) => b.clone(),
            (None, Some(p)) => self.pack_bind(p),
            (None, None) => Bind::Project,
        }
    }

    fn rule_bind(&self, i: usize, j: usize) -> Bind {
        self.rule_own[i][j].clone().unwrap_or_else(|| self.pack_bind(i))
    }

    /// The first unanswered pack; the number of packs when every one is.
    fn front(&self) -> usize {
        self.answered.iter().position(|a| !a).unwrap_or(self.packs.len())
    }

    fn files_front(&self) -> usize {
        self.files.iter().position(|(_, a)| a.is_none()).unwrap_or(self.files.len())
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if !self.packs.is_empty() {
            rows.push(Row::Head(Stage::Rules));
            for i in 0..self.packs.len() {
                rows.push(Row::Pack(i));
                if self.open.contains(&i) {
                    rows.extend((0..self.packs[i].rules.len()).map(|j| Row::Rule(i, j)));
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

    /// Whether ↑/↓ can stop on `row`: the answered steps of the stage in focus and its next one.
    fn reachable(&self, row: Row) -> bool {
        match (self.stage, row) {
            (Stage::Rules, Row::Pack(i) | Row::Rule(i, _)) => i <= self.front(),
            (Stage::Files, Row::File(k)) => k >= self.files_from && k <= self.files_front(),
            _ => false,
        }
    }

    fn focus_on(&mut self, row: Row) {
        self.focus = row;
        self.reason = None;
        let bind = match row {
            Row::Pack(i) => Some(self.pack_bind(i)),
            Row::Rule(i, j) => Some(self.rule_bind(i, j)),
            Row::File(k) => {
                self.choice = match &self.files[k].1 {
                    Some(StepAnswer::No(_)) => 1,
                    _ => 0,
                };
                None
            }
            _ => None,
        };
        if let Some(b) = bind {
            self.choice = index(&b);
        }
    }

    fn go_front(&mut self) -> Step {
        match self.stage {
            Stage::Rules => {
                let front = self.front();
                if front == self.packs.len() {
                    return Step::Done;
                }
                self.focus_on(Row::Pack(front));
            }
            Stage::Files => {
                let front = self.files_front();
                if front == self.files.len() {
                    return Step::Done;
                }
                self.focus_on(Row::File(front));
            }
            Stage::Tools => return Step::Done,
        }
        Step::Stay
    }

    fn mv(&mut self, down: bool) {
        let rows = self.rows();
        let Some(at) = rows.iter().position(|r| *r == self.focus) else { return };
        let next = if down {
            rows[at + 1..].iter().find(|r| self.reachable(**r)).copied()
        } else {
            rows[..at].iter().rev().find(|r| self.reachable(**r)).copied()
        };
        if let Some(r) = next {
            self.focus_on(r);
        }
    }

    /// Confirms the answer in focus (`reason` for an off or a skip).
    fn confirm(&mut self, reason: Option<String>) -> Step {
        match self.focus {
            Row::Pack(i) => {
                let b = bind_of(self.choice, reason);
                let parent = self.packs[i].parent.map(|p| self.pack_bind(p));
                self.own[i] = if parent.as_ref() == Some(&b) { None } else { Some(b) };
                self.answered[i] = true;
                self.go_front()
            }
            Row::Rule(i, j) => {
                let b = bind_of(self.choice, reason);
                self.rule_own[i][j] = (b != self.pack_bind(i)).then_some(b);
                let next = if j + 1 < self.packs[i].rules.len() { Row::Rule(i, j + 1) } else { Row::Pack(i) };
                self.focus_on(next);
                Step::Stay
            }
            Row::File(k) => {
                self.files[k].1 = Some(if self.choice == 0 { StepAnswer::Yes } else { StepAnswer::No(reason) });
                // Cancel at Forge's files ends apply (10.8): nothing after it is asked.
                if self.choice == 1 && self.files[k].0.kind == StepKind::Write {
                    return Step::Done;
                }
                self.go_front()
            }
            _ => Step::Stay,
        }
    }

    /// Answers every remaining step of the stage with its default (10.79).
    fn rest(&mut self) -> Step {
        match self.stage {
            Stage::Rules => self.answered.iter_mut().for_each(|a| *a = true),
            Stage::Files => {
                for (_, a) in &mut self.files[self.files_from..] {
                    a.get_or_insert(StepAnswer::Yes);
                }
            }
            Stage::Tools => {}
        }
        Step::Done
    }

    fn key(&mut self, k: KeyEvent) -> Step {
        let quit =
            k.code == KeyCode::Esc || (k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL));
        if quit {
            return Step::Quit;
        }
        if let Some(reason) = &mut self.reason {
            match k.code {
                KeyCode::Enter => {
                    let typed = reason.trim().to_owned();
                    let r = if typed.is_empty() { None } else { Some(typed) };
                    self.reason = None;
                    return self.confirm(
                        r.or_else(|| matches!(self.focus, Row::Pack(_) | Row::Rule(..)).then(|| OFF.to_owned())),
                    );
                }
                KeyCode::Backspace => {
                    reason.pop();
                }
                KeyCode::Left | KeyCode::Right => {
                    self.reason = None;
                    self.choice = if k.code == KeyCode::Left { self.choice.saturating_sub(1) } else { self.choice };
                }
                KeyCode::Char(c) => reason.push(c),
                _ => {}
            }
            return Step::Stay;
        }
        let choices = if matches!(self.focus, Row::File(_)) { 2 } else { 3 };
        match k.code {
            KeyCode::Up => self.mv(false),
            KeyCode::Down => self.mv(true),
            KeyCode::Left => self.choice = self.choice.saturating_sub(1),
            KeyCode::Right => self.choice = (self.choice + 1).min(choices - 1),
            KeyCode::Char(' ') => {
                let pack = match self.focus {
                    Row::Pack(i) => Some(i),
                    Row::Rule(i, _) => Some(i),
                    _ => None,
                };
                if let Some(i) = pack.filter(|i| !self.packs[*i].rules.is_empty()) {
                    if !self.open.remove(&i) {
                        self.open.insert(i);
                    }
                    self.focus_on(Row::Pack(i));
                }
            }
            KeyCode::Tab => return self.rest(),
            KeyCode::Enter => {
                let asks_reason = match self.focus {
                    Row::Pack(_) | Row::Rule(..) => self.choice == 2,
                    Row::File(k) => self.choice == 1 && self.files[k].0.kind == StepKind::Setup,
                    _ => false,
                };
                if asks_reason {
                    self.reason = Some(String::new());
                } else {
                    return self.confirm(None);
                }
            }
            _ => {}
        }
        Step::Stay
    }

    /// Draws and reads keys until the stage is answered; `false`: the person ended apply.
    fn run(&mut self) -> bool {
        if self.term.is_none() {
            return false;
        }
        loop {
            self.draw();
            match event::read() {
                Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => match self.key(k) {
                    Step::Stay => {}
                    Step::Done => return true,
                    Step::Quit => return false,
                },
                Ok(_) => {}
                Err(_) => return false,
            }
        }
    }

    fn draw(&mut self) {
        let Some(mut term) = self.term.take() else { return };
        let _ = term.draw(|f| self.frame(f));
        self.term = Some(term);
    }

    fn frame(&mut self, f: &mut Frame<'_>) {
        let [head, bar, body, keys] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(5), Constraint::Length(1)])
                .areas(f.area());
        let title = match self.stage {
            Stage::Rules => "Who the rules bind",
            Stage::Files => "Changes to your files",
            Stage::Tools => "Forge's own tools",
        };
        f.render_widget(
            Line::from(vec![
                Span::styled(" forge apply ", Style::new().bg(Color::Rgb(251, 146, 60)).fg(Color::Black).bold()),
                Span::raw("  "),
                Span::styled(title, Style::new().bold()),
            ]),
            head,
        );
        f.render_widget(self.progress(bar.width), bar);
        let [side, main] = Layout::horizontal([Constraint::Length(SIDE), Constraint::Min(20)]).areas(body);
        self.sidebar(f, side);
        self.main(f, main);
        f.render_widget(Span::styled(self.keys(), Style::new().fg(Color::DarkGray)), keys);
    }

    fn progress(&self, width: u16) -> Line<'static> {
        let total = self.packs.len() + self.files.len() + self.tools.len().max(1);
        let tools_done = self.tools.iter().filter(|(_, n)| n.is_some_and(|n| n != Progress::Installing)).count();
        let done = self.answered.iter().filter(|a| **a).count()
            + self.files.iter().filter(|(_, a)| a.is_some()).count()
            + tools_done;
        let w = usize::from(width.saturating_sub(7));
        let filled = w * done / total.max(1);
        Line::from(vec![
            Span::raw(" "),
            Span::styled("━".repeat(filled), Style::new().fg(Color::Rgb(251, 146, 60))),
            Span::styled("━".repeat(w - filled), Style::new().fg(Color::DarkGray)),
            Span::raw(format!(" {:>3}%", 100 * done / total.max(1))),
        ])
    }

    fn sidebar(&mut self, f: &mut Frame<'_>, area: Rect) {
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
        let dim = base.fg(Color::DarkGray);
        let w = usize::from(width);
        let mut spans = Vec::new();
        let answer_col = 9;
        match row {
            Row::Head(s) => {
                let name = match s {
                    Stage::Rules => "RULES",
                    Stage::Files => "YOUR FILES",
                    Stage::Tools => "FORGE'S TOOLS",
                };
                let style = match s.cmp(&self.stage) {
                    std::cmp::Ordering::Less => Style::new().fg(Color::Green),
                    std::cmp::Ordering::Equal => Style::new().fg(Color::Rgb(251, 146, 60)).bold(),
                    std::cmp::Ordering::Greater => Style::new().fg(Color::DarkGray),
                };
                return Line::styled(format!(" {name}"), style);
            }
            Row::Blank => return Line::raw(""),
            Row::Pack(i) => {
                let p = &self.packs[i];
                let done = self.answered[i];
                let front = self.stage == Stage::Rules && i == self.front();
                let (mark, ms) = if done {
                    ("✓", base.fg(Color::Green))
                } else if front {
                    ("●", base.fg(Color::Rgb(251, 146, 60)))
                } else {
                    ("○", dim)
                };
                let arrow = if p.rules.is_empty() {
                    "  "
                } else if self.open.contains(&i) {
                    "▾ "
                } else {
                    "▸ "
                };
                let name = if p.id.is_empty() {
                    "This project".to_owned()
                } else if p.parent.is_some() {
                    p.id.rsplit('/').next().unwrap_or(&p.id).to_owned()
                } else {
                    p.id.clone()
                };
                let text = format!("{}{arrow}{name}", "  ".repeat(self.depth(i)));
                spans.push(Span::styled(format!(" {mark} "), ms));
                spans.push(Span::styled(
                    fit(&text, w.saturating_sub(3 + answer_col)),
                    if done || front { base } else { dim },
                ));
                if done {
                    let b = self.pack_bind(i);
                    spans.push(Span::styled(format!("{:>width$}", short(&b), width = answer_col), base.fg(colour(&b))));
                }
            }
            Row::Rule(i, j) => {
                let r = &self.packs[i].rules[j];
                let b = self.rule_bind(i, j);
                let indent = "  ".repeat(self.depth(i) + 2);
                spans.push(Span::styled(format!(" {indent}"), base));
                spans.push(Span::styled("•", base.fg(colour(&b)).bold()));
                let name = r.id.rsplit('/').next().unwrap_or(&r.id).to_owned();
                let tag = if r.new { " new" } else { "" };
                spans.push(Span::styled(
                    format!(" {}", fit(&name, w.saturating_sub(indent.len() + 3 + tag.len()))),
                    base,
                ));
                spans.push(Span::styled(tag, base.fg(Color::Yellow)));
            }
            Row::File(k) => {
                let (step, answer) = &self.files[k];
                let front = self.stage == Stage::Files && k == self.files_front();
                let (mark, ms, label) = match answer {
                    Some(StepAnswer::Yes) => ("✓", base.fg(Color::Green), yes_label(step.kind)),
                    Some(StepAnswer::No(_)) => ("–", dim, no_label(step.kind)),
                    None if front => ("●", base.fg(Color::Rgb(251, 146, 60)), ""),
                    None => ("○", dim, ""),
                };
                spans.push(Span::styled(format!(" {mark} "), ms));
                spans.push(Span::styled(fit(&step.title, w.saturating_sub(3 + answer_col)), base));
                spans.push(Span::styled(format!("{label:>answer_col$}"), ms));
            }
            Row::Tool(t) => {
                let (name, now) = &self.tools[t];
                let (mark, ms, label) = tool_look(*now);
                spans.push(Span::styled(format!(" {mark} "), ms));
                spans.push(Span::styled(fit(name, w.saturating_sub(3 + answer_col)), base));
                spans.push(Span::styled(format!("{label:>answer_col$}"), ms));
            }
        }
        let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        if used < w {
            spans.push(Span::styled(" ".repeat(w - used), base));
        }
        Line::from(spans)
    }

    fn main(&self, f: &mut Frame<'_>, area: Rect) {
        let accent = Style::new().fg(Color::Rgb(251, 146, 60));
        let dim = Style::new().fg(Color::DarkGray);
        let bold = Style::new().bold();
        let (title, mut lines) = match self.focus {
            Row::Pack(i) => {
                let p = &self.packs[i];
                let title = if p.id.is_empty() { "This project".to_owned() } else { p.id.replace('/', " › ") };
                let mut lines = vec![Line::raw(p.description.clone()), Line::raw("")];
                if !p.why.is_empty() {
                    lines.push(Line::from(vec![Span::styled("Here because  ", dim), Span::raw(p.why.join("; "))]));
                }
                let n = p.rules.len();
                let new = p.rules.iter().filter(|r| r.new).count();
                let shows = if self.open.contains(&i) { "space hides them" } else { "space shows them under the pack" };
                lines.push(Line::from(vec![Span::styled("Rules         ", dim), Span::raw(format!("{n} · {shows}"))]));
                if new > 0 {
                    lines.push(Line::styled(
                        format!("              {new} new since the last apply"),
                        Style::new().fg(Color::Yellow),
                    ));
                }
                lines.push(Line::raw(""));
                lines.push(Line::styled("Who should these rules bind?", bold));
                lines.extend(self.choices(&BINDS));
                (title, lines)
            }
            Row::Rule(i, j) => {
                let r = &self.packs[i].rules[j];
                let mut lines = vec![Line::raw(r.description.clone()), Line::raw("")];
                lines.push(Line::from(vec![
                    Span::styled("More   ", dim),
                    Span::raw(format!("{} explain {}", forge_core::PROGRAM, r.id)),
                ]));
                if r.new {
                    lines.push(Line::styled("New since the last apply", Style::new().fg(Color::Yellow)));
                }
                lines.push(Line::raw(""));
                lines.push(Line::styled("Who should this rule bind?", bold));
                lines.extend(self.choices(&BINDS));
                let pack = if self.packs[i].id.is_empty() { "the project" } else { &self.packs[i].id };
                let follows = match &self.rule_own[i][j] {
                    Some(_) => format!("Set on this rule; {pack} says {}.", short(&self.pack_bind(i))),
                    None => format!("Follows {pack} ({}).", short(&self.pack_bind(i))),
                };
                lines.push(Line::styled(follows, dim));
                (r.id.clone(), lines)
            }
            Row::File(k) => {
                let step = &self.files[k].0;
                let mut lines = vec![Line::raw(step.what.clone()), Line::raw("")];
                lines.extend(step.body.iter().map(|l| {
                    let style = if l.starts_with('+') && !l.starts_with("+++") {
                        Style::new().fg(Color::Green)
                    } else if l.starts_with('-') && !l.starts_with("---") {
                        Style::new().fg(Color::Red)
                    } else {
                        Style::new()
                    };
                    Line::styled(format!("  {l}"), style)
                }));
                lines.push(Line::raw(""));
                let labels: [&str; 2] = match step.kind {
                    StepKind::Write => ["Write them", "Cancel"],
                    StepKind::Proposal | StepKind::Setup => ["Accept", "Skip"],
                };
                lines.extend(self.choices(&labels));
                (step.title.clone(), lines)
            }
            _ => {
                let mut lines = vec![
                    Line::styled("Forge's checks run these copies; your project's own tools are not touched.", dim),
                    Line::raw(""),
                ];
                let done = self.tools.iter().filter(|(_, n)| n.is_some_and(|n| n != Progress::Installing)).count();
                lines.push(Line::styled(format!("{done} of {} ready", self.tools.len()), bold));
                lines.push(Line::raw(""));
                let width = self.tools.iter().map(|(n, _)| n.chars().count()).max().unwrap_or(0);
                lines.extend(self.tools.iter().map(|(name, now)| {
                    let (mark, ms, label) = tool_look(*now);
                    Line::from(vec![
                        Span::styled(format!("{mark} "), ms),
                        Span::raw(format!("{name:<width$}  ")),
                        Span::styled(label, ms),
                    ])
                }));
                ("Forge's own tools".to_owned(), lines)
            }
        };
        if let Some(reason) = &self.reason {
            let ask = if matches!(self.focus, Row::File(_)) { "Why skip it? " } else { "Why off? " };
            lines.push(Line::raw(""));
            lines.push(Line::from(vec![
                Span::styled(ask, Style::new().fg(Color::Yellow)),
                Span::styled(format!("{reason}▍"), bold),
            ]));
            lines.push(Line::styled("kept in forge.yaml beside the decision · empty keeps the default reason", dim));
        }
        let block = Block::bordered().title(format!(" {title} ")).border_style(accent);
        f.render_widget(Paragraph::new(lines).block(block).wrap(Wrap { trim: false }), area);
    }

    fn choices(&self, labels: &[&str]) -> Vec<Line<'static>> {
        let mut spans = Vec::new();
        for (k, l) in labels.iter().enumerate() {
            let style = if k == self.choice {
                Style::new().bg(Color::Rgb(251, 146, 60)).fg(Color::Black).bold()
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

    fn keys(&self) -> String {
        if self.reason.is_some() {
            return " type a reason   enter confirm   ← choose again   esc quit".to_owned();
        }
        let space = if matches!(self.focus, Row::Pack(_) | Row::Rule(..)) { "   space rules" } else { "" };
        format!(" ↑↓ steps   ← → choose{space}   enter confirm   tab accept the rest   esc quit")
    }
}

impl Tour for Screen {
    fn rules(&mut self, packs: &[TourPack]) -> Option<RulesAnswers> {
        self.packs = packs.to_vec();
        self.own = packs.iter().map(|p| p.answer.clone()).collect();
        self.rule_own = packs.iter().map(|p| p.rules.iter().map(|r| r.own.clone()).collect()).collect();
        // A pack decided by its own entry or an enclosing pack's is answered.
        self.answered = Vec::with_capacity(packs.len());
        for (pack, own) in packs.iter().zip(&self.own) {
            let decided = own.is_some() || pack.parent.is_some_and(|p| self.answered[p]);
            self.answered.push(decided);
        }
        self.stage = Stage::Rules;
        let first = (0..packs.len())
            .find(|i| !self.answered[*i])
            .or_else(|| (0..packs.len()).find(|i| packs[*i].rules.iter().any(|r| r.new)))
            .unwrap_or(0);
        self.focus_on(Row::Pack(first));
        if !self.run() {
            return None;
        }
        Some(RulesAnswers { packs: self.own.clone(), rules: self.rule_own.clone() })
    }

    fn files(&mut self, steps: &[FileStep]) -> Option<Vec<StepAnswer>> {
        self.files_from = self.files.len();
        self.files.extend(steps.iter().map(|s| (s.clone(), None)));
        self.stage = Stage::Files;
        self.focus_on(Row::File(self.files_from));
        if !self.run() {
            return None;
        }
        Some(self.files[self.files_from..].iter().map(|(_, a)| a.clone().unwrap_or(StepAnswer::Yes)).collect())
    }

    fn tools(&mut self, names: &[String]) {
        self.tools = names.iter().map(|n| (n.clone(), None)).collect();
        self.stage = Stage::Tools;
        self.focus = Row::Blank;
        self.draw();
    }

    fn tool(&mut self, i: usize, now: Progress) {
        if let Some(t) = self.tools.get_mut(i) {
            t.1 = Some(now);
            self.draw();
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        if self.term.take().is_some() {
            let _ = execute!(std::io::stderr(), LeaveAlternateScreen);
            let _ = disable_raw_mode();
        }
        release();
    }
}

/// A tool's mark, its style and its word (10.84).
fn tool_look(now: Option<Progress>) -> (&'static str, Style, &'static str) {
    match now {
        None => ("○", Style::new().fg(Color::DarkGray), "waiting"),
        Some(Progress::Installing) => ("●", Style::new().fg(Color::Rgb(251, 146, 60)), "installing…"),
        Some(Progress::Installed) => ("✓", Style::new().fg(Color::Green), "installed"),
        Some(Progress::Ready) => ("✓", Style::new().fg(Color::Green), "already here"),
        Some(Progress::Failed) => ("✗", Style::new().fg(Color::Red), "failed"),
    }
}

fn index(b: &Bind) -> usize {
    match b {
        Bind::Project => 0,
        Bind::Me => 1,
        Bind::Off(_) => 2,
    }
}

fn bind_of(choice: usize, reason: Option<String>) -> Bind {
    match choice {
        0 => Bind::Project,
        1 => Bind::Me,
        _ => Bind::Off(reason.unwrap_or_else(|| OFF.to_owned())),
    }
}

fn short(b: &Bind) -> &'static str {
    match b {
        Bind::Project => "project",
        Bind::Me => "me",
        Bind::Off(_) => "off",
    }
}

fn colour(b: &Bind) -> Color {
    match b {
        Bind::Project => Color::Green,
        Bind::Me => Color::Blue,
        Bind::Off(_) => Color::Red,
    }
}

fn yes_label(kind: StepKind) -> &'static str {
    match kind {
        StepKind::Write => "write",
        StepKind::Proposal | StepKind::Setup => "accepted",
    }
}

fn no_label(kind: StepKind) -> &'static str {
    match kind {
        StepKind::Write => "cancel",
        StepKind::Proposal | StepKind::Setup => "skipped",
    }
}

/// `text` cut to `width` characters, an ellipsis marking the cut.
fn fit(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_owned();
    }
    let mut out = forge_core::text::first(text, width.saturating_sub(1)).to_owned();
    out.push('…');
    out
}
