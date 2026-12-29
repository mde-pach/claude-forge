//! What the keys do: moving among the steps, choosing and confirming an answer, typing a reason.

use forge_app::port::{Decision, StepAnswer, StepKind, off};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::sidebar::Row;
use super::{Screen, Stage};

/// What a key did.
pub(super) enum Step {
    /// Go on.
    Stay,
    /// The stage is answered.
    Done,
    /// The person ended apply.
    Quit,
}

impl Screen {
    /// Whether ↑/↓ can stop on `row`: the answered steps of the stage in focus and its next one.
    fn reachable(&self, row: Row) -> bool {
        match (self.stage, row) {
            (Stage::Rules, Row::Pack(i) | Row::Rule(i, _)) => i <= self.rules.front(),
            (Stage::Files, Row::File(k)) => k >= self.files_from && k <= self.files_front(),
            _ => false,
        }
    }

    pub(super) fn focus_on(&mut self, row: Row) {
        self.focus = row;
        self.reason = None;
        let bind = match row {
            Row::Pack(i) => Some(self.rules.pack(i)),
            Row::Rule(i, j) => Some(self.rules.rule(i, j)),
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
            self.choice = index(b);
        }
    }

    fn go_front(&mut self) -> Step {
        match self.stage {
            Stage::Rules => {
                let front = self.rules.front();
                if front == self.rules.packs().len() {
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
                self.rules.answer_pack(i, decision(self.choice, reason));
                self.go_front()
            }
            Row::Rule(i, j) => {
                self.rules.answer_rule(i, j, decision(self.choice, reason));
                let next = if j + 1 < self.rules.packs()[i].rules.len() { Row::Rule(i, j + 1) } else { Row::Pack(i) };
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
            Stage::Rules => self.rules.accept_rest(),
            Stage::Files => {
                for (_, a) in &mut self.files[self.files_from..] {
                    a.get_or_insert(StepAnswer::Yes);
                }
            }
            Stage::Tools => {}
        }
        Step::Done
    }

    /// Shows or hides the rules of the pack in focus.
    fn toggle_rules(&mut self) {
        let (Row::Pack(i) | Row::Rule(i, _)) = self.focus else { return };
        if self.rules.packs()[i].rules.is_empty() {
            return;
        }
        if !self.open.remove(&i) {
            self.open.insert(i);
        }
        self.focus_on(Row::Pack(i));
    }

    /// Whether the answer in focus is kept with a reason: an off, a setup skipped.
    fn asks_reason(&self) -> bool {
        match self.focus {
            Row::Pack(_) | Row::Rule(..) => self.choice == 2,
            Row::File(k) => self.choice == 1 && self.files[k].0.kind == StepKind::Setup,
            _ => false,
        }
    }

    /// A key while `reason` is typed: ← goes back to the choice before, → to the same one.
    fn type_reason(&mut self, mut reason: String, key: KeyCode) -> Step {
        match key {
            KeyCode::Enter => {
                let typed = reason.trim();
                return self.confirm((!typed.is_empty()).then(|| typed.to_owned()));
            }
            KeyCode::Left => {
                self.choice = self.choice.saturating_sub(1);
                return Step::Stay;
            }
            KeyCode::Right => return Step::Stay,
            KeyCode::Backspace => {
                reason.pop();
            }
            KeyCode::Char(c) => reason.push(c),
            _ => {}
        }
        self.reason = Some(reason);
        Step::Stay
    }

    pub(super) fn key(&mut self, k: KeyEvent) -> Step {
        let interrupts = k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL);
        if k.code == KeyCode::Esc || interrupts {
            return Step::Quit;
        }
        if let Some(reason) = self.reason.take() {
            return self.type_reason(reason, k.code);
        }
        let last = if matches!(self.focus, Row::File(_)) { 1 } else { 2 };
        match k.code {
            KeyCode::Up => self.mv(false),
            KeyCode::Down => self.mv(true),
            KeyCode::Left => self.choice = self.choice.saturating_sub(1),
            KeyCode::Right => self.choice = (self.choice + 1).min(last),
            KeyCode::Char(' ') => self.toggle_rules(),
            KeyCode::Tab => return self.rest(),
            KeyCode::Enter if self.asks_reason() => self.reason = Some(String::new()),
            KeyCode::Enter => return self.confirm(None),
            _ => {}
        }
        Step::Stay
    }

    /// The keys, as the bottom line says them.
    pub(super) fn keys(&self) -> String {
        if self.reason.is_some() {
            return " type a reason   enter confirm   ← choose again   esc quit".to_owned();
        }
        let space = if matches!(self.focus, Row::Pack(_) | Row::Rule(..)) { "   space rules" } else { "" };
        format!(" ↑↓ steps   ← → choose{space}   enter confirm   tab accept the rest   esc quit")
    }
}

fn index(d: &Decision) -> usize {
    match d {
        Decision::Project => 0,
        Decision::Personal => 1,
        Decision::Off(_) => 2,
    }
}

fn decision(choice: usize, reason: Option<String>) -> Decision {
    match choice {
        0 => Decision::Project,
        1 => Decision::Personal,
        _ => off(reason),
    }
}
