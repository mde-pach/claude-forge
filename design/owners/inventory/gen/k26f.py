import json, sys
ROOT="/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui"
INV="/private/tmp/claude-503/s/086674814698/scratchpad/inv"
P="packs/"
MISS=[]
def L(path, sub=None, nth=1):
    p=path if path.startswith(("packs/","crates/","spec/")) else P+path
    if sub is None: return p+":1"
    try: lines=open(f"{ROOT}/{p}",encoding="utf-8",errors="replace").read().split("\n")
    except Exception: MISS.append((p,sub)); return p+":1"
    c=0
    for i,l in enumerate(lines,1):
        if sub in l:
            c+=1
            if c==nth: return f"{p}:{i}"
    MISS.append((p,sub)); return p+":1"
F=[]
def f(code,concept,at,others,what,evidence,severity,inp):
    F.append({"code":code,"family":"pack-data","concept":concept,"at":at,"others":others,"what":what,"evidence":evidence,"severity":severity,"input":inp})

# ---- ai-models
f("PACKDUP","quoted model-id match",L("ai-models/rules/model-ids.yaml","{key}"),[L("ai-models/rules/deprecated-model-ids.yaml","{key}")],
  "The pattern that matches a quoted model id, with an optional provider prefix, is written 6 times across the two rules. It is not a shared template.",
  "'[\"''`]((anthropic|openai)[:/])?{key}[\"''`]' repeated per table entry", "smell",
  "Adding a provider prefix (e.g. bedrock/) means editing all 6 copies. A missed copy makes one table miss ids written with that prefix.")
f("PACKDUP","prose files are not code (role prose)",L("ai-models/rules/model-ids.yaml","!**/*.{md"),[L("ai-models/rules/deprecated-model-ids.yaml","!**/*.{md"),L("supply-chain/rules/no-tls-disable.yaml","!**/*.{md"),L("docs/roles/prose.yaml")],
  "Three grep rules spell out the prose exclusion list (md/mdx/rst/adoc, README*, CHANGELOG*, docs/**, doc/**) by hand. The docs pack's role prose has the mark prose, which already keeps grep targets off those files.",
  "scope: {files: [\"**\", \"!**/*.{md,mdx,rst,adoc}\", \"!**/README*\", \"!**/CHANGELOG*\", \"!**/docs/**\", \"!**/doc/**\"]}", "drift",
  "A project's guides/ folder that the prose role covers through config is still scanned by these three rules. Their hand-written list and the role have drifted apart.")
# ---- code
f("PACKDRIFT","test-framework packs",L("code/pack.yaml","python/pytest"),[L("code/pack.yaml","python/pytest",2),L("code/rules/no-test-edits.yaml","node-test"),L("code/rules/untested-change.yaml","node-test")],
  "'The test-framework packs' is listed 3 ways. code/pack.yaml norms list pytest, vitest, playwright, bun, jest, twice. no-test-edits adds typescript/node-test. untested-change names pytest, jest, node-test, vitest and leaves out bun and playwright.",
  "norms: [python/pytest, typescript/vitest, typescript/playwright, typescript/bun, typescript/jest] vs untested-change: [python/pytest, typescript/jest, typescript/node-test, typescript/vitest]", "drift",
  "A bun-test project changes src/x.ts with no test change: untested-change is not active (no listed pack), while the norm tells the agent tests are expected.")
f("PACKDRIFT","what a test file is",L("code/roles/test-files.yaml"),[L("code/rules/no-test-edits.yaml","scope"),L("code/rules/untested-change.yaml","scope"),L("docs/rules/changed-identifiers.yaml","scope")],
  "Test files are defined 4 times with different globs: role test-files (tests/**), the no-test-edits scope, the untested-change needs/exclusions and the changed-identifiers exclusions. Also untested-change leaves out migrations, *.d.ts and *.config.*, while changed-identifiers keeps them and adds .pyi.",
  "code/roles/test-files.yaml files vs per-rule literal lists", "drift",
  "src/__tests__/a.test.ts is a test for untested-change, yet it is outside role test-files (tests/**). A rule using @test-files treats it as source.")
f("PACKDUP","UI source files",L("code/rules/no-ease-in-ui.yaml","scope"),[L("code/rules/no-scale-zero-entrance.yaml","scope"),L("code/rules/no-transition-all.yaml","scope")],
  "Three rules carry the same UI-extension scope literally. No role names it.","identical scope lists","smell",
  "Adding .svelte to one rule leaves the other two blind to Svelte files.")
f("PACKDUP","dotenv templates",L("code/roles/env-files.yaml","!"),[L("code/roles/env-template.yaml"),L("docker/setups/dockerignore/setup.yaml",".env"),L("neon/pack.yaml",".env.example")],
  "env-files negates each template name by hand instead of !@env-template. The dockerignore setup keeps 4 template negations against the role's 8, and neon uses [.env.example, .env.sample, .env.template].",
  "env-files: \"!**/.env.example\", \"!**/.env.sample\", … (same names as env-template)", "drift",
  "Adding .env.defaults to env-template still leaves it in env-files, so env-not-committed forbids the template it allows.")
f("PACKDUP","Serena's languages",L("code/roles/serena-code.yaml"),[L("code/tools/serena.yaml","serena-code")],
  "serena-code holds 11 entries that repeat the same capture regex and differ only by language. Its extension list restates serena's mcp.languages, as the tool file's comment admits. It also depends on a template header string ('# Written by the project's tooling').",
  "serena.yaml comment: 'the role serena-code lists the same files'", "drift",
  "Adding a language to serena.yaml mcp.languages without editing serena-code: use-serena does not steer grep on that language's files to Serena.")
f("PACKDRIFT","grep-like and read commands",L("code/policies/use-serena.yaml","ugrep"),[L("code/commands/grep.yaml"),L("code/commands/rg.yaml"),L("code/commands/cat.yaml")],
  "use-serena lists [grep, egrep, fgrep, ugrep] twice and the read commands (cat, head, tail, sed, less, more, nl, bat) by hand. The command models already declare these (grep aliases egrep/fgrep, cat/sed/bat do: read). ugrep and ag have no model, and rg has a model but is not in the policy's grep list.",
  "command: {name: [grep, egrep, fgrep, ugrep], flags_any: [-r, -R, --recursive, --dereference-recursive]}", "drift",
  "`rg foo src/` on a Serena project is not steered to Serena, while `grep -r foo src/` is.")
f("PACKDUP","jscpd activation",L("code/jscpd/tools/jscpd.yaml","when"),[L("code/jscpd/pack.yaml","when")],
  "jscpd's reader `when` repeats the pack's `when` condition, and the duplicates cases repeat the same large fixtures 4 times.","read.duplicates-json.when == pack when","smell",
  "A change to the jscpd config names in one place leaves the reader and the pack active on different projects.")
f("ENGINE","config file must be git-ignored",L("code/rules/stryker-output-ignored.yaml","shell"),[],
  "Whether Stryker's output directory is git-ignored is checked by a shell script holding the list of config files, and when_changed repeats the scope. The engine already has forbidden-files and git-ignore mechanisms (secrets/env-not-committed uses files.forbidden with at/depends_on).",
  "run: whole: shell: … stryker.conf.* …","smell","A config the scope matches (stryker.config.*), but whose name is not one of the script's 8, is never checked, e.g. stryker.config.mts.")
# ---- docker
f("PACKDUP","docker-like CLI options",L("docker/commands/docker.yaml"),[L("docker/commands/podman.yaml"),L("docker/compose/commands/docker-compose.yaml")],
  "docker, podman and docker-compose command models carry the same option list. podman could alias docker. The list mixes compose-only flags in and lacks docker's global -c/--context value option.",
  "identical options.value lists in the three files","defect",
  "`docker -c prod volume rm data`: -c is not a value option, so `prod` is read as the subcommand and the docker-volumes policy does not ask.")
f("PACKDUP","compose files",L("docker/compose/roles/compose.yaml"),[L("docker/compose/pack.yaml","compose.yaml"),L("docker/pack.yaml","compose"),L("docker/compose/rules/no-links.yaml","compose"),L("docker/compose/rules/config-valid.yaml","ls "),L("grafana/pack.yaml","compose"),L("graphql/apollo-router/pack.yaml","compose"),L("graphql/apollo-mcp-server/pack.yaml","compose"),L("docker/compose/data/compose-services.yaml","compose")],
  "The compose file names (compose.yaml/yml, docker-compose.yaml/yml) are listed 9+ times: pack when and migration when, role compose, no-links scope (literal, not @compose), config-valid's shell `ls …`, the compose-services data and other packs' when.",
  "no-links scope literal list; config-valid shell: ls compose.yaml compose.yml docker-compose.yaml docker-compose.yml","drift",
  "A project whose stack is compose.override.yaml only or docker-compose.prod.yml: role compose may cover it, but no-links and config-valid do not.")
f("ENGINE","compose config validity",L("docker/compose/rules/config-valid.yaml","shell"),[],
  "config-valid decides in shell which compose file exists and runs `docker compose config`. File choice is a role/tool `files` concern the engine owns.",
  "shell: ls compose.yaml compose.yml docker-compose.yaml docker-compose.yml …","smell","A repo with two compose files at different depths: only the root one is validated.")
f("PACKDUP","norm restates rule",L("docker/compose/pack.yaml","5432"),[L("docker/compose/rules/datastore-loopback.yaml","5432"),L("docker/pack.yaml","norms"),L("terraform/pack.yaml","norms")],
  "Pack norms restate the exact lists their rules enforce (compose datastore ports and inline secrets, docker locked-install and secret ARG/ENV, terraform suppressions, unprotect and state files). Each list lives in the norm text, the rule description and the regex.",
  "port list 5432, 3306, … in norm, description and pattern","smell",
  "Adding 9042 (Cassandra) to datastore-loopback's regex leaves the norm and description telling the agent the old list.")
f("PACKDUP","unpinned image reference",L("docker/compose/rules/pinned-images.yaml",":latest"),[L("gitlab-ci/rules/pinned-images.yaml",":latest")],
  "The same unpinned-image regex sits in the compose and gitlab-ci rules, with no shared definition.","identical pattern strings","smell","A fix for registry ports (host:5000/img) applied to one rule only.")
f("PACKDUP","CI step forced to pass",L("github-actions/rules/ci-ratchet.yaml","true"),[L("gitlab-ci/rules/ci-ratchet.yaml","true")],
  "The same `|| true / exit 0 / :` ratchet regex sits in both CI packs.","identical pattern","smell","Adding `|| echo` to one pack only.")
f("PACKDRIFT",".env excluded from the Docker build context",L("docker/rules/dockerignore.yaml","first"),[L("docker/rules/dockerignore-ratchet.yaml","env"),L("docker/setups/dockerignore/setup.yaml","unless")],
  "The three .dockerignore items disagree. The companion path is `{file}.dockerignore`/`{dir}/.dockerignore` in the rule and `{path}.dockerignore`/`{dir}.dockerignore` in the setup. The .env-exclusion regexes differ too: the rule has no leading `/`, the ratchet has `^\\s*/?(\\*\\*/)?(\\.env…)`, and the setup's `unless` is `(?m)^[ \\t]*(?:[^#\\s][^\\n]*)?\\.env`. The credential list is repeated in the ratchet and the setup.",
  "rule first: [\"{file}.dockerignore\",\"{dir}/.dockerignore\",\".dockerignore\"] vs setup file: [\"{path}.dockerignore\",\"{dir}.dockerignore\",.dockerignore]","defect",
  "A .dockerignore holding only `!.env.example`: the setup's unless matches, so it adds nothing, while docker/dockerignore keeps reporting. One holding `/.env`: the ratchet counts it but the rule still reports it missing.")
f("PACKDUP","hadolint rule template",L("docker/rules/copy-not-add.yaml","hadolint"),[L("docker/rules/exec-form.yaml","hadolint"),L("docker/rules/hadolint-correctness.yaml","hadolint"),L("docker/rules/image-size.yaml","hadolint"),L("docker/rules/pin-base-image.yaml","hadolint"),L("docker/rules/pipefail.yaml","hadolint"),L("docker/rules/workdir.yaml","hadolint")],
  "7 rules repeat the same run block (whole/files hadolint lint), with when_changed equal to the scope. Their fixtures all add a .dockerignore so the dockerignore rule stays quiet.","run: {phase: lint, whole: {tool: hadolint …}, files: …, when_changed: [@dockerfile]}","smell",
  "Changing hadolint's op name means 7 edits.")
f("DOC","stale references in pack comments",L("docker/data/docker.yaml","builtins"),[L("docs/data/docs-mentions.yaml","builtins"),L("git/data/hook-managers.yaml","§10.3"),L("secrets/data/gitleaks.yaml","adapters"),L("sql/data/squawk.yaml","adapters"),L("terraform/data/tflint.yaml","builtins"),L("supply-chain/data/new-deps.yaml","forge_new_deps"),L("testcontainers/data/compose-services.yaml","§6.4"),L("docker/compose/data/compose-services.yaml","§"),L("ai-models/data/models.yaml","§"),L("code/data/config-formats.yaml","§")],
  "Data-file comments name gone things: .forge/builtins/<x>.yaml (the spec says .forge/data/), packs/*/adapters/*.yaml (now tools/), forge_<name> shell helpers (now extensions docker-nonroot, docs-mentions, tflint, new-deps) and old § section numbers.",
  "'A project's .forge/builtins/tflint.yaml replaces a key' / 'packs/secrets/adapters/gitleaks.yaml'","drift",
  "A reader who follows the comment writes .forge/builtins/gitleaks.yaml, which nothing reads.")
f("DOC","stale references in tool comments",L("secrets/tools/gitleaks.yaml","RELEASE_BINARIES"),[L("supply-chain/tools/osv-scanner.yaml","RELEASE_BINARIES"),L("terraform/tools/tflint.yaml","RELEASE_BINARIES"),L("terraform/tools/trivy.yaml","RELEASE_BINARIES"),L("git/tools/editorconfig-checker.yaml","RELEASE_BINARIES"),L("kubernetes/tools/kubeconform.yaml","forge_helm"),L("kubernetes/tools/kube-linter.yaml","RELEASE_BINARIES"),L("openapi/tools/oasdiff.yaml","RELEASE_BINARIES"),L("sql/tools/sqlfluff.yaml","forge_do"),L("sql/tools/squawk.yaml","forge_do"),L("toml/tools/taplo.yaml","forge_do"),L("yaml/tools/yamllint.yaml","forge_do"),L("code/tools/ast-grep.yaml","check.sh"),L("code/jscpd/tools/jscpd.yaml","§")],
  "Tool-file headers describe the shell-era runner (RELEASE_BINARIES, forge_do, forge_helm, check.sh, post-edit.sh) and § numbers. Today every run goes through the one runner and provision lives in the tool file.",
  "'the pin (RELEASE_BINARIES.gitleaks)… The secrets/gitleaks rule calls `forge_do gitleaks scan`'","drift","Read-only: misleads a maintainer about where pins and argv live.")
f("DOC","substitutes vs pick",L("terraform/tools/terraform.yaml","pick"),[L("terraform/tools/tofu.yaml","pick"),L("kubernetes/kustomize/tools/kustomize.yaml","adapter"),L("kubernetes/tools/kubectl.yaml","kustomize")],
  "Comments describe a `pick` selector and adapters, but the files use `substitutes` (when / when_unavailable).","'`pick` picks `tofu`…' vs substitutes: - {tool: tofu, when: …}","drift","Read-only.")
# ---- docs / git
f("PACKDRIFT","documentation files",L("docs/pack.yaml","README"),[L("docs/roles/docs.yaml","README"),L("docs/roles/prose.yaml","README")],
  "The docs pack's when, role docs and role prose each name READMEs differently ('README*' at the root, '**/README*', packages/*/README*).","when: README* vs docs: **/README* …","drift",
  "A repo whose only docs are packages/api/README.md: role docs holds it but the pack is not active, so docs-mentions never runs.")
f("PACKDRIFT","git restore options",L("git/commands/git.yaml","restore"),[L("git/commands/git.yaml","checkout")],
  "checkout and restore copy one value-option list, which gives restore checkout's -b/-B/--orphan. Only restore declares files_from: [--pathspec-from-file], though checkout takes it too.","git.yaml lines 10 and 14 identical; files_from only under restore","drift",
  "`git checkout --pathspec-from-file=paths.txt` discards the listed files, but the model does not read the file list for checkout, so the git-discard guard sees no paths.")
f("PACKDUP","1 MiB limit and fixture",L("git/rules/large-files.yaml","assets/big.bin"),[],
  "large-files states its 1 MiB limit as a literal, and its match case inlines a 1,048,612-character string as the fixture. The test format has no way to generate a sized file.",
  "line 13: assets/big.bin: \"xxxx… (1 MiB)\"","smell","Changing the threshold means rewriting a 1 MiB YAML line, and diffs of the file are unreadable.")
# ---- github-actions / gitlab
f("PACKDRIFT","workflow and action files",L("github-actions/rules/node24-actions.yaml","scope"),[L("github-actions/rules/zizmor.yaml","action.yml"),L("github-actions/rules/actionlint.yaml","scope"),L("github-actions/rules/ci-ratchet.yaml","scope"),L("github-actions/rules/no-removed-jobs.yaml","scope"),L("github-actions/pack.yaml","when"),L("terraform/rules/no-cancel-in-progress-apply.yaml","scope"),L("supply-chain/rules/audit-ignore-ratchet.yaml","workflows")],
  "No role names the workflow and action files. Each rule lists its own set: zizmor adds root action.yml, ai-action/node24/no-retired add .github/actions/**, and ci-ratchet/actionlint/no-removed-jobs keep workflows only. Some use .github/workflows/** and some *.yml/*.yaml.",
  "different scope lists per rule","drift","A root action.yml with `uses: actions/checkout@v4`: zizmor scans it, node24-actions does not.")
f("PACKDUP","GitLab CI files",L("gitlab-ci/rules/rules-not-only-except.yaml","scope"),[L("gitlab-ci/rules/global-keywords-in-default.yaml","scope"),L("gitlab-ci/rules/pages-publish-keyword.yaml","scope"),L("gitlab-ci/rules/no-debug-trace.yaml","scope"),L("gitlab-ci/rules/pinned-includes.yaml","scope"),L("gitlab-ci/rules/pinned-images.yaml","scope"),L("gitlab-ci/rules/ci-ratchet.yaml","scope"),L("gitlab-ci/rules/kubernetes-dashboard-keywords.yaml","scope")],
  "8 rules repeat the GitLab CI scope with no role. The reserved top-level keys that tell a job from a keyword differ: pages-publish-keyword includes `spec`, rules-not-only-except does not.",
  "pages-publish-keyword reserved list has spec; rules-not-only-except's has not","drift",
  "A .gitlab-ci.yml with a `spec:` header block holding only/except-like keys is read as a job by rules-not-only-except.")
f("PACKDUP","YAML ast-grep idioms",L("docker/compose/rules/no-links.yaml","block_mapping"),[L("gitlab-ci/rules/global-keywords-in-default.yaml","block_mapping"),L("kubernetes/kustomize/rules/no-deprecated-fields.yaml","block_mapping"),L("kubernetes/rules/no-plain-secret.yaml","kind")],
  "YAML ast-grep rules copy three idioms: the quoted-key regex `^[\"']?(key)[\"']?$`, the any-of string_scalar/double_quote_scalar/single_quote_scalar block, and the 3-level top-level `inside` chain. No utility rule or shorthand exists.",
  "inside: {kind: block_mapping, inside: {kind: block_node, inside: {kind: document}}}","smell","A tree-sitter-yaml node rename means editing every copy.")
f("PACKDUP","parse/schema reader lines",L("json/tools/check-jsonschema.yaml","lines"),[L("json/tools/check-jsonschema.yaml","lines",2)],
  "check-jsonschema's parse and schema readers declare identical `lines` patterns.","two identical lines blocks","smell","Fixing one pattern for a new check-jsonschema output format leaves the other broken.")
# ---- helm / kubernetes
f("PACKDUP","Helm chart files",L("kubernetes/helm/roles/helm-charts.yaml","Chart.yaml"),[L("kubernetes/helm/pack.yaml","Chart.yaml"),L("kubernetes/helm/tools/helm.yaml","Chart.yaml"),L("kubernetes/helm/rules/chart-api-v2.yaml","Chart.yaml"),L("kubernetes/pack.yaml","Chart.yaml")],
  "**/Chart.yaml is repeated in the pack when, role helm-charts, provision expose, the chart-api-v2 scope and the kubernetes pack when, instead of @helm-charts. The helm migration's CI/script file lists repeat compose-plugin-command's scope, and the second list lacks **/*.mk.","literal **/Chart.yaml in 5 files","drift","Read-only drift risk.")
f("PACKDRIFT","Helm templates are not YAML",L("kubernetes/rules/no-plain-secret.yaml","templates"),[L("kubernetes/rules/removed-apis.yaml","templates"),L("yaml/rules/valid.yaml","templates"),L("kubernetes/helm/roles/helm-templates.yaml")],
  "Three rules exclude `!**/templates/**` instead of `!@helm-templates`. They then skip every templates/ dir, Helm or not, and miss templates in a chart that configures another dir.",
  "scope: [\"**/*.yaml\", \"**/*.yml\", \"!**/templates/**\"]","defect",
  "A non-Helm repo with infra/templates/config.yaml holding a duplicate key: yaml/valid never checks it.")
f("ENGINE","removed Kubernetes APIs table",L("kubernetes/rules/removed-apis.yaml","apiVersion"),[],
  "removed-apis holds about 20 copies of the same ast-grep kind-match block, one per removed apiVersion/kind pair. It is a data table encoded as rule logic. A `data/` table read by one matcher, or pluto/kubent, would own it.",
  "repeated `- all: [has apiVersion …, has kind …]` blocks","smell","Adding the 1.32 removals means copy-editing more blocks, so one wrong kind is easy to miss.")
f("DEAD","kustomize build op",L("kubernetes/kustomize/tools/kustomize.yaml","build"),[L("kubernetes/tools/kubectl.yaml","\"build\"")],
  "The kustomize tool file (with kubectl as when_unavailable substitute) defines a `build` operation that no rule, extension or capability runs. The file says so itself ('No check runs it today'). kubectl.yaml exists only to back it.",
  "grep for tool: kustomize / kubectl or {op:kustomize/…} in packs/ and crates/: none","smell","Nothing. Two tool files with version ranges to maintain for zero runs.")
# ---- openapi
f("PACKDRIFT","OpenAPI linter config files",L("openapi/rules/config-ratchet.yaml","scope"),[L("openapi/pack.yaml","spectral"),L("openapi/tools/redocly.yaml","expose"),L("openapi/tools/spectral.yaml","expose"),"crates/forge-extensions/src/openapi/specs.rs:28","crates/forge-extensions/src/openapi/specs.rs:29"],
  "Linter config names differ in 5 places. The pack when has .spectral.json and redocly.yaml. config-ratchet has .redocly.yaml but no .spectral.json. redocly expose has redocly.yaml only, and spectral expose adds .spectral.js. The openapi extension hard-codes REDOCLY_CONFIG = redocly.yaml and SPECTRAL_RULESETS = [.spectral.yaml, .yml, .json].",
  "specs.rs: const SPECTRAL_RULESETS: [&str; 3] = [\".spectral.yaml\", \".spectral.yml\", \".spectral.json\"]","defect",
  "Loosening rules in .spectral.json is not ratcheted. A .spectral.js ruleset exposes spectral but the extension lints with Redocly.")
# ---- safety
f("PACKDUP","cloud CLI value options",L("safety/commands/gcloud.yaml"),[L("safety/commands/doctl.yaml"),L("azure/commands/az.yaml")],
  "gcloud, doctl and az command models share one 14-item value-option list that mixes flags of all three CLIs (--subscription/-g/--resource-group are az's, --context/-t/--access-token doctl's, --project/--zone/--configuration gcloud's).","value: [--project, --zone, --region, --account, --configuration, -o, --output, --subscription, -g, --resource-group, --context, -t, --access-token, --format] in all three","drift",
  "A value option added for one CLI (e.g. az --query) has to be copied to three files. A flag that is boolean in one CLI but listed as a value for another swallows the next word as its value.")
f("PACKDRIFT","lock files",L("safety/policies/lockfile-hand-edit.yaml","package-lock.json"),[L("safety/policies/lockfile-bash-write.yaml","lock"),L("code/roles/lockfiles.yaml"),L("supply-chain/rules/vuln-audit.yaml","scope"),L("supply-chain/pack.yaml","Cargo.lock")],
  "Lock file names are listed 4 ways. lockfile-bash-write repeats a regex 7 times. lockfile-hand-edit lists 19 names. Role lockfiles has 6. vuln-audit's scope has its own 11. There is no single lockfiles role carrying them all.",
  "lockfiles role: 6 entries vs lockfile-hand-edit 19","drift",
  "A rule using @lockfiles (e.g. generated/vendored exclusions) still treats Pipfile.lock or pdm.lock as source.")
f("PACKDRIFT","secret dotenv files",L("safety/policies/secret-read-bash.yaml","env"),[L("safety/policies/secret-files.yaml","env"),L("code/roles/env-files.yaml")],
  "Which .env files are secret is decided 3 ways: the Bash regex in secret-read-bash, the Read-tool permission globs in secret-files, and role env-files.","different literal sets","defect",
  "The agent reads .env.staging with the Read tool and secret-files does not deny it, while `cat .env.staging` is denied.")
f("PACKDUP","guard blocks repeated",L("safety/policies/docker-privileged.yaml","container"),[L("safety/policies/git-discard.yaml","decision"),L("safety/policies/git-no-verify.yaml","env")],
  "docker-privileged repeats its flags_any/value_flags block for `run` and `container run`. git-discard repeats 4 command matchers in deny and in ask, and git-no-verify repeats its env list.","duplicated matcher blocks","smell",
  "Adding --cap-add=ALL to one docker-privileged block misses `docker container run --cap-add=ALL`.")
# ---- secrets / terraform
f("PACKDRIFT","credential files",L("secrets/roles/credential-files.yaml"),[L("secrets/pack.yaml","p12"),L("secrets/rules/no-credential-files.yaml","description")],
  "The norm lists the credential files but leaves out *.keystore, id_ecdsa and id_ed25519, which the role has. The rule description restates the role.","norm list shorter than role","smell","Read-only: the agent's norm under-states what is forbidden.")
f("ENGINE","state files never committed",L("terraform/rules/state-not-committed.yaml","shell"),[L("secrets/rules/env-not-committed.yaml","forbidden"),L("secrets/rules/no-credential-files.yaml","forbidden")],
  "Terraform state uses a shell script (git ls-files | grep | sed, a loop over check-ignore) for what secrets/* express with the engine's files.forbidden mechanism (a role plus sibling/depends_on). The lock-file-ignored check is shell too.",
  "whole: shell: \"git ls-files -co --exclude-standard | grep -E '…tfstate…' …\"","smell",
  "A state file under a path with spaces or newlines, or in a submodule: the shell breaks where files.forbidden would not.")
f("PACKDUP","Terraform files",L("terraform/rules/no-unprotect.yaml","scope"),[L("terraform/rules/ephemeral-secret.yaml","scope"),L("terraform/rules/misconfig.yaml","scope"),L("terraform/rules/validate.yaml","scope"),L("terraform/rules/tflint.yaml","scope"),L("terraform/rules/no-new-suppressions.yaml","scope"),L("terraform/rules/protection-ratchet.yaml","scope"),L("terraform/rules/no-literal-state-passphrase.yaml","scope"),L("terraform/rules/fmt.yaml","scope"),L("terraform/rules/iam-no-wildcard-resource.yaml","scope"),L("terraform/rules/no-dynamodb-lock.yaml","scope")],
  "11 rules spell out [**/*.tf, **/*.tofu] (some adding tfvars, tf.json or tfbackend) with no terraform role.","scope: {files: [\"**/*.tf\", \"**/*.tofu\"]} x11","smell","Adding *.tftest.hcl coverage means editing 11 files.")
f("PACKDRIFT","format-files op of terraform vs tofu",L("terraform/tools/tofu.yaml","\"format-files\": [fmt]"),[L("terraform/tools/terraform.yaml","\"format-files\": [fmt, '{files}']")],
  "terraform's format-files is [fmt, '{files}'] with files: many. Its substitute tofu declares [fmt] with operations {rest: true} and no files. The substitute does not take the files the same way.",
  "tofu.yaml: \"format-files\": [fmt] / operations: \"format-files\": {rest: true}","defect",
  "In an OpenTofu repo, terraform/fmt's files run: tofu may format the whole working directory, or reject the files mode as unsupported, instead of formatting the changed files.")
f("PACKDUP","terraform/tofu reader",L("terraform/tools/tofu.yaml","read:"),[L("terraform/tools/terraform.yaml","read:")],
  "tofu.yaml repeats terraform.yaml's usage, errors and validate reader word for word.","identical read.validate blocks","smell","A fix to the 'init' skip pattern in one file only.")
f("PACKDUP","tflint ruleset tools",L("terraform/data/tflint.yaml","rulesets"),[L("terraform/pack.yaml","tflint-ruleset-aws"),L("terraform/tools/tflint-ruleset-aws.yaml"),L("terraform/tools/tflint-ruleset-google.yaml"),L("terraform/tools/tflint-ruleset-azurerm.yaml")],
  "The ruleset names appear in data rulesets, in pack code.tools and in 3 tool files that differ only by provider. The release URL template (github.com/terraform-linters/{name}) is in data plugin.dir/block and in each tool file.",
  "rulesets: {aws: tflint-ruleset-aws, …} and code.tools: [tflint, tflint-ruleset-aws, …]","drift",
  "Adding tflint-ruleset-opa to data rulesets without adding it to code.tools: the extension is not given the tool.")
# ---- sql
f("ENGINE","lint the newest migration",L("sql/rules/migration-lint.yaml","tail -n 1"),["packs/typescript/prisma/rules/migration-lint.yaml:7","packs/typescript/drizzle/rules/migration-lint.yaml:11"],
  "Three packs implement 'Squawk the newest migration' as a shell one-liner (sort | tail -n 1). sql and drizzle expand {role:…}, prisma calls git ls-files. The whole run picks the last-sorted file of the role, not the files the change touched.",
  "sql=$(printf '%s\\n' {role:sql-migrations} | LC_ALL=C sort | tail -n 1)","defect",
  "A change adding V2__rename.sql and V3__add.sql (Flyway): the whole run lints V3 only. Also Flyway's V10 sorts before V2 under LC_ALL=C, so 'newest' is wrong.")
f("PACKDUP","DATABASE_URL in .env",L("sql/ecosystem.yaml","local_file"),[L("sql/ecosystem.yaml","local_file",6)],
  "The `^[ \\t]*(export[ \\t]+)?DATABASE_URL[ \\t]*=[ \\t]*[\"']?` prefix is repeated in 6 local_file patterns, and env and .env signals duplicate each value.","6 copies of the prefix","smell","Supporting `DATABASE_URL: …` (YAML-style .env) means editing 6 regexes.")
f("PACKDRIFT","Supabase project location",L("sql/pack.yaml","supabase/config.toml"),[L("supabase/pack.yaml","supabase/config.toml"),L("sql/roles/sql-migrations.yaml","supabase/migrations"),L("sql/ecosystem.yaml","supabase/migrations")],
  "supabase/pack.yaml accepts */supabase/config.toml, but sql's when, sql.dialect and role sql-migrations only know a root supabase/.","root-only globs in sql","drift",
  "A monorepo with apps/api/supabase/migrations/…: supabase is active, sql is not, so applied-migrations and migration-lint never run on its migrations.")
f("DEAD","psql/mysql command value options",L("sql/commands/psql.yaml"),[L("sql/commands/mysql.yaml"),L("safety/policies/sql-destructive.yaml","arg_regex")],
  "psql and mysql models declare value options, but leave out psql -c/--command and mysql -e/--execute, the options that carry SQL. sql-destructive matches with arg_regex over all args, so the models help no current matcher read the SQL operand.",
  "psql value: [-U, -h, -p, -d, -f, …] (no -c)","smell","A future guard using option_values {-c: …} on psql would never see the SQL.")
# ---- supply-chain
f("PACKDRIFT","dependency confusion policy vs rule",L("supply-chain/policies/no-dependency-confusion-command.yaml","flags_any"),[L("supply-chain/rules/no-dependency-confusion.yaml","PIP_EXTRA_INDEX_URL")],
  "The rule catches PIP_EXTRA_INDEX_URL and UV_INDEX_STRATEGY in files, but the command policy has no env_any for them. no-tls-disable-command does use env_any for its env vars.","policy guards: flags_any/option_values only","defect",
  "`PIP_EXTRA_INDEX_URL=https://pypi.internal/simple pip install acme-utils` is not asked.")
f("TESTHOOK","registry URL override for tests",L("supply-chain/data/new-deps.yaml","FORGE_REGISTRY"),["crates/forge-extensions/src/supply_chain/new_deps/mod.rs:15"],
  "The registries carry env FORGE_REGISTRY_PYPI/NPM 'a mirror; the tests'. It is a product env knob that exists for the test harness (owner rule: no test hooks in product).","env: FORGE_REGISTRY_PYPI","smell","A user with FORGE_REGISTRY_NPM set by accident gets wrong existence answers.")
f("PACKDUP","curl value options",L("supply-chain/policies/insecure-download.yaml","value_flags"),[],
  "insecure-download carries a 33-item curl value_flags list inline. Other CLIs keep this in a commands/<cli>.yaml model, but curl has none, so a second curl policy must copy the list.","value_flags: [-o, --output, -H, …]","smell","A future remote-script curl guard parses `curl -o x.sh -k …` differently.")
f("PACKDUP","test fixture names",L("supply-chain/rules/audit-ignore-ratchet.yaml","osv-scanner.toml",2),[L("supply-chain/rules/no-dependency-confusion.yaml","requirementsexample.txt"),L("supply-chain/rules/no-tls-disable.yaml","example:")],
  "Cases put CI, Makefile, Dockerfile or pyproject content into one placeholder file name (osv-scanner.toml, requirementsexample.txt, example), so the scope's other globs are never exercised.","files: {osv-scanner.toml: \"      - run: uv run pip-audit --ignore-vuln …\"}","smell",
  "A scope typo in '.github/workflows/**' or '@dockerfile' goes undetected by the rule's own cases.")
f("PACKDRIFT","mise files",L("toolchain/pack.yaml","mise"),[L("toolchain/rules/pinned-versions.yaml","mise.*.toml")],
  "pinned-versions scopes mise.*.toml, but the pack's when lacks it.","when: [mise.toml, .mise.toml, .tool-versions, …]","drift","A repo with only mise.local.toml pinning node = 'latest': the pack is inactive, so it is not reported.")
f("PACKDUP","Shopify theme detection",L("shopify/pack.yaml","layout/theme.liquid"),[L("shopify/theme/pack.yaml","layout/theme.liquid"),L("supabase/pack.yaml","auth-helpers-nextjs",2)],
  "The parent shopify pack repeats the theme pack's when. supabase repeats its auth-helpers list in the pack when and the migration when.","same lists in parent/child and when/migration","smell","Read-only drift risk.")

seen=set()
with open(f"{INV}/p1/k26.findings.jsonl","w") as fh:
    for x in F: fh.write(json.dumps(x,ensure_ascii=False)+"\n")
print(len(F),"findings; missing anchors:",MISS)
