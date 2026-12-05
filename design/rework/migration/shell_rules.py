"""Hand rewrites of the v1 shell enforcements that used Forge's shell helpers (forge_pkg_deps,
forge_toml_get, forge_role_files, forge_new_files, forge_large_files, forge_related,
forge_state_file, forge_<extension> listers) or the `forge:<id> skipped` note protocol.

Spec 04.73: a shell command receives Forge's values only through placeholders ({files}, {tmp},
{role:x}, {fact:x}, {op:tool/op}, …); the helpers are gone. Each entry replaces the rule's
`enforce` (and sets the listed top-level fields); `gap` is recorded in the report. A skip note
becomes an enforcement `when` where the condition is deterministic, else a silent pass (exit 0):
v2 has no channel for a shell command to report "skipped" (gap).
"""
from __future__ import annotations

import io

from ruamel.yaml import YAML

SHELL: dict[str, dict] = {}


def rule(rid: str, enforce: str, gap: str | None = None, **top) -> None:
    SHELL[rid] = {"enforce": enforce, "gap": gap, "top": top}


rule("code/no-versioned-duplicates", r"""
- files:
    forbidden:
      added_only: true
      copy_of:
        pattern: '^(.+?)(?:[-_ ](?:v[0-9]+|new|old|copy|final|backup)|[ ]copy[ ][0-9]+)((?:\.[A-Za-z0-9]+)*)$|^(.+)\.(?:bak|orig)$'
        original: '${1}${2}${3}'
    says: "is a copy of {original}: change {original} in place and delete this file, unless the task asks for both versions side by side"
""")

rule("git/large-files", r"""
- files:
    forbidden:
      files: ["**", "!@lockfiles"]
      size_over: 1048576
      unless_attribute: filter=lfs
    says: "is over 1 MiB and Git LFS does not store it: ask the user whether to add it (or track it with git lfs track)"
""", gap="`unless_attribute` value form (name or name=value) is not specified in 04.62")

KUBE = ("run-as-non-root privilege-escalation-container privileged-container no-read-only-root-fs "
        "unset-memory-requirements latest-tag host-network host-pid host-ipc docker-sock sensitive-host-mounts "
        "drop-net-raw-capability mismatching-selector dangling-service deprecated-service-account-field "
        "invalid-target-ports liveness-port readiness-port startup-port unsafe-sysctls duplicate-env-var").split()

rule("kubernetes/kube-linter", f"""
- run:
    phase: lint
    whole: {{extension: kube-manifests, with: {{op: lint, checks: [{', '.join(KUBE)}]}}}}
""", gap="kube-manifests was a file lister for forge_do; a v2 extension is a check, so it now runs kube-linter's lint on the manifests it finds (extension change for the code porters)")

rule("kubernetes/rbac-advice", """
- run:
    phase: lint
    whole: {extension: kube-manifests, with: {op: lint, checks: [wildcard-in-rules, cluster-admin-role-binding]}}
""")

rule("openapi/lint", """
- run:
    phase: lint
    whole: {extension: openapi-specs, with: {check: lint}}
    when_changed: ["**/*.yaml", "**/*.yml", "**/*.json"]
""", gap="openapi-specs was a file lister for forge_do; it now runs redocly lint (redocly.yaml or no Spectral ruleset) and/or spectral lint (a .spectral.* ruleset) on the OpenAPI documents it finds")

rule("openapi/no-breaking", """
- run:
    phase: lint
    whole: {extension: openapi-specs, with: {check: breaking}}
    when_changed: ["**/*.yaml", "**/*.yml", "**/*.json"]
""")

rule("python/django/makemigrations", r"""
- run:
    phase: migration
    when: {files: [manage.py, "*/manage.py"]}
    whole:
      shell: |
        m=$(git ls-files manage.py '*/manage.py' | awk '{ print gsub("/", "/") "\t" $0 }' | sort -n | head -n 1 | cut -f 2)
        python "$m" makemigrations --check --dry-run --no-input > {tmp}/makemigrations 2>&1 && exit 0
        if grep -q "^Migrations for '" {tmp}/makemigrations; then
          grep -v 'RuntimeWarning\|warnings.warn\|consistent migration history' {tmp}/makemigrations
          printf 'Generate them: python %s makemigrations (then review and commit the new files)\n' "$m"
          exit 1
        fi
        exit 0
    when_changed: ["**/models.py", "**/models/**", "@django-migrations", "@django-settings"]
    timeout: 120
""", gap="'makemigrations could not run' was a skip note; now a silent pass (no shell skip channel)")

rule("python/library/py-typed", r"""
- run:
    phase: lint
    whole:
      shell: |
        {op:uv/build-wheel} {tmp}/wheel > {tmp}/wheel.log 2>&1 || exit 0
        {op:uv/run-python} '
        import os, sys, zipfile
        bad = 0
        for wheel in sorted(w for w in os.listdir(sys.argv[1]) if w.endswith(".whl")):
            names = set(zipfile.ZipFile(os.path.join(sys.argv[1], wheel)).namelist())
            tops = sorted({n.split("/")[0] for n in names if n.endswith(".py") and "/" in n and not n.split("/")[0].endswith((".dist-info", ".data"))})
            for top in tops:
                if top + "/py.typed" not in names:
                    bad = 1
                    print(f"{wheel}: package {top} has no py.typed: add an empty py.typed file next to its __init__.py (PEP 561), included in the wheel")
        sys.exit(bad)
        ' {tmp}/wheel
    when_changed: ["pyproject.toml", "**/py.typed"]
""", gap="'uv build --wheel failed' was a skip note; now a silent pass")

rule("python/project-table", r"""
- run:
    phase: lint
    when: {files: [pyproject.toml]}
    whole:
      shell: |
        awk '/^[ \t]*\[/ { t = $0; gsub(/[ \t]/, "", t) } t == "[project]" && /^[ \t]*requires-python[ \t]*=/ { f = 1 } END { exit !f }' pyproject.toml && exit 0
        printf 'pyproject.toml: no [project] requires-python; declare the project in a PEP 621 [project] table (name, version, requires-python, dependencies)\n'
        exit 1
    when_changed: [pyproject.toml]
""", gap="keys has no presence operation (a required key); forge_toml_get became an awk scan of pyproject.toml")

rule("python/pytest/run", r"""
- run:
    phase: test
    whole: {tool: pytest, op: test}
    files:
      shell: |
        if grep -qi pytest-testmon pyproject.toml uv.lock 2>/dev/null; then {op:pytest/test-changed}; else {op:pytest/test-files} {files}; fi
    files_via: related
    timeout: 300
""", gap="files_via names a data file (related) but not its key (pytest); data/related.yaml's `turn: true` has no spec meaning")

rule("python/sqlalchemy/alembic/migration-lint", """
- run:
    phase: migration
    whole: {extension: squawk-alembic, with: {revisions: heads}}
    files: {extension: squawk-alembic}
    when_changed: ["@alembic-migrations"]
""", gap="squawk-alembic's whole run (the heads' revision files, found with forge_do alembic heads) moves into the extension")

rule("sql/migration-lint", r"""
- run:
    phase: migration
    whole:
      shell: |
        sql=$(printf '%s\n' {role:sql-migrations} | LC_ALL=C sort | tail -n 1)
        [ -z "$sql" ] || {op:squawk/lint} "$sql"
    files: {tool: squawk, op: lint}
    when_changed: ["@sql-migrations"]
""")

for eco, manifest in (("npm", "**/package.json"), ("pypi", "**/pyproject.toml")):
    rule(f"supply-chain/new-{eco}-dep-exists", f"""
- run:
    phase: lint
    whole: {{extension: new-deps, with: {{ecosystem: {eco}}}}}
    when_changed: ["{manifest}"]
""", gap="the cooldown ($FORGE_COOLDOWN_SECONDS, from forge.yaml) has no place in v2: the extension needs it from a setting")

rule("typescript/angular/typecheck", r"""
- run:
    phase: typecheck
    when: {roles: [angular-tsconfig]}
    whole:
      shell: |
        rc=0
        for f in $(printf '%s\n' {role:angular-tsconfig}); do {op:ngc/typecheck} "$f" || rc=1; done
        exit $rc
""", gap="the skip note telling the user to set the angular-tsconfig role is lost (enforcement `when` skips silently)")

rule("typescript/astro/check", """
- run:
    phase: typecheck
    when: {dep: {ecosystem: npm, name: ["@astrojs/check", typescript]}}
    whole: {tool: astro, op: check}
""")

rule("typescript/astro/no-astrojs-tailwind", r"""
- grep:
    pattern: '"@astrojs/tailwind"[[:space:]]*:'
    says: "has @astrojs/tailwind, which supports Tailwind 3 only"
""")


def _no_new_dep(name: str, says: str) -> str:
    return f"""
- keys:
    files: [{{file: "**/package.json"}}]
    assert:
      - key: '{{dependencies,devDependencies,optionalDependencies,peerDependencies}}."{name}"'
        op: no-new-entries
        absent: empty
        says: "{says}"
"""


rule("typescript/mcp/no-new-v1-sdk", _no_new_dep("@modelcontextprotocol/sdk", "{1} adds @modelcontextprotocol/sdk (v1)"),
     gap="review: forge_pkg_deps diff became keys no-new-entries on one dependency key (absent: empty for created package.json)")
rule("typescript/react/no-create-react-app", _no_new_dep("react-scripts", "{1} adds react-scripts (Create React App)"),
     gap="review: as typescript/mcp/no-new-v1-sdk")
# `absent` is an enforcement field, not an assert field: fixed below
for rid in ("typescript/mcp/no-new-v1-sdk", "typescript/react/no-create-react-app"):
    SHELL[rid]["enforce"] = SHELL[rid]["enforce"].replace("        absent: empty\n", "").replace(
        "    files: [{file: \"**/package.json\"}]\n", "    files: [{file: \"**/package.json\"}]\n    absent: empty\n")

rule("typescript/nestjs/same-major", r"""
- keys:
    files: [{file: "**/package.json"}]
    assert:
      - key: '{dependencies,devDependencies,peerDependencies}./^@nestjs\/(common|core|testing|microservices|websockets|platform-[a-z.-]+)$/'
        op: same-major
        says: "{name} is on major {major}, {with} on major {with_major}"
""", gap="review: same-major without `with` (the matched entries compared with one another) is not spelled out in 04.53")

rule("typescript/npm/no-exotic-deps", r"""
- keys:
    files: [{file: "**/package.json"}]
    absent: empty
    assert:
      - key: '{dependencies,devDependencies,optionalDependencies,peerDependencies}.*'
        op: no-new-entries
        values_matching: '^(git\+|git:|github:|gitlab:|bitbucket:|https?://|[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(#.*)?$)'
        says: "{1} {entry} is {value}, not a registry version"
""", gap="review: a changed value (registry -> git URL) must count as a new entry of no-new-entries with values_matching")

rule("typescript/better-auth/schema-check", r"""
- run:
    phase: migration
    when: {roles: [better-auth-config]}
    whole:
      shell: |
        cfg=$(printf '%s\n' {role:better-auth-config} | head -n 1)
        if ! grep -Eq 'better-auth/adapters/drizzle|better-auth/adapters/prisma|@better-auth/drizzle-adapter|@better-auth/prisma-adapter' "$cfg" && [ {fact:db.host} != local ]; then exit 0; fi
        {op:better-auth/schema-check} "$cfg" > {tmp}/better-auth.out 2>&1
        case $? in
          0) ;;
          1) cat {tmp}/better-auth.out; printf 'Add the tables and fields above (generate them with the auth CLI or your ORM, then migrate).\n'; exit 1 ;;
          *) exit 0 ;;
        esac
    timeout: 180
""", gap="three skip notes (no config role, no local database, check could not run) become silent passes; {fact:db.host} is a machine fact read in a shell")

rule("typescript/cloudflare-workers/env-types-generated", r"""
- run:
    phase: codegen
    when: {roles: [wrangler-types]}
    whole:
      shell: |
        rc=0
        for f in $(printf '%s\n' {role:wrangler-types}); do {op:wrangler/codegen-check} "$f" || rc=1; done
        exit $rc
    when_changed: ["@wrangler-config", "@wrangler-types"]
""")

rule("typescript/drizzle/migration-lint", r"""
- run:
    phase: migration
    whole:
      shell: |
        sql=$(printf '%s\n' {role:drizzle-migrations} | grep '\.sql$' | LC_ALL=C sort | tail -n 1)
        [ -z "$sql" ] || {op:squawk/lint} "$sql"
    files:
      shell: |
        roles={role:drizzle-migrations}
        sql=$(for f in {files}; do printf '%s\n' "$roles" | grep -Fqx -- "$f" && printf '%s\n' "$f"; done)
        [ -z "$sql" ] || {op:squawk/lint} $sql
    when_changed: ["**/*.sql"]
""")

rule("typescript/prisma/destructive-migration", """
- run:
    phase: migration
    whole: {extension: prisma-drops}
    files: {extension: prisma-drops}
    when_changed: ["@prisma-migrations"]
""", gap="the v1 shell filtered drops the user accepted by grepping forge.yaml; v2's accept handles approval (07), so prisma-drops reports every drop",
     hint="Drop a column or table only after a deploy in which no code reads it (expand and contract), or ask the user to accept this drop.")

rule("typescript/prisma/migration-present", r"""
- run:
    phase: migration
    when:
      all:
        - content: {files: [prisma.config.ts], pattern: shadowDatabaseUrl}
        - not:
            all:
              - not: {files: ["prisma/migrations/**"]}
              - content: {files: [package.json], pattern: 'prisma[[:space:]]+db[[:space:]]+push'}
    whole:
      shell: |
        {op:prisma/migrations-check}
        case $? in 0) exit 0 ;; 2) exit 1 ;; *) exit 0 ;; esac
    when_changed: [prisma/schema.prisma]
""", gap="'prisma migrate diff could not compare' was a skip note; now a silent pass")

rule("typescript/typecheck", """
- run:
    phase: typecheck
    whole:
      shell: '{op:tsc/typecheck-incremental} {tmp}/tsc.tsbuildinfo'
""", gap="forge_state_file (a build-info file kept across runs in .forge/state/) has no placeholder: {tmp} is per run, so incremental typechecking loses its cache")

rule("typescript/typeorm/migration-present", r"""
- run:
    phase: migration
    when: {roles: [typeorm-datasource]}
    whole:
      shell: |
        ds=$(printf '%s\n' {role:typeorm-datasource} | head -n 1)
        case $ds in
          *.ts|*.mts|*.cts)
            if printf '%s\n' {role:esm-modules} | grep -Fqx -- "$ds"; then {op:typeorm-ts-node-esm/migrations-check} "$ds"
            else {op:typeorm-ts-node-commonjs/migrations-check} "$ds"; fi ;;
          *) {op:typeorm/migrations-check} "$ds" ;;
        esac
    timeout: 180
""", gap="the note asking the user to set the typeorm-datasource role is lost (enforcement `when` skips silently)")

_NUXT_READY = """
        - not:
            all:
              - content: {files: [tsconfig.json], pattern: '\\.nuxt/'}
              - not: {local_file: {file: .nuxt/tsconfig.json}}"""
rule("typescript/vue/typecheck", f"""
- run:
    phase: typecheck
    when:
      all:
        - content: {{files: [tsconfig.json], pattern: '"references"'}}{_NUXT_READY}
    whole: {{tool: vue-tsc, op: typecheck-build}}
- run:
    phase: typecheck
    when:
      all:
        - not: {{content: {{files: [tsconfig.json], pattern: '"references"'}}}}{_NUXT_READY}
    whole: {{tool: vue-tsc, op: typecheck}}
""", gap="'no .nuxt/ (run nuxt prepare)' skip note becomes a run-time local_file condition, skipped silently")

# merged away (code/no-test-edits takes the test-edits function)
for rid in ("typescript/bun/no-test-edits", "typescript/node-test/no-test-edits"):
    SHELL[rid] = {"enforce": "- run: {phase: test, whole: {function: test-edits}}\n", "gap": None, "top": {}}

# extension descriptions that change with the rewrites above
CODE_TOOLS = {("kubernetes", "kube-manifests"): ["kube-linter"], ("openapi", "openapi-specs"): ["redocly", "spectral", "oasdiff"]}
CODE_DESCRIPTIONS = {
    ("kubernetes", "kube-manifests"): "kube-linter's lint (with the checks given) on the Kubernetes manifests of the change's directories, found by their content (apiVersion and kind).",
    ("openapi", "openapi-specs"): "The repository's OpenAPI documents, found by their content: `check: lint` runs redocly lint (redocly.yaml, or no Spectral ruleset) and spectral lint (a .spectral.* ruleset); `check: breaking` runs oasdiff on each against its base.",
}


def apply(new, load, dump, Y, LOG, COUNT, pending) -> None:
    y = YAML()
    y.preserve_quotes = True
    for rid, spec in SHELL.items():
        pid, name = rid.rsplit("/", 1)
        p = new / pid / "rules" / f"{name}.yaml"
        if not p.exists():
            LOG["manual-check"].append({"file": str(p), "what": "shell rewrite target missing"})
            continue
        d = load(p)
        d["enforce"] = y.load(io.StringIO(spec["enforce"]))
        for k, v in spec["top"].items():
            if k not in d:
                d.insert(list(d.keys()).index("enforce"), k, v)
        dump(d, p)
        pending.pop(rid, None)
        COUNT["shell rules rewritten"] += 1
        if spec["gap"]:
            LOG["shell-rewrite"].append({"file": f"packs/{pid}/rules/{name}.yaml", "what": spec["gap"]})
    for (pid, name), desc in CODE_DESCRIPTIONS.items():
        p = new / pid / "pack.yaml"
        d = load(p)
        for e in d.get("code") or []:
            if e["name"] == name:
                e["description"] = desc
                e["tools"] = CODE_TOOLS[(pid, name)]
        dump(d, p)
