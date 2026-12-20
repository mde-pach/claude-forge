# raw name -> canonical ; extra definitions in DM
R={}; DM={}
def c(canon, definition, *raws):
    if definition: DM[canon]=definition
    for r in raws: R[r]=canon
# --- merged-item canonicals reached by finding names ---
c("assertions on only some paths of a test",None,"test runner ownership of a file","test-file scope","test-integrity rules for a JS test runner")
c("test runner owning a test file","which test runner owns a test file (decided per rule by an import regex; no fact or role)","test runner ownership of a file","test runner ownership per rule")
R["test-file scope"]="test files"
c("test-integrity rule set per test runner","the same integrity rules (conditional assert, exit 0, fewer asserts, more mocks, new skip, tautology, setup ratchet, env branch) written once per test runner",
  "test-integrity rule set per JS test runner","test-integrity rules for a JS test runner","test-runner integrity rule set")
c("assertions that test nothing",None,"tautological assertion in a test","tautological expect")
c("tests skipped or focused",None,"focused tests","focused tests (.only)")
c("tests pass",None,"pytest run mode (testmon or files)","whether pytest-testmon is used","timeout of the pytest run")
c("lint the newest migration",None,"lint the newest migration","names of the destructive-migration mechanism")
c("ORM query inside a loop",None,"N+1 query in a loop","query in loop","ORM query inside a loop")
c("write without where",None,"write without where")
c("SQL built by interpolation",None,"SQL built by interpolation","SQL built by interpolation (tainted SQL argument)","tainted SQL argument","raw SQL import check")
c("SQL text passed to execute()",None,"SQL text passed to execute() (raw SQL vs placeholder style)","sql placeholder style passed to execute")
c("migration present after a schema change",None,"migration present after a schema change")
c("schema push/update without migration (guard)",None,"schema push/update without migration (guard)")
c("money amounts as floats",None,"money amounts as floats","float-typed money field of a model")
c("names of money amounts","the names that mark a value as money (price, amount, total, tax, fee, …), restated per rule","names of money amounts")
c("unescaped HTML sink",None,"HTML sink rule")
c("permissive trust proxy",None,"permissive trust proxy")
c("JWT verification and algorithm pinning",None,"JWT algorithm pinning")
c("cookie security flags",None,"cookie store detection")
c("CORS allowing every origin",None,"CORS allowing every origin","CORS allowing every origin (FastAPI/Starlette)")
c("debug=True on an ASGI app",None,"debug=True on an ASGI app","debug=True on an ASGI app outside tests")
c("Express 5 route path syntax",None,"Express 5 route path syntax")
c("task argument is an ORM instance",None,"task argument is an ORM instance (celery)","task argument is an ORM instance (Celery)")
c("serializer/schema Meta exposing every field",None,"serializer/schema Meta exposing every field")
c("a package's deprecation warnings as pytest errors",None,"filterwarnings entry turning a package's deprecations into errors")
c("torch weights_only protection",None,"torch weights_only protection")
c("module state shared across SSR requests",None,"module state shared across SSR requests")
c("thinking budget_tokens on a model that rejects it",None,"models that reject thinking budget_tokens")
c("linter codes switched on for a pack",None,"linter codes switched on for a pack (rule template)","linter-codes rule template","ruff codes switched on by a framework pack")
c("CI step forced to pass",None,"CI step forced to pass")
c("unpinned container image reference",None,"unpinned container image reference","unpinned image reference")
c("file reads as its format",None,"pinned validator tool rule (one whole run over the scope)")
c("project type-checks",None,"project type-checks")
c("lock in sync with the manifests",None,"lock kept in sync rule per manager","lock-sync rule cases","where the stale-lock path is tested")
c("project environment made from the lock by the manager's sync",None,"project environment made from the lock by the manager's sync (setup)","the project's environment made from its lock by the manager's sync (setup)","environment made from the lock by the manager's sync","environment setup comment","environment setup of a package manager vs the manager fact")
c("lock files and lock command of a package manager",None,"lock files and lock command of a package manager","pack data 'locks'","package-manager lock files of a manager","a package manager's lock files for lock-sync","locks data header","locks data documentation","bun lock command")
c("release cooldown duration","how long a release must be public before a package manager may install it: one value restated by the engine constant, rules, setups and norms",
  "release cooldown duration","release cooldown","Forge's release cooldown","package manager release-age cooldown")
c("record selected by a request id without its owner",None)
c("type checker proposed where none is declared",None,"whether the project declares a type checker")
c("testcontainers setup",None,"Testcontainers setup per language")
c("TypeORM CLI tool",None,"TypeORM CLI tool","TypeORM CLI tool and command model per binary","one package exposing several binaries")
c("hook managers data",None,"block a hook manager's file gets","how a hook manager is seen to be installed","tag word `shell` of a hook block","spec reference of the hook-managers data")
c("test support blocks of a language",None,"test support blocks of a language")
c("test files",None,"which files are tests","which files are tests (cross-language)","which JS/TS files are tests","which Python files are tests","what a test file is","test files of a python project","test-files role literal","test files excluded from a rule's scope")
c("application code (not tests)","which files count as application code: every file minus the test roles, spelled per rule","application code (production files, not tests)","production code (not tests)","which JS files are production code (not tests)","vitest config/setup files excluded from app code")
c("installed dependencies and environments",None,"Python environment and cache directories","python environment and cache directories")
c("packaging files at the root",None,"Python manifests and lock files","python manifests and locks")
c("query execution plan",None)
c("uncovered code from a coverage report",None,"package manager hard-coded in a capability")
c("procedure capabilities written per source","the same procedure capability (Pulumi import, coverage gaps, dev server, codemod) written once per source pack","procedure capabilities written per source (pulumi import, coverage gaps, dev server, codemod)")
c("destructive IaC commands ask",None,"destructive IaC commands ask")
c("lock file written by hand",None,"lock files")
c("secret dotenv files","which dotenv files hold secrets (.env, .env.*), as the env-files role and the secret policies list them","secret dotenv files")
c("files that must never be committed","files a change must never commit (secrets, credentials, state, build output, binary locks), each checked by its own mechanism","files that must never be committed","forbidden file present","config file must be git-ignored","state files never committed")
# --- value options of command models ---
c("value options of JS package manager subcommands","which options of npm/pnpm/yarn/bun (and their exec runners) take a value, per subcommand",
  "JS package manager command grammar (npm/pnpm/yarn/npx/pnpx/bun/bunx)","install/ci options","package exec model","pnpm exec/dlx options","package manager install option model","package manager exec and create option model","yarn command-line grammar")
c("value options of Python manager subcommands","which options of a Python manager's add/install/run subcommands take a value",
  "value-taking options of a Python manager's add/install/run subcommands","option classes of a manager's add/install/run subcommands","pip and uv pip install option model","pip install and uv tool run option model")
c("value options of docker-like CLIs","which options of docker, podman and docker-compose take a value","docker-like CLI global/value options","docker-like CLI options")
c("value options of cloud CLIs","which options of gcloud, doctl and az take a value","cloud CLI value options","cloud CLI value options (gcloud/doctl/az)")
c("value options of git checkout and restore","which options of git checkout and git restore take a value","git checkout and restore value options","git restore options")
c("value options of curl","which curl options take a value (inline in a policy, no command model)","curl value options")
c("value options of SQL clients","which psql and mysql options take a value (and which carry SQL)","psql/mysql command value options")
c("manager identity of a command model","which manager a command model stands for (managed_by, manager.fact, environment_var)","manager identity stated twice in one command model")
c("where a launched package's binary is installed","where a package launched by a manager or runner has its binary (exec.installed layout)","where a launched package's binary is installed (exec.installed layout)","npm install layout in engine","uv's project environment path")
c("text naming a remote launch spec","the text that names a package fetched and run on the fly (uvx/uv tool run spec)","text naming a remote launch spec")
c("commands steered to Serena","which read and recursive-grep commands are steered to Serena's code tools","read and recursive-grep commands steered to Serena","grep-like and read commands")
c("how a manager adds a dependency","the command a project's manager uses to add or remove a dependency, as norms, guard reasons and migration guides tell it",
  "how a Python manager adds a dependency (norm, guard reason, migration guides)","how a manager adds a dev dependency (norm vs guard reason)","command that adds or removes a dependency, in migration guides")
c("installs bypassing the project's package manager","whether an install command bypasses the project's package manager","installs bypassing the project's package manager")
# --- tools ---
c("tool version ranges restating the whole ops table","each version range of a tool file restating every op when only some change","tool version ranges","tool version ranges restating the whole ops table","mypy 2.0 migration guide and per-range op lists")
c("Python tool definition boilerplate","the pin, package, source and needs every project Python tool file restates","Python tool definition boilerplate","Python tool pin and package stated twice")
c("one output format read by two readers","two readers of one tool declaring the same output-line pattern","one output format read by two readers (flake8, check-jsonschema)","flake8 output line format","parse/schema reader lines")
c("Terraform and OpenTofu tool contract","what terraform and its tofu substitute declare (ops, readers, files)","Terraform and OpenTofu tool contract","format-files op of terraform vs tofu","terraform/tofu reader","substitutes vs pick")
c("kubectl/kustomize build operation","the build operation of kustomize with kubectl as its substitute","kubectl/kustomize build operation","kustomize build op")
c("TypeScript compiler tool per TypeScript generation","the TypeScript compiler as tools per generation (tsc, typescript, typescript-native, the language server)","TypeScript compiler tool per TypeScript generation (tsc, typescript, typescript-native)","native TypeScript language server")
c("LSP language ids of TS/JS files","the LSP language id of each TS/JS file extension, declared in the TypeScript tool files","LSP language ids of TS/JS files")
c("Python manager tool asked only for sync","a Python manager tool file that only declares a sync operation","Python manager tool asked only for sync (pdm, pipenv)")
c("tflint ruleset tools","the tflint ruleset plugins as tools and the data that enables them","tflint ruleset tools")
c("declared operation no rule runs","a tool operation declared but run by no rule, audit, reader or extension","ruff json lint operation","vitest test-files operation")
c("tool config file lists","the config file names a tool lists (config.locations, audit files, pack when)","config file lists")
c("Forge's own install methods named in the engine","the engine's self-update hint naming Forge's own install methods (pipx, uv tool)","Forge's own install methods named in an engine crate","Forge's own install methods named in the engine (self-update hint)","update hint for a PyPI install of forge")
c("operations lock-sync asks of a manager's tool","the tool operations (lock-check, lock) the lock-sync function runs","operations lock-sync asks of a manager's tool","operations the lock-sync function asks","operations the lock-sync function calls","lock check operation name","lock write operation name","lock-sync operations")
c("registry URL of the new-deps check","the package registry URL the new-deps check asks, and its override for tests","registry URL of the new-deps check","registry URL override for tests")
c("logical records of a Dockerfile","a Dockerfile's logical records (continuations joined, comments dropped, stages)","logical records of a Dockerfile","logical records of a Dockerfile (continuations joined, comments dropped, stages)")
c("how a provider's output splits into items","whether a provider's output is one item per line or the whole output","how a provider's output splits into items")
c("declaration of related files","how a pack declares the files related to a file","declaration of related files")
c("declaration of what counts as a change","how a pack declares what counts as a change for compare (lines, comments)","declaration of what counts as a change (compare)")
# --- file sets / roles ---
c("lock files","the lock files of every ecosystem, listed by role, policies, rules and data","lock files (cross-ecosystem)","lock file names of the JS package managers","npm lock file names")
c("Docker Compose files","the Compose file names (compose.yaml, docker-compose.yml, …)","Docker Compose files","compose files")
c("Helm chart files","the files of a Helm chart","Helm chart files")
c("Helm templates","a Helm chart's templates, Kubernetes manifests only once rendered","Helm templates (not YAML)","Helm templates are not YAML")
c("GitHub workflow and action files","the GitHub Actions workflow and action files","GitHub workflow and action files","workflow and action files")
c("GitLab CI files","the GitLab CI files and the reserved top-level keys that tell a job from a keyword","GitLab CI files","GitLab CI files and reserved top-level keys")
c("Terraform files","the Terraform and OpenTofu files","Terraform files")
c("documentation files","documentation and prose files","documentation files")
c("prose files are not code","prose files that grep targets never look at","prose files are not code","prose files are not code (role prose)")
c("UI source files","the files that hold UI code (styles, components)","UI source files")
c("Next.js app router files","the files of the Next.js App Router (app/)","Next.js app router files","app router globs")
c("OpenAPI linter config files","the OpenAPI linters' config files (redocly, spectral)","OpenAPI linter config files")
c("formatter configs at the root",None,"prettier config file names")
c("Biome and ESLint config files","the Biome and ESLint config file names","Biome and ESLint config files")
c("Drizzle config file names","the drizzle.config file names and how its schema and out are read","Drizzle config file names","drizzle config names","config read by regex from source")
c("ruff config file names","the ruff config file names","ruff config file names")
c("pytest configuration files","the files pytest reads its options from (pytest.ini, pyproject, tox.ini, setup.cfg)","pytest configuration files","pytest options sources (pytest.ini, pyproject, tox.ini, setup.cfg)")
c("mypy configuration files","the mypy config file names","mypy configuration files")
c("Django settings files","the Django settings modules","Django settings files")
c("where the Django project's manage.py is","where the Django project's manage.py sits","where the Django project's manage.py is")
c("Alembic migrations and env.py location","where alembic's revisions and env.py are (script_location, version_locations)","Alembic migrations and env.py location","location of alembic's env.py","alembic migration files")
c("Prisma schema and migrations location","where the Prisma schema and migrations are (package.json prisma.schema, config)","Prisma schema and migrations location","Prisma migrations and schema location","Prisma migrations location","Prisma migrations roles config block")
c("Supabase project location","where the Supabase project (supabase/) and its migrations are","Supabase project location")
c("mise config files","the mise config file names","mise config files","mise files")
c("requirements file globs","the requirements*.txt file globs","requirements file globs")
c("scripts directories","the scripts directories rules exempt","scripts directories")
c("modules exempt from configuration rules","settings and script modules exempt from config rules","modules exempt from configuration rules","settings and script modules exempt from config rules")
c("credential files","credential containers (keystores, private keys, auth files)","credential files")
c("dotenv templates","dotenv templates (.env.example, …)","dotenv templates")
c(".dockerignore companion and .env exclusion","which .dockerignore goes with a Dockerfile and whether it excludes .env files",".dockerignore companion and .env exclusion",".env excluded from the Docker build context")
c("languages and files Serena serves","the languages Serena serves and their files","languages and files Serena serves","Serena's languages")
c("language of a path by extension","which language a path belongs to by its extension","language of a path by extension","language extension list","language file globs","files of the python language")
c("t3-env env files","the env schema files of t3-env (env.ts, env.mjs, env.js)","t3-env env files")
# --- facts ---
c("whether a Python unit publishes a library","whether a Python unit is a published library","whether a Python unit publishes a library","whether a Python unit is a published library")
c("whether a YAML file is a Kubernetes manifest","whether a YAML file is a Kubernetes manifest","whether a YAML file is a Kubernetes manifest")
c("whether the project uses ruff","whether the project uses ruff","whether the project uses ruff")
c("whether the project type-checks with ty","whether the project type-checks with ty or declares another type checker","whether the project type-checks with ty","whether the project type-checks with ty / declares a type checker")
c("project tool taking over from Forge's default Python tool","whether a project tool (black, isort, flake8, mypy) replaces Forge's default Python tool for format, lint or typecheck","project tool taking over from Forge's default Python tool (format, lint, typecheck)","the project tool taking over from Forge's default tool (format, lint, typecheck)","whether the project has its own python formatter")
c("whether the project declares sqlalchemy[asyncio]","whether the project declares the sqlalchemy[asyncio] extra","whether the project declares sqlalchemy[asyncio]","sqlalchemy[asyncio] extra declared","dependency extras declared by the project")
c("dependency sections of a manifest","the dependency sections of package.json and pyproject","dependency sections of a manifest (package.json, pyproject)")
c("items gated on one dependency version range","several items repeating one dependency version gate instead of a pack-level gate","items gated on one dependency version range","sqlalchemy 2.0 api gate","Next.js 16 gate comment","Next.js version literal")
c("database driver modules","which modules are database clients (for Next.js's data access layer)","database driver modules (Next.js DAL)","DB driver knowledge in nextjs")
c("DATABASE_URL in .env","the DATABASE_URL line of a .env file read as a signal","DATABASE_URL in .env")
c("local database gate","whether a rule needs a local database (facts db.host: local)","local database gate (db.host)")
c("Python version of rule-test environments","the Python version rule-test environments install","Python version of rule-test environments")
c("client packages of tests that connect to this machine","the client packages whose tests connect to this machine (pytest-socket loopback)","client packages of tests that connect to this machine","packages of tests that connect to this machine")
# --- packs ---
c("migration-only pack activation","a pack that exists only to hold one migration whose when repeats the pack's when","migration-only pack activation","migration-only pack activation (pack when = migration when)","pack when equals migration when","deprecated or renamed package and its replacement (migration-only pack)")
c("dead package described as migration and banned-import rule","a dead package described twice: as a migration and as a rule banning its import","dead package described as migration and TID251 rule","conditions in migration and rule for a dead package","capability id of a migration named by text")
c("service pack","a pack whose code talks to a service through a client it declares, named by the compose-services data","service pack (code talks to service X)","service pack (code talks to a Compose service)","service pack (Python code talks to service X)","activation condition of a cross-language service pack")
c("overlapping service packs","two service packs active on the same client packages (mysql and mariadb)","overlapping service packs","what a MySQL-family client stands for (python/mysql vs python/mariadb)")
c("pack activation repeated in parent and child pack","a parent pack repeating its child pack's detection in its own when","Shopify theme / Azure ARM detection in parent and child pack","Shopify theme detection")
c("where a tool is configured","the files where a tool is configured, as pack activation conditions read them","where a tool is configured (pack activation condition)","jscpd activation")
c("test-framework packs","the packs that bring a test framework","test-framework packs")
c("data merged by key from two packs","pack data of one name merged by key from several packs","data merged by key from two packs")
c("project override path of pack data","where a project overrides a pack data key (.forge/data/<name>.yaml)","project override path of pack data","stale data override path")
# --- text and comments ---
c("stale references in pack comments","comments in pack files naming mechanisms, files, rules or spec sections that no longer exist",
  "stale references in pack comments","stale references in pack comments and descriptions","stale references in tool comments","stale engine function names in tool comments","stale helper names in comments","spec references in pack comments","rule ids named in comments","missing referenced doc","uv tool comment","yarn tool absent-version wording","what pnpm's usage error covers","what migration-present does with prisma's exit codes","vue-tsc version","typescript pack code entries")
c("comment placement in tool files","comments placed away from the keys they describe","comment placement in tool files","merged rule comments")
c("text restated across pack items","the same prose (description, norm, guide, closing sentence) restated across pack items",
  "duplicated description text","policy and rule sharing one description","norm restates rule","norm restates the rule's list","norm and capability text","upgrade-capability closing instruction","finding texts restating fixture descriptions","what a setup action does")
c("setups with the same title","setup titles that collide or differ only in case","setups with the same title","setup titles","setup titles and conditions")
c("policy (command) and rule (files) twins","one intent written as a command policy and a files rule, each with its own lists","policy (command) and rule (files) twins","dependency confusion policy vs rule")
c("guard scope vs pack activation","guards naming commands of managers the pack is never active for","guard scope vs pack activation")
c("content repeated within one pack item","the same pattern, script or matcher block written twice inside one item",
  "script written twice for whole and files mode","same pattern written twice in one rule","guard blocks repeated","guard matcher blocks repeated within a policy","matcher name list","generated regex")
c("logic written as script in rule data","rule logic written as inline shell, node or Python instead of an engine mechanism",
  "logic in shell","logic written as shell/Python in rule data","inline node script","pnpm settings-location check script","tailwind @reference check script","text parsing of tool output","exit 77 convention","role names no file")
c("rule template copied across rules","one ast-grep or ruff rule block copied by hand into many rules (no shared utility)",
  "import alias resolution","Server Action utils","url-params util","request-input util","auth-call heuristics","schema-parse heuristics","effect gen block","Effect.gen body","quoted model-id match","YAML ast-grep idioms","YAML ast-grep idioms (quoted key, scalar kinds, top-level chain)","ruff banned-api rule shape","hadolint rule template","call option set to a forbidden literal","shared ast-grep utilities","TypeORM DataSource / TypeOrmModule options matcher","TypeORM DataSource/TypeOrmModule options matcher","ValidationPipe option rule","ValidationPipe option rules")
c("data table encoded as rule logic","a data table (models, removed APIs, names) hand-copied into rule patterns","model table in regex","removed Kubernetes APIs table","security name lists")
c("names that denote a secret","the names that mark a value as a secret, restated per rule","names that denote a secret","secret-looking names")
c("page-size parameter names","the names of a page-size parameter","page-size parameter names","names of a page-size parameter")
c("rule granularity for one intent across linters","one intent written as one rule with several linters in some packs and one rule per linter in others","rule granularity for one intent across linters","oxlint plugins a rule switches on")
c("tools a rule is about","the tools a rule declares versus the tools it checks","tools a rule is about")
c("rule test cases","the match/no_match cases and fixtures of a pack rule and what they exercise",
  "rule test cases for non-Python scopes","rule test cases that put other file kinds into one placeholder file","test fixture names","test fixtures","1 MiB limit and fixture","tool output text pinned","untested tool options","no-pass-with-no-tests scope")
c("test dependency versions of a pack's rule tests","the dependency versions a rule's test cases install","test dependency versions of a pack's rule tests","NestJS test deps")
c("ast-grep type binding of a receiver","binding a receiver to a library's type in an ast-grep where clause","type bindings of a library's receiver (ast-grep where)","what a TS/JS name refers to (import alias resolution)")
c("what a Python name refers to","which imported object a Python name is bound to","what a python name refers to","what a Python name refers to")
c("'use client' directive of a file","whether a file starts with the 'use client' directive","'use client' directive of a file","use client directive")
c("'use cache' directive","whether a function or file carries 'use cache'","use cache directive")
c("Server Action detection","which functions are Server Actions","Server Action detection")
c("call that checks authentication","which calls count as an authentication check","call that checks authentication")
c("call that validates input against a schema","which calls count as validating input against a schema","call that validates input against a schema")
c("value read from the URL","which values a handler reads from the URL (searchParams, params)","value read from the URL (Next.js)")
c("request input of a web handler","what a web handler reads from the caller (body, query, params, form, json)","request input (what a handler reads from the caller)","request input of a Node handler","request input of a Python web handler","request input of a web handler")
c("route handler decorators","the decorators that mark a Python web route handler","route handler decorators","route handler decorators (Python web frameworks)")
c("logging call and eagerly formatted message","a logging call and whether its message is formatted before the call","logging call and eagerly formatted message")
c("inplace=True on a pandas selection","whether inplace=True is used on a pandas selection","inplace=True on a pandas selection")
c("pydantic-settings rules and the BaseSettings field chain","where rules about pydantic-settings classes live and the BaseSettings field chain they copy","pydantic-settings rules and the BaseSettings field chain","rules about pydantic-settings classes")
c("AI model ids and their capabilities","the AI model ids, their retirement and what each rejects","AI model ids and their capabilities")
c("removed Kubernetes APIs",None,"removed Kubernetes APIs")
c("Effect.gen body",None)
c("generated OpenAPI client regexes","the header regexes that recognise generated OpenAPI clients","generated OpenAPI client regexes","regexes of generated OpenAPI code")
c("OpenTelemetry old attribute keys","the old OpenTelemetry semantic-convention attribute keys","OpenTelemetry old attribute keys")
c("settings that moved into pnpm-workspace.yaml","the pnpm settings that moved out of .npmrc / package.json into pnpm-workspace.yaml","settings that moved out of .npmrc / package.json into pnpm-workspace.yaml")
c("test-runner setup template","the no-network setup template the test-runner setup writes and the rules that require it","test-runner setup template names","test-runner setup coupling","no-network guard template (.ts/.cjs)")
c("deprecated ruff settings","the ruff setting names ruff deprecated","deprecated ruff settings in the project's config")
c("ruff's default rule selection","ruff's default rule selection","ruff's default rule selection")
c("codes condor leaves to the linter","the codes the condor dead-code check leaves to another rule","codes condor leaves to the linter")
c("roles condor does not scan","the roles the condor dead-code check skips","roles condor does not scan")
c("Biome starting config template","the starting biome.json Forge writes","Biome starting config template")
c("pytest settings setup action","the pytest settings setup-action code entry","pytest settings setup action")
# --- test harness fixtures (pack-data family rows of crates/forge-tests) ---
c("pack item file path of a kind","the path a pack item file of a kind is written at (rules/, policies/, …)",
  *["pack item file path of a kind (%s)"%k for k in ["capabilities/","catalogues/","commands/","data/","pack layout directories","policies/","roles/","rules/","setups/","tools/"]])
c("facts pack fixture","a fixture pack declaring the acme.* facts","facts pack fixture (acme.mode)","facts pack fixture (acme.mode, acme.kind)")
c("marker rule fixture","a fixture rule marking MARK in .txt files, and the pack holding it","marker rule fixture (MARK in .txt)","marker rule / marked pack fixture","pack fixture holding the marker rule")
c("no-increase grep rule fixture","a fixture grep rule that fails when matches increase","no-increase grep rule fixture","no-increase TODO grep rule fixture")
c("role fixture of every file","a fixture role covering every file, and its id","role fixture of every file","role id of every file fixture")
c("guard fixture denying shipit","a fixture guard denying shipit, and its reason","guard fixture denying shipit","reason of the shipit guard")
c("rule fixture running a shell command","a fixture rule whose action runs one shell command","rule fixture running one shell command","rule fixture running a shell action")
c("pack builder","the test pack builder with id and description","pack builder with id and description","id of a pack builder")
c("pack norm and when setters of the pack builder","the test pack builder's norm and when setters","pack norm / when setters in the pack builder","pack norm appended","pack norm appended whole","pack when condition set")
c("pack written below a directory","a test pack tree written below a packs or any directory","pack tree written below a packs directory","pack written below any directory")
c("project item file written into .forge/","a project-level pack item (pack, rule, policy, …) written into .forge/",
  "project items written into .forge/","project pack written","project rule file written","project policy file written","project capability file written","project setup file written","project role file written","project command model file written","project data file written")
c("units pack fixture","a fixture pack marking directories as units with unit.toml","units pack fixture (unit.toml)","directory made a unit (unit.toml written)")
# --- leftovers mapped onto their item ---
R["passive scroll listener"]="rule typescript/react/passive-listeners"
R["CORS allowing every origin"]="CORS allowing every origin"
R["number of alembic heads"]="alembic has a single head"
R["removed Kubernetes APIs"]="removed Kubernetes APIs"
c("import of a banned API","whether code imports a module or API a pack bans (ruff TID251 in Python, an import rule in TypeScript)",
  "banned python api through ruff TID251","banned Python API through ruff TID251","import of a banned module (TS)","ruff banned-api rule shape")
R["huggingface-cli replaced by hf"]="rule python/huggingface/no-huggingface-cli"
c("eagerly formatted logging message",None,"eagerly formatted log message")
R["alembic pack description"]="pack python/sqlalchemy/alembic"
R["anthropic/openai sdk rule placement"]="timeout=None on anthropic/openai sdk"
R["npm command model"]="command model typescript/npm/npm"
R["compose config validity"]="rule docker/compose/config-valid"
R["removed Kubernetes APIs"]="rule kubernetes/removed-apis"
c("host mounts of containers","whether a container mounts host paths or gets the host (compose services, docker run)","host mounts of containers")
c("setups with the same title",None,"setup template file setup.yaml")
c("Biome starting config template",None,"setup template file biome.json")
c("rejected Jest --testPathPattern flag","whether a script or command passes Jest's --testPathPattern, which Jest 30 rejects (rule and policy twin)","Jest 30 filters test files with --testPathPatterns; the old --testPathPattern flag is rejected by it, in package.json scripts and in commands.")
c("ts-node use","whether package.json or a command uses ts-node (rule and policy twin)","No ts-node, in package.json (scripts or dependencies) or run directly; it is unmaintained since 2023 and breaks on modern ESM. Run TypeScript with node file.ts (type stripping) or tsx.")
c("npm installs from git or remote sources","whether npm is allowed to install from git or remote sources (rule and policy twin)","npm is not allowed to install from any git or remote source (allow-git=all, allow-remote=all, in .npmrc or as a flag); such dependencies bypass the registry, its release-age checks and --ignore-script")
FIX={"reader fixture of whole lines":"a fixture tool reader taking whole lines","reader fixture with severity levels":"a fixture tool reader with severity levels","reader fixture of path:line:message":"a fixture tool reader of path:line:message lines",
"ty typecheck rule fixture":"a fixture rule type-checking with ty","gg tool file fixture (git grep as linter)":"a fixture tool file using git grep as a linter","gg tool fixture with an out operation":"a fixture gg tool with an out operation","gg tool fixture found nowhere":"a fixture gg tool that resolves nowhere",
"rule id of the gg rules":"the id of the fixture gg rules","rule fixture running a tool op":"a fixture rule running a tool operation","policy fixture denying rm":"a fixture policy denying rm","policy fixture denying rm -r":"a fixture policy denying rm -r",
"setup fixture adding one ignore line":"a fixture setup adding one ignore line","gg project builder":"the test project builder with the gg pack","files of a pack tree by path":"the files of a test pack tree by path","pack tree builder":"the test builder of a tree of packs",
"pack file placed at a relative path":"a test pack file placed at a relative path","grep rule fixture with a case path from its globs":"a fixture grep rule whose case path comes from its globs","grep rule fixture with match and no_match cases":"a fixture grep rule with match and no_match cases",
"workspace ecosystem pack fixture":"a fixture ecosystem pack declaring workspaces","pack ecosystem.yaml":"the ecosystem.yaml a test pack builder writes","Python project type-checked with ty (fixture)":"a fixture Python project type-checked with ty","uv project fixture declaring six":"a fixture uv project declaring six",
"script reporting a BROKEN text file first":"a fixture script reporting a BROKEN text file first","shell check passing without BROKEN lines":"a fixture shell check passing when no line is BROKEN","dependency ecosystem pack fixture (acmedeps)":"a fixture ecosystem pack declaring acmedeps dependencies",
"on-demand capability fixture":"a fixture on-demand capability","a path a glob matches":"a path a fixture glob matches (naive fill)","child pack added":"a child pack added by the test pack builder","pack fixture active under a condition holding the marker rule":"a fixture pack active under a condition, holding the marker rule",
"TODO rule fixture":"a fixture rule flagging TODO","advice NOTE rule fixture":"a fixture advice rule flagging NOTE","agent text of a NOTE finding":"the agent text of a fixture NOTE finding","agent text of a TODO finding":"the agent text of a fixture TODO finding",
"ignore action fixture for .gitignore":"a fixture ignore action for .gitignore","pack.yaml field set":"a pack.yaml field set by the test pack builder","rule test case of one file":"a fixture rule test case of one file","pack item files written without pack.yaml":"test pack item files written without a pack.yaml",
"TODO pack fixture":"a fixture pack holding the TODO rule","permission fixture keeping secrets out":"a fixture permission keeping secrets out","acme pack of the session tests":"the acme fixture pack of the session tests","project with pack t running gg lint":"a fixture project whose pack t runs gg lint"}
for k,v in FIX.items(): c(k,v,k)
c("creation of a starting ruff.toml","the setup that writes Forge's starting ruff.toml from its template","creation of a starting ruff.toml","template of forge's starting ruff.toml")
R["native TypeScript language server"]="TypeScript compiler tool per TypeScript generation"
