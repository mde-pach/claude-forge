# canonical -> (definition, [raw names, lowercase; "^prefix" matches a raw name starting with prefix])
C = {
# ---------- extensions: one check each (module descriptions, candidates, spec) ----------
"alembic-fk-index check": ("the alembic-fk-index extension: a column given a foreign key in a revision's upgrade also leads an index", [
 "^`alembic-fk-index`", "candidates of alembic-fk-index", "foreign key columns no index leads", "foreign key and covered columns", "record a foreign key column"]),
"condor check": ("the condor extension (rule python/no-dead-code): condor run on the unit and its findings in changed files", [
 "^`condor`", "candidates of condor", "condor findings of one run"]),
"docker-nonroot check": ("the docker-nonroot extension: the final stage of each Dockerfile runs as a non-root USER", [
 "^`docker-nonroot`", "candidates of docker-nonroot"]),
"docs-mentions check": ("the docs-mentions extension: documentation lines mentioning an identifier the change removed or changed", [
 "^`docs-mentions`", "candidate of docs-mentions"]),
"drf-permissions check": ("the drf-permissions extension: Django REST framework views declare who may call them", [
 "^`drf-permissions`", "candidates of drf-permissions"]),
"env-example check": ("the env-example-py/-ts extensions: settings fields of a changed file appear in the .env template next to it", ["fields a template leaves out", 
 "^`env-example-py`", "^`env-example-ts`", "^the core of `env-example-py`", "candidates of env-example checks", "candidates of env-example-py", "candidates of env-example-ts"]),
"helm check": ("the helm extension: helm lint, template and kubeconform on each chart holding a run's file", [
 "^`helm`", "candidates and notes of charts", "candidates and notes of helm", "helm lint, template and kubeconform on one chart"]),
"import-linter check": ("the import-linter extension: the project's lint-imports contracts on the unit and at the base", [
 "^`import-linter`", "candidates of import-linter"]),
"kube-manifests check": ("the kube-manifests extension: kube-linter on the Kubernetes manifests of the run's directories", [
 "^`kube-manifests`", "candidates of kube-manifests", "kube-linter operation", "kube-linter operation of kube-manifests"]),
"new-deps check": ("the new-deps extension: dependencies a change adds exist on their registry (PyPI or npm)", [
 "^`new-deps`", "candidates of new-deps", "new dependencies of a change"]),
"openapi-specs check": ("the openapi-specs extension: the unit's OpenAPI documents linted and diffed for breaking changes", [
 "^`openapi-specs`", "candidates of openapi-specs", "openapi check kind"]),
"pinned-requirements check": ("the pinned-requirements extension: a requirements entry a change adds pins an exact version", [
 "^`pinned-requirements`", "candidates of pinned-requirements"]),
"prisma-drops check": ("the prisma-drops extension: each DROP COLUMN / DROP TABLE of the run's Prisma migrations", [
 "^`prisma-drops`", "candidates of prisma-drops", "report a drop of a reported migration"]),
"public-api-py check": ("the public-api-py extension: names leaving a module's __all__ keep working with a deprecation", [
 "^`public-api-py`", "candidates of public-api-py"]),
"public-api-ts check": ("the public-api-ts extension: names a package's entry points export keep working or carry @deprecated", [
 "^`public-api-ts`", "candidates of public-api-ts"]),
"snapshot-stale check": ("the snapshot-stale extension: stale snapshot files shown at the turn's end", [
 "`snapshot-stale`: at the turn's end only (its entry's `runs`)", "candidates of snapshot-stale", "stale files shown", "stale snapshot files shown"]),
"squawk-alembic check": ("the squawk-alembic extension: squawk on the SQL each revision's upgrade renders", [
 "^`squawk-alembic`", "candidates of squawk-alembic"]),
"testcontainers-advice check": ("the testcontainers-advice extension: advice where compose runs a third-party service a language's code uses", [
 "^`testcontainers-advice`", "candidates of testcontainers-advice", "^compose files' third-party services"]),
"tflint check": ("the tflint extension: the pinned tflint with Forge's config in each directory of the run's Terraform files", [
 "^`tflint`", "candidates of tflint"]),
# ---------- extension data names / schemas / with ----------
"data name of an extension": ("the name of the declared data an extension reads, and the schema registered for it", [
 "compose-services data schema", "compose-services extension data name", "condor data schema", "condor extension data name",
 "data name compose-services", "data name condor", "data name docker", "data name docs-mentions", "data name new-deps", "data name squawk", "data name tflint",
 "docker data schema", "docker extension data name", "docker pack data name", "docker sandbox-values data name", "docs-mentions data schema", "docs-mentions extension data name",
 "new-deps data schema", "new-deps extension data name", "squawk data schema", "squawk extension data name", "tflint data schema", "tflint extension data name"]),
"with of an extension": ("the `with` settings an extension's rule entry passes, read as a type", [
 "kube-manifests with", "lock-sync with", "new-deps with", "openapi-specs with", "squawk-alembic with",
 "action's with read as a type", "an action's with read as a type"]),
"value of a setup action": ("the value an extension setup action's entry passes, read as a type", [
 "compose-services action value", "pytest settings action value", "test-runners action value", "setup action value read as a type", "setup action's value read as a type", "shape of an extension action's value"]),
"tool id an extension runs": ("the id of a declared tool an extension names in code", [
 "alembic tool id", "condor tool id", "helm tool id", "kube-linter tool id", "kubeconform tool id", "lint-imports tool id", "oasdiff tool id", "redocly tool id", "spectral tool id", "squawk tool id", "tflint tool id",
 "tool id alembic", "tool id condor", "tool id helm", "tool id kube-linter", "tool id kubeconform", "tool id lint-imports", "tool id oasdiff", "tool id redocly", "tool id spectral", "tool id squawk", "tool id tflint"]),
"role id an extension reads": ("the id of a declared role an extension names in code", [
 "alembic migrations role id", "compose role id", "dockerfile role id", "docs role id", "env template role id", "helm charts role id", "helm templates role id", "js test files role id",
 "prisma migration sql role id", "test files role id", "tool caches role id", "role alembic-migrations", "role docs", "role env-template", "role helm-charts", "role helm-templates",
 "role js-test-files", "role of compose files", "role of dockerfiles", "role prisma-migration-sql", "role test-files", "role tool-caches", "role and path names written in pack code"]),
# ---------- extensions support ----------
"extensions shared support": ("what the extensions share: a call's view of its request, their failures and how they become responses", [
 "^what the extensions share", "what the extensions share", "layer 3 of forge, pack code: the bundled packs' extensions, written against forge-sdk only"]),
"unit view of a call": ("the unit request seen through an extension's Call or Setup", ["call of a check with its views", "unit view of a call", "unit view of a setup"]),
"failure of a function or extension": ("an engine function's or extension's failure turned into a forge-failure response", ["check skipped with a note", "tool file and code disagree", 
 "failure of a function or extension", "extension failures", "forge-failure answer", "forge-failure response of a code", "forge-failure response of pack code"]),
"check response of a check's code": ("the response an extension check builds from its candidates and notes", ["check code result", "check response of a check's code"]),
"setup response of a setup action's code": ("the response an extension setup action builds: packages to add and an edit", ["setup response of a setup action's code", "setup response of packages and an edit"]),
"registration of the extensions": ("the table registering every extension of forge-extensions with the registry", ["registry table of the crate's extensions", "check fn as the registry takes it"]),
"registration of ecosystem code": ("the registration of a pack's ecosystem code (forms, lock readers, probes, prepares, type services, sandbox values)", [
 "registration of all ecosystem code", "registration of the docker pack's code", "registration of the python pack's code", "registration of the typescript pack's code",
 "layer 3 of forge, pack code: the bundled packs' ecosystem code, written against forge-sdk only"]),
# ---------- registry / code kinds ----------
"registry of pack code": ("every function compiled into Forge, by kind and name, with each data name's schema", [
 "^the registry of pack code", "every function compiled into forge", "registry of compiled pack code", "registry of the code compiled into forge",
 "the registry of compiled code", "^the code compiled into this forge", "empty registry", "every registered function's kind and name", "one registered function"]),
"registered function by kind and name": ("adding and finding a registered function by its kind and name", [
 "registered function by kind and name", "function of a kind by name", "function a resolved reference names"]),
"registered code of a kind's function": ("the conversion between a kind's function and the registry's registered code", [
 "registered code of a kind's function", "kind's function of a registered code", "registered code of a kind, unwrapped", "registered code of a kind, wrapped", "a code kind's function type", "code kind of a registered function"]),
"debug text of code": ("the debug rendering of registered code or engine functions", ["debug text of a registered code", "debug form of the engine functions"]),
"problem of the registry": ("an inconsistency of the code registry (duplicate, unregistered, schema)", [
 "problem of the registry", "code registry inconsistent", "registry problems against the catalog", "problems of one code entry"]),
"loader inventory": ("what the registry tells the pack loader: registered code, built-ins, grammars, data schemas, rule check", [
 "loader inventory of a context", "loader inventory of a registry", "loader inventory: ast-grep rule check", "loader inventory: built-ins", "loader inventory: data schema",
 "loader inventory: grammars", "loader inventory: registered code"]),
"engine built-ins registered": ("the engine functions entered into the registry as built-ins", ["engine built-ins registered", "engine functions registered with the pack code"]),
"schema of a data name": ("the schema registered for a data name and that the last code reading it declares it", [
 "schema registered for a data name", "schema of a data name, and that the last function reads it"]),
"declared code entries match the compiled inventory": ("that every pack code entry binds a compiled function, and each extension is declared once", [
 "declared code entries match the compiled inventory", "spec: code entry binding to compiled extension", "spec: every extension declared exactly once", "spec: uniqueness of code names",
 "spec: no code binding through text", "spec: extension action binding"]),
"code reference resolved": ("a pack item's code reference resolved to a kind and function", [
 "code reference resolved and composed", "spec: resolution of a code reference", "spec: code a pack item may reference", "spec: code an ecosystem may name", "spec: kinds of form and reader references",
 "spec: project pack code list rejected", "spec: type-service code entry"]),
# ---------- engine functions / calling code ----------
"engine functions and pack checks by name": ("the table of engine functions and check extensions, called by name", [
 "engine functions and pack checks by name", "engine function table", "engine functions constructed", "an engine function or check extension called by name",
 "calling an engine function or pack check by name", "function or extension called by name", "engine function signature"]),
"engine function call contract": ("one action request in, one action response out, for engine functions and check extensions", [
 "engine function call contract", "contract of engine functions and extensions", "^the contract of engine functions and pack extensions", "spec: action request and response contract",
 "check code signature", "one check call"]),
"engine function run as an action": ("an engine function or pack extension run as a rule's action (panic caught)", [
 "engine function run as an action", "pack extension run as an action (panic caught)", "spec: check extension runs at triggers"]),
"forge internal entry": ("`forge internal <function>`: a function or extension run on the request JSON from stdin, answer on stdout", [
 "^`forge internal <function>`", "answer of an internal entry", "exit of an internal entry", "run of an internal entry", "forge internal subcommands",
 "json a hidden command got on stdin"]),
"lock-sync engine function": ("the lock-sync engine function: a lock in step with its manifest", ["lock-sync engine function"]),
"lock-updated engine function": ("the lock-updated engine function: dependencies a lock change updated", ["lock-updated engine function", "lock-updated dependencies shown", "dependencies changed that no changed lock line names"]),
# ---------- action request / response (sdk) ----------
"action request": ("the request a check's code receives: rule, unit, change, declared inputs", [
 "action request", "action request of a function or extension", "unit request of an action request"]),
"request about a unit": ("what a request holds about its unit, handed to pack code (UnitRequest)", [
 "action request about a unit handed to pack code (unitrequest)", "what a request holds about its unit", "request to pack code about its unit", "unit request of a setup request"]),
"declared inputs of a request": ("the roles, facts, data and tools a request holds only when the code entry declared them", [
 "declared slots of an action request", "what a request holds only when declared", "undeclared slot asked", "spec: declared inputs of a code entry", "spec: declared inputs of an action request",
 "what an action's code entry declared", "data a code entry declares"]),
"file listing in a request": ("the unit's file listing, dependencies and pack settings carried by a request", [
 "file listing in an action request", "spec: file listing and settings in a request"]),
"action request scratch directory": ("the scratch directory made for one call of pack code", ["action request scratch directory", "directory made for a call", "run files of a call"]),
"action response": ("the response pack code returns: candidates, notes, how it ended", ["whether code ran", 
 "action response", "response of a code that ran", "response of a code that could not work here", "response with a note added", "spec: action that cannot work"]),
"action response read as findings": ("the engine turning an action response into candidates of the running rule", [
 "action response read as findings", "candidates of an action response", "spec: candidate fields kept"]),
"attribution of an action response": ("how a response's candidates are attributed (self or by file)", [
 "attribution of an action response", "spec: attribution of an action response", "how candidates are attributed"]),
"json schemas of the action request and response": ("the JSON schemas of the action request and response", ["json schemas of the action request and response"]),
"request part read as a type": ("a part of a request (settings, with, value, data) read into a pack code type", [
 "request part read as a type", "pack settings read as a type", "declared data read as a type", "declared data read as a type (setup)", "data shape mismatch", "pack data unusable by its code"]),
"pack settings handed to an extension": ("the pack's settings section given to an extension's request", ["pack settings handed to an extension"]),
"declared data": ("the merged entries of every loaded pack's data file of a name, given to the code that declares it", [
 "^declared data: the merged entries", "declared data of a call", "data entry `<data>.<key>`", "data entry of a request"]),
"severity of the request's rule": ("the severity of the rule a request is for", ["severity of the request's rule", "rule severity of a call", "rule an action is for"]),
"change as pack code reads it": ("the change as a request gives it: text now, text at base, existed, changed", ["path in the unit now", 
 "the change as an action request reads it (now, base, existed, changed)", "the change as pack code reads it (text now, text at base, existed, changed)",
 "moments of a request", "change of a request", "what a function reads of the change", "text of a file at the base", "text of a unit file now", "whether the base had a file",
 "whether a unit file exists now", "whether the change changed a path"]),
"trigger of a run": ("what triggered a run (after edit, at stop, by hand) as requests carry it", [
 "trigger of a run", "trigger as a check entry's runs word", "trigger kinds a check extension runs at", "spec: trigger of a forge check"]),
"whether a call may download": ("whether a pack code call may download", ["whether a call may download"]),
"setup action request": ("the request a setup action's code receives", ["setup action request", "request to a setup action's code", "call of a setup action", "one setup action call"]),
"setup action contract": ("the setup-action kind: request in, proposal of packages and edits out", [
 "the contract of a `setup-action`", "setup-action code signature", "what a setup action proposes"]),
# ---------- candidates / notes (sdk) ----------
"candidate built by pack code": ("a finding pack code reports before the run decides what it means: at a file, a line, or nowhere", [
 "candidate built by pack code (at a file, at a line, nowhere)", "finding before the run decides what it means (candidate)", "finding before disposition", "candidate about a file as a whole",
 "candidate about no file", "where a candidate is", "the nowhere location word", "other files a finding is about (default none)"]),
"candidate of a tool finding": ("a tool finding pack code relays as a candidate at its file, line and column", ["column of a finding relayed by pack code", "toolfinding to candidate at its line", "candidate of a reader finding (file, line, code)", "candidates of a lint operation at their lines"]),
"note for the person": ("a note pack code gives the person, with its kind", ["note for the person", "note kind", "sdk note of a kind for pack code"]),
"sdk mirror of core output kinds": ("the SDK's own severity and note kind and their conversions to and from core's", ["weight of a candidate", 
 "sdk mirror of core output kinds (severity, note kind) and their conversions", "core note kind of an sdk note kind", "core severity / note kind of an sdk one", "core severity of an sdk severity",
 "sdk note of a core note", "sdk value of a core note or severity"]),
"failure met through the sdk": ("the failures pack code meets through the SDK", [
 "failure met through the sdk", "^the failures pack code meets through the sdk", "sdk failure in pack code", "failure of a library function", "failure typed as string"]),
# ---------- sdk tools ----------
"tool run for pack code": ("a declared tool's operation run on pack code's behalf: the call, the resolved tool and its answer", [
 "^running a declared tool from pack code", "^running a declared tool: pack code names", "a declared tool's operation run for pack code", "call of a declared tool's operation and its answer",
 "answer of a pack code's tool call", "tool run by a pack extension", "spec: extension runs tools by operation", "^the sdk's tool port over this crate", "sdk tool port"]),
"answer of a skipped call": ("the answer pack code gets when its tool call was skipped", ["answer of a skipped call"]),
"note of an unavailable tool given to pack code": ("the note pack code gets when a tool it declared is unavailable", [
 "note of an unavailable tool given to pack code", "tool unavailable to pack code", "spec: case with unavailable tool fails"]),
"resolved tool command line": ("a declared tool as the run resolved it: program, arguments, version", ["resolved tool command line", "resolved declared tool", "declared tool as resolved"]),
"reading of a tool operation run": ("how an operation's run is read for a reader or pack code (placeholders, writes, report, keep)", ["codes a reader's keep names", 
 "reading of a pack code's operation run", "reading of a tool operation run for a reader (placeholders, writes, report, keep)", "reading of an operation run for a reader"]),
"what a failed tool answer says": ("the text and success of a tool answer an engine function reads", ["what a failed tool answer says", "whether a tool answer succeeded"]),
"files a reader writes for a run": ("the files a tool reader writes before its run", ["files a reader writes for a run"]),
# ---------- ports ----------
"ports of a pack code call": ("the World's ports pack code may use during a call", [
 "ports a pack code call may use", "ports of a pack code call", "^the world's ports pack code may use", "port limits"]),
"where pack code reads the repository": ("the view through which pack code reads a directory's files, never outside it", [
 "where pack code reads the repository", "^reading the files of one directory", "path escapes the read directory", "file unreadable at a path"]),
# ---------- sdk: type service ----------
"type-service contract": ("how a language's server starts and is configured, and the questions the type service asks it", [
 "^the contract of a `type-service`", "ty type-service code", "typescript type-service code", "^the python pack's `type-service` code", "^the typescript pack's `type-service` code"]),
"type server skeleton": ("the one type-server skeleton both packs' type-service code runs on", [
 "^the one type-server skeleton", "^what the `type-service` code of both packs shares", "type server dependencies directory (trait)", "type server dollar identifiers (trait)", "type server module path separator (trait)"]),
"question a where asks": ("a type question of an ast-grep `where`: the metavariable and the type spec it must hold", [
 "question a where asks", "type question a where asks", "what a question asks", "what a type question asks", "type or declaration spec"]),
"whether a where question holds": ("whether what the server found for a metavariable holds the question's spec", [
 "whether a where question holds", "whether a type spec holds of what a server found", "verdict of each type-question match", "answer for one match"]),
"what a server found for a metavariable": ("the types a server found for one metavariable", ["code a metavariable is bound to", "what a server found for one metavariable", "what a server found per metavariable", "one question's metavariable span"]),
"tsserver protocol": ("tsserver's wire, document sync and answers behind TsProtocol", ["^tsserver (typescript 5 and 6)"]),
# ---------- sdk: ecosystem contracts ----------
"ecosystem code contracts": ("the contracts of an ecosystem's code: form, lock-reader, probe, prepare, write-deps", [
 "^the contracts of an ecosystem's code", "form code signature", "lock-reader code signature", "probe code signature", "prepare code signature", "write-deps code signature", "modules code", "names code", "scoped names code",
 "pep503 names code", "python modules code", "python-modules code"]),
"what a form reads": ("what a form code is given: one manifest entry", ["what a form code reads (form input)", "what a form reads", "what a form reads as pack code receives it", "manifest entry read with a form", "shape of what a dependency form reads"]),
"what a probe says of an environment": ("what a probe is given and what it reports of an environment", ["what a probe is given", "what a probe says of an environment"]),
"what a prepare is called with": ("what an ecosystem's prepare is given", ["what a prepare is called with"]),
"what write-deps is called with": ("what an ecosystem's write-deps is given, and the file it writes", ["what write-deps is called with", "file write-deps writes"]),
"sandbox value contract": ("a value of this machine a sandbox policy names as {name}, found by pack code", [
 "^the contract of a `sandbox-value`", "sandbox-value code signature", "what a sandbox value is called with", "what a sandbox value found", "a sandbox value found on this machine",
 "spec: sandbox value from extension"]),
"dependency version": ("a dependency's version as pack code reads it: a version, the lowest a range admits, or unknown", [
 "^dependency versions as pack code reads them", "a dependency's version", "dependency version as json", "dependency version as text", "dependency version from json", "dependency version of a text"]),
"whether a version is in a range": ("whether a version satisfies a range", ["whether a version is in a range", "whether a dependency version is in a range"]),
"lowest version a range admits": ("the lowest version a version range admits", ["lowest version an npm range admits"]),
"sdk contract types": ("the crate the pack-code contract is written in: its root and public surface", [
 "sdk contract types", "crate root of the pack-code contract", "layer 3 of forge: the contract pack code is written against (architecture.md invariant 5)", "public surface of forge-sdk", "public path of an item of forge-sdk"]),
# ---------- ecosystems: python version notations ----------
"python version notations": ("PEP 440 specifiers, Poetry/Pipenv constraints, PEP 508 requirements and requirements files, read into ranges", [
 "^python's version notations"]),
"pep 508 requirement": ("a PEP 508 requirement: its name and specifier", [
 "pep 508 requirement", "name and specifier of a pep 508 requirement", "name of a pep 508 requirement", "name a pep 508 requirement names", "declared dependency of a pep 508 requirement", "requirement line regex"]),
"requirements of a requirements file": ("the requirements a pip requirements file lists", [
 "requirements of a requirements file", "name and entries of pep 508 requirements / requirements files", "how a requirements file's entries are read", "dependencies of a requirements file form", "dependencies of a requirements list form"]),
"range of a pep 440 specifier": ("the version range a PEP 440 specifier allows", ["range of a pep 440 specifier"]),
"lowest version of a pep 440 specifier": ("the lowest version a PEP 440 specifier allows", ["lowest version of a pep 440 specifier", "lowest version of a pep 508 requirement"]),
"range of a poetry/pipenv constraint": ("the version range a Poetry or Pipenv constraint allows", ["range of a poetry/pipenv constraint"]),
"lowest version of a poetry/pipenv constraint": ("the lowest version a Poetry or Pipenv constraint (string or table) allows", [
 "lowest version of a poetry/pipenv constraint", "lowest version of a poetry/pipenv constraint value", "lowest version of a poetry/pipenv value", "constraint string of a poetry/pipenv value"]),
"dependencies of a poetry/pipenv constraints table": ("the dependencies a Poetry/Pipenv constraints table declares, without non-package keys", [
 "dependencies of a poetry/pipenv constraints table", "constraint names that are no package", "constraint table non-package names", "poetry constraint table keys", "pyproject poetry constraint keys", "poetry constraint tables of a pyproject"]),
"python language dependency": ("the `python` dependency a project declares (requires-python, classifiers, setup.py, named versions)", [
 "python language dependency name", "python language dependency of a pep 440 specifier", "python language dependency of a setup.py", "python language dependency of named versions",
 "python language dependency of requires-python", "python language dependency of trove classifiers", "the language as a dependency name", "python classifier version regex", "python_requires regex"]),
"python ecosystem code": ("the python pack's ecosystem code (pypi): requirements, constraints, locks, names", ["^the `python` pack's ecosystem code", "ecosystem pypi"]),
"typescript ecosystem code": ("the typescript pack's ecosystem code (npm): ranges, pinned package manager, locks", ["^the `typescript` pack's ecosystem code"]),
"locked versions of a lock": ("the resolved versions a lock file lists, per lock format", [
 "locked versions of a [[package]] toml lock", "locked versions of a bun.lock", "locked versions of a package-lock.json", "locked versions of a pipfile.lock", "locked versions of a pnpm-lock.yaml",
 "locked versions of a yarn.lock", "locked entry of a name and version", "lock read with a lock-reader", "package a lock resolves"]),
"dependencies of an npm ranges form": ("the dependencies package.json sections declare with their ranges", ["dependencies of an npm ranges form", "dependencies of a package.json", "package.json dependency sections"]),
"pinned package manager": ("the package manager a package.json pins: its name and version as a dependency", ["dependency of a pinned package manager", "name and version of a package manager pin"]),
"pep 503 normalised name": ("a package name in PEP 503 normal form", ["names compared as written", 
 "pep 503 normal form of a name", "pep 503 normalised name", "pep 503 normalised name of a distribution", "pep 503 normalised package name", "pep503 separator run regex",
 "package name normalised by an ecosystem", "package name as an ecosystem compares it", "spec: package name comparison"]),
"whether a name matches a scope wildcard": ("whether a package name matches a scoped wildcard `@scope/*`", [
 "whether a dependency name matches a declares entry (scope wildcard @scope/*)", "whether a name matches a scope wildcard (@scope/*)", "whether a package name matches a scope wildcard (@scope/*)",
 "prefix a scoped wildcard name stands for", "prefix a wildcard package name stands for"]),
# ---------- ecosystems: python modules / environment ----------
"python-modules code": ("what an installed distribution provides, from its dist-info metadata", ["^modules `python-modules`", "modules of a distribution by its name", "modules installed distributions provide"]),
"top-level modules of installed distributions": ("the top-level modules installed distributions provide (top_level.txt, RECORD)", [
 "top-level modules of installed distributions", "installed distributions and their top-level modules", "top-level module of a record line", "top-level modules of a dist-info",
 "distribution name of a dist-info directory", "distributions whose modules differ from their name", "installed distributions of site-packages", "installed distributions' requirements and module owners",
 "distributions and local folders in package directories", "what package directories hold"]),
"python-sysconfig probe": ("the environment at a path, as its interpreter reports it: prefix, version, package directories", [
 "^probe `python-sysconfig`", "environment a python interpreter reports", "environment probed from its interpreter", "snippet printing an environment's prefix, version and package dirs",
 "python interpreter paths probe script", "spec: probe of a found environment"]),
"timeout of an interpreter probe": ("how long an interpreter probe may run", ["timeout of an interpreter probe", "python interpreter probe timeout"]),
"interpreter of an environment": ("the Python interpreter inside an environment's directory", ["interpreter of a python environment", "interpreter of an environment path"]),
"package directories of a python environment": ("the site-packages directories of an environment", [
 "package directories (site-packages) of a python environment", "site-packages directories of an environment", "site-packages files of a virtual environment", "site-packages of an environment"]),
"python-paths prepare": ("a copy of the project with its virtual environments linked (a base tree) and its PYTHONPATH", [
 "^prepare `python-paths`", "pythonpath of a base tree copy", "pythonpath variable name", "paths a site-packages file adds", "paths a virtual environment adds", "variable the copy's paths go in", "variable a copy's runs set"]),
"whether a venv imports project code from the working tree": ("whether a base copy's environment leaks project modules from the working tree", [
 "whether a venv's python imports project code from the working tree", "snippet listing project modules a venv imports from the tree", "python project-module leak script", "python import probe module",
 "test environment not isolated", "why a copy cannot be isolated"]),
"reach of a type service": ("which installed packages a Python file can see (reach), for unresolved imports", ["whether a distribution requires one of wanted, transitively", 
 "reach of a type service", "what answering reach needs", "whether the service's environment was found", "^whether a python file can see a package's types", "whether a file can see a package's types"]),
# ---------- ecosystems: docker ----------
"docker socket of this machine": ("this machine's Docker socket, as Docker itself defines it, and the sandbox paths it needs", [
 "^the `docker` pack's code", "^looking up docker's socket", "docker socket of this machine", "docker socket candidate paths", "docker socket sandbox value", "docker-socket data entry",
 "docker sandbox-values data file", "sandbox paths of the docker socket", "well-known docker socket", "socket named by docker_host", "socket path of a docker endpoint", "docker cli current context"]),
"whether a docker daemon answers ping": ("whether a Docker daemon answers a ping within its time", [
 "whether a docker daemon answers ping", "docker daemon ping", "docker daemon ping timeout", "how long a daemon has to answer ping", "probe limits"]),
# ---------- ecosystems: typescript text scanning ----------
"typescript declarations read as text": ("TypeScript declarations read as text: the name declared at a position, where a name is", [
 "^reading typescript declarations as text", "^the name declared at an offset", "declared name at an offset", "declared name at an offset (typescript)", "where a type is declared", "type alias heads before an offset"]),
"names a type is made of": ("the names a type expression or alias body is made of, and those a class header extends", [
 "^the names a type is made of", "names a type alias body is made of", "names a type expression is made of", "names a class or interface header extends", "type reference's last name and end"]),
"code bytes of typescript source": ("TypeScript source walked byte by byte skipping strings and comments", ["byte at an offset", "whether => is at an offset", "last occurrence of a needle before an offset", 
 "ts code bytes iterator", "code bytes iterator", "code byte with its offset", "next code byte", "last code byte before an offset", "next code offset past whitespace and comments",
 "offset past a bracket group", "offset past a group, string or byte", "offset past type arguments", "end of a js string literal", "whether a byte is a js quote"]),
"identifier at an offset": ("the identifier at or after an offset, by identifier characters", [
 "identifier at an offset", "identifier at an offset (identifier characters)", "first identifier at or after an offset", "identifier character", "identifier start character"]),
"whether identifiers take a dollar": ("whether a language's identifiers include `$`", ["python identifiers take dollar", "typescript identifiers take dollar"]),
"typescript declaration keywords": ("the keywords that start a TypeScript declaration", ["ts declaration keywords", "typescript declaration keywords"]),
"typescript type words": ("TypeScript type words that name no declaration", ["ts type words naming no declaration", "typescript type words"]),
"type alias body end": ("where a type alias body ends", ["end of a type alias body", "whether trivia ends a type alias body", "whether a statement ends before an offset"]),
"whether an offset is in an import clause": ("whether an offset lies in an import clause", ["whether an offset is in an import clause (typescript)"]),
"module path without its extension": ("a module path or specifier with its source extension stripped", [
 "module path without its extension", "module path of a js/ts specifier without its extension, and the source extensions", "module path of a relative js/ts specifier", "module a relative specifier names"]),
"typescript source extensions": ("the file extensions of TypeScript and JavaScript sources", [
 "typescript source extensions", "js/ts source extensions", "typescript entry point source extensions"]),
"module path separator": ("the separator of a module path in a language", ["python module path separator", "typescript module path separator"]),
"dependencies directory of a language": ("where a language's installed packages live", ["dependency install directory of a path", "python dependencies directory", "typescript dependencies directory"]),
"typescript type-context syntax kinds": ("the syntax kinds that mark a type-only context", ["typescript type-context syntax kinds", "type-only syntax kinds"]),
# ---------- ecosystems: python syntax ----------
"python syntax trees": ("Python syntax trees through ast-grep, read the way Python's ast reads them", ["the one node of an iterator", "named nodes below a node breadth first", "1-based line of a node", 
 "^python syntax trees (tree-sitter", "syntax tree of a python module", "parsed python module", "python node", "parsed tree of a path"]),
"parsed project python files": ("the parsed trees of the unit's or project's Python files", [
 "parsed project files", "parsed project python files", "parsed trees of the unit's python files"]),
"statement of a body": ("a statement of a module or class body as Python sees it", ["statement of a body as python sees it", "statements of a module or body"]),
"python source structure read by text": ("Python source structure read by text where the syntax tree reader exists", ["whether a definition is in a class body (text indentation)", 
 "python source structure read by text where the syntax tree reader exists", "python source scan skipping strings and comments", "end of a python logical line", "end of a python string literal on its line"]),
"modules a python text imports": ("the modules a Python source imports", [
 "modules a python text imports", "python's import statements, read as text", "spans of python import statements", "imports of a file cached by stamp"]),
"file of a dotted python module": ("the project file(s) of a dotted Python module name", ["file of a dotted python module", "files of a dotted python module", "project files of a python module"]),
"python escape sequences decoded": ("a Python string literal's escape sequences decoded", ["python escape sequences decoded"]),
"value of a string constant": ("the text of a string constant or literal node", ["value of a string constant", "value of one string literal"]),
"items of a display": ("the items of a list, tuple or set display", ["items of a list or tuple display", "items of a list, tuple or set display", "string items of a display"]),
"whether a node is a definition": ("whether a node defines a function or a class", ["whether a node is a class definition", "whether a node is a function definition"]),
"value of a plain assignment": ("the value assigned to a target by a plain assignment", ["value of a plain assignment to a target", "assignment statement", "node as an assignment"]),
"body of a top-level python function": ("the body of a top-level Python function", ["body of a top-level python function", "body of a top-level python function (text)"]),
"last name of an expression": ("the last name of a dotted expression", [
 "last name of an expression", "trailing identifier of an expression", "last segment of a dotted name", "member name after a dot", "dotted name of a name chain"]),
"python class creation hooks": ("the class-creation hooks a class gets", ["class creation hooks", "python class creation hooks"]),
"deprecation warning classes": ("the warning classes that count as deprecations, project ones included", [
 "deprecation warning classes", "python deprecation warning classes", "deprecation categories and warners of the project", "whether a node names a deprecation category", "whether a warn call's category is a deprecation"]),
"whether code warns with a deprecation": ("whether a call, decorator or definition warns with a deprecation", [
 "whether a call warns or wraps with a deprecation", "whether a node warns with a deprecation", "whether a decorator deprecates", "whether a def or class is decorated with a deprecation",
 "whether a module keeps a name importable with a warning", "what warns in the project"]),
"literal names of __all__": ("the names a module's __all__ lists, appended or extended", ["literal names of __all__", "names __all__.append/extend adds", "tree and __all__ of a module"]),
"whether a python name is private": ("whether a Python name is private", ["whether a python name is private"]),
"definitions on a changed line": ("the definitions a changed line holds, by language and side", ["language of a changed file", 
 "definitions a changed line holds", "definitions on a js/ts line (text)", "definitions on a python line (text)", "definitions on one changed line by language", "definitions by side",
 "record a definition by side", "record a parameter by side", "name a non-def python line defines", "name of a definition"]),
"identifiers the change removed or changed": ("identifiers whose definitions the change removed or changed", ["identifiers whose definitions the change removed or changed", "changed identifiers"]),
# ---------- extensions: doc mentions ----------
"doc lines mentioning an id": ("lines of a document that mention an identifier as code (fence-aware)", ["shortest identifier looked for", 
 "doc lines mentioning a changed identifier", "lines of a doc mentioning changed ids (fence-aware)", "whether a doc line mentions an id as code", "whether id is dot-qualified in a text",
 "whether a parameter is used as code in a line", "mentions listed", "mentions listed count"]),
# ---------- extensions: drf ----------
"what a drf view lacks": ("what a Django REST framework view lacks in its permissions", [
 "what a drf view lacks", "what a class says of its permissions", "whether a class is a drf view and gets permissions", "drf view resolution", "whether a permission value restricts",
 "drf permissions hint", "drf open-settings explanation text", "project classes by name", "classes walked for a hierarchy", "class nesting", "positional bases of a class"]),
"default_permission_classes of settings": ("whether the Django settings restrict DEFAULT_PERMISSION_CLASSES", [
 "default_permission_classes values a node sets", "whether settings restrict default_permission_classes"]),
"settings modules django runs with": ("the settings modules Django runs with", [
 "settings modules django runs with", "module django_settings_module is set to", "modules a settings module star-imports", "files a `from m import *` may read"]),
# ---------- extensions: env example ----------
"settings fields of a source": ("the settings fields (pydantic-settings) or keys (Zod env) a changed source declares", [
 "fields of pydantic-settings classes (text)", "keys of a zod env schema (text)", "pydantic settings detector", "pydantic-settings reader", "t3-env settings detector", "zod env reader",
 "settings field", "body lines of settings classes", "settings class body line", "whether a pydantic field has a default", "whether a settings field has a default", "language settings reader"]),
# ---------- extensions: alembic / sql ----------
"alembic revision files": ("the python/sqlalchemy/alembic extensions' shared revision files: which revisions a run examines", [
 "^the `python/sqlalchemy/alembic` pack's extensions", "revision files a run examines", "which revisions are linted", "head revision files", "reported or history migration", "migration file being read",
 "migration reader state", "statements of one migration read"]),
"revision id of an alembic revision file": ("the revision id and down_revision of an Alembic revision file", ["revision id of an alembic revision file", "down_revision value of a revision file"]),
"revision range a revision's upgrade covers": ("the revision range an upgrade's SQL is rendered for", ["revision range a revision's upgrade covers"]),
"what an alembic call says of columns": ("what one SQLAlchemy/Alembic call says of columns", ["what one sqlalchemy/alembic call says of columns", "call arguments", "positional and keyword arguments of a call"]),
"sql statements of a migration": ("a migration's SQL statements, comments out", [
 "sql statements of a migration, comments out", "sql statement", "part of a line outside sql comments"]),
"what one sql statement does to tables": ("what a SQL statement does to tables and columns", ["name after a prefix", 
 "what one sql statement does to tables", "what an alter table does to columns", "column names of a create table", "columns create index statements lead with", "table columns", "table dropped for redefinition"]),
# ---------- extensions: docker / compose / testcontainers ----------
"logical records and stages of a dockerfile": ("a Dockerfile's logical records and its stages", ["logical records and stages of a dockerfile"]),
"whether a dockerfile's final stage runs as root": ("whether a Dockerfile's final stage runs as root, following stages", [
 "whether a dockerfile's final stage runs as root", "max from stage hops", "stage links followed", "images exempt from the non-root rule"]),
"compose default files": ("the compose file names Docker Compose reads by default", ["compose default files"]),
"third-party services of a compose file": ("the third-party services a compose file runs", [
 "third-party services of a compose file", "third-party compose service", "compose services of a unit", "compose services gathered for a language",
 "compose services a language's code uses (service pack active)", "docker/compose pack settings"]),
"repository of an image reference": ("the repository of an image reference without registry, tag or digest", ["repository of an image reference (no registry, tag, digest)"]),
"data image entry": ("a data entry naming an image, its name and contains-text", ["name of a data image entry", "contains-text of a data image entry", "whether an image reference is a data image entry"]),
"testcontainers module of an image": ("the testcontainers module that starts an image's service, per language", ["how modules become packages", 
 "testcontainers module of an image", "image of a testcontainers module", "testcontainers modules and languages", "packages proposed for compose services' testcontainers modules"]),
"whether a language's tests use testcontainers": ("whether a language's test suite uses Testcontainers, and why not", [
 "whether a language's test suite uses testcontainers", "whether a language's tests use testcontainers", "language whose tests use testcontainers", "testcontainers import pattern of a language",
 "why a language's tests do not use testcontainers"]),
"compose-services setup action": ("the compose-services setup action: development packages starting third-party services in tests", ["^the setup action `compose-services`"]),
# ---------- extensions: setup actions pytest / test-runners ----------
"pytest settings setup action": ("the pytest `settings` setup action: a tool's settings in the file it reads them from", ["whether nothing is wanted", 
 "^the setup action `settings`", "proposal of the pytest settings setup action", "names of the settings added", "settings to add", "setting value added"]),
"test-runners setup action": ("the test-runners setup action: per JavaScript test runner, a setup file loaded and random order on", [
 "^the setup action `test-runners`", "proposal of the test-runners setup action", "test runner", "runner versions", "setup file and its name", "setup file package", "setup file package of the test runners",
 "load of an optional setup file"]),
"planned edit of a runner's config": ("a runner's config edited to load the setup file and turn random order on, by config kind", [
 "^a runner's config edited to load the setup file", "planned edit of a runner's config", "planned runner edit", "where settings go per config kind", "whether an edit loads the setup file", "whether an edit shuffles"]),
"tool's settings file": ("the settings read from the first config place that holds them, and its text with settings added", [
 "^the tool's settings file", "how a tool keeps settings", "file of a settings place", "place of a test runner's settings object", "settings target of a level", "candidate settings files of an entry point"]),
"setting in several forms": ("a setting written in one of several forms, and whether the project has it", [
 "setting in several forms", "forms of a setting", "whether the project has a setting in one of its forms", "whether a settings key is set", "words of settings"]),
"setting value": ("a setting value from JSON and its text", ["setting value of a json value", "text of a setting value"]),
"plugin settings": ("the settings a plugin brings and whether options switch it off", [
 "settings a plugin brings", "whether a plugin brings settings", "whether the project has a plugin's settings", "plugin offered", "option switching a plugin off", "whether options turn a plugin off",
 "whether options have a name"]),
"append unless present": ("adding an item, export or line only when it is not already there", [
 "append unless present", "item added once", "item appended once (append unless present)", "export added once"]),
"order kept where already set": ("an existing order kept when settings are added", ["order kept where already set"]),
"package added as a test dependency": ("a manifest with test dependencies added", [
 "package.json with test dependencies added", "pyproject.toml with test dependencies added", "package a setup action needs", "manifest packages cannot be added to", "test packages not declared"]),
"version of a package the project runs": ("the version of an installed package the project runs, from its manifest", [
 "version of a package the project runs", "directory of an installed package"]),
# ---------- extensions: public api ----------
"exports of a module": ("the names a JS/TS module exports: listed, default, namespace re-exports", ["module text", "package modules reader", 
 "exports of a module", "exports of a js/ts module", "listed exports of a module", "default exports of a module", "namespace re-exports of a module", "declared exports of a module", "exported name",
 "export at an offset", "whether an export aliases another", "string targets of an exports value"]),
"source files of a package's entry points": ("the source files a package's entry points may come from", ["source files of a package's entry points", "source files a built entry point may come from"]),
"whether an export carries @deprecated": ("whether a JSDoc before a declaration or export holds @deprecated", ["whether an export carries @deprecated", "whether a jsdoc before an offset has @deprecated"]),
"public api removal hint": ("the hint and agent text for a removed public name", ["public api removal hint", "agent hint text of a removed public api", "candidate of a deleted module with public names"]),
# ---------- extensions: whole-project python checks ----------
"whole-project python checks support": ("what condor and import-linter share: files of a kind, a base copy, findings placed at files", [
 "^what the whole-project checks of the `python` packs share", "attribution of a whole-tree run's findings against its base", "tree as it was at the base for a whole-tree run", "shadow-file arguments of the base tree",
 "no-import entries of the base tree's run", "file a whole-project finding is reported in", "line of a whole-project finding", "identity of a whole-project finding across runs"]),
"condor finding": ("one condor finding: file, line, identity, whether it blocks", ["kinds another rule reports", 
 "condor finding", "file of a condor finding", "line of a condor finding", "identity of a condor finding across runs", "whether a condor finding blocks", "whether a condor finding's file is judged",
 "condor exclude arguments", "condor unused-code hint"]),
"broken contracts of lint-imports' report": ("the broken import contracts read from lint-imports' report", [
 "broken contracts", "broken contracts of a report", "broken contracts of lint-imports' report", "broken contracts read from lint-imports' report text", "lint-imports broken exit", "lint-imports kept exit",
 "lint-imports run on a tree", "whether the change edited the contracts"]),
"import chain breaking a contract": ("an import chain breaking a contract and the files and line it is placed at", ["line numbers of a link", 
 "import chain breaking a contract", "chain with its files", "chain placed at its module files", "candidate of a placed chain", "file a placed chain is reported in", "files a placed chain is about",
 "line of a placed chain", "identity of a chain across runs", "import of a chain"]),
# ---------- extensions: new-deps ----------
"lookup of a dependency on its registry": ("a new dependency looked up on its registry (PyPI or npm) and what it says", ["ecosystem asked", 
 "lookup of a dependency on its registry", "registry lookup result", "registry json document of a url", "lookup run state", "npm lookups of a change", "pypi lookups of a change",
 "^npm: the names a changed `package.json` gains", "^pypi: the names a changed `pyproject.toml` gains", "largest registry document", "largest registry document read"]),
"facts of a registry document": ("the facts a PyPI project or npm package document gives (release times, publishing evidence)", [
 "facts of a pypi project document", "facts of an npm package document", "npm package facts", "pypi project facts", "findings of npm facts", "findings of pypi facts", "publishing evidence"]),
"registry url and replacing env var": ("a registry's base URL and the variable that replaces it", ["registry url and replacing env var", "registry base url replaced by an env var"]),
"npm registries": ("the registries .npmrc names and whether a name is looked up at npm's public one", [
 "registries .npmrc names", "registries .npmrc names (package dir, then repository)", "whether a name is looked up at npm's public registry", "whether a registry url is npm's public one",
 "names a private index or non-index source serves"]),
"registry name and range of an npm spec": ("the registry name and range an npm spec gives", ["registry name and range of an npm spec", "npm package spec regex", "package and spec"]),
"newest version a range allows": ("the newest published version a range allows", ["newest version a range allows"]),
"dependency names a pyproject declares": ("the dependency names a pyproject.toml declares", [
 "dependency names a pyproject.toml declares", "dependency names of a pyproject", "pyproject requirement keys", "pyproject requirement list keys"]),
"release cooldown": ("how long a release must be published before a new dependency may use it", ["length of the supply-chain release cooldown", "whether a time is within the cooldown"]),
# ---------- extensions: openapi / helm / tflint / kube ----------
"openapi document by its content": ("whether a file is an OpenAPI document, by the version near its top", [
 "bytes searched for the openapi version", "openapi version head bytes"]),
"relative $ref targets of a document": ("the files a document's relative $refs point at, now or at base", ["relative $ref targets of a document", "files a document $refs, now or at base"]),
"openapi lint candidates on added lines": ("lint candidates of an OpenAPI document kept on added lines", ["openapi lint candidates on added lines", "whether added lines hold an output value"]),
"oasdiff breaking candidates against the base": ("breaking changes oasdiff reports against the base document", ["oasdiff breaking candidates against the base"]),
"redocly config file": ("the redocly config file name", ["redocly config file", "redocly config file name"]),
"spectral ruleset files": ("the spectral ruleset file names", ["spectral ruleset file names", "spectral ruleset files"]),
"chart-level candidate": ("a candidate about a Helm chart as a whole", ["chart-level candidate"]),
"what a kubeconform resource result becomes": ("the candidate a kubeconform resource result becomes", ["what a kubeconform resource result becomes"]),
"tflint rulesets": ("the provider rulesets tflint enables, from the lock and the config template", [
 "provider rulesets tflint enables", "rulesets a lock file lists", "ruleset in use", "lock entry naming a tflint ruleset's provider", "template filled with a ruleset's name, provider, version", "tflint plugin layout",
 "terraform lock file name"]),
# ---------- extensions: snapshot / test blocks ----------
"sources a snapshot test imports": ("sources a snapshot test imports and whether it compares output with snapshots", [
 "sources a snapshot test imports", "whether a test compares output with snapshots", "stale snapshot hint"]),
"test and support blocks of a source": ("a test file's test and support blocks, per language, compiled from the catalog", [
 "test and support blocks of a source", "test blocks compiled from the catalog", "test blocks per language", "block of a test file", "one edited test block", "what became of a test block",
 "whether a path's language has test blocks", "language grammar and compiled test block rules", "debug form of test blocks", "support block name length", "blocks a change edited or removed", "block text without formatting",
 "metavariable naming a block", "one block rule match"]),
# ---------- ecosystems: lsp / ast-grep ----------
"language server protocol client": ("the LSP client for any server a tool file declares: start, initialise, open files, ask", ["^the language server protocol, for any server"]),
"char boundary at or before an offset": ("the char boundary at or before a byte offset, for LSP positions against byte offsets", [
 "char boundary at or before an offset"]),
"ast-grep rule compiled for a grammar": ("an ast-grep rule compiled for a language grammar", [
 "ast-grep rule compiled for a grammar", "rule compiled for the job's grammar", "load-time check of an ast-grep rule"]),
"matches of an ast-grep rule": ("the matches of an ast-grep rule in a source", ["matches of an ast-grep rule in a source", "one ast-grep match", "ast-grep match with a where"]),
"linked grammars": ("the language grammars this build links, by name", [
 "linked grammars", "linked grammar by name", "grammars this build links", "names of the linked grammars", "grammars and ast-grep check port", "grammars port given to the loader"]),
# ---------- ecosystems: declarations / ecosystem.yaml ----------
"ecosystem declaration": ("an ecosystem.yaml declaration read and merged by rank", ["names declared before", 
 "ecosystem declaration", "merged ecosystem declarations", "one read ecosystem.yaml", "ecosystem.yaml files read", "names one ecosystem.yaml declares", "names ecosystem files declare",
 "ranked entries ordered, project replacing bundled at a rank", "ranked entries per ecosystem", "ranked entry with its declaration", "ranked entry with where it was declared", "one ecosystem compiled",
 "ecosystem index compiled", "spec: ecosystem id declared once"]),
"dependency a manifest declares": ("a dependency a manifest declares, by key and form", [
 "dependency a manifest declares", "dependency keys a manifest declares (package.json sections, pyproject keys)", "manifest file names", "key and form of a dependency source", "one dependency source",
 "dependency source", "whether the unit declares a dependency", "unit's dependencies of an ecosystem"]),
"lock files of a package manager": ("the lock files a package manager writes and which is read for an ecosystem", [
 "lock files of a package manager", "a lock file versions are read from", "lock file read for an ecosystem", "lock of a manifest with its path", "one lock", "lock file unreadable", "lock that does not parse"]),
"environment entry": ("an ecosystem's environment entry: ways it is found, what it does when none is, how a base copy takes it", [
 "one environment entry", "package manager environment entry", "ecosystem environment lookup", "one way of finding an environment", "what an environment entry does when none found",
 "how a base copy takes an environment", "environment base", "hoisting directory of an environment", "spec: environment entry chosen for a unit", "spec: ways an environment is found",
 "spec: one environment for every reader in a run", "environment entry manager is a value of its ecosystem's manager fact"]),
"environment probe and prepare code": ("the probe and prepare code an environment entry names", ["environment probe and prepare code", "ecosystem environment with prepare", "ecosystems with an environment"]),
"base tree environment": ("an environment rebuilt in a base tree from links to its packages", ["environment rebuilt from links to its packages", "environment rooted at a directory"]),
"environment activation": ("an environment's activation: exports and context lines for the agent's shell", [
 "environment activation", "environment activation exports and context lines", "environments activated in the agent's shell", "agent shell activations", "what the agent's shell activates"]),
"how an installed manifest names a package": ("how an installed package's manifest gives its name and version", [
 "how an installed manifest names a package", "how an installed package's manifest gives name and version", "version an installed package manifest gives", "version of an installed package from its manifest"]),
"how an ecosystem installs packages": ("how an ecosystem installs packages and what installs a rule test project's", ["how an ecosystem installs packages", "what installs a rule test project's packages", "install marker of an npm or pypi install"]),
"ecosystems a case's tools read": ("the ecosystems a rule test case's tools read", ["ecosystems a case's tools read"]),
"rule-test manifest": ("the manifest a pack rule test project is given, per ecosystem", [
 "npm rule-test manifest file name", "python rule-test manifest file name", "test project's npm manifest", "test project's pypi manifest", "package a rule test declares", "case manifests declaring the case packages"]),
"ecosystem code failed": ("an ecosystem code call that failed", ["ecosystem code failed"]),
"language declaration": ("a language's declaration", ["language declaration", "one language"]),
"library entry": ("a library pack entry", ["library entry", "one library"]),
"signals of a fact": ("what the signals of a fact say", ["one signal of a fact", "what a signal says about its fact", "what signals say about a fact", "signals seen per fact", "facts' signals form no cycle"]),
"value of a declared fact": ("the value of a declared fact", ["value of a declared fact"]),
"whether a condition reads the machine": ("whether a condition reads machine facts at run time", ["whether a condition reads the machine", "whether a condition reads the machine (run time)"]),
# ---------- other: regex / patterns ----------
"compiled regular expression": ("a regular expression compiled once (macro), from code or pack data", [
 "compiled regular expression", "compiled regular expression of pack data", "regex compiled once", "regex compiled once (macro)", "regex literal compiled once", "compiled expression of a pattern",
 "editable finder mapping regex"]),
"pattern ready to match": ("a pattern as written, compiled with its options, and its equality and display", [
 "pattern ready to match", "pattern as written", "pattern compiled with case option", "display of a pattern", "equality of patterns", "whether a pattern matches a text", "first groups of a pattern's matches"]),
"grep enforcement run": ("a grep enforcement's patterns run per record", ["grep enforcement run", "grep patterns", "patterns of a grep enforcement per record", "pattern driver file reading"]),
"pattern driver": ("forbid per match, ratchet by counts", ["pattern driver: forbid per match, ratchet by counts", "ratchet direction", "ratchet over per-file counts", "whether a match is dropped by unless"]),
"ast-grep enforcement run": ("an ast-grep enforcement run", ["ast-grep enforcement run"]),
"whether a path is a glob pattern": ("whether a path holds glob wildcards", ["whether a path is a glob pattern", "whether an environment way path is a glob pattern", "whether an environment way path is a pattern"]),
"unit files a glob matches": ("the unit's files a glob matches, and the files of a declared role", ["unit files a glob matches", "files of a declared role", "glob invalid"]),
"placeholder filling of a template": ("a template's {placeholders} filled with values", ["placeholder filling of a template"]),
"shell quoting of a word": ("a word quoted for a shell command line", ["shell quoting of a word"]),
"whole command line": ("a command line shown as the person would run it", ["whole command line"]),
"whether a name occurs as a whole word": ("whether a name occurs as a whole word in a text", ["whether a name occurs as a whole word in a text", "^small text helpers"]),
"lines joined with a trailing newline": ("lines joined, ending with a newline", ["lines joined with a trailing newline"]),
"quoted strings of a text": ("the quoted strings of a text", ["quoted strings of a text", "which quoted strings", "identifier without quotes"]),
"text with comments blanked": ("source text with its comments blanked, offsets kept", ["js text with comments blanked"]),
"file text read lossily": ("a file's text read with invalid UTF-8 replaced", ["file text read lossily"]),
"one value or a list": ("a setting written as one value or a list", ["one value or a list", "list of a one-or-many value"]),
"cycle through a node of a graph": ("a cycle through a node, rendered a -> b", ["cycle through a node of a graph", "graph has no cycle, rendered a -> b", "graph has no cycle, rendered a → b"]),
"identifiers": ("identifiers validated once at the edge, cheap to clone", ["^identifiers: validated once at the edge"]),
"empty json map": ("an empty JSON object value", ["empty json map"]),
"json value invalid": ("a JSON value that does not parse", ["json value invalid"]),
"name the program was invoked as": ("the name the program was invoked as", ["name the program was invoked as"]),
# ---------- other: time ----------
"wall clock": ("the wall clock port: time now, since epoch", ["wall clock port", "wall clock time now", "wall clock time since epoch", "time: the wall clock (for records, logs and freshness)"]),
"calendar arithmetic": ("civil dates against days since the epoch, ISO 8601 times to seconds", [
 "civil date of days since epoch", "days since epoch of a civil date", "seconds since epoch of an iso 8601 time", "utc date of epoch seconds", "seconds in an hour and a day; calendar arithmetic"]),
"seconds in a day": ("the number of seconds in a day", ["seconds in a day", "seconds per day"]),
"seconds in an hour": ("the number of seconds in an hour", ["seconds in an hour"]),
"monotonic clock read": ("a monotonic clock reading", ["monotonic clock read"]),
"milliseconds of a duration": ("a duration in milliseconds", ["milliseconds of a duration"]),
"cpu time of this process": ("the CPU time this process used", ["cpu time of this process"]),
# ---------- other: http / limits ----------
"http limits": ("HTTP connect, body stall and download timeouts and redirect limit", ["http body stall timeout", "http connect timeout", "http download timeout", "http max redirects"]),
"limits of a part of forge": ("behaviour numbers a crate keeps as module constants (download, extension, hook-session/apply/pack)", [
 "download limits", "extension limits", "hook-session/apply/pack limits"]),
# ---------- other: world / env ----------
"the world": ("the only place Forge touches its surroundings, built from this process", [
 "the world: the only place forge touches its surroundings", "world of this process", "world of an environment"]),
"environment snapshot": ("the process environment read once at start into an immutable snapshot", [
 "environment snapshot", "environment snapshot of the process", "environment snapshot of values", "the process environment, read once at start into an immutable snapshot", "environment port", "variables of the environment"]),
"value of a variable": ("a variable's value, empty as unset, raw, or forced to a choice", [
 "value of a variable", "environment variable, empty as unset", "raw value of a variable", "forced choice of a variable", "switch of a variable", "invalid variable value", "environment variable invalid",
 "absolute path held by a variable", "path held by a variable"]),
"this machine's operating system": ("this machine's OS, as policies name it", ["this machine's operating system", "this machine's os as policies name it"]),
"home directory": ("the home directory and its absence", ["home directory", "home directory not found"]),
"claude code configuration directory": ("Claude Code's configuration directory and user settings", ["claude code configuration directory", "claude code user settings"]),
"claude code's executable": ("Claude Code's executable", ["claude code's executable"]),
"claude code minimum version": ("the minimum Claude Code version Forge needs", ["claude code minimum version", "spec: claude code minimum version"]),
"state root": ("the root directory of Forge's state", ["state root"]),
"shared record file name": ("the shared record's file name", ["shared record file name"]),
"executable of this process": ("the path of this process's executable", ["executable of this process"]),
"retries of a busy executable": ("retries when an executable is busy (ETXTBSY)", ["retries of a busy executable"]),
"process identity": ("this process's identity", ["process identity"]),
"process exit code": ("the exit code of an ended process", ["process exit code", "exit code of an ended process"]),
"interrupt handling": ("the interrupting signals held while a process group runs, and the watcher that stops it", ["process group watcher", "signal watcher poll interval", "signals held by a guard", "interrupting signals", "interrupt flags"]),
"process entry": ("the entry point of a process", ["process entry"]),
"working directory at start": ("the working directory at start, and when it is unreadable", ["working directory at start", "working directory unreadable"]),
"starting directory of a command": ("a command's starting directory: CLAUDE_PROJECT_DIR else the working directory", [
 "starting directory of a command", "starting directory of a command (claude_project_dir else the working directory)"]),
"repository the working directory is in": ("the repository a command works on, and git's absence", [
 "repository the working directory is in", "git not installed", "spec: git required", "spec: project command outside git"]),
"file unwritable at a path": ("a file that cannot be written at a path", ["file unwritable at a path", "io failure at a path", "io error of a cache file"]),
"debug log": ("the debug log: one JSON line per command and per process it ran", ["^the debug log (`forge_debug`", "spec: debug log", "run of a command with debug log"]),
# ---------- other: identity of Forge ----------
"program name": ("Forge's program name, in messages, help and generated files", [
 "program name", "program name in messages", "program name of forge", "program name of forge in messages and generated files", "forge program name", "forge's program name",
 "spec: program name in help and version", "spec: two program names"]),
"version of this build": ("the version of this Forge build", ["version of this build", "forge build version"]),
"forge's release repository": ("the GitHub repository of Forge's releases and its URL", ["forge's release repository", "forge's repository url", "default release download url"]),
"forge's own install channel": ("the channel this Forge was installed through", ["forge's own install channel"]),
"platform's release target triple": ("this platform's release target triple", ["platform's release target triple"]),
"npm packages of a release": ("the npm packages and launcher of a release", ["npm packages of a release", "npm launcher of the platform binary", "npm main package", "pypi wheel of the binary"]),
"script install of a release": ("install.sh: download, verify, install, marker", ["script install of a release (download, verify, install, marker)", "install and source-build instructions"]),
"crate layering": ("the layers of Forge's crates and what each owns", [
 "`claude-forge` (also installed as `forge`): layer 6 of forge, the composition root", "layer 0 of forge: what every other crate stands on", "layer 5 of forge: the use cases", "crate root of the use cases",
 "decisions of the composition root"]),
"public surface of a crate": ("the pub items of a crate no other crate names", ["pack code registration and data types", 
 "public surface of consts", "public surface of forge-core", "public surface of forge-ecosystems", "public surface of forge-launcher", "pub items used only inside forge-core"]),
"module dependency direction": ("the direction of module dependencies within a crate", [
 "module dependency direction in forge-cli::(root)", "module dependency direction in forge-ecosystems::typescript", "module dependency direction in forge-sdk::(root)"]),
"one word per concept": ("one name per concept: a type, function or word used for different things across crates", [
 "the word place", "the word verdict",
 "name `dialect` across crates", "name `guard` across crates", "name `holds` across crates", "name `location` across crates", "name `lsp` across crates", "name `match` across crates", "name `node` across crates",
 "name `note` across crates", "name `notekind` across crates", "name `os` across crates", "name `outcome` across crates", "name `path_of` across crates", "name `refusal` across crates",
 "name `resolvedtool` across crates", "name `severity` across crates", "name `stdin` across crates", "name `switch` across crates", "name `text` across crates", "four types named hit, two named tree, two entry, two check"]),
"meaning carried by booleans and parallel options": ("a meaning carried by bool flags or parallel Options instead of a type", ["meaning carried by booleans and parallel options"]),
"spec references in pack data comments": ("spec section references written in pack data comments", ["spec references in pack data comments"]),
"framework names in pack code": ("framework names written in pack code", ["framework names in pack code"]),
# ---------- launcher ----------
"version launcher": ("before any command, the binary runs the Forge release the repository's lock pins", [
 "^the version launcher: before any command", "launcher run before any command", "spec: launcher execs the pinned binary", "spec: launcher outside a project", "spec: launched binary never relaunches",
 "spec: repository found by the launcher", "spec: user commands run the installed forge", "spec: user lock pins nothing", "spec: lock pins the running version"]),
"launcher decision": ("what the launcher does for this process: run here, exec the pinned release, download, refuse", [
 "launcher decision", "launcher decision from the situation", "launcher decision of this process", "what the launcher decision reads", "what this process does after the launcher", "carrying out a launcher decision"]),
"command class as the launcher sees it": ("which command an argument list runs, as far as the launcher cares", [
 "^the command line as far as the launcher cares", "command class as the launcher sees it", "command class of an argument list", "which command an argument list runs", "whether an argument is a flag",
 "whether the arguments are a hook call"]),
"commands the version launcher launches": ("which commands go through the version launcher", [
 "commands the version launcher handles", "which commands the version launcher launches", "spec: commands through the version launcher", "spec: self commands never launched"]),
"launcher's choice when the pin is not cached": ("what a command does when the pinned release is not in the cache", [
 "launcher decision when the pinned release is not cached", "download policy of a command when the pin is not cached", "what a command does when the pin is not cached", "spec: pinned version not cached",
 "hook event that downloads in background", "hook event that downloads in the background"]),
"pin the launcher reads": ("the one field of the shared record the launcher reads: forge = <version>", [
 "^the one field of the shared record the launcher reads", "forge pin key in the record", "spec: launcher reads the lock's first key"]),
"whether the pinned release is cached": ("whether the pinned release is in the cache", ["whether the pinned release is cached", "cache path and lock file of a pinned release"]),
"replacing this process with the cached release": ("exec of the cached pinned release", ["replacing this process with the cached release"]),
"running version of forge in the launcher": ("the running Forge version the launcher compares to the pin", [
 "running version of forge in the launcher", "running forge version", "version of a forge launcher-download caller (running version)"]),
"variable naming the launched version": ("the environment variable a launched release reads its version from", ["variable naming the launched version", "launched version variable"]),
"release download": ("a pinned release downloaded, verified and placed in the cache", [
 "^getting a pinned forge release into", "download, verification and placement of a release binary", "pinned release installed into the cache, waiting for its lock",
 "pinned release installed unless another download holds its lock", "why a pinned release could not be installed", "outcome of a non-waiting download"]),
"release asset name and checksum line": ("a release asset's name and its SHA256SUMS line", [
 "release asset name and sha256sums line of a release", "release archive name and checksum line", "checksum of an asset in sha256sums", "largest sha256sums accepted"]),
"detached download": ("the hidden command and detached process that download a pinned release", [
 "background download command", "hidden background download command", "hidden command words of the detached download", "detached forge download process", "starting the detached download"]),
"launcher note": ("what the launcher tells the person when the command runs here although the lock pins another version", [
 "^what the launcher tells the person", "what became of the pinned release's download", "why no download happened"]),
"refusal of apply --upgrade with a newer pin": ("apply --upgrade refused when the pin is newer than the installed Forge", [
 "refusal of apply --upgrade when the pin is newer than the installed forge", "refusal of apply --upgrade with a newer pin", "whether the installed forge is older than the pinned one", "command the launcher refuses",
 "spec: apply --upgrade"]),
"self update": ("`forge self update`: the installed binary replaced with a release, by install method", [
 "^`forge self update [--version <v>]`", "forge self update command", "spec: self update", "spec: self update keeps pins", "spec: self update up to date", "latest release version", "largest latest file read",
 "largest latest-version file read"]),
"install method of this forge": ("how this Forge was installed, read from its marker", [
 "install method of this forge", "how forge was installed", "spec: self update by install method", "cargo install line", "cargo install line for self-update"]),
# ---------- cli composition ----------
"command line of forge": ("every command, flag and argument of spec 11, as clap parses them", ["one command", 
 "^the command line of spec 11", "forge apply flags", "forge check --all flag", "forge check flags", "forge diff/status flags", "forge exec arguments", "forge explain flags", "forge hook arguments",
 "forge pack subcommands", "forge remove flags", "forge self subcommands", "forge subcommand names", "forge types arguments", "forge use arguments", "name of the use subcommand", "level flags of a setup command",
 "render form of --json", "forms of forge serve", "forge serve words", "serve words of a server", "target of forge serve words", "spec: user and settings-local exclusive"]),
"command dispatch": ("each parsed command dispatched to its use case", ["command dispatch", "command dispatch to its use case"]),
"order of agent refusal, launcher and note routing": ("the order main applies agent refusal, the launcher and note routing", ["order of agent refusal, launcher and note routing"]),
"commands the agent may run": ("the forge commands an agent may run, and the refusal of the others", [
 "commands the agent may run", "forge commands the agent may run", "spec: command-line refusal from an agent", "spec: command-line refusal to the agent", "checks run by hand refused"]),
"exit of a use case": ("how a use case ends: an exit code and text, or an error", [
 "^how a use case ends", "exit code and text of a use case's end", "exit code of a use case's end", "exit of a use case's error", "a use case's output and ending", "unclassified use-case failure",
 "spec: exit codes", "spec: error line and exit", "spec: no exit 3 or 4", "spec: diff exit code", "spec: status exit code", "spec: exit code of forge check", "spec: command stopped by a load issue",
 "spec: pack validate exit and output", "exit and text of a clap error"]),
"stdout closed": ("stdout closed while a command writes", ["stdout closed", "stdout closed error", "spec: closed stdout"]),
"ports of a use case": ("the ports a use case speaks and listens through", ["terminal lines held during a run", 
 "the ports a use case speaks and listens through", "ports of the process", "where a use case's words go", "^forge-app's `out` and `prompt` ports"]),
"context of a command": ("what every use case is given: the World, the registries and the ports, built once by the composition root", [
 "^what every use case is given", "the world, registries and ports of a command", "debug text of a context", "^the adapters between the layers below"]),
"level a command works on": ("finding the level a command works on and loading what every use case reads", [
 "^finding the level a command works on", "project loaded for a command", "level of a setup command", "whether a command works at user level", "what a level is read into", "project config refused",
 "packs do not load"]),
"a level made ready": ("one pass over a loaded level: facts, plan, tools, this machine's side of the desired state", [
 "^one pass over a loaded level", "a level made ready", "a level made ready for runs", "a level read and made ready for commands", "a level read once for setup commands", "one read of a loaded level for setup commands",
 "reading a loaded level and making it ready", "^the steps apply, diff, status, explain and remove share", "desired state not built", "project facts not gathered"]),
"whether a command renders a report": ("whether a command renders its report", ["whether a command renders a report"]),
"terminal prompt port": ("the terminal implementation of the Prompt port", ["terminal prompt port", "tour of apply"]),
"asking the person a question": ("a question to the person at the terminal and their answer", [
 "asking the person a question", "a question to the person", "reply to a question", "the person's answer", "line the person typed", "read with echo off", "label of a no answer", "label of a yes answer"]),
"whether a person can be asked": ("whether a person is at the terminal to be asked", [
 "whether a person can be asked", "whether a person is at the terminal", "the person at the terminal", "no terminal", "no terminal prompt", "no terminal: every question answered no", "no terminal tour",
 "no terminal: tour", "no tour: files stage", "no tour: rules stage", "no tour: tool progress", "no tour: tools stage"]),
"apply's tour": ("apply's tour on the whole terminal: progress bar, sidebar of steps, the step in focus", [
 "^apply's tour on the whole terminal", "apply's tour state and terminal", "spec: apply tour", "tour screen of an attended terminal", "tour screen opened on the terminal", "terminal restored when the tour ends",
 "tour loop until a stage is answered", "draw of the tour", "frame of the tour", "main panel of the tour", "progress bar of the tour", "tour accent colour", "key help line", "tour rows",
 "sidebar of the tour", "sidebar row", "sidebar rows", "sidebar width", "line of a sidebar row", "depth of a tour pack", "depth of a pack"]),
"focus in the tour": ("which step of the tour has focus and how keys move it", [
 "tour stage in focus", "focus and choice on a row", "focus moved up or down", "focus on the stage's next step", "first unanswered file step", "first unanswered pack", "whether arrows can stop on a row",
 "effect of a key", "effect of a key in the tour", "what a key did"]),
"choices of a tour step": ("the choices of a tour step, their labels and what each writes", [
 "choices of a tour step and what each writes", "choice buttons of a step", "choice index of a bind", "colour of a bind", "short word of a bind", "number of choices of a tour step",
 "labels of a pack's or rule's answers", "what each answer writes", "text of a declined or off decision at forge apply"]),
"rules stage of apply's tour": ("the tour stage where rules are answered under their packs", ["rules stage of apply's tour", "spec: rules stage", "spec: rules listed under a pack in the tour"]),
"tools stage of apply's tour": ("the tour stage showing each tool's progress", [
 "tools stage of apply's tour", "tools stage of the tour", "spec: tools stage", "progress of one tool in apply's tour", "progress of one tool in the tour", "look of a tool's progress"]),
"your-files stage of apply's tour": ("the tour stage where file steps are answered", ["your-files stage of apply's tour", "file steps stage of the tour", "spec: your files stage"]),
"text of a capability for forge use": ("what forge use prints for a capability, a catalogue or an unavailable name", [
 "text of a capability for forge use", "text of an unavailable capability for forge use", "capability not available error", "spec: use prints a capability text", "spec: use prints a catalogue listing",
 "spec: use with an unavailable name", "spec: use writes and downloads nothing"]),
"forge types request": ("a forge types question built from an op and fields, and its unreadable-request answer", ["forge types request from op and fields", "unreadable-request text"]),
"what forge serve runs": ("the server a forge serve target runs", ["what forge serve runs"]),
"spec: --yes accepts every setup": ("apply --yes accepting every setup", ["spec: --yes accepts every setup"]),

"unresolved imports of declared dependencies": ("unresolved-import lines a type server reports, matched by the tool file's pattern and dropped for declared dependencies", [
 "import a type server cannot resolve (unresolved-import line)", "unresolved imports of declared dependencies dropped (08.45)", "module root of an unresolved import", "unresolved-import pattern of a tool file"]),
"whether a requirements entry pins an exact version": ("how a requirements file pins its entries and whether a line is unpinned", [
 "how a requirements file pins", "how a requirements file pins its entries", "whether a requirements line is unpinned", "pep 440 pinned version regex"]),
"whether a name is preceded by type": ("whether a TypeScript name follows the `type` keyword", ["whether a name is preceded by type", "keyword `type` read in typescript source"]),
"what a run judges as pack code receives it": ("the coverage of a run (whole unit or the change) as a request carries it", ["what a run judges as pack code receives it", "coverage of an optional change"]),
"dry run of a setup command": ("apply or remove showing what they would do without writing", ["spec: apply dry-run", "spec: remove dry-run"]),
"entries of an ecosystem.yaml section": ("the entries of a map or list section of ecosystem.yaml whose names parse, with pointers", [
 "entries of a list section compiled with pointers", "entries of a map section whose names parse", "entries of a map section whose names parse, quietly"]),
"default reviewer model and effort": ("the model and effort a reviewer setup uses by default", ["default reviewer effort", "default reviewer model"]),
"manifests reader of the engine": ("the engine functions' reader of manifests", ["manifests reader of the engine", "debug view of manifests"]),
"area of an after-edit run": ("the area an after-edit run covers", ["area of an after-edit run"]),
"config places of a declared tool": ("the config places of a declared tool a request carries", ["config places of a declared tool"]),
"decorator expressions of a definition": ("the decorator expressions of a Python definition", ["decorator expressions of a definition"]),
"directories never scanned as project sources": ("directories left out when scanning project sources (.git, worktrees)", ["directories never scanned as project sources"]),
"findings in one text per line": ("a pattern's findings in a text, one per line with distinct messages", ["findings in one text per line, distinct messages"]),
"identifier's name": ("the name of an identifier node", ["identifier's name"]),
"names of type parameters": ("the names of a TypeScript declaration's type parameters", ["names of type parameters"]),
"one publish entry": ("one publish entry of an ecosystem declaration", ["one publish entry"]),
"package dependency entry without import count": ("an import-linter package dependency entry without its import count", ["package dependency entry without import count"]),
"pseudo-terminal size": ("the size of the harness's pseudo-terminal", ["pseudo-terminal size"]),
"pytest ecosystem id": ("the ecosystem id the pytest setup names", ["pytest ecosystem id"]),
"record unreadable or refused": ("a record that cannot be read or is refused, at the edge", ["record unreadable or refused"]),
"accept entries applied by a run": ("accept entries a run applies", ["spec: accept entries applied by the run"]),
"pack dump": ("forge pack dump", ["spec: pack dump"]),
"pack validate on a directory": ("forge pack validate on a pack directory", ["spec: pack validate on a directory"]),
"pass of a test case": ("when a pack test case passes", ["spec: pass of a test case"]),
"test cases pack test runs": ("which test cases forge pack test runs", ["spec: which test cases pack test runs"]),
"what an ask answer depends on": ("what an environment ask's answer depends on (its cache inputs)", ["what an ask answer depends on"]),
"whether a definition is async": ("whether a Python definition is async", ["whether a definition is async"]),
"whether a file is a python source or pyproject": ("whether a file is a Python source or pyproject.toml", ["whether a file is a python source or pyproject"]),
"whether a name is an object literal key": ("whether a name stands as an object literal's key", ["whether a name is an object literal key"]),
"whether a string constant below a node is a name": ("whether a string constant under a node names a definition", ["whether a string constant below a node is a name"]),
"whether a type is known": ("whether a server knows a type", ["whether a type is known"]),
"alias whose body holds an offset": ("the type alias whose body holds an offset", ["alias whose body holds an offset"]),
"back-off of a process wait": ("the growing pause between polls of a waited process", ["back-off of a process wait"]),
"feature switched off": ("a Forge feature switched off by its environment variable", ["feature switched off"]),
"server failure": ("a supervised server's failure as a command error", ["server failure"]),
"id that names nothing": ("a command-line or config id that names no loaded item, and its refusal", ["command-line id that names nothing", "config ids that name nothing", "spec: explain of an unknown id"]),
"machine facts to a fixed point": ("machine facts evaluated until no signal changes them", ["machine facts to a fixed point"]),
}
