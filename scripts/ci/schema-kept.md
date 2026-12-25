# Schema fields kept though no bundled pack uses them

Each line: `<Type.field>: <why a project pack needs it> (<spec number>)`. `scripts/ci/architecture.py` leaves these
out of its "schema fields used by no bundled pack" count. A field is listed only when a project's own packs need it
and the spec defines it as such; "might be useful" is not a reason.

- rule.replaces: a project rule takes the place of a pack's rule in its units, the override mechanism (02.20)
- policy.replaces: a project policy takes the place of a pack's policy, the override mechanism (02.20)
- capability.replaces: a project capability takes the place of a pack's capability, the override mechanism (02.20)
- catalogue.replaces: a project catalogue takes the place of a pack's catalogue, the override mechanism (02.20)
- catalogue.when: a project catalogue in `.forge/catalogues/` has no pack, so its own `when` is its only gate (05.94)
- Action.from: a project's pack lies in its repository, where a text named `.gitignore` or `package.json` would act (05.85)
- setup.replaces: a project setup takes the place of a pack's setup, the override mechanism (02.20)
- EntryFile.tool: a project refuses a tool, an MCP server's included, which no other key names (04.95)
- Notes.macos: the note of a policy whose sandbox entries do less on macOS; the packs' one is about Linux (04.93)
- CommandFields.last_word: a command is told with the same keys wherever a policy tells one (04.110)
- CommandFields.word_or_stdin: a command is told with the same keys wherever a policy tells one (04.110)
- CallFile.word: a command is told with the same keys wherever a policy tells one (04.110)
- CallFile.word_or_stdin: a command is told with the same keys wherever a policy tells one (04.110)
- CallFile.last_word: a command is told with the same keys wherever a policy tells one (04.110)
- CallFile.without: a command is told with the same keys wherever a policy tells one (04.110)
- CallFile.edit: a project counts the edits of some files, as the packs count reads (04.123)
- KeyTest.is: a key test has a condition's words wherever one is written (03.38)
- Judging.args: an operation of a run on files is given its arguments (04.68)
- Judging.with: Forge's own code of a run on files is given it (04.68)
- Judging.tools: a shell command of a run on files has them on its PATH (04.73)
- Judging.new_file: a new finding of a run on files is advice about a new file, as of the whole run (04.70)
- Fix.args: a fixing operation is given its arguments (04.68)
- Fix.with: Forge's own code that fixes is given it (04.68)
- Fix.shell: a project repairs with a command of its own (04.78)
- Fix.tools: a shell command that fixes has them on its PATH (04.73)
- Fix.codes: a fixing operation is told them, and a fix that reports takes their findings (04.68)
- Filter.shell: a project formats with a command of its own (04.76)
- Filter.tools: a shell command that formats has them on its PATH (04.73)
