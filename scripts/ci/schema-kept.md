# Schema fields kept though no bundled pack uses them

Each line: `<Type.field>: <why a project pack needs it> (<spec number>)`. `scripts/ci/architecture.py` leaves these
out of its "schema fields used by no bundled pack" count. A field is listed only when a project's own packs need it
and the spec defines it as such; "might be useful" is not a reason.

- rule.replaces: a project rule takes the place of a pack's rule in its units, the override mechanism (02.20)
- policy.replaces: a project policy takes the place of a pack's policy, the override mechanism (02.20)
- capability.replaces: a project capability takes the place of a pack's capability, the override mechanism (02.20)
- catalogue.replaces: a project catalogue takes the place of a pack's catalogue, the override mechanism (02.20)
- catalogue.when: a project catalogue in `.forge/catalogues/` has no pack, so its own `when` is its only gate (05.94)
- setup.replaces: a project setup takes the place of a pack's setup, the override mechanism (02.20)
- Guard.reason: the project's own words the agent reads when its guard refuses a command (04.91)
- Permission.reason: the project's own words the agent reads when its hook permission refuses a file tool (04.95)
- Behaviour.reason: the project's own words the agent reads when its behaviour decides a call (04.91)
- CallCase.after: the only way a policy's cases exercise `gap` and `quiet: <seconds>`, which a behaviour sets (04.126)
