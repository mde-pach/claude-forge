import json, os, sys, yaml
ROOT = "/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui"
INV = "/private/tmp/claude-503/s/086674814698/scratchpad/inv"
P = "packs/typescript/"
files = [l.split("\t")[0] for l in open(f"{INV}/lists/k22.files").read().splitlines() if l.strip()]

def kind_of(rel):
    r = rel[len(P):]
    if "/rules/" in "/" + r: return "rule"
    if "/policies/" in "/" + r: return "policy"
    if "/tools/" in "/" + r: return "tool"
    if r.endswith("ecosystem.yaml"): return "ecosystem"
    if r.endswith("pack.yaml"): return "pack"
    return "other"

groups = {
 "test-integrity: conditional assertion": ["bun/rules/no-conditional-expect.yaml","jest/rules/no-conditional-expect.yaml","node-test/rules/no-conditional-assert.yaml"],
 "test-integrity: process.exit(0) in tests": ["bun/rules/no-exit-zero.yaml","jest/rules/no-exit-zero.yaml","node-test/rules/no-exit-zero.yaml"],
 "test-integrity: assertion count ratchet": ["bun/rules/no-fewer-expects.yaml","jest/rules/no-fewer-expects.yaml","node-test/rules/no-fewer-asserts.yaml"],
 "test-integrity: matcher override": ["bun/rules/no-matcher-override.yaml","jest/rules/no-matcher-override.yaml"],
 "test-integrity: mock count ratchet": ["bun/rules/no-mock-increase.yaml","jest/rules/no-mock-increase.yaml","node-test/rules/no-mock-increase.yaml"],
 "test-integrity: skip/only/todo ratchet": ["bun/rules/no-new-skip.yaml","jest/rules/no-new-skip.yaml","node-test/rules/no-new-skip.yaml"],
 "test-integrity: tautological assertion": ["bun/rules/no-tautological-expect.yaml","jest/rules/no-tautological-expect.yaml","node-test/rules/no-tautological-assert.yaml"],
 "test-integrity: test setup ratchet": ["bun/rules/test-setup-ratchet.yaml","jest/rules/setup-ratchet.yaml"],
 "test-integrity: app code branching on test env": ["jest/rules/no-test-env-branch.yaml","node-test/rules/no-test-env-branch.yaml"],
 "ORM query inside a loop": ["drizzle/rules/no-query-in-loop.yaml","kysely/rules/no-query-in-loop.yaml","mongoose/rules/no-query-in-loop.yaml"],
 "raw SQL from interpolated values": ["drizzle/rules/no-sql-raw.yaml","kysely/rules/no-sql-raw.yaml","hono/rules/no-raw-interpolation.yaml"],
 "update/delete without where": ["drizzle/rules/write-with-where.yaml","kysely/rules/write-with-where.yaml"],
 "permissive trust proxy": ["express/rules/no-permissive-trust-proxy.yaml","fastify/rules/no-permissive-trust-proxy.yaml"],
 "Express 5 / path-to-regexp 8 route syntax": ["express/rules/path-syntax-v5.yaml","nestjs/rules/express-path-syntax.yaml"],
 "JS lock kept in sync": ["bun/rules/lock-sync.yaml","npm/rules/lock-sync.yaml"],
 "package manager release-age cooldown": ["bun/rules/release-age.yaml","npm/rules/release-age.yaml","npm/policies/release-age-command.yaml","bun/setups/setup/setup.yaml"],
 "package manager lock data": ["bun/data/locks.yaml","npm/data/locks.yaml"],
 "package exec launcher command model": ["bun/commands/bunx.yaml","npm/commands/npx.yaml","bun/commands/bun.yaml","npm/commands/npm.yaml"],
 "no ts-node": ["node/policies/no-ts-node-command.yaml","node/rules/no-ts-node.yaml","node/pack.yaml"],
 "no git/remote dependency sources": ["npm/policies/no-exotic-sources-command.yaml","npm/rules/no-exotic-sources.yaml","npm/rules/no-exotic-deps.yaml"],
 "no legacy-peer-deps/force": ["npm/policies/no-legacy-peer-deps.yaml","npm/rules/no-legacy-peer-deps-config.yaml"],
 "install-script approvals": ["npm/policies/allow-scripts-command.yaml","npm/rules/allow-scripts.yaml","bun/rules/trusted-deps.yaml"],
 "jest testPathPattern": ["jest/policies/no-test-path-pattern-command.yaml","jest/rules/no-test-path-pattern.yaml"],
 "Effect.gen body checks": ["effect/rules/no-run-inside-gen.yaml","effect/rules/no-throw-in-gen.yaml"],
 "Server Action detection (use-server-file/exported-async-function/action utils)": ["nextjs/rules/mutation-revalidates.yaml","nextjs/rules/rate-limit-sensitive-actions.yaml","nextjs/rules/server-action-auth.yaml","nextjs/rules/server-action-return-dto.yaml","nextjs/rules/server-action-validate-input.yaml"],
 "auth-call name heuristics": ["nextjs/rules/route-handler-auth.yaml","nextjs/rules/server-action-auth.yaml"],
 "schema-parse name heuristics": ["nextjs/rules/route-handler-validate.yaml","nextjs/rules/server-action-validate-input.yaml"],
 "request-input util": ["node/rules/path-traversal.yaml","node/rules/ssrf-user-url.yaml"],
 "url-params util": ["nextjs/rules/no-search-params-authz.yaml","nextjs/rules/open-redirect.yaml"],
 "cookie store detection": ["nextjs/rules/cookie-flags.yaml","nextjs/rules/cookies-set-in-render.yaml","express/rules/session-cookie-flags.yaml"],
 "linter codes switched on for a pack": ["nextjs/rules/biome.yaml","nextjs/rules/eslint.yaml","nextjs/rules/oxlint.yaml","nextjs/react/rules/biome.yaml","nextjs/react/rules/oxlint.yaml","eslint/rules/type-checked.yaml"],
 "ValidationPipe option": ["nestjs/rules/validation-pipe-whitelist.yaml","nestjs/rules/validation-pipe-forbid-non-whitelisted.yaml"],
 "service pack (when only)": ["cassandra/pack.yaml","clickhouse/pack.yaml","elasticsearch/pack.yaml","kafka/pack.yaml","localstack/pack.yaml","mariadb/pack.yaml","memcached/pack.yaml","minio/pack.yaml","mongodb/pack.yaml","mssql/pack.yaml","mysql/pack.yaml","nats/pack.yaml","neo4j/pack.yaml"],
 "migration-only pack": ["node-sass/pack.yaml","next-auth/pack.yaml","faker/pack.yaml","emotion/pack.yaml","mui/pack.yaml","google-genai/pack.yaml"],
 "JWT algorithm pinning": ["hono/rules/jwt-alg.yaml","jsonwebtoken/rules/verify-algorithms.yaml"],
 "secrets reaching the browser": ["nextjs/rules/no-public-secret-env.yaml","nextjs/react/rules/client-env-public-only.yaml","astro/rules/no-secret-in-client-script.yaml","astro/rules/use-astro-env.yaml"],
 "forbidden file present (git ls-files; false)": ["astro/rules/content-config-location.yaml","bun/rules/text-lockfile.yaml","eslint/rules/flat-config-only.yaml"],
 "per-file shell loop over a role": ["angular/rules/typecheck.yaml","cloudflare-workers/rules/env-types-generated.yaml","astro/rules/on-demand-prerender.yaml"],
 "package.json exports checked by inline node": ["library/rules/exports-map.yaml","library/rules/types-condition-first.yaml"],
 "import-of-a-module ban": ["express/rules/no-async-errors.yaml","express/rules/no-async-handler.yaml","faker/rules/no-faker-import.yaml","nextjs/rules/no-next-router.yaml","nextjs/rules/no-next-head-in-app.yaml","mcp/rules/no-new-v1-sdk.yaml","langchain/rules/no-legacy-chains.yaml","apollo/rules/no-legacy-server-imports.yaml"],
 "codemod capability ending with search-again paragraph": ["expo/capabilities/expo-sdk-bump.yaml","mcp/capabilities/sdk-v2-codemod.yaml","nextjs/capabilities/cache-components-adoption.yaml"],
 "dev server capability (start, curl, stop)": ["nextjs/capabilities/dev-check.yaml","inngest/capabilities/inngest-dev-server.yaml","mastra/capabilities/mastra-dev-studio.yaml","astro/capabilities/verify.yaml","electron/capabilities/electron-cdp-drive.yaml"],
 "Anthropic model list in a regex": ["anthropic/rules/no-budget-tokens.yaml","anthropic/rules/no-forced-tool-choice.yaml"],
 "drizzle config file list": ["drizzle/ecosystem.yaml","drizzle/roles/drizzle-migrations.yaml","drizzle/roles/drizzle-schema.yaml"],
 "migration present after schema change": ["drizzle/rules/migration-present.yaml","mikro-orm/rules/migration-present.yaml"],
 "schema push/update guard": ["drizzle/policies/no-push.yaml","drizzle/policies/no-push-force.yaml","mikro-orm/policies/schema-update.yaml","mikro-orm/policies/schema-guard.yaml"],
 "linter tool model": ["biome/tools/biome.yaml","eslint/tools/eslint.yaml"],
 "biome/eslint config file lists": ["biome/pack.yaml","eslint/pack.yaml"],
 "use client first-statement directive": ["nextjs/react/rules/client-env-public-only.yaml","nextjs/react/rules/client-hooks.yaml","nextjs/react/rules/no-server-in-client.yaml","nextjs/react/rules/no-ssr-false-in-server.yaml","nextjs/rules/error-boundary-client.yaml","nextjs/rules/dal-server-only.yaml"],
}
alias = ["aws-cdk/rules/nag-suppressions.yaml","aws-lambda/rules/no-callback-handler.yaml","aws-s3/rules/no-public-acl.yaml","bcrypt/rules/no-sync-hash-in-async.yaml","better-auth/rules/no-csrf-disable.yaml","better-auth/rules/trusted-origins.yaml","effect/rules/no-run-inside-gen.yaml","effect/rules/no-throw-in-gen.yaml","fastify/rules/no-permissive-trust-proxy.yaml","graphql-yoga/rules/masked-errors.yaml","hono/rules/no-raw-interpolation.yaml","jsonwebtoken/rules/no-decode-trust.yaml","jsonwebtoken/rules/verify-algorithms.yaml","mikro-orm/rules/no-global-context.yaml","nestjs/rules/dto-is-class.yaml","nestjs/rules/dto-not-type-import.yaml","nestjs/rules/http-exception.yaml","nestjs/rules/validate-nested-type.yaml","drizzle/rules/no-sql-raw.yaml","bun/rules/no-mock-increase.yaml","express/rules/session-cookie-flags.yaml","fastify/rules/plugin-style.yaml","nextjs/rules/update-tag-actions-only.yaml"]
groups["hand-rolled import alias resolution instead of where: declared"] = alias

notes = json.load(open(os.path.join(os.path.dirname(__file__), "notes.json")))

def same_as_for(r):
    out = []
    for g, members in groups.items():
        if r in members:
            out += [P + m for m in members if m != r]
    seen = []
    for o in out:
        if o not in seen: seen.append(o)
    return seen

def groups_for(r):
    return [g for g, m in groups.items() if r in m]

def auto(rel, d):
    k = kind_of(rel); bits = []
    if not isinstance(d, dict): return ""
    if k == "rule":
        enf = d.get("enforce") or []
        kinds = []
        for e in enf:
            if isinstance(e, dict):
                for kk in e: kinds.append(kk)
        bits.append("enforce: " + ",".join(kinds))
        t = d.get("tests")
        if isinstance(t, dict):
            bits.append("tests %d match/%d no_match%s" % (len(t.get("match") or []), len(t.get("no_match") or []), "/%d fails" % len(t["fails"]) if t.get("fails") else ""))
            if not t.get("deps"): bits.append("no deps")
        else:
            bits.append("no tests")
        if d.get("when"): bits.append("when " + json.dumps(d["when"], sort_keys=True)[:90])
    elif k == "policy":
        bits.append("guards %d; tests %s" % (len(d.get("guards") or []), "yes" if d.get("tests") else "none"))
    elif k == "pack":
        bits.append("when " + json.dumps(d.get("when"), sort_keys=True)[:100])
        for key in ("norms","migrations","tool_off","codes","roles"):
            if d.get(key): bits.append("%s %d" % (key, len(d[key])))
    elif k == "tool":
        ops = d.get("operations") or {}
        bits.append("ops: " + ",".join(list(ops)[:12]))
        rs = (d.get("versions") or {}).get("ranges") or []
        bits.append("%d version ranges" % len(rs))
    return "; ".join(bits)

def concept(rel, d, text):
    if isinstance(d, dict) and isinstance(d.get("description"), str):
        return d["description"].strip()[:200]
    r = rel[len(P):]
    if "/commands/" in "/" + r or r.startswith("commands/"): return "command-line model of " + os.path.basename(r)[:-5] + " for the guard"
    if "/data/" in "/" + r or r.startswith("data/"): return "pack data '" + os.path.basename(r)[:-5] + "'"
    if "/setups/" in r: return "setup template file " + os.path.basename(r)
    if r == "ecosystem.yaml" or r.endswith("/ecosystem.yaml"): return "ecosystem signals/locks/environments for " + (r.split("/")[0] if "/" in r else "typescript")
    for line in text.splitlines():
        if line.startswith("#"): return line.lstrip("# ").strip()[:200]
    return os.path.basename(r)

out = []
for rel in files:
    text = open(os.path.join(ROOT, rel)).read()
    try:
        d = json.loads(text) if rel.endswith(".json") else yaml.safe_load(text)
    except Exception as e:
        d = None
    r = rel[len(P):]
    k = kind_of(rel)
    note = notes.get(r)
    gs = groups_for(r)
    base = auto(rel, d)
    n = "; ".join(x for x in [note, ("groups: " + " | ".join(gs)) if gs else "", base] if x)
    out.append({"file": rel, "kind": k, "concept": concept(rel, d, text), "family": "pack-data", "same_as": same_as_for(r), "note": n})
with open(f"{INV}/p1/k22.jsonl", "w") as f:
    for o in out: f.write(json.dumps(o, ensure_ascii=False) + "\n")
print(len(out), len(set(o["concept"] for o in out)), sum(1 for o in out if o["same_as"]))
