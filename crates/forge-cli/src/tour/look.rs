//! How the state of a step looks, in the sidebar as in the panel: its mark, its colours, its word.

use forge_app::port::{Decision, Progress, StepAnswer, StepKind};
use ratatui::style::Color;

/// The colour of what is in focus.
pub(super) const ACCENT: Color = Color::Rgb(251, 146, 60);

/// A step's look.
pub(super) struct Look {
    pub(super) mark: &'static str,
    pub(super) colour: Color,
    /// Its answer, or how far it is.
    pub(super) word: &'static str,
    pub(super) word_colour: Color,
}

impl Look {
    fn new(mark: &'static str, colour: Color, word: &'static str) -> Look {
        Look { mark, colour, word, word_colour: colour }
    }

    /// A step not answered yet, `front` being the next one.
    fn open(front: bool) -> Look {
        if front { Look::new("●", ACCENT, "") } else { Look::new("○", Color::DarkGray, "") }
    }

    /// A pack's, with its answer once given.
    pub(super) fn of_pack(answer: Option<&Decision>, front: bool) -> Look {
        match answer {
            Some(d) => Look { word_colour: colour(d), ..Look::new("✓", Color::Green, short(d)) },
            None => Look::open(front),
        }
    }

    /// A file step's.
    pub(super) fn of_file(kind: StepKind, answer: Option<&StepAnswer>, front: bool) -> Look {
        let (yes, no) = match kind {
            StepKind::Write => ("write", "cancel"),
            StepKind::Proposal | StepKind::Setup => ("accepted", "skipped"),
        };
        match answer {
            Some(StepAnswer::Yes) => Look::new("✓", Color::Green, yes),
            Some(StepAnswer::No(_)) => Look::new("–", Color::DarkGray, no),
            None => Look::open(front),
        }
    }

    /// A tool's (10.84).
    pub(super) fn of_tool(now: Option<Progress>) -> Look {
        match now {
            None => Look::new("○", Color::DarkGray, "waiting"),
            Some(Progress::Installing) => Look::new("●", ACCENT, "installing…"),
            Some(Progress::Installed) => Look::new("✓", Color::Green, "installed"),
            Some(Progress::Ready) => Look::new("✓", Color::Green, "already here"),
            Some(Progress::Failed) => Look::new("✗", Color::Red, "failed"),
        }
    }
}

pub(super) fn short(d: &Decision) -> &'static str {
    match d {
        Decision::Project => "project",
        Decision::Personal => "me",
        Decision::Off(_) => "off",
    }
}

pub(super) fn colour(d: &Decision) -> Color {
    match d {
        Decision::Project => Color::Green,
        Decision::Personal => Color::Blue,
        Decision::Off(_) => Color::Red,
    }
}

/// `text` cut to `width` characters, an ellipsis marking the cut.
pub(super) fn fit(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        return text.to_owned();
    }
    let mut out = forge_core::text::first(text, width.saturating_sub(1)).to_owned();
    out.push('…');
    out
}
