import json, os, re, sys
ROOT = "/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui"
INV = "/private/tmp/claude-503/s/086674814698/scratchpad/inv"
paths = [l.strip() for l in open(f"{INV}/work/k23.paths") if l.strip()]
T = "packs/typescript/"
def t(p): return T + p

def kind_of(p):
    parts = p.split("/")
    if "/tools/" in p: return "tool"
    if "/rules/" in p: return "rule"
    if "/policies/" in p: return "policy"
    if p.endswith("ecosystem.yaml"): return "ecosystem"
    if p.endswith("pack.yaml"): return "pack"
    return "other"

def desc(text):
    m = re.search(r'^description:\s*(.*)$', text, re.M)
    if not m: return ""
    d = m.group(1).strip().strip('"').strip("'")
    return d

def short(s, n=150):
    s = re.sub(r'\s+', ' ', s)
    return s if len(s) <= n else s[:n-1].rsplit(' ', 1)[0] + "…"

def item(p):
    rel = p[len(T):]
    parts = rel.split("/")
    for k in ("rules","policies","tools","commands","roles","capabilities","catalogues","data","setups"):
        if k in parts:
            i = parts.index(k); return "/".join(parts[:i]) or "typescript", k, parts[i+1].replace(".yaml","")
    return "/".join(parts[:-1]) or "typescript", "top", parts[-1]

concept_override = {

 t("npm/setups/setup/setup.yaml"): ("other", "setup typescript/npm/setup: npm's release-age cooldown (.npmrc, devEngines npm>=11.10) and lock creation/update"),
 t("pnpm/setups/setup/setup.yaml"): ("other", "setup typescript/pnpm/setup: pnpm's release-age cooldown (pnpm-workspace.yaml minimumReleaseAge) and pnpm-lock.yaml creation"),
 t("yarn/setups/setup/setup.yaml"): ("other", "setup typescript/yarn/setup: yarn's release-age cooldown (.yarnrc.yml npmMinimalAgeGate) and yarn.lock creation"),
 t("prisma/tools/prisma.yaml"): ("tool", "tool prisma: Prisma CLI, validate and migrations-check (migrate diff against the migrations)"),
 t("setups/test-runner/no-network.cjs"): ("other", "test-runner setup template: CommonJS no-network guard blocking outbound hosts in tests"),
 t("setups/test-runner/no-network.ts"): ("other", "test-runner setup template: TypeScript no-network guard blocking outbound hosts in tests"),
 t("setups/tsconfig/tsconfig.json"): ("other", "tsconfig setup template: the strict tsconfig.json Forge writes"),
 t("pnpm/data/locks.yaml"): ("other", "data locks.pnpm: pnpm's lock files, manifest, lock command, lock-updated rank, install, exec, kept_by"),
 t("yarn/data/locks.yaml"): ("other", "data locks.yarn: yarn's lock files, manifest, lock command, lock-updated rank, install, exec, kept_by"),
 t("pnpm/ecosystem.yaml"): ("ecosystem", "ecosystem pnpm: js.pm signals, pnpm-lock reader rank, workspaces"),
 t("yarn/ecosystem.yaml"): ("ecosystem", "ecosystem yarn: js.pm/js.yarn signals, yarn-lock reader rank, Plug'n'Play environment launch"),
}

G = {}  # same_as groups
def group(name, members, note=""):
    for m in members:
        G.setdefault(t(m), set()).update(t(x) for x in members if x != m)
group("envsetup", ["npm/setups/environment/setup.yaml","pnpm/setups/environment/setup.yaml","yarn/setups/environment/setup.yaml"])
group("pmsetup", ["npm/setups/setup/setup.yaml","pnpm/setups/setup/setup.yaml","yarn/setups/setup/setup.yaml"])
group("releaseage", ["pnpm/rules/release-age.yaml","yarn/rules/release-age.yaml"])
group("locksync", ["pnpm/rules/lock-sync.yaml","yarn/rules/lock-sync.yaml"])
group("locksdata", ["pnpm/data/locks.yaml","yarn/data/locks.yaml"])
group("pmeco", ["pnpm/ecosystem.yaml","yarn/ecosystem.yaml"])
group("pmcmd", ["pnpm/commands/pnpm.yaml","yarn/commands/yarn.yaml","pnpm/commands/pnpx.yaml"])
group("pmtool", ["npm/tools/npm.yaml","pnpm/tools/pnpm.yaml","yarn/tools/yarn.yaml"])
group("typeormcmd", ["typeorm/commands/typeorm.yaml","typeorm/commands/typeorm-ts-node-esm.yaml","typeorm/commands/typeorm-ts-node-commonjs.yaml"])
group("typeormtool", ["typeorm/tools/typeorm.yaml","typeorm/tools/typeorm-ts-node-esm.yaml","typeorm/tools/typeorm-ts-node-commonjs.yaml"])
group("typeormsync", ["typeorm/rules/no-synchronize.yaml","typeorm/rules/synchronize-expression.yaml"])
group("migpresent", ["prisma/rules/migration-present.yaml","typeorm/rules/migration-present.yaml"])
for r in ["no-conditional-expect","no-fewer-expects","no-new-skip","no-tautological-expect"]:
    group(r, [f"playwright/rules/{r}.yaml", f"vitest/rules/{r}.yaml"])
group("cfgpol", ["playwright/policies/config-file.yaml","vitest/policies/config-file.yaml"])
group("focused", ["rules/no-focused-tests.yaml","vitest/rules/no-new-skip.yaml"])
group("prismaroles", ["prisma/roles/prisma-migration-sql.yaml","prisma/roles/prisma-migrations.yaml"])
group("queryloop", ["prisma/rules/no-query-in-loop.yaml","typeorm/rules/no-query-in-loop.yaml"])
group("interp", ["prisma/rules/no-raw-interpolation.yaml","typeorm/rules/no-qb-where-interpolation.yaml","typeorm/rules/no-raw-query-interpolation.yaml"])
group("money", ["prisma/rules/no-float-money.yaml","rules/money-no-float.yaml"])
group("ownership", ["prisma/rules/ownership-scope.yaml"])
group("lsp", ["tools/tsc.yaml","tools/typescript-native.yaml","tools/typescript-language-server.yaml"])
group("tsclike", ["tools/tsc.yaml","tools/typescript-native.yaml","tools/typescript.yaml"])
group("typecheck", ["rules/typecheck.yaml","vue/rules/typecheck.yaml"])
group("tssetups", ["setups/tsconfig/setup.yaml","setups/install-typescript/setup.yaml"])
group("nonet", ["setups/test-runner/no-network.ts","setups/test-runner/no-network.cjs"])
group("upgradecap", ["react/capabilities/react-19-upgrade.yaml","react-native/capabilities/rn-upgrade-helper-diff.yaml"])
group("reactlint", ["react/rules/biome.yaml","react/rules/oxlint.yaml"])
group("t3lint", ["t3-env/rules/biome.yaml","t3-env/rules/oxlint.yaml"])
group("tslint3", ["rules/biome-checks.yaml","rules/eslint-checks.yaml","rules/oxlint-checks.yaml"])
group("biomepacks", ["solid/rules/biome.yaml","svelte/rules/biome.yaml","vue/rules/biome.yaml","turbo/rules/biome.yaml"])
group("testroles", ["roles/js-test-files.yaml","roles/ts-tests.yaml","roles/e2e-tests.yaml"])
group("pmroles", ["roles/js-packaging-files.yaml","roles/js-type-environment.yaml"])
group("svcpacks", ["opensearch/pack.yaml","postgres/pack.yaml","rabbitmq/pack.yaml","redis/pack.yaml"])
group("vitesecret", ["vite/rules/no-public-secret-env.yaml","vite/rules/no-public-secret-env-file.yaml","vue/nuxt/rules/no-public-secret.yaml"])
group("modstate", ["svelte/kit/rules/no-shared-module-state.yaml","vue/nuxt/rules/no-shared-module-state.yaml"])
group("rawhtml", ["rules/no-html-sinks.yaml","react/rules/no-dangerous-html.yaml","svelte/rules/no-at-html.yaml","vue/rules/no-v-html.yaml"])
group("openapi", ["openapi/rules/no-generated-edits.yaml","openapi/rules/regenerate.yaml"])
group("genedits", ["openapi/rules/no-generated-edits.yaml","tanstack-router/policies/no-generated-edits.yaml"])
group("vue2nuxtflags", ["vue/nuxt/rules/no-process-flags.yaml"])

notes = {
 t("npm/setups/environment/setup.yaml"): "copy of the per-manager env-from-lock setup; lock globs restate data locks.npm files",
 t("pnpm/setups/environment/setup.yaml"): "copy of the per-manager env-from-lock setup; lock glob restates data locks.pnpm files",
 t("yarn/setups/environment/setup.yaml"): "copy of the per-manager env-from-lock setup, plus js.yarn berry gate",
 t("npm/setups/setup/setup.yaml"): "cooldown literal '7' days; engine action what/why copied from the cooldown action (line 28-29)",
 t("pnpm/setups/setup/setup.yaml"): "cooldown literal 10080 minutes (7 days) while the rule floor is the engine's 3-day cooldown",
 t("yarn/setups/setup/setup.yaml"): "cooldown literal 10080 minutes; lock action restates locks.yarn command",
 t("pnpm/rules/release-age.yaml"): "description hardcodes 3 days/4320 while the assert reads at_least: cooldown (engine constant)",
 t("yarn/rules/release-age.yaml"): "description hardcodes 3 days/4320 while the assert reads at_least: cooldown (engine constant)",
 t("pnpm/rules/lock-sync.yaml"): "comment points to crates/forge-cli/tests/check.rs (missing); no_match cases 1 and 3 identical",
 t("yarn/rules/lock-sync.yaml"): "comment points to crates/forge-cli/tests/check.rs (missing); no_match cases 1 and 3 identical up to key order",
 t("pnpm/data/locks.yaml"): "header comment uses old names (forge_lock, §6.4/§10.5, .forge/builtins/lock.yaml); rank 1 vs ecosystem.yaml rank 20",
 t("yarn/data/locks.yaml"): "header comment uses old names (forge_lock, §6.4/§10.5, .forge/builtins/lock.yaml); rank 3 vs ecosystem.yaml rank 30",
 t("pnpm/commands/pnpm.yaml"): "option value lists repeated x4; subcommand list includes yarn-only commands; exec/dlx options repeat pnpx.yaml",
 t("yarn/commands/yarn.yaml"): "copy of pnpm.yaml: value lists carry pnpm/npm options, subcommand list carries pnpm-only commands",
 t("pnpm/tools/pnpm.yaml"): "comment line 30 says usage cannot cover exit 2, line 73 does; lines 4-6 claim checks never run pnpm/node helpers",
 t("pnpm/rules/settings-location.yaml"): "same long shell in whole (12) and files (14); embeds a node JSON scanner and an .npmrc key list",
 t("tailwind/rules/apply-reference.yaml"): "same shell in whole and files; React-19-style version gate repeated per rule",
 t("npm/tools/lockfile-lint.yaml"): "read.names lists package-lock.json only (no npm-shrinkwrap.json)",
 t("openapi/rules/no-generated-edits.yaml"): "generated-header, OpenAPI-document and generator regexes repeated in-file and in regenerate.yaml",
 t("openapi/rules/regenerate.yaml"): "repeats no-generated-edits' regexes",
 t("opentelemetry/rules/semconv-stable-keys.yaml"): "same old-key regex twice (lines 14-15)",
 t("pack.yaml"): "stray comment lines 15-16 (§3.5, `test_runners`; code is test-runners) before migrations",
 t("prisma/pack.yaml"): "prisma >=7 <8 gate repeated x4 in norms (and in 3 rules); when files prisma/schema.prisma hardcoded",
 t("prisma/roles/prisma-migration-sql.yaml"): "config block identical to prisma-migrations.yaml",
 t("prisma/roles/prisma-migrations.yaml"): "config block identical to prisma-migration-sql.yaml; rules hardcode prisma/migrations instead",
 t("prisma/rules/migration-lint.yaml"): "hardcodes prisma/migrations paths instead of role prisma-migration-sql",
 t("prisma/rules/migration-present.yaml"): "no tests (exempt: when reads machine fact db.host); hardcodes prisma/migrations and schema.prisma",
 t("prisma/rules/validate.yaml"): "when_changed hardcodes prisma/schema.prisma",
 t("prisma/tools/prisma.yaml"): "NOTE line 16 stale (rule maps exit 2->1, others ->77); ops hardcode prisma/migrations and schema.prisma",
 t("prisma/rules/destructive-migration.yaml"): "comments cite SPECS §13.1 and forge_prisma_drops (old names); extension prisma-drops reads the role",
 t("typeorm/rules/migration-present.yaml"): "no tests (exempt: db.host machine fact); picks one of 3 binaries in shell",
 t("typeorm/roles/typeorm-datasource.yaml"): "description only: set by the user in forge.yaml",
 t("typeorm/tools/typeorm.yaml"): "same as the two ts-node files except range from 0.3.0",
 t("typeorm/tools/typeorm-ts-node-esm.yaml"): "byte-identical to typeorm-ts-node-commonjs.yaml",
 t("typeorm/tools/typeorm-ts-node-commonjs.yaml"): "byte-identical to typeorm-ts-node-esm.yaml",
 t("typeorm/commands/typeorm.yaml"): "identical to the two other typeorm command files",
 t("typeorm/commands/typeorm-ts-node-esm.yaml"): "identical to typeorm.yaml",
 t("typeorm/commands/typeorm-ts-node-commonjs.yaml"): "identical to typeorm.yaml",
 t("typeorm/rules/no-synchronize.yaml"): "40-line DataSource/TypeOrmModule matcher identical to synchronize-expression",
 t("typeorm/rules/synchronize-expression.yaml"): "40-line matcher identical to no-synchronize except the value predicate",
 t("rules/eslint-checks.yaml"): "no tests (exempt: tool-only, no settings)",
 t("rules/silent-errors.yaml"): "no tests (exempt); one rule with biome+eslint+oxlint while react splits per tool",
 t("solid/rules/biome.yaml"): "no tests (exempt: tool-only)",
 t("testing-library/rules/eslint.yaml"): "no tests (exempt: tool-only)",
 t("turbo/rules/biome.yaml"): "no tests (exempt: tool-only)",
 t("roles/js-formatter-configs.yaml"): "lists 9 prettier config names; prettier/pack.yaml when lists 18",
 t("roles/js-type-environment.yaml"): "lacks npm-shrinkwrap.json that js-packaging-files has",
 t("roles/js-test-files.yaml"): "test globs differ from ts-tests (includes e2e/**, any extension)",
 t("roles/ts-tests.yaml"): "test globs differ from js-test-files",
 t("roles/e2e-tests.yaml"): "e2e/** and tests/e2e/**; playwright/axe shell hardcodes e2e/* instead",
 t("playwright/rules/axe.yaml"): "shell hardcodes 'e2e/*' '*.spec.*' instead of role e2e-tests",
 t("playwright/rules/no-tautological-expect.yaml"): "accepts expect.soft; the vitest copy does not",
 t("vitest/rules/no-tautological-expect.yaml"): "copy of playwright's without expect.soft",
 t("vitest/rules/no-exit-zero.yaml"): "scope hardcodes test globs and !e2e/** instead of roles",
 t("vitest/rules/no-test-env-branch.yaml"): "copy of jest/node-test no-test-env-branch; excludes root-only vitest.config.*/vitest.setup.*",
 t("vitest/tools/vitest.yaml"): "op test-files is read by no rule",
 t("vue/tools/vue-tsc.yaml"): "comment cites vue-tsc.md (missing) and says the engine must read the version from the package",
 t("yarn/tools/yarn.yaml"): "comment says forge_has_tool (old name); lock-check/lock op names are a contract with the engine's lock-sync",
 t("tools/tsc.yaml"): "LSP languages map repeated in typescript-native and typescript-language-server",
 t("tools/typescript-native.yaml"): "LSP languages map repeated from tsc.yaml",
 t("tools/typescript-language-server.yaml"): "LSP languages map repeated from tsc.yaml",
 t("setups/tsconfig/setup.yaml"): "title TypeScript, same as install-typescript",
 t("setups/install-typescript/setup.yaml"): "title TypeScript, same as tsconfig setup",
 t("rules/no-network-setup.yaml"): "scope hardcodes test/no-network.ts|cjs, the setup template names",
 t("policies/no-pass-with-no-tests.yaml"): "description says bun test, but also guards jest, playwright and vitest",
 t("react/capabilities/react-19-upgrade.yaml"): "closing sentence copied in rn-upgrade-helper-diff",
 t("react-native/capabilities/rn-upgrade-helper-diff.yaml"): "closing sentence copied from react-19-upgrade",
 t("react/rules/biome.yaml"): "same comment as oxlint.yaml",
 t("react/rules/oxlint.yaml"): "oxlint plugins block repeated in 4 rules",
 t("react/rules/no-dangerous-html.yaml"): "oxlint plugins block repeated",
 t("rules/oxlint-checks.yaml"): "oxlint plugins block repeated",
 t("t3-env/rules/oxlint.yaml"): "oxlint plugins block repeated; same globs as biome.yaml",
 t("t3-env/rules/biome.yaml"): "description names env.ts, env.mjs; globs also env.js",
 t("react/pack.yaml"): "react >=19 gate repeated x4 in norms and in 7 rules",
 t("tailwind/pack.yaml"): "tailwindcss >=4 gate repeated x3 and in 4 rules",
 t("zod/pack.yaml"): "zod >=4 gate repeated x3 and in 4 rules",
 t("vite/rules/no-public-secret-env.yaml"): "secret-name list (5 names) repeated in -file rule and pack norm; nuxt list differs",
 t("vite/rules/no-public-secret-env-file.yaml"): "secret-name list repeated",
 t("vue/nuxt/rules/no-public-secret.yaml"): "secret-name list differs from vite's",
 t("vue/nuxt/rules/no-process-flags.yaml"): "grep rule carrying tools: [tsc] (about tsc's deprecation)",
 t("prisma/rules/no-float-money.yaml"): "money-name list shared with rules/money-no-float",
 t("prisma/rules/no-query-in-loop.yaml"): "loop/map-callback structure shared with typeorm",
 t("typeorm/rules/no-query-in-loop.yaml"): "loop/map-callback structure shared with prisma",
}

rows = []
for p in paths:
    full = os.path.join(ROOT, p)
    text = open(full, encoding="utf-8", errors="replace").read()
    k = kind_of(p)
    pack, folder, stem = item(p)
    if p in concept_override:
        k, concept = concept_override[p]
    else:
        d = short(desc(text))
        if folder == "tools": concept = f"tool {stem}: {d}"
        elif folder == "rules": concept = f"rule typescript/{pack}/{stem}: {d}" if pack != "typescript" else f"rule typescript/{stem}: {d}"
        elif folder == "policies": concept = f"policy {stem} ({pack}): {d}"
        elif folder == "roles": concept = f"role {stem}: {d}"
        elif folder == "capabilities": concept = f"capability {stem} ({pack}): {d}"
        elif folder == "catalogues": concept = f"catalogue {stem} ({pack}): {d}"
        elif folder == "commands": concept = f"command {stem}: how Forge parses a {stem} command line (subcommands, options, manager)"
        elif folder == "setups":
            m = re.search(r'^title:\s*(.*)$', text, re.M)
            concept = f"setup {pack}/{stem}: {m.group(1).strip() if m else stem}"
        elif folder == "top" and stem == "pack.yaml":
            concept = f"pack {'typescript/' + pack if pack != 'typescript' else 'typescript'}: {d}"
        else: concept = d or stem
    rows.append({"file": p, "kind": k, "concept": concept, "family": "pack-data",
                 "same_as": sorted(G.get(p, [])), "note": notes.get(p, "")})
with open(f"{INV}/p1/k23.jsonl", "w") as f:
    for r in rows: f.write(json.dumps(r, ensure_ascii=False) + "\n")
print(len(rows), len({r['concept'] for r in rows}), sum(1 for r in rows if r['same_as']))
