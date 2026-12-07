# Architecture decision records

Short records (Nygard format) of decisions that shape Forge. New decisions get the next number; a reversed decision
is marked superseded, never edited away.

| # | Decision |
|---|---|
| 1 | [Rules are decided only by deterministic facts](0001-rules-are-structural.md) |
| 2 | [Forge is the engine; domain content lives in packs](0002-forge-is-the-engine.md) |
| 3 | [No backward compatibility](0003-no-backward-compatibility.md) |
| 4 | [Every concept is a type, decided once](0004-one-concept-one-type.md) |
| 5 | [Packs compose by nesting with one meaning](0005-nested-pack-composition.md) |
| 6 | [Policies are rules to users, a separate kind in packs](0006-policies-are-rules-with-their-own-kind.md) |
| 7 | [Tests run one way, against real tools](0007-tests-one-way-real-tools.md) |
| 8 | [The spec is the reference](0008-spec-is-the-reference.md) |
| 9 | [Exit 1 means no, exit 2 means could not run](0009-exit-codes-no-and-could-not-run.md) |
| 10 | [One Condition, Kleene truth, sites with a time](0010-one-condition-with-sites-and-times.md) |
| 11 | [The engine reads role markers, never role names](0011-role-markers-not-role-names.md) |
| 12 | [Severity is the rule's, and `fix` is the one repair](0012-severity-and-fix-on-the-rule.md) |
| 13 | [Actions get context only through placeholders and one typed contract](0013-placeholders-and-one-action-contract.md) |
| 14 | [Every rule and policy carries tests](0014-tests-required-for-rules-and-policies.md) |
| 15 | [The capability selector is a port configured by data](0015-capability-selector-is-a-port.md) |
| 16 | [Setups replace offers and init templates](0016-setups-replace-offers-and-templates.md) |
| 17 | [A tool's source is an ordered list of kinds](0017-tool-source-is-an-ordered-list.md) |
| 18 | [Tool resolution and network policy are fixed once](0018-tool-table-and-network-policy-once.md) |
| 19 | [Tool configs are edited through format dialects](0019-config-editing-through-dialects.md) |
| 20 | [One server lifecycle, switch and start command](0020-one-server-lifecycle.md) |
| 21 | [Policy precedence: deny over ask over allow](0021-policy-precedence-deny-ask-allow.md) |
| 22 | [Duties and the deferral rule between levels](0022-duties-and-deferral-between-levels.md) |
| 23 | [The Bash guard fails closed](0023-bash-guard-fails-closed.md) |
| 24 | [Two records, one format; remove is a diff against nothing](0024-record-and-remove-by-diff.md) |
| 25 | [The lock pins the version; self update owns the install](0025-version-pin-and-updates.md) |
| 26 | [Vocabulary renames](0026-vocabulary-renames.md) |
