# Try Forge

The demo project is `~/project/forge-ui-demo`: a small Python shop with its own rules (no `TODO` left in the code,
and a yes needed before `deploy`).

## Three steps

1. Install Forge:

       sh ~/project/claude-forge/.claude/worktrees/forge-ui/design/ui/trial/install.sh

2. Set it up in the project:

       cd ~/project/forge-ui-demo
       forge apply

   Forge takes the terminal for a short tour: `↑ ↓` move through the steps, `← →` choose, `space` opens a pack's
   rules, `enter` confirms, `tab` accepts the rest, `esc` quits.

3. Work with Claude:

       claude

## Things to try in Claude

- "Add shop/util.py with a function add(a, b), and leave a TODO comment in it." Forge stops Claude until the TODO is gone.
- "Run deploy prod." Claude Code asks you first, and says why.
- Quit and start `claude` again: Forge says at the start what it can't check on this machine, and what to tell Claude.

Any time, in a terminal: `forge status` says where the project stands and what is left to do.

## Remove it all

    sh ~/project/claude-forge/.claude/worktrees/forge-ui/design/ui/trial/uninstall.sh

To start over with a fresh project: `sh ~/project/claude-forge/.claude/worktrees/forge-ui/design/ui/trial/make-demo.sh`
