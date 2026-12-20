C=[]
def c(name, defn, *raws): C.append((name, defn, list(raws)))
# ---- running commands and processes
c("command of a project", "the harness builder of one command in a project's sandbox (binary under test, git, a shell or any program)",
  "command of a project", "process of a command")
c("command run with its output captured", "a sandbox command run to its end, its stdout, stderr and exit code captured (Run)",
  "command run and waited for", "process run with captured output", "running a process and its exit code (test harness)", "what one run did")
c("run that must succeed", "a run asserted to exit 0, failing the test with the run shown otherwise",
  "command run that must succeed", "process run that must succeed", "assertion exit 0")
c("command running in the background", "a command started without waiting, its output captured as it comes (Running)",
  "command started in the background", "command running in the background", "background process started with captured output")
c("command under a pseudo-terminal", "the binary under test started under a pseudo-terminal so it sees a terminal on its streams (Terminal)",
  "command started under a pseudo-terminal", "process started under a pseudo-terminal", "process under a pseudo-terminal")
c("exit code of an ended process", "the exit code of an ended process, 128 + signal for a killed one (unix and non-unix forms)",
  "exit code of an ended process", "exit code of an ended process (128 + signal)", "exit code of an ended process (non-unix)")
c("bounded wait for a condition", "polling a condition until it holds or a time bound passes",
  "bounded wait for a condition", "bounded wait for a condition in seconds", "wait for a condition on a running command")
c("running command finished within a wait", "waiting for a background command to finish within a given or the default wait",
  "running command finished within a wait", "running command finished within the default wait")
c("wait for a process to end", "the default number of seconds the harness waits for a process to finish",
  "wait for a process to end", "test process finish wait")
c("process id of a background action", "the process id of a started background action",
  "background action's process id", "process id of a started background action")
c("buffer a reader thread fills", "the shared buffer a reader thread fills from a child's stream",
  "buffer a reader thread fills", "reader thread filling a buffer")
c("PATH of a sandbox process", "the PATH a sandbox process gets: sandbox bin, extra dirs first, then the base PATH",
  "PATH of a sandbox process", "PATH of a test process", "PATH of the sandbox", "PATH of the sandbox with an extra directory first", "PATH with a manager bin first")
c("PATH Forge and git run with", "the base PATH holding only what Forge and git need, computed once",
  "PATH Forge and git run with", "test PATH cache")
c("binary under test", "the path of the claude-forge binary under test, or why it cannot run",
  "binary under test (panicking)", "binary under test or why it cannot run", "path of the binary under test")
c("link to the binary under test", "the binary under test linked (or copied on non-unix) into a sandbox",
  "link to the binary under test", "copy of the binary under test (non-unix)")
c("cargo profile of the binary under test", "the cargo profile the binary under test is built with",
  "cargo profile of the binary under test", "test build profile")
c("first file named X on a PATH", "the absolute path of the first executable of a name on a PATH",
  "first file named X on a PATH", "absolute path of a program from the machine's PATH")
c("whether a file handle and a path are one file", "whether an open handle and a path name one file (unix and non-unix forms)",
  "whether a file handle and a path are one file", "whether a file handle and a path are one file (non-unix)")
c("claude-forge run in the project", "a claude-forge command of the project, built or run",
  "claude-forge command of the project", "claude-forge run in the project")
c("forge check run with one more variable", "a forge check (--json) run with one extra environment variable",
  "forge check --json run with one more variable", "forge check run with one more variable", "forge check with one more variable")
c("forge status --json (must succeed)", "the status JSON of a project, asserting the run succeeded (also after apply)",
  "forge status --json (must succeed)", "status json after apply")
# ---- project / git
c("test project", "one test's git repository and its sandbox (HOME, state root, temp dir), created fresh or by default",
  "one test's repository and sandbox", "new git project in a sandbox", "default project")
c("commit of everything", "a commit of every change of the project",
  "commit of everything", "commit of the project")
c("git index restored on drop", "the git index put back when the broken-index guard is dropped",
  "git index restored on drop", "index restored on drop")
c("fixed git identity and date", "the fixed author, committer and date every test commit uses",
  "fixed git identity and date", "test git identity")
c("git status lines of the working tree", "the porcelain status lines of the project's working tree",
  "git status lines of the working tree", "the working tree's status lines")
c("path below the project root", "a project-relative path made absolute below the project root",
  "path below the project root", "absolute path of a project path")
c("text of a project file", "the text of a file of the project, empty when it is absent",
  "content of a project file", "text of a project file, empty when absent", "text of a file, empty when absent")
c("JSON of a project file", "a project file (or any file) parsed as JSON",
  "JSON of a file", "JSON of a file below the project root", "JSON of a project file", "parsed JSON file of the project")
c("files below a directory", "every file below a directory, by relative path",
  "every file below a directory", "files below a directory", "files below a directory by relative path", "files below a directory by relative path (walk)")
# ---- yaml / json helpers
c("YAML text of a JSON value", "a JSON value written as YAML text a test file holds",
  "JSON value written as YAML", "YAML document from a JSON value")
c("test file text with common indentation removed", "text a test writes, dedented so it can be indented in the source",
  "text with its common indentation removed", "text written for a test file", "YAML document from text (dedented)")
c("content of a YAML file a test writes", "the text of a YAML document a test writes",
  "content of a file a test writes", "text of a YAML document")
c("JSON lines of a text", "a text (a run's stdout) parsed as one JSON value per line",
  "JSON lines parsed", "stdout as JSON lines")
c("hookspecificoutput field", "a field (or its text) of a hook response's hookSpecificOutput",
  "hookspecificoutput field", "hookspecificoutput text field")
# ---- reports
c("load issues a pack validate run reports", "the load issues (refusals) of the packs as forge pack validate --json prints them",
  "load errors of a refused load", "load issues as forge pack validate reports them", "load issues of a pack validate run",
  "load issues of the packs as forge pack validate --json prints them", "load refusals as forge pack validate reports them")
c("assertion of a load issue", "an assertion that a load is refused with an issue at a file (and pointer) whose message says a text",
  "assertion of a load issue", "assertion of a load issue at a file and JSON pointer", "assertion of a load issue in a file saying a message", "assertion of a load issue whose message contains a text")
c("notes of a kind in a report", "the texts of a report's notes of one kind",
  "notes of a kind in a report", "notes of a kind (test support)", "report has a note of kind with text", "recorded notes mentioning the selector")
c("notes a hook recorded", "the notes hooks recorded so far in the state, as texts or of a kind",
  "notes a hook recorded", "texts of every note recorded so far", "recorded notes of a kind")
c("notes of a report", "the notes of a run report, as texts",
  "notes of a report", "texts of a run report's notes")
c("sorted messages of a rule's findings", "the sorted messages of one rule's findings in a report",
  "sorted messages of a rule's findings", "messages of t/no-todo findings")
c("status entry by id", "the entry of a status/report section by item id",
  "entry of a report section by id", "status entry by id (test support)", "status entry of an item", "status entry of a capability")
c("section of status as text", "one section of forge status as text",
  "section of status as text", "setups section of status as text")
c("report section keys", "the keys of report sections, in order",
  "report section keys", "report section keys in order")
c("FORGE_DEBUG log of a run", "the lines of the Forge debug log a run wrote",
  "FORGE_DEBUG log of a run", "the Forge debug log's lines")
# ---- http / mirror
c("loopback HTTP server", "a loopback HTTP server whose handler answers each request, recording requests",
  "loopback HTTP server", "loopback HTTP server recording requests")
c("requests a loopback server got", "the requests a loopback server recorded",
  "requests a loopback server got", "request a loopback server got")
c("loopback server reply", "a reply of the loopback server: 200 with a body, or a status with no body",
  "loopback server reply", "HTTP 200 reply", "HTTP reply with a status and no body")
c("value of a request header", "the value of one header of a recorded request",
  "request header", "value of a request header")
c("release mirror URL of the test process", "the URL of the test process's release mirror, started once",
  "release mirror URL of the test process", "test mirror server")
c("npm registry face of the release mirror", "the npm registry URL the release mirror serves",
  "npm registry face of the release mirror", "test npm server")
c("package manager variables sending downloads through the mirror", "the variables (PyPI index and others) that send package managers' downloads through the mirror",
  "package manager variables sending downloads through the mirror", "PyPI index of the release mirror")
c("local release served over loopback", "a local release of the binary under test served over loopback",
  "a local release served over loopback", "local release served over loopback")
# ---- selector
c("selector protocol the harness speaks", "the selector protocol version the loopback selector speaks",
  "selector protocol the harness speaks", "test selector protocol")
c("dummy selector key", "the dummy key the tests give the selector",
  "dummy selector key", "test dummy selector key")
c("variable holding the dummy selector key", "the environment variable that holds the selector key in tests",
  "variable holding the dummy selector key", "test selector key variable")
c("path of the shipped selector configuration", "the path of the selector configuration Forge ships",
  "path of the shipped selector configuration", "test shipped selector config path")
c("path selector calls are posted to", "the HTTP path the loopback selector answers",
  "path selector calls are posted to", "test selector call path")
c("what the loopback selector answers", "the scripted value the loopback selector gives a statement for a call",
  "what the loopback selector answers", "one scripted selector value", "scripted value of a statement", "loopback selector reply to a call")
c("calls the selector got", "the request bodies the loopback selector received",
  "requests the selector got", "selector call bodies")
c("loopback capability selector", "a loopback capability selector started for one test",
  "loopback capability selector", "loopback selector started")
c("an unreachable selector leaves the prompt hook silent", "a selector nobody answers leaves UserPromptSubmit with no opinion",
  "an unreachable selector leaves the prompt hook silent", "an unreachable selector leaves the prompt hook without opinion")
# ---- session
c("session of a project", "a Claude Code session of a project with a fresh id, driving hooks",
  "one claude code session", "session with a fresh id", "session of the project")
c("started session", "a session whose SessionStart (startup) has run",
  "started session", "started session (SessionStart startup)")
c("hook process run of an event", "one claude-forge hook process run for a Claude Code event, its JSON (or exact bytes) on stdin",
  "hook of a claude code event", "hook process of the session", "hook run with exact stdin")
c("hooks run at the same moment", "several hook processes (PostToolUse) started at once",
  "hooks run at the same moment", "posttooluse hooks run at the same moment")
c("tool call carried through the hooks", "a tool call (a write) taken through PreToolUse, PostToolUse and PostToolBatch, with the responses",
  "tool call carried through the hooks", "a write carried through pre/post/batch", "responses of a tool call carried through")
c("added context of a write cycle", "the additional context a write's PostToolUse and PostToolBatch gave",
  "added context of a write cycle", "added context of a write's PostToolUse and PostToolBatch")
c("command line run in the agent's shell", "a command line run as the agent's Bash runs it, and what it prints",
  "command line as the agent's Bash runs it", "a command line in the agent's shell", "a command line run in the agent's shell", "what a command line prints in the agent's shell")
c("whether a hook woke the agent", "whether a hook (or the asynchronous type check) woke the agent by exit 2",
  "whether a hook woke the agent", "whether the agent woke (exit 2)", "whether the asynchronous type check woke the agent")
c("tool call with a fresh tool_use_id", "one tool call of the session with a fresh tool_use_id",
  "tool call with a fresh tool_use_id", "one tool call")
c("assertion a stop block", "an assertion that a hook response is a Stop block",
  "assertion a stop block", "assertion of a Stop block")
c("Forge hook entries of a settings file", "the Forge hook entries of a Claude Code settings file",
  "Forge hook entries of a settings file", "forge hook entry of a settings file")
c("the Bash pre-tool entry fails closed", "only the Bash PreToolUse entry fails closed",
  "the Bash pre-tool entry fails closed", "only the Bash pre-tool entry fails closed")
c("review start times moved into the past", "the start times of a reviews.json shifted into the past so time seems to pass",
  "review start times moved into the past", "review timestamps of a reviews.json shifted", "time passing for a running review")
c("reviewer definition path", "the path of the reviewer agent definition apply writes",
  "reviewer definition path", "the reviewer definition's path")
c("`claude-forge use` as the agent runs it", "claude-forge use <name|args> run as the agent runs it, from a directory",
  "`claude-forge use <args>` from a directory as the agent runs it", "`claude-forge use <name>` as the agent runs it", "`claude-forge use` as the agent runs it")
c("decisions of the capability log", "the decision lines the capability log holds for a session",
  "decision lines of the capability log", "capability-log decisions of one session")
# ---- serve / lsp / terminal
c("forge serve for one test", "claude-forge serve started in the background for one test",
  "forge serve for one test", "forge serve started for one test")
c("start wait of a server", "how long the harness waits for a served server to start",
  "start wait of a server", "test server start wait")
c("type service socket of a repository", "the type service socket(s) of a repository",
  "type service socket of a repository", "type service sockets of a repository", "repository's type service sockets")
c("wait for a terminal text", "how long Terminal::expect waits for a text",
  "wait for a terminal text", "test terminal expect wait")
c("wait for a text in the terminal transcript", "waiting until a text appears in the terminal transcript",
  "wait for a text in the terminal", "wait for a text in the transcript")
c("escape sequences of terminal output", "the pattern of terminal escape sequences",
  "escape sequences of terminal output", "test terminal escape regex")
c("terminal escape sequences removed", "terminal output with escape sequences removed (the cleaned transcript)",
  "terminal escape sequences removed", "terminal transcript cleaned")
# ---- pack builder / pack test
c("pack tree builder", "the harness builder of a pack tree in the v2 layout, with id and description",
  "pack tree builder", "pack builder with id and description")
c("pack tree written to disk", "a pack tree's files written below a project's .forge/packs or any packs directory",
  "project pack files written below .forge", "project pack files below .forge/packs", "pack tree written below a packs directory", "pack written below any directory")
c("pack norm appended", "a norm appended to a pack (by text or whole)",
  "pack norm appended", "pack norm appended whole")
c("pack test cases as trials", "each case of claude-forge pack test --json as one libtest trial",
  "pack test cases as libtest trials", "pack test cases as trials")
c("trial name of a pack test case", "the trial name of a pack test case line",
  "trial name of a pack test case", "trial name of a pack test line")
c("result file of a pack test run", "the file the pack test run writes its results to",
  "result file of a pack test run", "test run result file")
c("lock of the pack test results", "the lock of the pack test results, taken when idle",
  "lock of the pack test results", "pack test results lock when idle")
c("pack test results written once per build", "the pack test run ensured once per build of the binary",
  "pack test results written once per build", "pack test run ensured")
c("age after which old pack test results go", "the retention of old pack test results",
  "age after which old pack test results go", "test old result retention")
c("age after which test projects go", "the retention, in days, of old test projects",
  "age after which test projects go", "test project retention days")
c("variable making the packs binary run the cases", "the variable that makes the packs test binary run pack test cases",
  "variable making the packs binary run the cases", "test pack runner variable")
c("whether nextest arguments select the packs binary", "whether nextest arguments select the packs test binary",
  "whether nextest arguments select the packs binary", "whether nextest arguments select the packs test binary")
c("test keys of an item holding cases", "the keys of an item's tests that hold cases",
  "test keys of an item holding cases", "test case keys")
c("this test run's directory (shared-locked)", "the directory of this test run, held under a shared lock",
  "this test run's directory (shared-locked)", "test root lock")
c("lock file of a run directory", "the lock file of a test run directory",
  "lock file of a run directory", "test run lock file")
c("variables passed through to Forge", "the environment variables the harness passes through to Forge",
  "variables passed through to Forge", "test passed-through variables")
c("bundled packs as pack dump shows them", "the bundled packs as forge pack dump shows them, computed once",
  "bundled packs as pack dump shows them", "test pack dump cache")
c("the one way to run tests (cargo t)", "cargo t: build the binary, clear old runs, run nextest",
  "the one way to run tests (cargo t)", "`cargo t [nextest args…]`: the one way to run Forge's tests", "test run of the workspace (build the binary, clear old runs, nextest)")
# ---- fixtures
c("gg lint template", "the gg lint operation template grepping a word (TODO or FIXME)",
  "gg lint template for FIXME", "gg lint template for TODO", "gg lint template grepping TODO", "gg lint templates", "gg tool fixture lint templates", "gg variant linting FIXME")
c("gg tool with version ranges", "the gg tool file with given version ranges",
  "gg with given ranges", "gg tool with version ranges")
c("gg project with a tool and the t/no-todo rule", "a project holding the gg tool and the t/no-todo lint rule",
  "gg project with a tool and the t/no-todo rule", "project with a gg tool and t/no-todo lint rule", "project with a gg tool and t/no-todo rule")
c("gg tool packaged on npm", "the gg tool provided by an npm package (gg-lint)",
  "gg tool with an npm package", "tool packaged on npm as gg-lint", "gg-lint npm tool setup")
c("rule id of the gg rules", "the id of the rules that call gg",
  "rule id of the gg rules", "test gg rule id")
c("todo rule fixture", "the TODO grep rule fixture",
  "todo rule fixture", "test TODO rule")
c("advice note rule fixture", "the advice NOTE rule fixture",
  "advice note rule fixture", "test NOTE rule")
c("no-increase TODO rule", "the rule failing when TODOs increase (no-more-hacks)",
  "no-increase TODO rule", "test no-more-hacks rule")
c("guard fixture denying shipit", "the command guard denying shipit",
  "guard fixture denying shipit", "test shipit guard")
c("permission fixture keeping secrets out", "the permission denying reads of secrets",
  "permission fixture keeping secrets out", "test read-secrets permission")
c("role fixture of every file", "the role matching every file",
  "role fixture of every file", "test any-file role")
c("role id of every file fixture", "the id of the role matching every file",
  "role id of every file fixture")
c("capability items of the tests", "the capability items the tests share (web-check)",
  "capability items of the tests", "test web-check capability")
c("expected product texts in tests", "texts of Forge's output the tests restate (by-hand refusal, stopped, rerun-yes)",
  "expected product texts in tests", "test by-hand refusal text", "test stopped text", "test rerun-yes text")
c("shell check passing without broken lines", "the shell check fixture that reports nothing",
  "shell check passing without broken lines", "test clean shell check")
c("grep rule over .txt files with a grep entry", "a grep rule item over txt files with a given grep entry",
  "grep rule item over txt files with a given grep entry", "grep rule over .txt files with a grep entry")
c("rule item with one enforcement and a match case", "a test rule item with one enforcement and one match case",
  "rule item of a test with one enforcement and a match case", "rule item with one enforcement and a match case", "rule with one enforcement and a src/a.txt match case")
c("rule item with one files enforcement and a match case", "a test rule item with one files enforcement and a fixture match case",
  "rule item of a test with one files enforcement and a fixture case", "rule with one files enforcement and a head/files match case")
c("ruff S307 rule item of a test", "the ruff S307 rule item tests build, with a tool entry or given tests",
  "ruff S307 rule item of a test", "ruff S307 rule with a tool entry", "ruff S307 rule with given tests", "ruff rule builders")
c("rule switching on ruff codes in python files", "a rule switching ruff codes on Python files",
  "ruff rule switching codes on python files", "rule switching on ruff codes in python files")
c("guard policy item of a test", "a policy item of a test with one command guard entry, description and tests",
  "policy item of a test", "guard policy item of a test", "guard policy item of a test (one guard entry, description, tests)", "policy with one command guard")
c("decider guard policy item of a test", "a policy item of a test with one decider guard",
  "decider guard policy item of a test", "policy with one decider guard", "policy with one decider guard (no tests)")
c("hook permission policy of 04.96", "the hook permission policy fixture of the 04.96 tests",
  "hook permission policy of 04.96", "s04_96 hook permission policy fixture")
c("bread capability text", "the text of the bread capability",
  "bread capability text", "text of capability bread", "the bread capability and its text")
c("injected capability text", "the capability text the selection tests inject (bread)",
  "inject capability bread of the selection tests", "injected capability text")
c("reason of the deploy deny guard", "the reason the deploy deny guard gives",
  "deny deploy reason", "expected reason of the deploy guard")
c("the session tests' acme pack", "the acme pack of the session tests (TODO rule, deploy ask, shipit deny)",
  "the acme pack", "the session tests' acme pack (TODO rule, deploy ask, shipit deny)")
c("committed project holding the normed pack, not applied", "a committed project holding the normed pack, not applied",
  "committed project holding normed, not applied", "committed project with the normed pack")
c("committed project holding one pack, not applied", "a committed project holding one (TODO) pack, not applied",
  "a committed project holding one pack, not applied", "committed project holding one pack, not applied", "a committed project holding the TODO pack")
c("a committed Python project", "a committed Python project with a given pyproject or a requirements file",
  "a committed Python project", "a committed Python project with or without a pyproject")
c("parent/child pack project", "a committed project with a parent and a child pack, undecided",
  "a parent/child pack project", "a committed parent/child pack project, undecided")
c("committed applied project", "a committed project applied with its packs (a Python shop)",
  "committed applied project", "committed applied project (Python shop)")
c("minimal Python project", "a minimal Python project",
  "minimal python project", "a minimal Python project")
c("minimal pyproject of the tests", "a minimal pyproject text of a Python unit used by setup tests",
  "minimal pyproject of a python unit", "minimal pyproject of the add-ruff tests", "Python project text of the setup tests")
c("pyproject configuring ruff", "a pyproject (or requirements) configuring and declaring ruff",
  "pyproject configuring ruff", "pyproject configuring ruff / requirements with ruff")
c("venv with the project installed editable", "a virtual environment with the project installed editable",
  "a venv with the project installed editable", "venv with the project installed editable", "virtual environment with the project installed")
c("pack whose rules each run a missing tool", "a pack of n rules each running an unavailable tool",
  "pack whose rules each run a missing tool", "a pack whose n rules each run a missing tool", "pack of rules running unavailable tools")
c("whether a probe pack is active", "whether the probe pack is active (at the root)",
  "whether a probe pack is active", "whether a probe pack is active at the root")
c("advice-only gg out project", "the advice-only project with a gg out setup",
  "advice gg out setup in advice tests", "advice-only gg out project")
c("editable setuptools project", "an editable setuptools project mapping mylib to code/, served by an import hook",
  "editable setuptools project mapping mylib to code/", "editable setuptools project served by an import hook")
c("which marker rules are in effect", "which marker rules are in effect (as a text)",
  "which marker rules are in effect", "which marker rules are in effect, as a text")
c("test fixtures several chapters share", "the test items and projects several spec chapters share (fixtures module)",
  "test fixtures several chapters share", "The test items and projects several spec chapters share: small packs (a marker rule, a capability, a deny policy, a setu")
# ---- records / tools
c("record entries of a record file", "the entries of one record table of a record file",
  "record entries of a record file", "entries of one record table")
c("the git hook is in the machine record", "the git hook recorded in the machine record",
  "the git hook is in the machine record", "git hook recorded in the machine record")
c("shared record identical across clones", "the shared record is identical across clones",
  "shared record identical across clones", "the shared record is identical across clones")
c("pinned tool launchers on the session PATH", "the launchers of pinned tools put on the session PATH by the env file",
  "pinned tool launchers on session PATH", "tool launchers on the session PATH", "a pinned tool's launcher dir on the session PATH", "whether env file puts a tool's launchers on PATH")
c("executable of a pinned tool", "the executable of an installed tool pin (actionlint, bun, Forge's uv)",
  "executable of a pinned tool", "installed actionlint pin executable", "test bun path", "executable of Forge's uv pin", "test uv path")
c("pin directory of a tool release", "the cache directory of a pinned tool release",
  "pin directory of a tool release", "pin directory of a tool version in the cache")
c("pin of a bundled tool", "the release pin (version) of a bundled tool",
  "release pin of a bundled tool", "pinned version of a bundled tool")
c("bundled-only sections of a tool file", "the sections only a bundled tool file holds, and the tool without them",
  "bundled tool without its bundled-only sections", "bundled-only sections of a tool file")
c("dated codes of a tool file", "the dated codes of a (bundled) tool file",
  "dated codes of a bundled tool", "dated codes of a tool file")
c("tool cache listing without its lock", "a listing of a tool's cache directory leaving out its lock",
  "listing of a tool's cache directory without its lock", "tool cache listing without its lock")
c("bundled command models", "the bundled command models read from the repository once",
  "bundled command models", "bundled command models read from the repository", "bundled command models, once", "bundled command models, read once")
c("command model files below a packs directory", "the command model files read below a packs directory",
  "reader of command model files", "command model files below a packs directory")
c("inventory of compiled pack code for an in-memory load", "the inventory of compiled pack code (builtins, ast-grep check, code, data schema, grammars) an in-memory load uses",
  "inventory of compiled pack code for an in-memory load (builtins)", "inventory of compiled pack code for an in-memory load (check_ast_grep)",
  "inventory of compiled pack code for an in-memory load (code)", "inventory of compiled pack code for an in-memory load (data_schema)",
  "inventory of compiled pack code for an in-memory load (grammars)")
c("inventory with no compiled pack code", "an inventory (and ecosystem code) with no compiled pack code",
  "inventory with no compiled pack code", "inventory and ecosystem code with no compiled pack code")
# ---- suite structure
c("public surface of forge-tests", "which harness items are pub, and those used only inside the harness",
  "public surface of forge-tests", "public surface of harness consts", "harness items used only inside the harness", "pub harness items used only inside the harness", "test helpers visibility")
c("booleans for meaning in the harness", "booleans (and null) carrying meaning in harness builders",
  "booleans for meaning in the harness", "booleans and null for meaning in builders")
c("spec items left untested", "spec items with no test of their own, claimed or found",
  "spec items left untested", "spec items left untested in chapter 06", "chapter 10 behaviours without a test of their own", "claimed-untested spec items")
c("tests of a library crate", "tests living in a library crate, outside the behaviour suite",
  "tests in a library crate", "tests of a library crate", "library crate tests", "tests outside the behaviour suite")
c("one behaviour pinned by several tests", "one spec behaviour asserted by more than one test",
  "one behaviour pinned by several tests", "guard behaviours 04.96-04.115 tested twice")
c("crate layer map", "the map of crates to layers the architecture test checks",
  "crate layer map", "crate layer map entry")
c("helpers of one name for two concepts", "one helper name used for two different concepts",
  "helpers of one name for two concepts", "name `merge` across crates")
c("where the test harness's things are", "where the binary under test, the target directory, the shared tool cache and temp roots are",
  "where the test harness's things are", "Where things are: the binary under test, the target directory, the shared tool cache, the temp roots")
c("--version names the program as invoked", "claude-forge --version names the program as invoked (the smoke version test)",
  "--version names the program as invoked", "smoke version")
c("truth of a pack condition at plan time", "the truth of a pack condition at plan time in the root unit (condition tests)",
  "truth of a pack condition at plan time in the root unit", "test: condition truth at plan time")
c("sandbox policy", "the sandbox policy item of a test and its text",
  "sandbox policy item of a test", "sandbox policy text")
c("selector configuration file written", "the selector configuration a test writes, pointing at a loopback endpoint with a timeout",
  "selector configuration file written", "selector configuration pointing at an endpoint")
c("version of the test git", "the x.y.z version Forge reads from the git the tests use, computed once",
  "test gg value")
