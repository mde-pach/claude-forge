//! Apply's tour on the whole terminal (10.79–10.84): a progress bar, a sidebar of every step with its answer, the
//! step in focus. Drawn with ratatui on the alternate screen; the lines told meanwhile are held and printed when it
//! ends.

mod keys;
mod look;
mod panel;
mod sidebar;

use std::collections::BTreeSet;
use std::io::Stderr;

use forge_app::port::{FileStep, Progress, RulesStage, StepAnswer, Tour};
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::{Frame, Terminal};

use self::keys::Step;
use self::look::ACCENT;
use self::sidebar::Row;
use crate::held::{hold, release};

/// The sidebar's width.
const SIDE: u16 = 36;

/// The stage in focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Rules,
    Files,
    Tools,
}

/// The tour: the terminal it draws on and every stage's state.
pub(crate) struct Screen {
    term: Option<Terminal<CrosstermBackend<Stderr>>>,
    rules: RulesStage,
    /// The packs whose rules are listed.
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
            rules: RulesStage::default(),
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

    /// The first file step without an answer.
    fn files_front(&self) -> usize {
        self.files.iter().position(|(_, a)| a.is_none()).unwrap_or(self.files.len())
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
                Span::styled(" forge apply ", Style::new().bg(ACCENT).fg(Color::Black).bold()),
                Span::raw("  "),
                Span::styled(title, Style::new().bold()),
            ]),
            head,
        );
        f.render_widget(self.progress(bar.width), bar);
        let [side, main] = Layout::horizontal([Constraint::Length(SIDE), Constraint::Min(20)]).areas(body);
        self.sidebar(f, side);
        self.panel(f, main);
        f.render_widget(Span::styled(self.keys(), Style::new().fg(Color::DarkGray)), keys);
    }

    /// The tools whose install ended.
    fn tools_done(&self) -> usize {
        self.tools.iter().filter(|(_, now)| now.is_some_and(|now| now != Progress::Installing)).count()
    }

    fn progress(&self, width: u16) -> Line<'static> {
        let total = self.rules.packs().len() + self.files.len() + self.tools.len().max(1);
        let done = (0..self.rules.packs().len()).filter(|i| self.rules.answered(*i)).count()
            + self.files.iter().filter(|(_, a)| a.is_some()).count()
            + self.tools_done();
        let w = usize::from(width.saturating_sub(7));
        let filled = w * done / total.max(1);
        Line::from(vec![
            Span::raw(" "),
            Span::styled("━".repeat(filled), Style::new().fg(ACCENT)),
            Span::styled("━".repeat(w - filled), Style::new().fg(Color::DarkGray)),
            Span::raw(format!(" {:>3}%", 100 * done / total.max(1))),
        ])
    }
}

impl Tour for Screen {
    fn rules(&mut self, stage: RulesStage) -> Option<RulesStage> {
        self.rules = stage;
        self.stage = Stage::Rules;
        let packs = self.rules.packs();
        let first = Some(self.rules.front())
            .filter(|i| *i < packs.len())
            .or_else(|| packs.iter().position(|p| p.rules.iter().any(|r| r.new)))
            .unwrap_or(0);
        self.focus_on(Row::Pack(first));
        self.run().then(|| self.rules.clone())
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
