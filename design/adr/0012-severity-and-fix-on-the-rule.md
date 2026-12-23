# 12. Severity is the rule's, and `fix` is the one repair

Status: accepted (2026-12-05)

Superseded in part: `fix` is `apply` and `reports`; there is no `check` and no `needed` finding (04.78–04.81).

## Context
Whether a rule blocked depended on `advise` mode and on `forge_advise`/`forge_once` wrappers sniffed in shell text;
repair was spread over `after_edit`, `fix_run` and `fix_lints`, and the lock relocked at commit as an exception.

## Decision
A rule's `severity` (`error`, `advice`, `advice-in-turn`) says whether it blocks. A rule has at most one `fix`
(`apply`, optional `check`). The run policy of the trigger (08.6) decides whether fixes and rewrites apply; at commit
they never do and the finding names the command. Advice rules also run at turn end, shown once through the advice
ledger.

## Consequences
No command text is inspected to decide blocking. A run that cannot apply a fix reports its `needed` finding.
