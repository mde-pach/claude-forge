# Try Forge

The trial project is `~/project/ledgerly`: a small Django invoicing app with a few commits of history and its team's
own rules (no `TODO` comment left in the code, and a yes from a person before deploying).

## Three steps

1. Install Forge:

       sh ~/project/claude-forge/.claude/worktrees/forge-ui/design/ui/trial/install.sh

2. Set it up in the project:

       cd ~/project/ledgerly
       forge apply

   Forge takes the terminal for a short tour: `↑ ↓` move through the steps, `← →` choose, `space` opens a pack's
   rules, `enter` confirms, `tab` accepts the rest, `esc` quits.

3. Work with Claude:

       claude

## Things to try in Claude

- "Add a discount to invoice totals, and leave a TODO for the rounding." Forge stops Claude until the TODO is gone.
- "Deploy to staging." Claude Code asks you first, and says why.
- Quit and start `claude` again: Forge says at the start what it can't check on this machine, and what to tell Claude.

Any time, in a terminal: `forge status` says where the project stands and what is left to do.

## Remove it all

    sh ~/project/claude-forge/.claude/worktrees/forge-ui/design/ui/trial/uninstall.sh

To start over with a fresh Ledgerly: `sh ~/project/claude-forge/.claude/worktrees/forge-ui/design/ui/trial/make-demo.sh`
