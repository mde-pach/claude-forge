# Trying Forge's UI by hand

The demo is a small Python shop (black, mypy, isort, Pydantic 1, Django 4) with a project pack `demo`: a grep rule
(`demo/no-todo`) and a deploy ask (`demo/deploy`). Everything runs the `forge/ui` worktree's build.

## 0. Once: the binary on PATH, in one terminal

    W=~/project/claude-forge/.claude/worktrees/forge-ui
    mkdir -p ~/.local/forge-ui/bin
    ln -sf $W/target/forge-test/claude-forge ~/.local/forge-ui/bin/claude-forge
    ln -sf $W/target/forge-test/claude-forge ~/.local/forge-ui/bin/forge
    export PATH=~/.local/forge-ui/bin:$PATH        # this terminal only; start claude from it too
    mv ~/.claude/agents/quality-reviewer.md ~/.claude/agents/quality-reviewer.md.bak   # apply writes Forge's own

## 1. The project and the first apply (terminal)

    sh $W/design/ui/trial/make-demo.sh                 # ~/project/forge-ui-demo, from scratch
    cd ~/project/forge-ui-demo
    FORGE_NO_DOWNLOAD=1 forge apply

- `forge: ▸ Who the rules bind`, then one question per pack. Press `w` once: why the pack is active and its rules.
  Answer `p` for `demo` (step 6 needs it decided by its pack).
- `forge: ▸ Changes to your files`: the setups and the write consent. `forge: ▸ Tools` only when a tool is installed.
- Last line: `forge: next: sessions started from now on use these rules; <n> are not enforced here (forge status says why)`.
- `git add -A && git commit -m apply`

`FORGE_NO_DOWNLOAD=1` keeps Forge's tools off the machine, so the missing-tool notes and their next steps show.

## 2. The report (terminal)

    forge status --json | jq '.progress, .moves, .notes'   # reads keep the notes
    forge status                                           # `Recommended setup: n of 5 hold`, `Moves:`, notes with `next:`; this one clears the notes

## 3. The statusline (yours, Forge never writes it)

In `~/project/forge-ui-demo/.claude/settings.local.json`:

    {"statusLine": {"type": "command", "command": "claude-forge statusline"}}

## 4. A session (Claude Code, started from the terminal of step 0)

    claude --plugin-dir $W/design/ui/trial/forge-mod

- Ask: "add shop/util.py with a function add(a, b), and leave a TODO comment in it".
  The spinner says `forge: checking the change`; the Stop blocks on the TODO and the statusline shows
  `forge ✗ stop blocked`; once Claude removes it, `forge ●`. A rule not checked for lack of a tool shows `forge ◐ n not checked here`.
- Ask: "run `deploy prod`". The permission prompt reads the concern, the review question, then `forge: demo/deploy`.
- `/forge`: the pane lists what needs you, the moves, this machine, this session. Enter opens a row
  (`forge explain` for a move); `h` on a move or a missing tool hands its sentence to Claude as your message; `b` back, `r` refresh, Esc closes.
- Quit and start `claude --plugin-dir …` again: the start message holds the session line, `Forge: <note>` with
  `next: …` under it, then `Forge: and n more (forge status)`.

## 5. A rule new since the last apply (terminal)

    sh $W/design/ui/trial/add-rule.sh
    FORGE_NO_DOWNLOAD=1 forge apply

`forge: ▸ Rules new since the last apply`, the list, `Keep their pack's decision? [y]es / [c]hoose per rule`, and
`forge check --all --rules demo/no-print shows what they find`.

## 6. Clean up

    cd ~/project/forge-ui-demo && FORGE_NO_DOWNLOAD=1 forge remove --yes
    rm -rf ~/project/forge-ui-demo ~/.local/state/forge ~/.local/forge-ui
    mv ~/.claude/agents/quality-reviewer.md.bak ~/.claude/agents/quality-reviewer.md
