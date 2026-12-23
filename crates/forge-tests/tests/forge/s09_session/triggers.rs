//! 09 "Capability triggers": 09.40 (a person's prompt) and 09.99 (a trigger answered by the entry already on its
//! event), against the harness's loopback capability selector.

use forge_tests::selector::{BREAD_TEXT, bread, bread_selector, decisions};
use forge_tests::{Pack, json};

use super::support::*;

#[test]
fn s09_40_every_prompt_is_a_trigger_one_continuing_the_turn_too() {
    let p = bread_selector().project(&[Pack::new("acme").capability("bread", bread())]);
    let s = p.session();
    s.session_start("startup");

    s.prompt("Rename the variable x to count in app.py.").context_lacks(BREAD_TEXT);
    // No Stop in between: this prompt continues the turn.
    let continuing = s.prompt("Also bake a loaf of sourdough bread for dinner.");

    continuing.has_context(BREAD_TEXT);
    // One line per capability per decision (05.48).
    let mine: Vec<_> = decisions(&p.capability_log()).into_iter().filter(|d| d.session == s.id()).collect();
    assert_eq!(mine.len(), 2, "one decision per prompt:\n{}", p.capability_log());
}

#[test]
fn s09_99_a_trigger_on_an_answered_event_is_answered_by_that_entry() {
    let p = bread_selector().project(&[Pack::new("acme").capability("bread", bread())]);
    let settings = json_at(&p, ".claude/settings.json");
    let on_prompt: Vec<Entry> =
        forge_entries(&settings).into_iter().filter(|e| e.event == "UserPromptSubmit").collect();
    assert!(
        on_prompt.iter().all(|e| e.hook_event == "prompt"),
        "the prompt trigger has an entry of its own: {on_prompt:#?}"
    );
    let s = p.session();
    s.session_start("startup");

    let responses = s.dispatch("UserPromptSubmit", json!({"prompt": "Bake a loaf of sourdough bread for dinner."}));

    assert_eq!(responses.len(), 1, "{responses:#?}");
    responses[0].has_context(BREAD_TEXT);
}
