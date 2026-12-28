# Schema fields kept though no bundled pack uses them

Each line: `<Type.field>: <why a project pack needs it> (<spec number>)`. `scripts/ci/architecture.py` leaves these
out of its "schema fields used by no bundled pack" count. A field is listed only when a project's own packs need it
and the spec defines it as such; "might be useful" is not a reason.

- policy.replaces: a project policy takes the place of a pack's policy, the override mechanism (02.20)
- capability.replaces: a project capability takes the place of a pack's capability, the override mechanism (02.20)
- catalogue.replaces: a project catalogue takes the place of a pack's catalogue, the override mechanism (02.20)
- setup.replaces: a project setup takes the place of a pack's setup, the override mechanism (02.20)
- Lock.ecosystem: a project's manager locks packages of another ecosystem with its own, as conda does pip's (03.25)
- Members.lines: a project's workspace file is a text without keys, as cabal.project is (03.19)
- Members.within: such a text lists its members in one of its parts, as cabal.project does under `packages:` (03.19)
- Reference.lines: a version is named on another line of a text without keys, as in a Gradle or sbt script (03.77)
- Through.key: a project's file writes a name or a version inside a longer text, or in its path (03.77)
- Through.steps: a project's file writes a name or a version inside a longer text, or in its path (03.77)
- Findings.data: a project's tool reads its report by its format's name (06.169)
- Action.findings: a project's shell command prints a report of its own form, read as a tool's is (04.74)
- AstGrep.fix: a project rewrites what its rule finds, without a program of its own (04.135)
- AstSearch.transform: the rewrite needs a name made from a part of the match, as ast-grep writes it (04.135)
- CaseCall.says: a project's policy has cases with reasons of their own, each with what to do instead (04.91)
- ExecutableFile.executable: a test of a rule on executable files says which are (04.83)
- ExecutableFile.text: a test of a rule on executable files says which are (04.83)
- FileSet.executable: a project asks its scripts to be executable, or its data not to be (04.57)
- Entry.language: an entry of a rule on several languages is about the files of one (04.57)
- ValueTest.equals: a file is told by the value of a key, a number or a boolean included, as `private: true` (03.38)
- Operation.program: a project's tool installs several programs, each a check of its own, as pre-commit-hooks (06.172)
