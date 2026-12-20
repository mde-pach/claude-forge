import json, re
ROOT="/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui"
INV="/private/tmp/claude-503/s/086674814698/scratchpad/inv"
paths=[l.split("\t")[0].strip() for l in open(f"{INV}/lists/k26.files") if l.strip()]
P="packs/"
def kind_of(p):
    if "/tools/" in p: return "tool"
    if "/rules/" in p: return "rule"
    if "/policies/" in p: return "policy"
    if p.endswith("/ecosystem.yaml"): return "ecosystem"
    if p.endswith("/pack.yaml"): return "pack"
    return "other"
def desc(text):
    m=re.search(r'^description:\s*(.*)$',text,re.M)
    if not m: return ""
    return m.group(1).strip().strip('"').strip("'")
def short(s,n=140):
    s=re.sub(r'\s+',' ',s)
    return s if len(s)<=n else s[:n-1].rsplit(' ',1)[0]+"…"
SUBS=("rules","policies","tools","commands","roles","capabilities","catalogues","data","setups")
def concept(p,text):
    rel=p[len(P):]; parts=rel.split("/")
    pack=[];sub=None;name=None
    for i,x in enumerate(parts):
        if x in SUBS:
            sub=x; name=parts[i+1].rsplit(".",1)[0] if parts[i+1].endswith(".yaml") else parts[i+1]; break
        if x.endswith(".yaml"): break
        pack.append(x)
    pk="/".join(pack)
    d=short(desc(text))
    if sub is None:
        base=parts[-1]
        if base=="pack.yaml": return f"{pk} pack: activation"+(f" — {d}" if d else "")
        if base=="ecosystem.yaml": return f"{pk} ecosystem facts/signals"
    label={"rules":"rule","policies":"policy","tools":"tool","commands":"command model","roles":"role","capabilities":"capability","catalogues":"catalogue","data":"data","setups":"setup"}[sub]
    return f"{pk} {label} {name}"+(f": {d}" if d else "")
def g(*xs): return [P+x for x in xs]
SAME={}; NOTE={}
def grp(note,*xs):
    full=[P+x for x in xs]
    for f in full:
        SAME.setdefault(f,[]); SAME[f]+= [o for o in full if o!=f and o not in SAME[f]]
        if note: NOTE[f]=(NOTE.get(f,"")+"; " if NOTE.get(f) else "")+note
def note(x,n):
    f=P+x; NOTE[f]=(NOTE.get(f,"")+"; " if NOTE.get(f) else "")+n

grp("same quoted-model-id regex pattern and same prose exclusions; prose exclusions also in supply-chain/no-tls-disable and docs role prose","ai-models/rules/model-ids.yaml","ai-models/rules/deprecated-model-ids.yaml","supply-chain/rules/no-tls-disable.yaml")
note("ai-models/data/models.yaml","comment cites §6.2 (stale section reference)")
grp("ARM $schema content pattern and bicep/ARM file globs repeated in parent and child pack","azure/pack.yaml","azure/bicep/pack.yaml")
note("chrome-extension/pack.yaml","manifest file list x3 and MV2 pattern x2 (when + migration.when)")
grp("pulumi import/migration procedure per IaC source","azure/bicep/capabilities/pulumi-import.yaml","cloudformation/capabilities/pulumi-import.yaml","terraform/capabilities/pulumi-migration.yaml")
grp("coverage-gap procedure per language","dart/capabilities/coverage-gaps.yaml","go/capabilities/coverage-gaps.yaml")
grp("same UI-file extension scope, no shared role","code/rules/no-ease-in-ui.yaml","code/rules/no-scale-zero-entrance.yaml","code/rules/no-transition-all.yaml")
grp("env-files negations re-list the env-template globs instead of !@env-template","code/roles/env-files.yaml","code/roles/env-template.yaml")
grp("serena-code role repeats the language/extension list of serena's mcp.languages (comment admits it)","code/roles/serena-code.yaml","code/tools/serena.yaml")
grp("use-serena re-lists read commands (cat/head/tail/sed/bat…) and grep aliases the command models already carry","code/policies/use-serena.yaml","code/commands/cat.yaml","code/commands/sed.yaml","code/commands/bat.yaml","code/commands/grep.yaml","code/commands/rg.yaml")
grp("jscpd's reader when repeats the pack when","code/jscpd/pack.yaml","code/jscpd/tools/jscpd.yaml")
note("code/jscpd/rules/duplicates.yaml","cases repeat the same large fixtures 4x")
note("code/pack.yaml","norms list the test-framework packs twice; other copies in rules no-test-edits/untested-change differ")
grp("test-file definition and test-framework pack list differ per rule","code/rules/no-test-edits.yaml","code/rules/untested-change.yaml","code/roles/test-files.yaml","docs/rules/changed-identifiers.yaml")
note("code/rules/stryker-output-ignored.yaml","shell script with config-file list; when_changed repeats scope")
note("code/tools/ast-grep.yaml","comments cite §16.2, check.sh forge_counts/forge_forbid, post-edit.sh, tests.sh (stale)")
note("code/data/config-formats.yaml","comment cites §6.2 keys (stale)")
grp("identical option lists; podman/docker-compose could alias docker","docker/commands/docker.yaml","docker/commands/podman.yaml","docker/compose/commands/docker-compose.yaml")
grp("compose file list repeated (pack when, migration when, role, rules, other packs' when)","docker/compose/pack.yaml","docker/compose/roles/compose.yaml","docker/compose/rules/no-links.yaml","docker/compose/rules/config-valid.yaml","docker/pack.yaml","grafana/pack.yaml","graphql/apollo-router/pack.yaml","graphql/apollo-mcp-server/pack.yaml")
grp("same unpinned-image regex","docker/compose/rules/pinned-images.yaml","gitlab-ci/rules/pinned-images.yaml")
grp("same '|| true / exit 0' ratchet regex","github-actions/rules/ci-ratchet.yaml","gitlab-ci/rules/ci-ratchet.yaml")
grp(".dockerignore location placeholders and .env-exclusion regex differ across the three","docker/rules/dockerignore.yaml","docker/rules/dockerignore-ratchet.yaml","docker/setups/dockerignore/setup.yaml")
grp("hadolint rule template: run whole/files hadolint, when_changed = scope, fixtures add .dockerignore","docker/rules/copy-not-add.yaml","docker/rules/exec-form.yaml","docker/rules/hadolint-correctness.yaml","docker/rules/image-size.yaml","docker/rules/pin-base-image.yaml","docker/rules/pipefail.yaml","docker/rules/workdir.yaml")
grp("ports/secrets lists repeated between compose norms and rules","docker/compose/rules/datastore-loopback.yaml","docker/compose/rules/no-inline-secrets.yaml")
grp("host-mount regexes repeated","docker/compose/rules/no-host-root-mounts.yaml","safety/policies/docker-privileged.yaml")
grp("compose-services data merged by key from two packs (by design); comments stale (§6.4, forge_testcontainers_advice)","docker/compose/data/compose-services.yaml","testcontainers/data/compose-services.yaml")
grp("testcontainers setup per language","docker/compose/setups/python-testcontainers/setup.yaml","docker/compose/setups/typescript-testcontainers/setup.yaml")
note("docker/data/docker.yaml","comment names forge_docker_nonroot §6.4 and .forge/builtins/docker.yaml (stale)")
note("docs/data/docs-mentions.yaml","comment names forge_docs_mentions and .forge/builtins (stale)")
grp("docs/README file sets differ between pack when, docs role and prose role","docs/pack.yaml","docs/roles/docs.yaml","docs/roles/prose.yaml")
grp("hook-managers data merged by key (by design); comment cites §10.3 .forge/builtins","git/data/hook-managers.yaml","pre-commit/data/hook-managers.yaml")
note("git/commands/git.yaml","checkout and restore share one option list including checkout-only -b/-B/--orphan")
note("git/rules/large-files.yaml","1 MiB literal plus an inline 1 MiB fixture line")
note("git/tools/editorconfig-checker.yaml","comment names RELEASE_BINARIES/forge_do (stale)")
grp("workflow file globs repeated, sets differ per rule (root action.yml, .github/actions/**)","github-actions/pack.yaml","github-actions/rules/actionlint.yaml","github-actions/rules/ai-action-dangerous-sandbox.yaml","github-actions/rules/ai-action-wildcard-users.yaml","github-actions/rules/no-removed-jobs.yaml","github-actions/rules/no-retired-artifact-actions.yaml","github-actions/rules/node24-actions.yaml","github-actions/rules/zizmor.yaml","github-actions/rules/zizmor-advice.yaml","github-actions/rules/ci-ratchet.yaml")
grp("same gitlab-ci scope list repeated, no role; reserved top-level key lists differ","gitlab-ci/rules/global-keywords-in-default.yaml","gitlab-ci/rules/kubernetes-dashboard-keywords.yaml","gitlab-ci/rules/no-debug-trace.yaml","gitlab-ci/rules/pages-publish-keyword.yaml","gitlab-ci/rules/pinned-includes.yaml","gitlab-ci/rules/rules-not-only-except.yaml","gitlab-ci/rules/ci-ratchet.yaml","gitlab-ci/rules/pinned-images.yaml")
note("json/tools/check-jsonschema.yaml","parse and schema readers have identical lines")
grp("**/Chart.yaml repeated in pack when, role, provision expose, rule scope, kubernetes pack","kubernetes/helm/pack.yaml","kubernetes/helm/roles/helm-charts.yaml","kubernetes/helm/rules/chart-api-v2.yaml","kubernetes/helm/tools/helm.yaml","kubernetes/pack.yaml")
note("kubernetes/rules/removed-apis.yaml","~20 copies of the same kind-match block; a table in rule YAML")
grp("!**/templates/** instead of !@helm-templates","kubernetes/rules/no-plain-secret.yaml","kubernetes/rules/removed-apis.yaml","yaml/rules/valid.yaml")
grp("kustomize build op with kubectl substitute; no rule or code runs it","kubernetes/kustomize/tools/kustomize.yaml","kubernetes/tools/kubectl.yaml")
note("kubernetes/tools/kubeconform.yaml","comment names RELEASE_BINARIES/forge_helm (stale)")
note("kubernetes/tools/kube-linter.yaml","comment names RELEASE_BINARIES (stale)")
grp("linter config file sets differ (pack when, ratchet, tool expose, extension constants)","openapi/pack.yaml","openapi/rules/config-ratchet.yaml","openapi/tools/redocly.yaml","openapi/tools/spectral.yaml")
note("openapi/tools/oasdiff.yaml","comment names RELEASE_BINARIES (stale)")
grp("value-option lists of other CLIs mixed into one copied list","safety/commands/gcloud.yaml","safety/commands/doctl.yaml","azure/commands/az.yaml")
grp("lock file names listed 7x in a regex and 19x in a list; role lockfiles has 6","safety/policies/lockfile-bash-write.yaml","safety/policies/lockfile-hand-edit.yaml","code/roles/lockfiles.yaml","supply-chain/rules/vuln-audit.yaml")
grp("which .env files are secret differs between Read-tool permission, bash regex and role","safety/policies/secret-read-bash.yaml","safety/policies/secret-files.yaml","code/roles/env-files.yaml")
note("safety/policies/docker-privileged.yaml","flags_any/value_flags blocks repeated for run and container run")
note("safety/policies/git-discard.yaml","4 command matchers repeated in deny and ask guards")
note("safety/policies/git-no-verify.yaml","env list repeated twice")
grp("destructive IaC commands ask","safety/policies/terraform-destroy.yaml","safety/policies/pulumi-destructive.yaml","safety/policies/cdk-destructive.yaml")
note("secrets/data/gitleaks.yaml","comment cites packs/secrets/adapters/gitleaks.yaml, §6.4/§16.5, .forge/builtins (stale)")
note("secrets/tools/gitleaks.yaml","comment cites RELEASE_BINARIES and forge_do (stale)")
grp("credential file list repeated (role, norm, rule description); norm list is shorter","secrets/roles/credential-files.yaml","secrets/pack.yaml","secrets/rules/no-credential-files.yaml")
grp("'never committed' files: forbidden mechanism vs shell git ls-files","secrets/rules/env-not-committed.yaml","secrets/rules/no-credential-files.yaml","terraform/rules/state-not-committed.yaml","git/rules/no-build-artifacts.yaml")
grp("shopify theme files repeated in parent pack when","shopify/pack.yaml","shopify/theme/pack.yaml")
note("sql/data/squawk.yaml","comment cites packs/sql/adapters/squawk.yaml and .forge/builtins (stale); also read by python/alembic squawk-alembic code")
note("sql/ecosystem.yaml","DATABASE_URL line prefix regex repeated in 6 .env signals")
grp("'lint only the newest migration' as a shell one-liner per pack","sql/rules/migration-lint.yaml","typescript/prisma/rules/migration-lint.yaml","typescript/drizzle/rules/migration-lint.yaml")
note("sql/tools/sqlfluff.yaml","comment cites forge_do (stale); 3.0.0..3.0.1 range has a null op (cannot lint)")
note("sql/tools/squawk.yaml","comment cites forge_do (stale)")
grp("supabase auth-helpers list repeated in pack when and migration when","supabase/pack.yaml")
note("supply-chain/data/new-deps.yaml","env FORGE_REGISTRY_* exists for 'the tests'; comment names forge_new_deps (stale)")
grp("new-deps rule per ecosystem; same cooldown literal 259200","supply-chain/rules/new-npm-dep-exists.yaml","supply-chain/rules/new-pypi-dep-exists.yaml")
grp("policy (command) and rule (files) twins with different coverage","supply-chain/policies/no-tls-disable-command.yaml","supply-chain/rules/no-tls-disable.yaml")
grp("policy (command) and rule (files) twins with different coverage (env var not in policy)","supply-chain/policies/no-dependency-confusion-command.yaml","supply-chain/rules/no-dependency-confusion.yaml")
note("supply-chain/policies/insecure-download.yaml","curl value_flags list inlined in the policy, not a curl command model")
note("supply-chain/rules/audit-ignore-ratchet.yaml","all cases use osv-scanner.toml even for CI/Makefile content")
note("supply-chain/rules/no-dependency-confusion.yaml","all cases use requirementsexample.txt even for Dockerfile/pyproject content")
note("supply-chain/tools/osv-scanner.yaml","comment cites RELEASE_BINARIES (stale)")
grp("same tf/tofu scope repeated in 11 rules; no role","terraform/rules/ephemeral-secret.yaml","terraform/rules/fmt.yaml","terraform/rules/iam-no-wildcard-resource.yaml","terraform/rules/misconfig.yaml","terraform/rules/no-dynamodb-lock.yaml","terraform/rules/no-literal-state-passphrase.yaml","terraform/rules/no-new-suppressions.yaml","terraform/rules/no-unprotect.yaml","terraform/rules/protection-ratchet.yaml","terraform/rules/tflint.yaml","terraform/rules/validate.yaml")
grp("terraform and tofu tool files: same usage/errors/validate reader; format-files differs","terraform/tools/terraform.yaml","terraform/tools/tofu.yaml")
grp("ruleset tool files differ only by provider; ruleset names also in data rulesets and pack code.tools","terraform/tools/tflint-ruleset-aws.yaml","terraform/tools/tflint-ruleset-azurerm.yaml","terraform/tools/tflint-ruleset-google.yaml","terraform/data/tflint.yaml","terraform/pack.yaml")
note("terraform/tools/tflint.yaml","comment cites RELEASE_BINARIES and forge_tflint (stale)")
note("terraform/tools/trivy.yaml","comment cites RELEASE_BINARIES (stale)")
note("terraform/pack.yaml","norms restate rules no-new-suppressions/no-unprotect/state-not-committed")
grp("pinned validator rule: one whole run of a pinned tool over the scope","toml/rules/valid.yaml","yaml/rules/valid.yaml","json/rules/valid.yaml")
note("toolchain/rules/pinned-versions.yaml","scope has mise.*.toml, pack when does not")
note("testcontainers/policies/sandbox-docker.yaml","{docker-socket} value comes from forge-ecosystems docker code")
grp("pinned PyPI tool with uvx package provision","toml/tools/taplo.yaml","yaml/tools/yamllint.yaml","sql/tools/squawk.yaml")

out=[]
for p in paths:
    try: text=open(f"{ROOT}/{p}",encoding="utf-8",errors="replace").read()
    except Exception as e: text=""
    out.append({"file":p,"kind":kind_of(p),"concept":concept(p,text),"family":"pack-data","same_as":SAME.get(p,[]),"note":NOTE.get(p,"")})
with open(f"{INV}/p1/k26.jsonl","w") as fh:
    for o in out: fh.write(json.dumps(o,ensure_ascii=False)+"\n")
bad=[k for k in list(SAME)+list(NOTE) if k not in paths and not k.startswith("packs/typescript")]
print(len(out), "unknown keys:", bad)
