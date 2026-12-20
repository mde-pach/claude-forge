import json,re,os
os.chdir(os.path.dirname(os.path.abspath(__file__)))
M={}
def m(k,**kw): M.setdefault(k,{}).update(kw)
def F(code,at,what,sev,ev='',others=(),inp='',gap='G2',src=(),family=None):
    d={'code':code,'at':at,'others':list(others),'what':what,'evidence':ev,'severity':sev,'input':inp,'verdict':'confirmed','gap':gap,'src':list(src)}
    if family: d['family']=family
    return d
def addf(k,f): M.setdefault(k,{}).setdefault('findings',[]).append(f)
def drop(k,*srcs): M.setdefault(k,{}).setdefault('drop_findings',[]).extend(srcs)
def kinds(k,**_): pass
def ai(k,d): M.setdefault(k,{}).setdefault('add_impl',{}).update(d)
def ki(k,d): M.setdefault(k,{}).setdefault('kinds',{}).update(d)
def di(k,*ats): M.setdefault(k,{}).setdefault('drop_impl',[]).extend(ats)
def D(inp,*answers): return {'input':inp,'answers':list(answers)}

# ---------------- spec-only concepts: tests from speconly.txt ----------------
TESTS={}
cur=None
for l in open('speconly.txt'):
    if l.startswith('## '): cur=l[3:].split(' | ')[0].strip(); TESTS[cur]=[]
    elif l.strip().startswith('T '): TESTS[cur].append(l.strip()[2:].split()[0])
SINGLE_ENF='single owner: callers reach it only through %s; keep its helpers private (pub(crate) at most); the behaviour test%s pins it'
def S(k,owner,osh,enf=None,extra=None,family=None,status='single',defn=None):
    imp={owner:'owner'}
    for t in TESTS.get(k,[]): imp[t]='test'
    if extra: imp.update(extra)
    ai(k,imp)
    tn=', '.join(re.sub(r'.*/','',t) for t in TESTS.get(k,[])) or ''
    m(k,status=status,owner_now=owner,owner_should=osh,enforce=enf or (SINGLE_ENF%(owner,(' ('+tn+')') if tn else '')))
    if family: m(k,family=family)
    if defn: m(k,definition=defn)

H='crates/forge-app/src/hook/'
G='crates/forge-guard/src/'
C='crates/forge-capabilities/src/'
S("Bash pre-tool fails closed",'crates/forge-app/src/host/hooks.rs:149','forge_app::host::hooks',family='hooks-session',
  defn='The pre-tool entry for Bash fails closed (onFailure: block): only a hook process that does not answer refuses the call (09.111).',
  extra={'crates/forge-app/src/host/hooks.rs:51':'owner'})
S("SessionStart git context limits",H+'decide/events.rs:38','forge_app::hook::decide::events',extra={H+'budgets.rs:118':'owner'},family='hooks-session',
  defn='The repository facts the agent receives at SessionStart: at most 20 lines (branch, changed files, first paths, recent commits), limits from Budgets (09.23).')
S("active gate of a catalogue or capability",C+'gates.rs:40','forge_model::plan (the Plan places capabilities and catalogues with their decisions; one active-item list for both kinds)',
  status='multi-same',extra={'crates/forge-app/src/catalogue.rs:18':'copy'},family='capabilities',
  enf='one function over the Plan answers "active here" for capabilities and catalogues; forge-capabilities gather and forge-app catalogue::active both call it (CI pattern: `.decision` filters on plan capabilities/catalogues outside forge-model)',
  defn='A capability or catalogue is active where its pack is active, its when holds and its decision allows it (05.15, 05.94, 07.18).')
S("advice ledger",'crates/forge-check/src/settle.rs:20','forge_check::settle',extra={H+'turn.rs:204':'delegate'},family='hooks-session',
  defn='The advice already shown this turn, so advice is shown once per turn (08.52).')
S("ask routed to the person",H+'decide/ask.rs:27','forge_app::hook::decide::ask',family='hooks-session',defn='An ask routed to the person stays an ask (09.81).')
for k,sp in [("behaviour limit and total",'04.119'),("behaviour reset and gap",'04.120'),("behaviour without count",'04.121'),("call matching no kind",'04.124')]:
    S(k,G+'behaviour.rs:140','forge_guard::behaviour',extra={G+'behaviour.rs:128':'owner'},family='guard-commands',
      defn={'04.119':'The call that reaches a behaviour limit, or its total, is decided and the counts restart (04.119).',
            '04.120':'A reset call or a gap longer than the behaviour gap restarts its counts (04.120).',
            '04.121':'A behaviour without count decides every matching call (04.121).',
            '04.124':'A call matching no kind of a behaviour changes nothing (04.124).'}[sp])
S("capabilities never block a hook",C+'session.rs:118','forge_capabilities::session',family='capabilities',
  enf='structural: TriggerOutcome carries context and notes only (no deny/ask variant), so a capability cannot refuse; s05_61 pins it',
  defn='A capability never blocks, asks or fails a hook (05.61).')
S("capability never enforces",C+'session.rs:118','forge_capabilities::session',family='capabilities',status='multi-same',
  enf='structural: TriggerOutcome has no refusal variant; spec 01.11 and 05.61 state it twice: keep 05.61 and make 01.11 a reference',
  defn='A capability informs the agent and never enforces (01.11, 05.61).')
S("capability text unchanged",C+'deliver.rs:81','forge_capabilities::deliver',extra={C+'use_cmd.rs:15':'delegate'},family='capabilities',
  defn="A capability's text is given exactly as its file holds it (11.12).")
for k,line,sp in [("prompt trigger",6,'05.21'),("task-created keep trigger",12,'05.23'),("task-started trigger",19,'05.24'),("todo-started trigger",30,'05.25'),
                 ("plan-approved trigger",41,'05.26'),("subagent-started trigger",49,'05.27'),("command-failed trigger",56,'05.28')]:
    S(k,'crates/forge-capabilities/data/triggers.yaml:%d'%line,'forge_capabilities::triggers (embedded triggers.yaml row, read by Triggers::embedded)',
      extra={C+'triggers.rs:206':'delegate'},family='capabilities',
      enf='one row of the embedded triggers.yaml, fired only by Triggers::fire; test %s pins it'%sp,
      status='multi-same' if k=='prompt trigger' else 'single')
S("decision of each decider",G+'decider/mod.rs:47','forge_guard::decider',extra={G+'decider/mod.rs:69':'delegate'},family='guard-commands',
  defn='What each built-in decider decides (the DECIDERS table, 04.111).')
S("empty batch and held sweep",H+'decide/events.rs:180','forge_app::hook::decide::events',family='hooks-session',
  defn='A batch end with no held findings says nothing; held findings older than the held sweep are dropped (09.65).')
S("failure inside Forge in a hook",H+'decide/mod.rs:465','forge_app::hook::decide',extra={H+'mod.rs:116':'delegate'},family='hooks-session',
  defn='A failure inside Forge (a missing record, an unreadable plan, git failing, the type service) never refuses a call: no opinion and a forge-failure note (09.108).')
S("findings without tool_use_id",H+'decide/post.rs:169','forge_app::hook::decide::post',family='hooks-session',
  defn='A call without a tool_use_id gives its findings at once instead of holding them for the batch (09.62).')
S("guard matches parsed simple commands",G+'guard.rs:241','forge_guard::guard',family='guard-commands',
  defn='A guard matches the parsed simple commands of a line, never its raw text (04.98).')
S("hook permission allowed tools",G+'guard.rs:207','forge_guard::guard',family='guard-commands',
  defn='A permission decided by the hook gives its reason, on file tools only (04.95).')
S("hook permission reason",H+'decide/pre.rs:132','forge_app::hook::decide::pre',family='hooks-session',
  defn='A permission the hook decides refuses with its own reason (09.48).')
S("hook that cannot do its work",H+'decide/mod.rs:465','forge_app::hook::decide',family='hooks-session',
  enf='principle: every Ports error becomes `failed` (no opinion + note); no `?` from Ports reaches `run`; test s09_108 pins the outcome',
  defn='A hook that cannot do its work says nothing and leaves a note (01.5).')
S("hooks never read key from environment",H+'runtime/mod.rs:140','forge_app::hook::runtime',extra={C+'store.rs:86':'delegate'},family='capabilities',
  enf='the hook builds the selector only from SelectorStore (store.rs); clippy disallowed_methods keeps env reads out of forge-app; s05_42 pins it',
  defn="Hooks read the selector key only from Forge's store, never from the session environment (05.42).")
S("hooks never write norms files",H+'runtime/mod.rs:238','forge_apply (the norms files are written only by the apply writer)',family='hooks-session',
  enf='structural: the hook runtime has no apply writer; Ports::norms_files only reads; s05_14 pins it',
  defn='No hook writes a norms file; only apply does (05.14).')
S("key confined to authorization",C+'store.rs:31','forge_capabilities::store',extra={C+'selector.rs:102':'delegate'},family='capabilities',
  enf='SelectorKey is opaque (no Debug/Display of the secret; expose() used only by the HTTP authorization header); s05_41 pins it',
  defn='The selector key appears only in the authorization of a selector call, never in logs, notes or the record (05.41).')
S("launcher PATH for exposed tools",H+'decide/events.rs:60','forge_app::hook::decide::events',extra={H+'runtime/mod.rs:506':'delegate'},family='hooks-session',
  defn='For each tool the session plan exposes (06.101), its launchers are written and one PATH entry per launcher directory goes to the session environment (09.26).')
S("messages to reviewers denied",H+'decide/agents.rs:76','forge_app::hook::decide::agents',extra={H+'decide/agents.rs:100':'owner'},family='hooks-session',
  defn='Messages to and from a reviewer are denied (09.96).')
S("missing input fields",'crates/forge-app/src/host/wire.rs:208','forge_app::host::wire',family='hooks-session',
  defn="A hook input missing a field the event needs is HookEvent::Incomplete: no opinion, never a failure (09.5).")
S("no record means no active policy",H+'runtime/planning.rs:158','forge_app::hook::runtime::planning',family='hooks-session',
  defn='Without a record, no policy is active in the session (09.21).')
S("no selector call without candidates",C+'session.rs:118','forge_capabilities::session',family='capabilities',
  defn='With no candidate capability left, the selector is not asked (05.33).')
S("on-demand line that does not fit",C+'deliver.rs:81','forge_capabilities::deliver',family='capabilities',
  defn='An on-demand line that does not fit the capability budget is left out and named in a note (05.56).')
for k,sp,d in [("other selector failure outcome",'05.45','An answer that does not parse leaves one forge-failure note and selects nothing (05.45).'),
               ("selector timeout and unreachable outcome",'05.43','An unreachable or timed-out selector selects nothing and leaves one note (05.43).'),
               ("selector failure outcome",'01.13','A selector failure never reaches the agent nor delays it (01.13, 05.46).'),
               ("selector failure never reaches agent",'05.46','A selector failure never reaches the agent (05.46).')]:
    S(k,C+'session.rs:118','forge_capabilities::session',extra={C+'error.rs:123':'delegate'},family='capabilities',defn=d,
      status='multi-same' if k=='selector failure outcome' else 'single')
TESTS["selector failure never reaches agent"]=[]
ai("selector failure never reaches agent",{'crates/forge-tests/tests/forge/s05_norms_capabilities_setups/capabilities.rs:275':'test'})
for k,sp,d in [("package manager change in a session",'09.19','A new package manager in the repository brings its guard at the next call (09.19).'),
               ("session plan follows the repository",'09.18','A policy that became active applies from the next call: the session plan follows the repository (09.18).'),
               ("session plan build failure",'09.22','A session plan that fails to build answers no opinion (09.22).')]:
    S(k,H+'runtime/planning.rs:158','forge_app::hook::runtime::planning',family='hooks-session',defn=d)
S("path directories readable",H+'runtime/mod.rs:463','forge_app::hook::runtime',extra={H+'decide/pre.rs:86':'delegate'},family='hooks-session',
  defn="The agent's PATH directories may be read, not changed (09.44).")
S("record files readable",H+'runtime/mod.rs:463','forge_app::hook::runtime',extra={H+'decide/pre.rs:86':'delegate'},family='hooks-session',
  defn='Reading a record file is not refused (09.43).')
S("agent refused forge's cache and state roots",H+'decide/pre.rs:86','forge_app::hook::decide::pre',extra={H+'runtime/mod.rs:463':'delegate','crates/forge-tests/tests/forge/s09_session/pre_tool.rs:64':'test'},family='hooks-session',
  defn="The agent is refused changes to Forge's cache and state roots (01.26).")
S("permission request routing",H+'decide/agents.rs:145','forge_app::hook::decide::agents',family='hooks-session',
  defn='A permission request is routed like an ask and answered with a verdict (09.86).')
for k,sp,d in [("permission review duty",'09.14','With the user level applied, a permission request is reviewed by the user level only (09.14).'),
               ("internals refusal duty with user level",'09.12','With the user level applied, the user level holds the internals refusal (09.12).'),
               ("internals refusal duty without user level",'09.13','Without the user level, the project level holds the internals refusal (09.13).')]:
    S(k,H+'scope.rs:52','forge_app::hook::scope',family='hooks-session',defn=d)
for k,t in [("internals refusal duty with user level",'crates/forge-tests/tests/forge/s09_session/entries.rs:250'),("internals refusal duty without user level",'crates/forge-tests/tests/forge/s09_session/entries.rs:216')]:
    pass
S("personal layers given to the session",H+'runtime/mod.rs:214','forge_app::hook::runtime',extra={H+'decide/events.rs:60':'delegate'},family='hooks-session',status='multi-same',
  enf='one owner (Live::personal_layers); spec 06.69 and 09.27 restate it: keep 09.27 and make 06.69 a reference; one test (s09_27) instead of s06_69_a/b',
  defn='The personal configuration layers given to the session at SessionStart, by variable or by option (06.69, 09.27).')
S("place a model takes part",C+'selector.rs:72','forge_capabilities::selector',extra={C+'session.rs:118':'delegate'},family='capabilities',
  enf='structural: the selector port is called only from at_trigger with candidates (active, not given); no other model call exists (CI pattern on HTTP clients)',
  defn='The only place a model takes part: the selector deciding the relevant gate among active capabilities (01.12).')
addf("place a model takes part",F('GAP','spec/01-principles.md:62',"01.12 (a model takes part only in the selector's relevant gate, over active capabilities) has no test: s05_33/s05_35 assert the candidates sent, none asserts an inactive capability's statements are left out of the selector call.",'drift',
  ev='close/c11-spec.ver: tested-elsewhere 01.12 refuted (selection.rs:402-421 asserts only both candidates are sent)',gap='G11',src=['close/c11-spec.ver:V']))
S("policies judged per level",H+'scope.rs:81','forge_app::hook::scope',extra={H+'scope.rs:52':'delegate'},family='hooks-session',
  defn='The project level judges the policies; the user level judges only its duties (09.10).')
S("project hook outside a project",H+'mod.rs:84','forge_app::hook',extra={H+'mod.rs:111':'delegate'},family='hooks-session',
  defn='A project hook outside any project says nothing and writes nothing (09.7).')
S("review question of a rule",H+'review.rs:48','forge_app::hook::review',family='hooks-session',
  defn="A rule's review question, asked of the reviewer with the ask (04.20).")
for k,d in [("review without verdict",'A review with no verdict leaves the ask refused (09.98).'),("settled ask",'A reached verdict settles the same ask (09.82).'),
            ("verdicts expire with the turn request",'A new prompt unsettles earlier verdicts (09.85).')]:
    S(k,H+'review.rs:145','forge_app::hook::review',extra={H+'review.rs:197':'delegate',H+'decide/agents.rs:130':'delegate'},family='hooks-session',defn=d)
for k,d in [("reviewer edits denied",'The reviewer never changes files (09.90).'),("reviewer's own ask",'A reviewer\'s own ask is denied with its reason (09.84).'),
            ("what judges a reviewer call",'A reviewer\'s calls are judged by refusals and guards but never trigger capabilities or runs (09.9).')]:
    S(k,H+'decide/agents.rs:76','forge_app::hook::decide::agents',extra={H+'decide/mod.rs:484':'delegate'},family='hooks-session',defn=d)
for k,d in [("run and exec subcommands",'A run subcommand makes a command position and an exec subcommand fetches unless local (04.105).'),
            ("subcommand selection and versioned names",'The longest sub selects; versioned command names match their model (04.103).'),
            ("what the guard follows",'The guard follows what runs: wrappers, runners, shells and substitutions (04.99).')]:
    S(k,G+'line/call.rs:35','forge_guard::line::call',extra={G+'line/call.rs:134':'owner'},family='guard-commands',defn=d)
S("server tool calls reach kind entries",'crates/forge-app/src/host/hooks.rs:86','forge_app::host::hooks',family='hooks-session',
  defn="A server tool's calls reach the hook entries of its kind (read, edit) (09.3).")
S("server tool refused by its facet",H+'decide/mod.rs:407','forge_app::hook::decide',extra={H+'decide/pre.rs:261':'delegate'},family='hooks-session',
  defn="A refused server tool is denied with its facet's reason (09.49).")
S("session end",H+'decide/mod.rs:484','forge_app::hook::decide',family='hooks-session',
  defn='SessionEnd says nothing; it unregisters the type service and clears Bash snapshots (09.102).')
S("session line",H+'decide/events.rs:93','forge_app::hook::decide::events',family='hooks-session',status='multi-same',
  enf='one function (session_line); spec 09.113 and 11.42 state it twice: keep 11.42 and make 09.113 a reference',
  defn='The session line Forge prints at SessionStart: two notes, then how many more (09.113, 11.42).')
S("setups never in hooks",'crates/forge-app/src/hook/decide/mod.rs:484','forge_app (setups only in the apply use case)',family='hooks-session',
  enf='structural: the hook crate path has no setup port (Ports lists none); test s05_91 if any, else a GAP',
  defn='Setups are never offered or run in hooks (05.91).')
S("silent success of a hook",H+'decide/mod.rs:454','forge_app::hook::decide',family='hooks-session',
  enf='principle: Decision::none is the default answer; a hook speaks only through Response variants (DR12)',
  defn='A hook that succeeds with nothing to say prints nothing (01.6).')
S("statement omitted or out of range",C+'select.rs:73','forge_capabilities::select',family='capabilities',
  defn='A statement the selector left out, or with a value out of range, does not hold (05.20).')
S("structural matching of enforcements",'crates/forge-check/src/exec/astgrep.rs:19','forge_check::exec (enforcement executors)',family='hooks-session',
  enf='principle: an enforcement matches structurally (grep/ast-grep/tool/keys/files executors); no model call in forge-check',
  defn='Enforcements match code structurally, never through a model (01.10).')
S("tool server reads and edits as read and edit",G+'permission.rs:111','forge_guard::permission',extra={'crates/forge-app/src/hook/decide/pre.rs:117':'delegate'},family='guard-commands',
  defn="A tool server's reads and edits are matched by permissions as reads and edits of their paths (04.97).")
S("tools exposed to a session",H+'cache.rs:251','forge_app::hook::cache',extra={H+'cache.rs:92':'owner'},family='hooks-session',
  defn='The tools a session exposes on its PATH: pinned tools the project declares or configures, not tools only rules run (06.101).')
S("triggers started by hooks",'crates/forge-check/src/policy.rs:267','forge_check::policy (Trigger -> RunPolicy)',extra={H+'decide/mod.rs:56':'delegate',H+'decide/mod.rs:60':'delegate'},family='hooks-session',
  defn='The run triggers the hooks start: after an edit (against the turn base or HEAD) and at the turn end (08.2).')
S("type check in unattended sessions",H+'decide/post.rs:256','forge_app::hook::decide::post',family='hooks-session',
  defn='In an unattended SDK session the type check follows the typecheck switch (09.68).')
S("unknown hook event",'crates/forge-app/src/host/wire.rs:208','forge_app::host::wire',extra={H+'decide/mod.rs:484':'delegate'},family='hooks-session',
  defn='An unknown hook event gets no opinion (09.6).')
S("unreadable catalogue",H+'runtime/catalogues.rs:16','forge_app::hook::runtime::catalogues',family='capabilities',
  defn='A catalogue that cannot be read leaves a note and gives nothing (05.104).')
S("variables without claude_env_file",H+'decide/events.rs:60','forge_app::hook::decide::events',family='hooks-session',
  defn='Without CLAUDE_ENV_FILE, the session variables go in the context (09.28).')
S("yields_to suppression",C+'deliver.rs:89','forge_capabilities::deliver',family='capabilities',
  defn='A capability yielding to one selected or given is not given (05.52).')
S("session line",H+'decide/events.rs:93','forge_app::hook::decide::events',family='hooks-session',status='multi-same',
  enf='one function (session_line); spec 09.113 and 11.42 state it twice: keep 11.42 and make 09.113 a reference')
S("SessionStart git context limits",H+'decide/events.rs:38','forge_app::hook::decide::events',extra={H+'budgets.rs:118':'owner'},family='hooks-session')
# tests for the 'nothing' concepts (spec number only in the definition)
ai("capabilities never block a hook",{'crates/forge-tests/tests/forge/s05_norms_capabilities_setups/capabilities.rs:367':'test'})
ai("internals refusal duty with user level",{})
ai("internals refusal duty with user level",{'crates/forge-tests/tests/forge/s09_session/entries.rs:233':'test'})
ai("internals refusal duty without user level",{'crates/forge-tests/tests/forge/s09_session/entries.rs:243':'test'})
ai("setups never in hooks",{'crates/forge-tests/tests/forge/s05_norms_capabilities_setups/setups.rs:562':'test'})
ai("agent refused forge's cache and state roots",{'crates/forge-tests/tests/forge/s09_session/pre_tool.rs:49':'test'})
ai("selector failure outcome",{'crates/forge-tests/tests/forge/s05_norms_capabilities_setups/capabilities.rs:275':'test'})
ai("capability never enforces",{'crates/forge-tests/tests/forge/s05_norms_capabilities_setups/capabilities.rs:367':'test'})
ai("hook that cannot do its work",{'crates/forge-tests/tests/forge/s09_session/state.rs:110':'test'})
ai("silent success of a hook",{'crates/forge-tests/tests/forge/s09_session/post_tool.rs:254':'test'})
addf("decision of each decider",F('GAP','spec/04-rules-and-policies.md:449',"04.111 (each decider has its decision; an entry giving the other decision is refused at load) has no test named s04_111 and is not in the c11 closure: the load refusal of a decider entry with the wrong decision is unpinned.",'drift',
  ev='git grep "fn s04_111" crates/forge-tests: no match; guards.rs jumps from s04_110 to s04_112',gap='G11'))
addf("review question of a rule",F('GAP','spec/04-rules-and-policies.md:102',"04.20 (`review` is accepted on a rule only when one of its run actions is test-edits) has no test named s04_20: the load refusal of a review on another rule is unpinned.",'drift',
  ev='git grep "fn s04_20_" crates/forge-tests: no match; file_scope.rs covers 04.1-04.18',gap='G11'))

# ---------------- naming concepts ----------------
NAMES=["Action","Context","Counts","Decision","Exit","Install","Level","Moment","Origin","Places","Question","Reason","Reply","Report","Request","Scope","Settings","Terminal","ToolCall","Trigger","Verdict","decide","diff","run","schemas","serve"]
for n in NAMES:
    m("name `%s` across crates"%n,status='no-owner',owner_now='none',owner_should='n/a (naming: one exported name per meaning)',family='other',
      enforce='rename so each exported name means one thing across crates (or keep it crate-private); a CI script over `pub use`/`pub` item names of every crate flags a name exported by two crates')
m("homonym types inside forge-app",status='no-owner',owner_now='none',owner_should='n/a (naming inside forge-app)',family='other',
  enforce='one name per meaning inside forge-app (Prompt/Read/... renamed); a CI check of duplicate type names per crate')

# ---------------- judged concepts ----------------
m(".forge output directories excluded from plan inputs",status='multi-same',owner_now='crates/forge-packs/src/source.rs:21',owner_should='forge_packs::source',
  enforce='one exported constant (forge-packs source) for the .forge directories, used by the hook cache fingerprint; CI pattern on the ".forge/" literal outside forge-packs and forge-core',
  definition='The .forge output directories left out of the hook plan-cache inputs (the same list the loader skips).')
ai(".forge output directories excluded from plan inputs",{'crates/forge-packs/src/source.rs:21':'owner'})
m("Bash command carried through the hooks",status='multi-differ',owner_now='crates/forge-tests/src/session.rs:392',owner_should='forge_tests::session (one helper running a line as the agent\'s Bash: sourcing CLAUDE_ENV_FILE, with CLAUDE_PROJECT_DIR)',
  enforce='one harness helper (Session::agent_bash) that bash_through calls between its PreToolUse and PostToolUse; no other `sh -c` in forge-tests (CI pattern)',
  differences=[D("SessionStart exported PATH to a venv; bash_through(\"python -c 1\")","crates/forge-tests/src/session.rs:421 bash_through: runs the system python (no CLAUDE_ENV_FILE sourced, no CLAUDE_PROJECT_DIR)","crates/forge-tests/src/session.rs:392 agent_bash: sources CLAUDE_ENV_FILE, runs the venv's python")])
ai("Bash command carried through the hooks",{'crates/forge-tests/src/session.rs:392':'owner'})
m("Claude Code configuration directory",status='multi-differ',owner_now='crates/forge-core/src/world/env.rs:169',owner_should="forge_app::host (Claude Code's configuration directory is host knowledge, INV7; read through forge-core Env as a port value)",
  kinds={'crates/forge-core/src/world/env.rs:169':'owner','crates/forge-app/src/project.rs:63':'delegate','crates/forge-app/src/pipeline.rs:144':'delegate','crates/forge-apply/src/place.rs:215':'delegate','crates/forge-tests/src/fixtures.rs:397':'copy','crates/forge-tests/src/project.rs:114':'copy'},
  enforce='only Env::claude_config_dir reads CLAUDE_CONFIG_DIR/~/.claude; the harness asks the product (or one forge-tests helper honouring CLAUDE_CONFIG_DIR); CI pattern on the ".claude" literal outside forge-core env.rs and forge-app host',
  differences=[D('CLAUDE_CONFIG_DIR set in the test environment','crates/forge-core/src/world/env.rs:169 Env::claude_config_dir: writes the user level under $CLAUDE_CONFIG_DIR','crates/forge-tests/src/fixtures.rs:397 / project.rs:114: read <home>/.claude')])
m("Claude Code event of a hook word",status='multi-differ',owner_now='none',owner_should='forge_app::host::hooks (the hook entries table ROWS: one row per hook word with its Claude Code event)',
  kinds={'crates/forge-app/src/host/hooks.rs:51':'owner','crates/forge-app/src/hook/event.rs:16':'copy','crates/forge-app/src/hook/event.rs:59':'copy','crates/forge-app/src/host/hooks.rs:82':'local','crates/forge-app/src/host/wire.rs:208':'delegate'},
  enforce="EventName carries no Claude Code event (drop the strum `claude` props); host ROWS is the one table and wire.rs asks it; CI pattern on Claude Code event literals (PreToolUse, PostToolBatch, ...) outside forge-app/src/host",
  differences=[D('stdin of the post-tool-types hook without hook_event_name','crates/forge-app/src/host/hooks.rs:51 ROWS: post-tool-types is registered at PostToolBatch','crates/forge-app/src/hook/event.rs:59 default_claude_event: PostToolUse (the input is answered as PostToolUse)')])
m("Claude Code knowledge outside the host module",status='no-owner',owner_now='none',owner_should='forge_app::host (INV7: the only module that knows Claude Code)',family='hooks-session',
  enforce='scripts/ci/architecture.py INV7 check: Claude Code tool names, event names, env vars (CLAUDECODE, CLAUDE_*), file names (.claude/, settings.json) and transcript markers only under crates/forge-app/src/host')
for f in [F('INV7','crates/forge-apply/src/desired/commit.rs:12',"Claude Code's CLAUDECODE variable is written into the commit-check shell text twice in forge-apply (CHECK, GIT_HOOK), beside forge-core's Env::caller; nothing ties the three and none is in forge-app's host module.",'smell',
            ev='commit.rs:12 `pub const CHECK: &str = "sh -c \'[ -z \\"$CLAUDECODE\\" ] || exit 0; ...`; :17 GIT_HOOK same test; env.rs:134 `if self.get("CLAUDECODE").is_some()`',
            others=['crates/forge-apply/src/desired/commit.rs:17','crates/forge-core/src/world/env.rs:134'],gap='G1',src=['conv/fresh-r1:3'])]:
    addf("Claude Code knowledge outside the host module",f)
ai("Claude Code knowledge outside the host module",{'crates/forge-apply/src/desired/commit.rs:12':'local','crates/forge-apply/src/desired/commit.rs:17':'local','crates/forge-core/src/world/env.rs:134':'local'})
m("Claude Code tools of a tool kind",status='multi-same',owner_now='crates/forge-app/src/host/mod.rs:58',owner_should='forge_app::host',
  kinds={'crates/forge-app/src/host/mod.rs:58':'owner','crates/forge-app/src/host/hooks.rs:86':'delegate'},
  enforce="host::tools_of is the one list of Claude Code tool names per kind; triggers.yaml and forge-packs FileTool name tools only through it (or are checked against it at build); CI pattern on Claude Code tool-name literals outside host")
m("Claude Code's worktree directory",status='no-owner',owner_now='none',owner_should='forge_app::host (one constant for Claude Code\'s .claude/worktrees)',
  enforce='one host constant; forge-model files.rs and condor pack code get it as data; CI pattern on ".claude/worktrees" outside forge-app/src/host')
m("a pack's own name (last id segment)",status='multi-same',owner_now='crates/forge-core/src/ids.rs:202',owner_should='forge_core::ids (PackId::last)',
  kinds={'crates/forge-app/src/hook/decide/norms.rs:10':'copy'},enforce='keep the typed PackId in the hook cache and call PackId::last; CI pattern on rsplit(\'/\') over ids outside forge-core')
ai("a pack's own name (last id segment)",{'crates/forge-core/src/ids.rs:202':'owner'})
m("after-edit run of repository files",status='single',owner_now='crates/forge-app/src/hook/runtime/edits.rs:39',owner_should='forge_app::hook::runtime::edits',
  enforce='Ports::after_edit is the only door; the run itself is forge-check Run under Trigger::AfterEdit')
ai("after-edit run of repository files",{'crates/forge-app/src/hook/runtime/edits.rs:39':'owner','crates/forge-app/src/hook/runtime/mod.rs:288':'delegate'})
m("agent name of an active item",status='multi-differ',owner_now='crates/forge-capabilities/src/gates.rs:40',owner_should="forge_model::plan (one list of active capabilities and catalogues with unique agent names across both kinds)",
  kinds={'crates/forge-capabilities/src/gates.rs:40':'owner','crates/forge-capabilities/src/gates.rs:71':'owner','crates/forge-app/src/catalogue.rs:18':'copy','crates/forge-app/src/catalogue.rs:12':'copy','crates/forge-capabilities/src/gates.rs:12':'local'},
  enforce='one function names every active item (capability or catalogue) with a name unique across kinds; `use <name>` looks it up once; forge-app catalogue::active deleted',
  differences=[D('active capability acme/notes and active catalogue other/notes','crates/forge-capabilities/src/gates.rs:40 gather: capability short name `notes`','crates/forge-app/src/catalogue.rs:18 active: catalogue short name `notes` too; `claude-forge use notes` silently returns the capability'),
               D('two packs listed out of id order in the plan','crates/forge-capabilities/src/gates.rs:40 gather: sorted by pack id','crates/forge-app/src/catalogue.rs:18 active: plan order')])
m("assertion a wake",status='single',owner_now='crates/forge-tests/src/session.rs:661',owner_should='forge_tests::session',
  kinds={'crates/forge-tests/src/session.rs:661':'owner','crates/forge-app/src/host/wire.rs:45':'local','crates/forge-tests/tests/forge/s09_session/post_tool.rs:264':'test'},
  enforce='one harness assertion (HookResponse::wakes); tests never compare the exit code to 2 themselves')
m("behaviour policy",status='single',owner_now='crates/forge-guard/src/behaviour.rs:140',owner_should='forge_guard::behaviour (decision) over forge_packs::model::guard::Behaviour (the loaded policy)',
  kinds={'crates/forge-packs/src/model/guard.rs:315':'owner','crates/forge-guard/src/behaviour.rs:1':'owner'},
  enforce='forge-packs owns the loaded Behaviour; forge-guard behaviour::step is the only function deciding on it (classify/step private to forge-guard)')
m("behaviour state of a policy for an agent",status='multi-same',owner_now='crates/forge-guard/src/guard.rs:32',owner_should='forge_guard::guard (BehaviourCounts port) with one map-backed adapter',
  kinds={'crates/forge-guard/src/guard.rs:32':'owner','crates/forge-guard/src/behaviour.rs:43':'owner','crates/forge-app/src/hook/decide/pre.rs:32':'copy','crates/forge-app/src/pack/policy.rs:50':'copy'},
  enforce='one adapter (a BTreeMap<RuleId, BehaviourState> keyed by RuleId) used by the hook and pack test; FreshSession stays the empty case',
  differences=[])
m("caller's role in the session",status='single',owner_now='crates/forge-app/src/hook/decide/mod.rs:401',owner_should='forge_app::hook::decide (an Actor variant: main, subagent, reviewer)',
  enforce='the role is a variant of Actor resolved once in hook::answer; no `reviewer: bool` field (DR4)')
m("capability log decisions",status='single',owner_now='crates/forge-tests/tests/forge/s05_norms_capabilities_setups/selection.rs:58',owner_should='forge_tests::selector (one reader of the capability log in the harness)',
  kinds={'crates/forge-tests/tests/forge/s05_norms_capabilities_setups/selection.rs:58':'owner'},
  enforce='tests read the log only through forge_tests::selector::decisions')
m("capability trigger",status='single',owner_now='crates/forge-capabilities/src/triggers.rs:92',owner_should='forge_capabilities::triggers',
  kinds={'crates/forge-capabilities/data/triggers.yaml:0':'owner','crates/forge-capabilities/src/triggers.rs:164':'owner','crates/forge-capabilities/src/triggers.rs:15':'owner','crates/forge-capabilities/src/triggers.rs:170':'owner','crates/forge-app/src/hook/runtime/mod.rs:112':'delegate'},
  enforce='Trigger is built only by Triggers::embedded from triggers.yaml (private fields); request/keep become one enum (DR4/DR5)')
m("catalogue test case",status='single',owner_now='crates/forge-packs/src/model/items.rs:1006',owner_should='forge_packs::model::items (CatalogueCase; wire Case stays private to wire)',
  kinds={'crates/forge-packs/src/wire/catalogue.rs:49':'delegate'},enforce='INV1: wire Case is pub(crate) in wire; downstream sees only CatalogueCase')
m("catalogues given after an edit",status='single',owner_now='crates/forge-app/src/hook/runtime/catalogues.rs:16',owner_should='forge_app::hook::runtime::catalogues (entries from forge_check::catalogue)',
  kinds={'crates/forge-app/src/hook/decide/mod.rs:309':'owner','crates/forge-app/src/hook/runtime/catalogues.rs:1':'owner','crates/forge-app/src/hook/runtime/catalogues.rs:16':'owner','crates/forge-app/src/hook/decide/mod.rs:90':'delegate'},
  enforce='Ports::catalogues is the only door; CatalogueAnswer built only there')
ai("catalogues given after an edit",{'crates/forge-tests/tests/forge/s05_norms_capabilities_setups/catalogues.rs:208':'test'})
m("command line that loads a capability or catalogue",status='multi-same',owner_now='crates/forge-capabilities/src/deliver.rs:29',owner_should='forge_capabilities::deliver (on_demand_line from forge_core::PROGRAM and USE)',
  kinds={'crates/forge-capabilities/src/deliver.rs:29':'owner','crates/forge-capabilities/src/deliver.rs:31':'delegate','crates/forge-capabilities/src/session.rs:174':'owner','crates/forge-app/src/hook/runtime/mod.rs:438':'delegate','crates/forge-app/src/hook/decide/mod.rs:86':'delegate','crates/forge-app/src/catalogue.rs:158':'copy','crates/forge-app/src/report/text.rs:178':'copy','crates/forge-apply/src/desired/mod.rs:119':'copy','crates/forge-packs/src/load/migrations.rs:168':'copy'},
  enforce='one function renders `<PROGRAM> use <name>` (deliver::on_demand_line or a forge-core helper); CI pattern on the "claude-forge use" literal anywhere in crates/',
  differences=[D('forge_core::PROGRAM renamed','crates/forge-capabilities/src/deliver.rs:29: on-demand lines follow the new name','crates/forge-app/src/catalogue.rs:158, report/text.rs:178, forge-apply desired/mod.rs:119, forge-packs migrations.rs:168: keep the literal claude-forge')])
m("command matcher",status='single',owner_now='crates/forge-packs/src/model/guard.rs:85',owner_should='forge_packs::model::guard (CommandMatcher) evaluated only by forge_guard::matcher',
  kinds={'crates/forge-guard/src/matcher.rs:1':'delegate'},enforce='CommandMatcher built only at load; holds/matches functions private to forge-guard matcher.rs')
ai("command matcher",{'crates/forge-tests/tests/forge/s04_rules/policies/guards.rs:183':'test'})
m("command models re-exported",status='single',owner_now='crates/forge-packs/src/model/command.rs:621',owner_should='forge_packs::model::command (a domain type distinct from the file format; forge-guard re-exports the domain type only)',
  kinds={'crates/forge-packs/src/model/command.rs:621':'owner','crates/forge-packs/src/model/command.rs:225':'owner','crates/forge-guard/src/model.rs:8':'delegate'},
  enforce='INV1: the serde/JsonSchema command file types stay in forge-packs wire; forge-guard sees only the domain model')
m("command position a wrapper runs",status='multi-differ',owner_now='none',owner_should='forge_guard::line::call (one reading of a wrapper through its model options, clusters included)',
  kinds={'crates/forge-guard/src/line/mod.rs:136':'owner','crates/forge-guard/src/line/walk/run.rs:68':'copy'},
  enforce='the walk asks SimpleCommand::effective / Call for the wrapped position; option tests go through args::Opt::is (clusters); CI pattern on `== "-S"`-style option name tests in forge-guard',
  differences=[D("uv project: `env -iS 'pip install requests'`","crates/forge-guard/src/line/walk/run.rs:68 wrapped/given: -S tested by exact name, the cluster -iS is not a split, the script is never parsed: not denied","`env -i -S 'pip install requests'`: split read, pip install denied")])
m("command position after a runner's options",status='multi-differ',owner_now='crates/forge-guard/src/line/call.rs:148',owner_should='forge_guard::line::args (tokens gives the module value position, attached or separate)',
  kinds={'crates/forge-guard/src/line/call.rs:148':'owner','crates/forge-guard/src/line/args.rs:80':'owner','crates/forge-guard/src/line/call.rs:153':'local'},
  enforce='command_after reads the module word from args::tokens (value position) instead of o.next-1',
  differences=[D('uv project: `python3 -mpip install requests`','crates/forge-guard/src/line/call.rs:153 command_after: o.next-1 is the `-mpip` word, no model, pip never a command position: not denied','`python3 -m pip install requests`: pip is a command position: denied')])
m("command positions",status='multi-differ',owner_now='crates/forge-guard/src/line/call.rs:87',owner_should='forge_guard::line::call (Call::does over the model, options skipped)',
  kinds={'crates/forge-guard/src/line/call.rs:87':'owner','crates/forge-app/src/hook/runtime/mod.rs:242':'local','crates/forge-packs/src/model/command.rs:523':'copy'},
  enforce='Command::does_with deleted (or private); Live::only_reads asks Call::does; CI pattern on `does_with` outside forge-guard',
  differences=[D('Bash `git -C . log forge.lock`','crates/forge-app/src/hook/runtime/mod.rs:242 only_reads via Command::does_with([-C, ., log, forge.lock]): None -> Touch::Changes, refused as an internals change','crates/forge-guard/src/line/call.rs:87 Call::does: reads `git log` -> Read (09.43: reading allowed)'),
               D('a model with subcommands and its own `does: read`, called with an unknown subcommand','crates/forge-packs/src/model/command.rs:523 does_with: Read','crates/forge-guard/src/line/call.rs:87 Call::does: None')])
ai("command positions",{'crates/forge-tests/tests/forge/s04_rules/policies/guards.rs:49':'test'})
m("command-line refusal",status='multi-differ',owner_now='crates/forge-app/src/hook/decide/pre.rs:99',owner_should='forge_app::check (AGENT_COMMANDS: the one list of forge commands an agent may run, asked by the hook)',
  kinds={'crates/forge-app/src/hook/decide/pre.rs:99':'owner','crates/forge-app/src/check.rs:63':'owner'},
  enforce='one table (AGENT_COMMANDS) with statusline in it; the docs page is generated from it or checked by docs/scripts/check-pages.ts',
  differences=[D('`forge pack dump` run by the agent','spec 11.30: exempt','docs/src/pages/reference/cli.astro:16: listed as refused (not among the exceptions)')])
ai("command-line refusal",{'crates/forge-tests/tests/forge/s09_session/pre_tool.rs:104':'test','crates/forge-tests/tests/forge/s11_outputs_cli.rs:542':'test'})
m("commands a guard entry judges",status='single',owner_now='crates/forge-packs/src/model/items.rs:779',owner_should='forge_packs::model::items (a Where-like enum: every command or these)',
  kinds={'crates/forge-packs/src/model/items.rs:779':'owner','crates/forge-guard/src/guard.rs:78':'copy'},
  enforce='DR4: replace Option<Vec<CommandMatcher>> by an enum built at load; CompiledGuard holds the model type, not a copy',definition='The commands of a line a guard entry judges: every command when absent (04.109).')
ai("commands a guard entry judges",{'crates/forge-tests/tests/forge/s04_rules/policies/guards.rs:153':'test'})
m("context text of a delivery",status='multi-same',owner_now='crates/forge-capabilities/src/deliver.rs:131',owner_should='forge_capabilities::deliver',
  kinds={'crates/forge-capabilities/src/deliver.rs:131':'owner','crates/forge-app/src/hook/decide/pre.rs:99':'copy'},
  enforce='deliver::render is the only renderer of the on-demand section; command_line asks it; CI pattern on the on-demand heading literal outside deliver.rs')
m("crate description of forge-capabilities",status='single',owner_now='crates/forge-capabilities/src/lib.rs:3',owner_should='forge_capabilities (lib.rs doc; Cargo description restates it)',
  kinds={'crates/forge-capabilities/src/lib.rs:3':'owner','crates/forge-capabilities/Cargo.toml:3':'copy'},enforce='CI check that Cargo description and README agree with lib.rs (two gates, no capability tests)')
m("decider and behaviour results",status='no-owner',owner_now='none',owner_should='forge_guard::decider (one Found/Decided enum for deciders and behaviours)',
  enforce='DR4: replace Option<Option<String>> and the Found.reason Option with variants; clippy option_option lint denied')
m("deny response with a reason",status='multi-same',owner_now='crates/forge-app/src/hook/decide/pre.rs:27',owner_should='forge_app::hook::decide (one Decision::deny)',
  kinds={'crates/forge-app/src/hook/decide/pre.rs:27':'owner','crates/forge-app/src/hook/decide/agents.rs:11':'copy'},enforce='one constructor Decision::deny in decide/mod.rs; the two module helpers deleted')
m("double-quoted escapes removed",status='multi-differ',owner_now='crates/forge-guard/src/line/walk/word.rs:96',owner_should='forge_guard::line::walk::word',
  kinds={'crates/forge-guard/src/line/walk/word.rs:96':'owner','crates/forge-guard/src/line/lex.rs:115':'copy'},
  enforce='the fallback tokenizer calls unescape_dquoted; one escape table',
  differences=[D('a line with a syntax error holding "a\\<newline>b"','crates/forge-guard/src/line/lex.rs:115 tokenizer: keeps the backslash-newline (word a\\\\\\nb)','crates/forge-guard/src/line/walk/word.rs:96 grammar: removes it (word ab)')])
m("entrypoints of an unattended session",status='multi-same',owner_now='crates/forge-app/src/hook/review.rs:95',owner_should='forge_app::host (CLAUDE_CODE_ENTRYPOINT values are Claude Code knowledge)',
  kinds={'crates/forge-app/src/hook/review.rs:95':'owner','crates/forge-app/src/hook/mod.rs:51':'copy','crates/forge-tests/src/session.rs:99':'test'},
  enforce='one host enum of entrypoints (print, sdk-cli, ...) with Attendance derived from it; CI pattern on "sdk-cli" outside host')
m("exit code of a hook call",status='multi-differ',owner_now='crates/forge-app/src/host/wire.rs:45',owner_should='forge_app::host::wire (an exit enum: Quiet or Wake)',
  kinds={'crates/forge-app/src/host/wire.rs:45':'owner','crates/forge-cli/src/main.rs:273':'delegate','crates/forge-tests/src/session.rs:661':'test'},
  enforce='Emitted.code becomes an enum mapped to ExitCode in one place; no i32->u8 conversion with a default',
  differences=[D('an Emitted.code outside u8 (e.g. 256)','crates/forge-app/src/host/wire.rs:45: the hook meant a non-zero exit','crates/forge-cli/src/main.rs:279: u8::try_from fails -> exit 0 (success)')])
m("fact for the guard",status='multi-differ',owner_now='crates/forge-guard/src/context.rs:20',owner_should='forge_guard::context (Surroundings::fact port, one adapter per caller)',
  kinds={'crates/forge-guard/src/context.rs:20':'owner','crates/forge-app/src/hook/runtime/mod.rs:188':'delegate','crates/forge-app/src/pack/policy.rs:30':'delegate','crates/forge-check/src/exec/records.rs:123':'delegate'},
  enforce='the port is the door; each adapter answers from its source (session facts, case facts, nothing known)',
  differences=[D('a guard needing a fact (package manager) judged in forge check records','crates/forge-check/src/exec/records.rs:123 Detached::fact: None (unknown)','crates/forge-app/src/hook/runtime/mod.rs:188 Around::fact: the root unit\'s fact')])
m("hook of a Claude Code event",status='single',owner_now='crates/forge-tests/src/session.rs:255',owner_should='forge_tests::session',kinds={'crates/forge-tests/src/session.rs:255':'owner'},
  enforce='one harness entry runs a hook; tests never spawn `forge hook` themselves')
m("hook process entry",status='single',owner_now='crates/forge-app/src/hook/mod.rs:84',owner_should='forge_app::hook',
  kinds={'crates/forge-app/src/hook/mod.rs:84':'owner','crates/forge-cli/src/main.rs:33':'delegate'},enforce='hook::run is the only entry forge-cli calls for `forge hook`')
m("how a session started",status='multi-same',owner_now='crates/forge-app/src/hook/event.rs:258',owner_should='forge_app::hook::event (StartSource)',
  kinds={'crates/forge-app/src/hook/event.rs:258':'owner','crates/forge-tests/tests/forge/s05_norms_capabilities_setups/selection.rs:51':'test'},
  enforce='StartSource parsed in host wire; the harness has one session_start helper used by all chapter-05 tests')
m("id of a call a snapshot collects",status='multi-same',owner_now='crates/forge-app/src/hook/decide/post.rs:23',owner_should='forge_app::hook::decide (Ctx::snapshot_id beside Ctx::snapshotted)',
  kinds={'crates/forge-app/src/hook/decide/post.rs:23':'owner','crates/forge-app/src/hook/decide/pre.rs:240':'copy'},enforce='one method on Ctx; pre.rs calls it')
m("installer command line",status='single',owner_now='crates/forge-app/src/host/hooks.rs:119',owner_should="forge_core (built from Forge's release repository constant, env.rs:15)",
  kinds={'crates/forge-app/src/host/hooks.rs:119':'owner'},enforce='the install URL derives from the release repository constant; CI pattern on "releases/latest/download/install.sh" outside one place')
ai("installer command line",{'crates/forge-core/src/world/env.rs:15':'delegate'})
addf("installer command line",F('DUP','crates/forge-app/src/host/hooks.rs:119',"The installer command line hard-codes the GitHub owner/repository (mde-pach/claude-forge) that forge-core's release repository constant (env.rs:15) and self_update's install method also name: a renamed repository leaves the not-installed message pointing at the old URL.",'drift',
  ev='hooks.rs:119 `const INSTALL: &str = "curl -LsSf https://github.com/mde-pach/claude-forge/releases/latest/download/install.sh | sh";`',others=['crates/forge-core/src/world/env.rs:15','crates/forge-app/src/self_update.rs:14'],gap='G16',src=['p1 copy row same_as']))
m("installs of commands at every command position",status='single',owner_now='crates/forge-guard/src/decider/package.rs:144',owner_should='forge_guard::decider::package',
  kinds={'crates/forge-guard/src/decider/package.rs:144':'owner','crates/forge-guard/src/decider/mod.rs:76':'delegate'},enforce='decider::installs is the public door delegating to package::installs (private)')
m("internals refusal",status='single',owner_now='crates/forge-app/src/hook/decide/pre.rs:86',owner_should='forge_app::hook::decide::pre',
  kinds={'crates/forge-app/src/hook/decide/pre.rs:86':'owner','crates/forge-app/src/hook/decide/pre.rs:23':'owner'},
  enforce='one refusal function and text; spec restates it in 01.26, 09.42, 09.12, 09.13 (keep 09.42, reference it)')
ai("internals refusal",{'crates/forge-tests/tests/forge/s09_session/pre_tool.rs:49':'test'})
m("kind of a tool call",status='multi-differ',owner_now='crates/forge-app/src/host/mod.rs:50',owner_should='forge_app::host (ToolKind from kind_of; hook::event::Tool carries it instead of a parallel enum)',
  kinds={'crates/forge-app/src/host/mod.rs:15':'owner','crates/forge-app/src/host/mod.rs:50':'owner','crates/forge-app/src/hook/event.rs:85':'copy','crates/forge-app/src/host/mod.rs:45':'local'},
  enforce='one enum of tool kinds (ToolKind) used by both host and hook::event; no catch-all arm in wire.rs tool_of (DR5)',
  differences=[D('a server tool whose kind is ServerOther','crates/forge-app/src/host/mod.rs:15 ToolKind::ServerOther: exists only for matcher expansion, never produced by kind_of','crates/forge-app/src/hook/event.rs:85 Tool: has Server and Other instead; host/wire.rs:110 catch-all maps (Read|Edit|ServerOther, _) to Tool::Other')])
addf("kind of a tool call",F('DUP','crates/forge-app/src/host/mod.rs:15',"ToolKind {Shell, Read, Edit, ServerOther, Agent, Handback, Message} and hook::event::Tool {Shell, Read, Edit, Server, Agent, Handback, Message, Other} enumerate the same kinds by hand; ToolKind::ServerOther is never produced by kind_of and the catch-all arm in wire.rs covers combinations that cannot happen (DR5). Claude Code's file tool names are also an enum in forge-packs (FileTool) parsed by forge-guard, outside host (INV7).",'smell',
  ev='host/mod.rs:15 ToolKind{...}; event.rs:85 Tool{...}; host/wire.rs:95-110 maps kind_of(name) then re-parses FileTool',others=['crates/forge-app/src/hook/event.rs:85','crates/forge-app/src/host/wire.rs:110','crates/forge-packs/src/model/items.rs:712'],gap='G1',src=['conv/fresh-r0:4']))
m("last turn of a session transcript",status='single',owner_now='crates/forge-app/src/host/transcript.rs:80',owner_should='forge_app::host::transcript (reader) producing forge_capabilities::digest::LastTurn (type)',
  kinds={'crates/forge-app/src/host/transcript.rs:1':'owner','crates/forge-app/src/host/transcript.rs:80':'owner','crates/forge-capabilities/src/digest.rs:122':'owner'},
  enforce='only host::transcript reads the transcript format; LastTurn constructed only there')
m("logical records of a file",status='multi-same',differences=[],owner_now='crates/forge-check/src/exec/records.rs:17',owner_should='forge_sdk (one logical-record reader pack code and the engine share; forge-check delegates)',
  kinds={'crates/forge-check/src/exec/records.rs:17':'owner','crates/forge-check/src/exec/records.rs:47':'owner','crates/forge-extensions/src/docker/nonroot.rs:78':'copy','crates/forge-extensions/src/docker/nonroot.rs:108':'copy'},
  enforce='forge-extensions asks the SDK for logical records; CI pattern on hand-joined `\\\\` continuations in forge-extensions')
m("milliseconds in a second",status='multi-same',owner_now='crates/forge-guard/src/behaviour.rs:25',owner_should='forge_guard::behaviour (Moment::from_secs / after)',
  kinds={'crates/forge-guard/src/behaviour.rs:25':'owner','crates/forge-app/src/hook/decide/pre.rs:143':'copy','crates/forge-app/src/pack/policy.rs:155':'copy'},
  enforce='Moment built only by its own constructors (private field); forge-app never multiplies by 1000')
m("moment some seconds later",status='multi-same',owner_now='crates/forge-guard/src/behaviour.rs:24',owner_should='forge_guard::behaviour',
  kinds={'crates/forge-guard/src/behaviour.rs:24':'owner','crates/forge-app/src/hook/decide/pre.rs:143':'copy','crates/forge-app/src/pack/policy.rs:142':'copy'},
  enforce='Moment::after is the only arithmetic on moments; private inner value')
m("nearest directory at or above holding something",status='multi-differ',owner_now='crates/forge-core/src/relpath.rs:75',owner_should='forge_core::relpath (ancestors with a stop rule)',
  kinds={'crates/forge-core/src/relpath.rs:75':'owner','crates/forge-app/src/hook/scope.rs:95':'copy','crates/forge-guard/src/decider/ephemeral.rs:107':'copy','crates/forge-launcher/src/pin.rs:81':'copy'},
  enforce='one forge-core walk-up taking the stop (git top, nested .git) as an argument; CI pattern on `.ancestors()` outside forge-core',
  differences=[D('a nested repository (a directory holding .git) between the start and the git toplevel','crates/forge-guard/src/decider/ephemeral.rs:107 installed: stops at the nested .git','crates/forge-app/src/hook/scope.rs:95 nearest: stops at the git toplevel')])
m("numbers of the capability path (digest limits vs session budgets)",status='multi-same',owner_now='crates/forge-app/src/hook/budgets.rs:106',owner_should='forge_app::hook::budgets (Budgets; DigestLimits built from it)',
  kinds={'crates/forge-app/src/hook/budgets.rs:106':'owner','crates/forge-capabilities/src/digest.rs:27':'copy','crates/forge-capabilities/src/digest.rs:161':'local'},
  enforce='DigestLimits has no constants of its own: the hook passes Budgets values; the disclosure text reads the same values')
m("one-letter options a single-sign word is written as",status='multi-differ',owner_now='crates/forge-guard/src/line/args.rs:31',owner_should='forge_guard::line::args (Opt::letters, used by tokens and Args::has)',
  kinds={'crates/forge-guard/src/line/args.rs:31':'owner','crates/forge-guard/src/line/args.rs:97':'copy','crates/forge-guard/src/line/args.rs:158':'copy'},
  enforce='one cluster reading (Opt::letters) called by tokens and has; the other two deleted',
  differences=[D('`-é` (a two-byte letter after the sign)','crates/forge-guard/src/line/args.rs:31 Opt::letters: one option -é','crates/forge-guard/src/line/args.rs:97 tokens: not a cluster (no char boundary at 2), never split')])
m("optional user configuration file (absent means default)",status='multi-differ',owner_now='none',owner_should='forge_core::fs (one read_optional: absent -> None, other errors typed)',
  kinds={'crates/forge-capabilities/src/config.rs:67':'copy','crates/forge-capabilities/src/store.rs:128':'copy','crates/forge-capabilities/src/triggers.rs:170':'local','crates/forge-core/src/world/http.rs:154':'copy'},
  enforce='one forge-core read_optional; CI pattern on `ErrorKind::NotFound` outside forge-core',
  differences=[D('a directory at the selector.yaml path','crates/forge-capabilities/src/store.rs:128 read_optional: an error','forge-apply / config.rs:67 load: reads none (the shipped configuration)')])
m("package-add detail text (it adds a, b and c)",status='multi-same',owner_now='crates/forge-guard/src/decider/package.rs:152',owner_should='forge_guard::decider::package',
  kinds={'crates/forge-guard/src/decider/package.rs:161':'owner','crates/forge-guard/src/guard.rs:225':'copy'},enforce='one detail function (package::list) used by the decider and the guard edit path')
ai("package-add detail text (it adds a, b and c)",{'crates/forge-guard/src/decider/package.rs:152':'owner'})
m("package-add judging an edit",status='single',owner_now='crates/forge-guard/src/guard.rs:220',owner_should='forge_guard::decider (a DECIDERS table property: judges edits)',
  kinds={'crates/forge-guard/src/guard.rs:220':'owner','crates/forge-guard/src/decider/mod.rs:51':'local'},enforce='DR3: a column of the DECIDERS table, no inline name test')
m("packs do not load",status='multi-differ',owner_now='crates/forge-app/src/exit.rs:57',owner_should='forge_app::error (one typed pack-load failure rendered at the edge)',
  kinds={'crates/forge-app/src/exit.rs:57':'owner','crates/forge-app/src/hook/error.rs:33':'copy'},
  enforce='one error variant carrying the issues; hook and CLI render it from the same variant',
  differences=[D('4 pack errors and 1 warning','crates/forge-app/src/exit.rs:57 AppError::Packs: every issue (warnings included), one per line','crates/forge-app/src/hook/error.rs:33 HookError: the first 3 errors joined by "; "')])
m("parsed command line",status='multi-differ',owner_now='crates/forge-guard/src/line/mod.rs:202',owner_should='forge_guard::guard (Guard::parse: the line from cwd and home with the guard\'s models)',
  kinds={'crates/forge-guard/src/line/mod.rs:189':'owner','crates/forge-guard/src/line/mod.rs:202':'owner','crates/forge-guard/src/line/mod.rs:1':'owner','crates/forge-guard/src/line/walk.rs:49':'local','crates/forge-guard/src/guard.rs:155':'owner','crates/forge-app/src/hook/runtime/mod.rs:253':'delegate','crates/forge-app/src/hook/decide/pre.rs:212':'delegate','crates/forge-app/src/hook/decide/mod.rs:40':'delegate','crates/forge-app/src/pack/policy.rs:140':'delegate','crates/forge-capabilities/src/digest.rs:173':'delegate','crates/forge-check/src/exec/records.rs:147':'delegate'},
  enforce='Line::parse private to forge-guard; callers use Guard::parse (one Start built from cwd and home)',
  differences=[D('Bash `cd ~ && pip install x` judged by forge check records vs the hook','crates/forge-check/src/exec/records.rs:147: home None (cd ~ unknown)','crates/forge-app/src/hook/runtime/mod.rs:253: home given'),
               D('the capability digest of a call','crates/forge-capabilities/src/digest.rs:173: parsed from the root','crates/forge-app/src/hook/runtime/mod.rs:253: parsed from the call\'s cwd')])
m("paths a tool call names",status='multi-differ',owner_now='crates/forge-guard/src/context.rs:74',owner_should='forge_app::host::wire (paths of a tool input) + forge_guard::context::Context::absolute (one resolution, ~ and $HOME expanded)',
  kinds={'crates/forge-guard/src/context.rs:74':'owner','crates/forge-app/src/host/wire.rs:85':'owner','crates/forge-app/src/host/mod.rs:76':'owner','crates/forge-app/src/hook/decide/pre.rs:41':'copy','crates/forge-app/src/hook/decide/events.rs:169':'copy','crates/forge-app/src/host/transcript.rs:7':'copy','crates/forge-app/src/pack/policy.rs:100':'copy','crates/forge-core/src/relpath.rs:33':'delegate','crates/forge-guard/src/decider/package.rs:135':'local','crates/forge-guard/src/permission.rs:151':'local','crates/forge-guard/src/permission.rs:158':'local'},
  enforce='one resolution function (Context::absolute over relpath::resolve) used by pre, events and permission; one reader of input paths (wire claude_paths) used by transcript and policy cases',
  differences=[D('Edit file_path "~/notes.md"','crates/forge-app/src/hook/decide/pre.rs:41 and forge-guard context.rs:74: $HOME/notes.md','crates/forge-app/src/hook/decide/events.rs:169 absolute_path: <cwd>/~/notes.md (repo_path None, the mirror copies a file that does not exist)'),
               D('Edit of ~/proj/pyproject.toml with root /home/u/proj','forge-guard behaviour matchers and internals: pyproject.toml in the repository','crates/forge-app/src/hook/decide/events.rs:175 repo_path: None, manifest_adds and the test-edit ask skip it'),
               D('relative "a.txt" with cwd /r/sub','crates/forge-guard/src/context.rs:74: /r/sub/a.txt','crates/forge-guard/src/permission.rs:151 path_matches (if reached with a relative path): /r/a.txt'),
               D('tool input {file_path: "", path: "src"}','crates/forge-app/src/host/wire.rs:85: drops the empty one, src','crates/forge-app/src/host/transcript.rs:7 and pack/policy.rs:100: take ""'),
               D('"$X/a"','crates/forge-guard/src/context.rs:74 and pre.rs:41: <cwd>/$X/a (a literal path)','crates/forge-guard/src/decider/package.rs:135 inside: unknown, taken as inside')])
m("per-hook-word behaviour",status='multi-same',owner_now='none',owner_should='forge_app::host::hooks (columns of the hook entries table: spinner, not-installed message, lock-while-deciding)',
  kinds={'crates/forge-app/src/hook/event.rs:66':'local','crates/forge-app/src/host/hooks.rs:127':'local','crates/forge-app/src/host/hooks.rs:139':'local'},
  enforce='DR3: one row per hook word holds these properties; no matches! on hook word strings')
m("performing effects",status='single',owner_now='crates/forge-app/src/hook/runtime/effects.rs:15',owner_should='forge_app::hook::runtime::effects',
  kinds={'crates/forge-app/src/hook/decide/mod.rs:320':'owner','crates/forge-app/src/hook/runtime/effects.rs:1':'owner','crates/forge-app/src/hook/runtime/effects.rs:15':'owner'},
  enforce='effects::perform is the only performer; Effect variants only built in decide')
m("permission request verdict",status='single',owner_now='crates/forge-app/src/hook/decide/agents.rs:145',owner_should='forge_app::hook::decide::agents',
  kinds={'crates/forge-app/src/hook/decide/agents.rs:145':'owner','crates/forge-tests/src/session.rs:550':'test'},enforce='the harness reads the verdict only through HookResponse::verdict')
m("permission rule syntax",status='multi-differ',owner_now='crates/forge-guard/src/permission.rs:78',owner_should='forge_packs::load (PermissionRule parsed once at load, DR1; forge-guard receives the typed rule)',
  kinds={'crates/forge-guard/src/permission.rs:78':'owner','crates/forge-packs/src/model/items.rs:750':'copy','crates/forge-packs/src/load/items/policy.rs:74':'copy','crates/forge-app/src/pack/policy.rs:71':'copy'},
  enforce='one parser at load producing a typed rule; the schema regex generated from or checked against it; pack cases parsed by the same function',
  differences=[D('`Read(src/**` (no closing paren) via: hook in a bundled pack (trusted, not schema-validated; a project pack is refused by the schema)','crates/forge-packs/src/load/items/policy.rs:74 load: accepted','crates/forge-guard/src/permission.rs:78 Guard::new: fails in hook planning, every PreToolUse ends in a GuardError note and no policy decides'),
               D('`Bash()` in a bundled pack','crates/forge-packs/src/model/items.rs:750 schema regex (project packs): refused','crates/forge-guard/src/permission.rs:78 parse: every Bash call'),
               D('case `mcp__my-srv__x(arg)`','crates/forge-app/src/pack/policy.rs:71 text_call: refuses the "-" and runs it as a shell command','crates/forge-guard/src/permission.rs:78: accepts the tool')])
m("permissions of a policy",status='single',owner_now='crates/forge-packs/src/load/items/policy.rs:79',owner_should='forge_packs::load::items::policy (tool names checked against data from forge-app host, not a forge-packs enum)',
  kinds={'crates/forge-packs/src/load/items/policy.rs:79':'owner','crates/forge-packs/src/model/items.rs:712':'local'},enforce='INV7: FileTool moves to host; the loader gets the known tool names as data')
m("private directory mode",status='multi-same',owner_now='none',owner_should='forge_core::fs (one private_dir creating 0700 directories)',
  kinds={'crates/forge-app/src/hook/store.rs:129':'copy','crates/forge-capabilities/src/store.rs:20':'copy'},
  enforce='one forge-core function creates private directories; CI pattern on `0o700` outside forge-core')
addf("private directory mode",F('DUP','crates/forge-app/src/hook/store.rs:129','The private directory mode 0o700 is written in forge-app hook store and again in forge-capabilities store; nothing ties them.','drift',
  ev='store.rs:129 private dir mode; capabilities store.rs:20 DIR_MODE',others=['crates/forge-capabilities/src/store.rs:20'],gap='G16'))
m("private file mode",status='multi-same',owner_now='none',owner_should='forge_core::fs (one private file writer, 0600)',
  kinds={'crates/forge-app/src/hook/store.rs:130':'copy','crates/forge-capabilities/src/log.rs:17':'copy','crates/forge-capabilities/src/store.rs:22':'copy'},
  enforce='one forge-core private write; CI pattern on `0o600` outside forge-core')
addf("private file mode",F('DUP','crates/forge-app/src/hook/store.rs:130','The private file mode 0o600 is written three times (hook store PRIVATE_FILE, capability log FILE_MODE, selector store) with no shared owner.','drift',
  ev='hook/store.rs:130 PRIVATE_FILE; capabilities log.rs:17 FILE_MODE; capabilities store.rs:22',others=['crates/forge-capabilities/src/log.rs:17','crates/forge-capabilities/src/store.rs:22'],gap='G16'))
m("program and subcommand of a command line",status='multi-differ',owner_now='crates/forge-guard/src/line/call.rs:35',owner_should='forge_guard::line::call (Call::at: the command read through its model)',
  kinds={'crates/forge-guard/src/line/call.rs:35':'owner','crates/forge-capabilities/src/digest.rs:172':'copy','crates/forge-capabilities/src/digest.rs:161':'local'},
  enforce='the digest asks Call::at for program and subcommand; the word-shape heuristic deleted',
  differences=[D('Bash `cat secrets`','crates/forge-capabilities/src/digest.rs:172 command_target: `cat secrets` (an argument sent to the remote selector, against 05.30)','crates/forge-guard/src/line/call.rs:35 Call::at: no subcommand for cat'),
               D('Bash `git -C repo status`','crates/forge-capabilities/src/digest.rs:172: `git`','crates/forge-guard/src/line/call.rs:35: `git status`')])
m("program name in messages to the person",status='multi-same',owner_now='crates/forge-core/src/lib.rs:38',owner_should='forge_core (PROGRAM)',
  kinds={'crates/forge-core/src/lib.rs:38':'owner','crates/forge-core/src/lib.rs:41':'owner','crates/forge-capabilities/src/error.rs:111':'copy','crates/forge-capabilities/src/store.rs:52':'copy'},
  enforce='messages name the program through forge_core::PROGRAM; CI pattern on "`forge " in message literals')
m("public surface of the hook module",status='single',owner_now='crates/forge-app/src/hook/mod.rs:32',owner_should='forge_app::hook',kinds={'crates/forge-app/src/hook/mod.rs:32':'owner','crates/forge-app/src/port.rs:36':'local','crates/forge-cli/src/main.rs:20':'local'},
  enforce='unreachable_pub plus pub(crate) for every item forge-cli does not name; the crate root re-exports only run, statusline, Level, Emitted')
m("quiet period of a behaviour",status='single',owner_now='crates/forge-guard/src/behaviour.rs:31',owner_should='forge_guard::behaviour over forge_packs::model::guard::Quiet',
  kinds={'crates/forge-guard/src/behaviour.rs:31':'owner','crates/forge-packs/src/model/guard.rs:302':'owner'},enforce='Quiet loaded by forge-packs; QuietUntil and is_quiet private to forge-guard')
ai("quiet period of a behaviour",{'crates/forge-tests/tests/forge/s04_rules/policies/behaviours.rs:150':'test'})
m("reason text of a policy entry",status='multi-same',owner_now='none',owner_should='forge_guard::guard (one reason_of(entry, policy))',
  kinds={'crates/forge-guard/src/guard.rs:189':'copy','crates/forge-guard/src/guard.rs:214':'copy','crates/forge-guard/src/guard.rs:223':'copy','crates/forge-guard/src/guard.rs:232':'copy'},
  enforce='one private helper; the reason resolved at compile (Guard::new) into the compiled entry')
di("reason text of a policy entry",':214',':223',':232')
m("redirection operator and target",status='multi-same',owner_now='crates/forge-guard/src/line/walk/redirect.rs:118',owner_should='forge_guard::line (one operator table for the walk and the fallback tokenizer)',
  kinds={'crates/forge-guard/src/line/mod.rs:85':'owner','crates/forge-guard/src/line/walk/redirect.rs:118':'owner','crates/forge-guard/src/line/lex.rs:173':'copy','crates/forge-guard/src/line/lex.rs:54':'copy'},
  enforce='one operator table and tab stripping shared by walk and lex')
m("refusal of use for an unavailable name",status='multi-same',owner_now='crates/forge-capabilities/src/use_cmd.rs:9',owner_should='forge_capabilities::use_cmd (NotAvailable rendered at the edge)',
  kinds={'crates/forge-capabilities/src/use_cmd.rs:9':'owner','crates/forge-app/src/capability.rs:39':'copy'},enforce='DR7: forge-app renders the typed NotAvailable; no second sentence')
ai("refusal of use for an unavailable name",{'crates/forge-tests/tests/forge/s05_norms_capabilities_setups/capabilities.rs:333':'test'})
m("remote spec text of a launcher",status='multi-same',owner_now='packs/python/uv/commands/uv.yaml:50',owner_should='pack data (command models exec.remote); forge_guard::decider::ephemeral reads it only',
  kinds={'packs/python/uv/commands/uv.yaml:50':'owner','packs/typescript/npm/commands/npx.yaml:5':'owner','crates/forge-guard/src/decider/ephemeral.rs:203':'copy'},
  enforce='INV4/DR14: no fallback text in the engine; exec.remote required at load')
m("repository path of the hook's working directory",status='multi-differ',owner_now='none',owner_should='forge_app::project (one resolution of the repository root and the cwd in it, canonical forms on both sides, shared by hook scope, CLI and launcher)',
  kinds={'crates/forge-app/src/hook/scope.rs:107':'copy','crates/forge-app/src/project.rs:55':'copy','crates/forge-launcher/src/lib.rs:70':'copy','crates/forge-app/src/hook/runtime/planning.rs:230':'delegate','crates/forge-core/src/relpath.rs:7':'delegate'},
  enforce='one function returns (root, here) in one path form; Scope stores the canonical cwd; CI pattern on canonicalize() in forge-app outside it',
  differences=[D('forge.yaml only in /r/sub of git repository /r','crates/forge-app/src/hook/scope.rs:107: hook root /r/sub (RepoId, session store and notes there)','crates/forge-app/src/project.rs:55: forge apply/check use /r'),
               D('relative CLAUDE_PROJECT_DIR','crates/forge-launcher/src/lib.rs:70: joined to the cwd','crates/forge-app/src/hook/scope.rs:107: used as given'),
               D('macOS, repository at /tmp/r (/tmp -> /private/tmp), Claude Code cwd /tmp/r/sub','crates/forge-app/src/hook/scope.rs:107 resolve_at: root /private/tmp/r (canonical), Scope.cwd /tmp/r/sub (raw)','crates/forge-app/src/hook/runtime/planning.rs:230: relative_to gives None, here = "", policies placed only in unit sub are not applied')])
addf("repository path of the hook's working directory",F('DR2','crates/forge-app/src/hook/runtime/planning.rs:230',"The hook guard compares a canonical repository root with the raw envelope cwd: resolve_at canonicalizes the start to find the root but keeps Scope.cwd as given, so relative_to fails when the cwd is reached through a symlink and `here` falls back to the root; policies placed only in a sub-unit are not applied to the call.",'defect',
  ev='scope.rs:113-115 `let top = top.canonicalize().unwrap_or(top); let start = cwd.canonicalize().unwrap_or_else(|_| cwd.clone()); let root = nearest(&start, &top)?;` and :131 `Scope { .., cwd }`; planning.rs:230 `let here = forge_core::relpath::relative_to(self.scope.root(), &self.scope.cwd).unwrap_or_default();`',
  others=['crates/forge-app/src/hook/scope.rs:107','crates/forge-core/src/relpath.rs:7'],inp='macOS: repository at /tmp/r (/tmp -> /private/tmp), Claude Code cwd /tmp/r/sub, a policy placed only in unit sub: root /private/tmp/r, relative_to(root, /tmp/r/sub) is None, here = "", the policy is not applied',gap='G1',src=['conv/fresh-r2:21']))
m("review lifecycle transition",status='no-owner',owner_now='none',owner_should='forge_app::hook::review (ReviewState with one transition function, DR10)',
  kinds={'crates/forge-app/src/hook/review.rs:121':'local'},enforce='DR10: one `ReviewState::step(event)`; ReviewState constructors private to review.rs')
m("review linked at SubagentStart",status='single',owner_now='crates/forge-app/src/hook/review.rs:160',owner_should='forge_app::hook::review',
  kinds={'crates/forge-app/src/hook/review.rs:160':'owner','crates/forge-app/src/hook/decide/agents.rs:112':'delegate'},enforce='Review::agent is the only link; agents.rs asks it')
m("reviewer Agent call of the main agent",status='single',owner_now='crates/forge-app/src/hook/decide/agents.rs:100',owner_should='forge_app::hook::decide::agents',
  kinds={'crates/forge-app/src/hook/decide/agents.rs:100':'owner','crates/forge-tests/tests/forge/s09_session/support.rs:69':'test'},enforce='main_call is the only reader; the harness builds the call through one support helper')
m("reviewer model and effort",status='single',owner_now='crates/forge-core/src/world/env.rs:233',owner_should='forge_app::host (Claude Code subagent frontmatter defaults), read through forge_core Env',
  kinds={'crates/forge-core/src/world/env.rs:233':'owner','crates/forge-core/src/world/env.rs:238':'owner','crates/forge-app/src/pipeline.rs:49':'local','crates/forge-app/src/pipeline.rs:50':'local'},
  enforce='INV7: defaults move into host beside reviewer_definition; pipeline.rs passes values only')
m("selection internals",status='no-owner',owner_now='none',owner_should='forge_capabilities (crate-private items)',family='capabilities',
  enforce='unreachable_pub + pub(crate) for threshold, DEFAULT_THRESHOLD, call_for, decide, decide_one, on_demand_line, Digest internals; lib.rs re-exports only what forge-app names')
m("selector configuration shape",status='multi-differ',owner_now='crates/forge-capabilities/src/config.rs:78',owner_should='forge_capabilities::config',
  kinds={'crates/forge-capabilities/src/config.rs:78':'owner','crates/forge-tests/src/selector.rs:34':'copy'},
  enforce='DR9: the harness asks the binary (or deserializes with the product type); no line-match reader of selector.yaml',
  differences=[D('`model: some-model  # pinned`','crates/forge-capabilities/src/config.rs:78 YAML: some-model','crates/forge-tests/src/selector.rs:34 shipped: "some-model  # pinned"')])
m("selector limits",status='multi-same',owner_now='crates/forge-capabilities/src/select.rs:11',owner_should='forge_capabilities::config (a policy value in SelectorConfig, DR13)',
  kinds={'crates/forge-capabilities/src/select.rs:11':'owner','crates/forge-capabilities/src/selector.rs:20':'owner'},enforce='DR13: behaviour numbers in a policy type, not module constants')
m("selector port",status='single',owner_now='crates/forge-capabilities/src/selector.rs:72',owner_should='forge_capabilities::selector',
  kinds={'crates/forge-capabilities/src/config.rs:22':'delegate','crates/forge-capabilities/src/selector.rs:1':'owner','crates/forge-capabilities/src/selector.rs:72':'owner'},
  enforce='CapabilitySelector trait is the only door to a selector; the HTTP implementation built only in forge-cli composition')
m("session environment file",status='single',owner_now='crates/forge-core/src/world/env.rs:174',owner_should='forge_core::world::env (read) ; forge_app::host (Claude Code knowledge)',
  kinds={'crates/forge-core/src/world/env.rs:174':'owner','crates/forge-tests/src/project.rs:134':'test'},enforce='only Env::claude_env_file reads CLAUDE_ENV_FILE')
m("session of a project",status='single',owner_now='crates/forge-tests/src/session.rs:58',owner_should='forge_tests::session',
  kinds={'crates/forge-tests/src/session.rs:58':'owner','crates/forge-tests/src/project.rs:487':'delegate'},enforce='Project::session delegates to Session::new')
m("session store item update",status='no-owner',owner_now='none',owner_should='forge_app::hook::store (a read-modify-write under the store lock for every event, or Effects that are deltas)',
  kinds={'crates/forge-app/src/hook/store.rs:239':'local','crates/forge-app/src/hook/mod.rs:120':'local','crates/forge-app/src/hook/event.rs:67':'local','crates/forge-app/src/hook/decide/stop.rs:38':'local','crates/forge-app/src/hook/runtime/effects.rs:43':'local'},
  enforce='every event that writes the session state decides under the store lock, or every Effect is a delta applied by store.update under the lock (no SetTurn replacing the whole turn)')
m("session store sweep",status='single',owner_now='crates/forge-app/src/hook/runtime/effects.rs:118',owner_should='forge_app::hook::store (sweep under each store\'s lock)',
  kinds={'crates/forge-app/src/hook/runtime/effects.rs:118':'owner','crates/forge-app/src/hook/runtime/effects.rs:129':'local','crates/forge-app/src/hook/store.rs:182':'delegate'},enforce='the sweep takes each other store\'s lock before removing it')
m("session-start hook name",status='multi-same',owner_now='crates/forge-launcher/src/command.rs:7',owner_should='forge_app::host::hooks (the hook word table)',
  kinds={'crates/forge-launcher/src/command.rs:7':'copy','crates/forge-app/src/host/hooks.rs:52':'owner','crates/forge-app/src/host/hooks.rs:127':'copy','crates/forge-app/src/host/hooks.rs:141':'copy'},
  enforce='one constant for each hook word (EventName as_str); the launcher shares it through forge-core or is checked by a test')
m("setup statements",status='multi-same',owner_now='crates/forge-guard/src/line/mod.rs:40',owner_should='forge_guard::line::builtins (SETUP derived from CHDIR, POPD, DECLARE)',
  kinds={'crates/forge-guard/src/line/mod.rs:40':'owner','crates/forge-guard/src/line/mod.rs:32':'owner'},enforce='SETUP built by concatenating the other builtin lists (const fn), never restated')
di("setup statements",':34',':38')
ai("setup statements",{'crates/forge-guard/src/line/mod.rs:34':'owner','crates/forge-guard/src/line/mod.rs:38':'owner'})
m("shell lines moving PATH and variables from before to now",status='multi-differ',owner_now='crates/forge-app/src/activate.rs:152',owner_should='forge_app::activate',
  kinds={'crates/forge-app/src/activate.rs:152':'owner','crates/forge-app/src/activate.rs:37':'copy'},
  enforce='Activated::exports calls the quoted line writer (lines); one shell quoting through forge-core shell words',
  differences=[D("repository at '/Users/me/My Projects/app' with .venv",'crates/forge-app/src/activate.rs:37 exports: PATH written unquoted (broken export line at SessionStart)','crates/forge-app/src/activate.rs:152 lines: quoted')])
m("single-quote removal",status='multi-same',owner_now='crates/forge-guard/src/line/walk/word.rs:16',owner_should='forge_guard::line::walk::word',
  kinds={'crates/forge-guard/src/line/lex.rs:105':'copy'},enforce='the fallback tokenizer delegates quote removal to walk::word')
ai("single-quote removal",{'crates/forge-guard/src/line/walk/word.rs:16':'owner'})
m("state writes performed while a hook decides",status='no-owner',owner_now='none',owner_should='forge_app::hook::runtime::effects (writes are Effects performed after decide, DR12/INV7)',family='hooks-session',
  enforce='Ports methods are read-only (&self with no writer); launch_dirs, snapshot and bash_tree return what to write as Effects')
m("stdout as one JSON value",status='single',owner_now='crates/forge-app/src/host/wire.rs:248',owner_should='forge_app::host::wire',
  kinds={'crates/forge-app/src/host/wire.rs:248':'owner','crates/forge-tests/src/run.rs:290':'test'},enforce='one writer of hook stdout')
m("test edits approved this turn",status='multi-same',owner_now='crates/forge-check/src/functions/tests.rs:24',owner_should='forge_check::functions::tests (ApprovedTests, Serialize, stored as is in the turn)',
  kinds={'crates/forge-check/src/functions/tests.rs:24':'owner','crates/forge-app/src/hook/turn.rs:209':'copy','crates/forge-app/src/hook/turn.rs:219':'copy'},
  enforce='DR9: the turn stores ApprovedTests itself (one type for one state); no raw BTreeSet<(String,String)>')
ai("test edits approved this turn",{'crates/forge-tests/tests/forge/s09_session/pre_tool.rs:177':'test'})
m("test edits of a file",status='multi-differ',owner_now='crates/forge-app/src/hook/runtime/mod.rs:312',owner_should='forge_check::functions::tests (the test-edits function decides test files; the hook asks it)',
  kinds={'crates/forge-app/src/hook/decide/mod.rs:190':'owner','crates/forge-app/src/hook/runtime/mod.rs:312':'owner'},
  enforce='one decision of "a test file the rule judges" in forge-check, over the model roles (INV2)',
  differences=[D('forge.yaml roles {test-files: {set: ["qa/**"]}} and a test in qa/','crates/forge-app/src/hook/runtime/mod.rs:320 hook: RoleMarker::Tests from the facts (role set honoured)','crates/forge-check/src/functions/tests.rs:240 forge-check: also matches the role default files globs')])
m("test file a test-edits rule judges",status='multi-differ',owner_now='none',owner_should='forge_model::facts (role membership) asked by forge_check::functions::tests',
  kinds={'crates/forge-model/src/facts.rs:324':'owner','crates/forge-app/src/hook/runtime/mod.rs:312':'copy','crates/forge-check/src/functions/tests.rs:226':'copy'},
  enforce='INV2: role membership is decided by forge-model facts only; forge-check never matches role globs itself',
  differences=[D('forge.yaml roles {test-files: {set: ["qa/**"]}}, a test in tests/','crates/forge-model/src/facts.rs:324 (and the hook): not a test file (set replaces the default)','crates/forge-check/src/functions/tests.rs:240: a test file (default files globs matched)')])
m("tests a change of a test file edits",status='single',owner_now='crates/forge-app/src/hook/runtime/mod.rs:312',owner_should='forge_app::hook::runtime',kinds={'crates/forge-app/src/hook/decide/mod.rs:64':'delegate'},
  enforce='Ports::test_edits is the door; Live::test_edits the only implementation')
ai("tests a change of a test file edits",{'crates/forge-app/src/hook/runtime/mod.rs:312':'owner'})
m("tool and specifier of a Tool(specifier) text",status='multi-differ',owner_now='crates/forge-guard/src/permission.rs:78',owner_should='forge_guard::permission (PermissionRule::parse, or its load-time successor)',
  kinds={'crates/forge-app/src/pack/policy.rs:71':'copy'},enforce='pack cases parse Tool(specifier) with PermissionRule::parse',
  differences=[D('a case naming an MCP tool with "-" (mcp__my-srv__x(arg))','crates/forge-app/src/pack/policy.rs:71 text_call: not a tool, run as a shell command','crates/forge-guard/src/permission.rs:78: a tool call')])
ai("tool and specifier of a Tool(specifier) text",{'crates/forge-guard/src/permission.rs:78':'owner'})
m("turn-end run",status='single',owner_now='crates/forge-app/src/hook/runtime/mod.rs:296',owner_should='forge_app::hook::runtime (forge_check Run under Trigger::TurnEnd)',
  kinds={'crates/forge-app/src/hook/decide/mod.rs:60':'delegate'},enforce='Ports::turn_end is the door')
ai("turn-end run",{'crates/forge-app/src/hook/runtime/mod.rs:296':'owner'})
m("two sandbox entries at one depth conflict",status='multi-differ',owner_now='none',owner_should='forge_packs::load::items::policy (one merge rule decided at load; apply uses the merged value)',
  kinds={'crates/forge-packs/src/load/items/policy.rs:147':'copy','crates/forge-apply/src/desired/mod.rs:259':'copy','crates/forge-apply/src/desired/mod.rs:285':'copy'},
  enforce='load produces the merged sandbox per level; forge-apply writes it without merging',
  differences=[D("two same-depth policies with sandbox filesystem.allowWrite '{a}' and '{b}' (a non-literal array)",'crates/forge-packs/src/load/items/policy.rs:147: load error "both set sandbox"','crates/forge-apply/src/desired/mod.rs:259: would merge both lists')])
m("use command output",status='single',owner_now='crates/forge-app/src/capability.rs:27',owner_should='forge_app::capability (edge) over forge_capabilities::use_cmd',
  kinds={'crates/forge-app/src/capability.rs:1':'owner','crates/forge-app/src/capability.rs:27':'owner','crates/forge-capabilities/src/use_cmd.rs:1':'owner'},enforce='use_capability returns the text or NotAvailable; forge-app renders both')
m("variables a declaration command sets",status='multi-same',owner_now='crates/forge-guard/src/line/walk.rs:214',owner_should='forge_guard::line::walk (Line.variables / SimpleCommand.assigns)',
  kinds={'crates/forge-guard/src/line/walk.rs:214':'owner','crates/forge-guard/src/matcher.rs:83':'copy','crates/forge-guard/src/line/mod.rs:239':'copy'},
  enforce='matchers read the assignments the walk recorded; no re-split of words on "="; one NAME(+)=value reader')
drop("variables a declaration command sets",'p1/p10.f:30','fam/g07:F162')
addf("variables a declaration command sets",F('DUP','crates/forge-guard/src/matcher.rs:88',"exports_any re-splits declaration words on '=' though the walk already recorded them as assignments; they agree today because the walk writes NAME=value words (ver g07 M7 refuted the NAME+ case).",'smell',
  ev='matcher.rs:88 `cmd.words[e + 1..].iter().any(|w| w.text.split_once(\'=\')...)`; walk.rs:226 `words.push(Word::plain(format!("{name}={value}")))`',others=['crates/forge-guard/src/line/walk.rs:214'],src=['p1/p10.f:30','fam/g07:F162']))
addf("variables a declaration command sets",F('DUP','crates/forge-guard/src/line/walk.rs:214',"Walker::declaration records `export PATH+=:/x` as the assignment (\"PATH\", \":/x\") and the word \"PATH=:/x\": an append is read as a plain set, while is_assignment (line/mod.rs:239) knows NAME+=. The walk and is_assignment disagree on what the statement does.",'drift',
  ev='walk.rs:224-227 `let (name, value) = self.assignment(k, src); words.push(Word::plain(format!("{name}={value}"))); assigns.push((name, value));`; mod.rs:241-243 `let name = name.strip_suffix(\'+\').unwrap_or(name);`',
  others=['crates/forge-guard/src/line/mod.rs:239'],gap='G2',src=['ver/g07:missed0']))
m("what a command or subcommand does",status='multi-differ',owner_now='crates/forge-packs/src/model/command.rs:56',owner_should='forge_guard::line::call (Call::does reads Does through the model, options skipped)',
  kinds={'crates/forge-packs/src/model/command.rs:56':'owner','crates/forge-packs/src/model/command.rs:523':'copy'},
  enforce='Command::does_with deleted; Does read only through Call',
  differences=[D('`git -C sub log .forge/x` (git.yaml: dir: [-C], log does: read)','crates/forge-packs/src/model/command.rs:523 does_with: matches subcommands at args[0] (-C) -> None -> a change','crates/forge-guard/src/line/call.rs:87 Call::does: log -> Read')])
m("what a package or launcher call does",status='no-owner',owner_now='none',owner_should='forge_guard::decider (exhaustive matches over Does, ADR 0006)',family='guard-commands',
  kinds={'crates/forge-guard/src/decider/package.rs:234':'local','crates/forge-guard/src/decider/package.rs:248':'local','crates/forge-guard/src/decider/ephemeral.rs:134':'local','crates/forge-guard/src/permission.rs:147':'local'},
  enforce='clippy wildcard_enum_match_arm denied in forge-guard (ADR 0006: no catch-all arms)')
m("what the guard reads a call as",status='multi-differ',owner_now='crates/forge-app/src/hook/decide/pre.rs:117',owner_should='forge_guard (an Act built from a typed call in one function both the hook and pack test use)',
  kinds={'crates/forge-app/src/hook/decide/pre.rs:117':'owner','crates/forge-app/src/pack/policy.rs:131':'copy'},
  enforce='one Act builder; forge pack test calls it with the case call',
  differences=[D('policy permission `WebFetch(domain:example.com)` with a case WebFetch(domain:example.com)','crates/forge-app/src/pack/policy.rs:131 pack test: Act::Other(Some(arg)) -> decided','crates/forge-app/src/hook/decide/pre.rs:117 session: Act::Other(None) -> never decides'),
               D('permission `Glob` (via hook), case [{tool: Glob}] without path','crates/forge-app/src/pack/policy.rs:131: Act::Other(None) -> decided','crates/forge-app/src/hook/decide/pre.rs:117: Act::Files(Glob, []) -> no path, no opinion'),
               D('a server read/edit tool','crates/forge-app/src/hook/decide/pre.rs:117 session: Act::Files(Read|Edit, paths)','crates/forge-app/src/pack/policy.rs:131 pack test: Act::Other')])
m("where an ask goes",status='single',owner_now='crates/forge-app/src/hook/review.rs:106',owner_should='forge_app::hook::review (AskPolicy::of)',
  kinds={'crates/forge-app/src/hook/decide/ask.rs:1':'delegate','crates/forge-app/src/hook/decide/ask.rs:27':'delegate','crates/forge-app/src/hook/review.rs:78':'owner','crates/forge-app/src/hook/review.rs:106':'owner'},enforce='AskPolicy built only by AskPolicy::of; route matches it exhaustively')
m("whether a command only reads",status='multi-differ',owner_now='crates/forge-guard/src/line/call.rs:87',owner_should='forge_guard::line::call (Call::does == Read)',
  kinds={'crates/forge-app/src/hook/runtime/mod.rs:242':'copy','crates/forge-app/src/hook/decide/mod.rs:96':'delegate'},
  enforce='Live::only_reads asks Call::does',differences=[D('Bash `git -C . log forge.lock`','crates/forge-app/src/hook/runtime/mod.rs:242 only_reads (does_with): not a read -> internals refusal','crates/forge-guard/src/line/call.rs:87 Call::does: Read')])
ai("whether a command only reads",{'crates/forge-guard/src/line/call.rs:87':'owner'})
m("whether a command sets a matcher's variable",status='single',owner_now='crates/forge-guard/src/matcher.rs:78',owner_should='forge_guard::matcher (over the walk\'s recorded assignments)',
  kinds={'crates/forge-guard/src/matcher.rs:73':'owner','crates/forge-guard/src/matcher.rs:78':'owner','crates/forge-guard/src/matcher.rs:83':'local','crates/forge-guard/src/line/walk.rs:214':'delegate','crates/forge-guard/src/line/mod.rs:239':'local','crates/forge-guard/src/decider/ephemeral.rs:93':'local'},
  enforce='assigns_any/sets_any read SimpleCommand.assigns only (exports_any folded into the walk); ver g07 M7 refuted the NAME+ difference')
m("whether a line's text names a launcher",status='multi-differ',owner_now='crates/forge-guard/src/decider/ephemeral.rs:68',owner_should='forge_guard::line (the parsed Line: positions and words, never the raw text)',
  kinds={'crates/forge-guard/src/decider/ephemeral.rs:68':'owner','crates/forge-guard/src/line/walk.rs:49':'local'},
  enforce='DR8: deciders read the parsed Line only; no split of the raw text',
  differences=[D('`$TOOL cowsay  # like npx` with TOOL unassigned','crates/forge-guard/src/decider/ephemeral.rs:68 names_launcher (raw text): the comment word npx makes it true -> "cannot be checked" finding','the parsed line: names no launcher')])
m("whether a permission rule covers a call",status='single',owner_now='crates/forge-guard/src/permission.rs:111',owner_should='forge_guard::permission',
  kinds={'crates/forge-guard/src/permission.rs:111':'owner','crates/forge-guard/src/permission.rs:67':'owner','crates/forge-guard/src/guard.rs:257':'delegate'},enforce='PermissionRule::matches private to forge-guard; guard.rs permission_holds delegates')
m("whether a person attends the session",status='multi-same',owner_now='crates/forge-app/src/hook/review.rs:99',owner_should='forge_app::host (entrypoint values) -> Attendance',
  kinds={'crates/forge-app/src/hook/review.rs:99':'owner','crates/forge-app/src/hook/review.rs:95':'owner','crates/forge-app/src/hook/mod.rs:51':'copy','crates/forge-app/src/hook/mod.rs:54':'local'},
  enforce='Attendance::of is the only reader of the entrypoint; PRINT_ENTRYPOINT deleted')
m("whether a prompt is the person's",status='multi-differ',owner_now='crates/forge-capabilities/src/digest.rs:114',owner_should="forge_app::host (Claude Code's message markers are host knowledge; one predicate used by wire and transcript)",
  kinds={'crates/forge-capabilities/src/digest.rs:114':'owner','crates/forge-app/src/host/wire.rs:179':'delegate','crates/forge-app/src/host/transcript.rs:15':'copy'},
  enforce='one host predicate; forge-capabilities gets the classified prompt',
  differences=[D('a whitespace-only prompt','crates/forge-app/src/host/wire.rs:179 hook: the person\'s (the turn opens)','crates/forge-app/src/host/transcript.rs:15 transcript: not the person\'s (last turn not reset)')])
m("whether a prompt runs Forge (load pre-check)",status='multi-same',owner_now='crates/forge-capabilities/src/session.rs:174',owner_should='forge_capabilities::session (loads)',
  kinds={'crates/forge-capabilities/src/session.rs:174':'owner','crates/forge-app/src/hook/runtime/mod.rs:438':'copy'},enforce='forge-app calls loads without its own is_forge pre-scan')
m("whether a trigger reads a hook call",status='multi-same',owner_now='crates/forge-capabilities/src/triggers.rs:221',owner_should='forge_capabilities::triggers (Trigger::listens_to, made pub)',
  kinds={'crates/forge-capabilities/src/triggers.rs:221':'owner','crates/forge-capabilities/src/triggers.rs:235':'owner','crates/forge-app/src/hook/runtime/mod.rs:413':'copy'},enforce='listens_to public; forge-app calls it')
m("whether a word is written as an option",status='multi-differ',owner_now='crates/forge-guard/src/line/mod.rs:255',owner_should='forge_guard::line::args (one is_option used by tokens and every decider)',
  kinds={'crates/forge-guard/src/line/mod.rs:255':'owner','crates/forge-guard/src/line/args.rs:91':'copy','crates/forge-guard/src/line/walk/run.rs:193':'copy','crates/forge-guard/src/decider/package.rs:242':'copy','crates/forge-check/src/exec/keys/ops/entries.rs:29':'copy'},
  enforce='one function; CI pattern on starts_with(\'-\') in forge-guard and forge-check outside args.rs',
  differences=[D('`echo - | sh`','crates/forge-guard/src/line/walk/run.rs:193 piped_text: drops "-" as an option','crates/forge-guard/src/line/args.rs:91 tokens: keeps it positional'),
               D('uv project: `python3 -m venv --prompt x /tmp/scratch`','crates/forge-guard/src/decider/package.rs:242 bypass_at: target x (inside the repo) -> denied','`python3 -m venv /tmp/scratch`: not denied'),
               D('`+x` with a plus vocabulary','crates/forge-guard/src/line/args.rs:91 tokens: an option','crates/forge-guard/src/line/mod.rs:255 is_option: not an option')])
m("whether a word names a local path or package",status='multi-differ',owner_now='crates/forge-guard/src/decider/package.rs:63',owner_should='forge_guard::decider (one is_local with the model\'s local prefixes)',
  kinds={'crates/forge-guard/src/decider/package.rs:63':'owner','crates/forge-guard/src/decider/ephemeral.rs:190':'copy','crates/forge-guard/src/decider/ephemeral.rs:210':'copy'},
  enforce='ephemeral asks package::is_local',
  differences=[D('a spec matching a `local` prefix of the model (e.g. file:)','crates/forge-guard/src/decider/package.rs:63 is_local: local','crates/forge-guard/src/decider/ephemeral.rs:190 classify/initializer: a remote spec')])
m("whether a word reads as a subcommand",status='multi-differ',owner_now='crates/forge-guard/src/line/call.rs:35',owner_should='forge_guard::line::call (subcommands read through the model)',
  kinds={'crates/forge-capabilities/src/digest.rs:161':'copy'},enforce='the digest asks Call::at',
  differences=[D('Bash `cat secrets`','crates/forge-capabilities/src/digest.rs:161: secrets reads as a subcommand','crates/forge-guard/src/line/call.rs:35: cat has no subcommands')])
ai("whether a word reads as a subcommand",{'crates/forge-guard/src/line/call.rs:35':'owner'})
m("whether an install changes the project's packages",status='multi-differ',owner_now='crates/forge-guard/src/decider/package.rs:57',owner_should='forge_guard::decider::package (Install::changes_project, made pub)',
  kinds={'crates/forge-guard/src/decider/package.rs:57':'owner','crates/forge-check/src/exec/records.rs:155':'copy'},enforce='forge-check calls Install::changes_project',
  differences=[D("a dry-run option declared in the command model's top-level options (not the subcommand's)",'crates/forge-guard/src/decider/package.rs:57 package decider: the install changes packages','crates/forge-check/src/exec/records.rs:155 records: skipped as a dry run')])
m("whether an option word is of an option class",status='multi-differ',owner_now='crates/forge-guard/src/line/args.rs:170',owner_should='forge_guard::line::args (Opt::is: by name or cluster letters)',
  kinds={'crates/forge-guard/src/line/args.rs:170':'owner','crates/forge-packs/src/model/command.rs:177':'copy','crates/forge-guard/src/decider/discard.rs:25':'copy','crates/forge-guard/src/decider/ephemeral.rs:156':'copy','crates/forge-guard/src/decider/package.rs:53':'copy'},
  enforce='Options::is private to forge-packs (used only to build Opt); every reading goes through Opt::is',
  differences=[D('uv project: `pip install -Ur requirements.txt`','crates/forge-guard/src/decider/package.rs:53 install_at (Options::is by name): -Ur not Requirements -> let through','`pip install -U -r requirements.txt`: denied'),
               D("`env -iS 'pip install requests'`",'crates/forge-guard/src/line/walk/run.rs wrapped/given: Split by name -> script never parsed','`env -i -S ...`: parsed'),
               D('`npx -yp cowsay ./x.js`','crates/forge-guard/src/decider/ephemeral.rs:156 Launch::operand: misses Package -> no ephemeral-exec finding','`npx -y -p cowsay ./x.js`: a finding')])
m("whether the selector is asked here",status='multi-differ',owner_now='crates/forge-capabilities/src/store.rs:86',owner_should='forge_capabilities::store (one function: load config + state -> typed SelectorHere with its error)',
  kinds={'crates/forge-capabilities/src/store.rs:86':'owner','crates/forge-app/src/hook/runtime/mod.rs:149':'copy','crates/forge-app/src/hook/runtime/mod.rs:158':'local','crates/forge-app/src/apply/ask.rs:82':'copy','crates/forge-app/src/report/sources/machine.rs:65':'copy'},
  enforce='one forge-capabilities function composes config load and store state; callers render its typed result',
  differences=[D('<config>/selector.yaml with `timeout_ms: 0`','crates/forge-app/src/hook/runtime/mod.rs:149 hook: selector never consented, no note','crates/forge-app/src/report/sources/machine.rs:65 status: prints the configuration error')])
drop("whether the selector is asked here",'close/c10-dr.f:34')
m("whether the session store is used here",status='multi-differ',owner_now='crates/forge-app/src/hook/scope.rs:81',owner_should='forge_app::hook::scope (Scope::applied)',
  kinds={'crates/forge-app/src/hook/mod.rs:111':'copy'},enforce='keeps_state and applied_project deleted; Scope::applied answers',
  differences=[D('user-level hook without a user record','crates/forge-app/src/hook/mod.rs:111 keeps_state: true (store locked, loaded, written)','crates/forge-app/src/hook/scope.rs:81 Scope::applied: false (no opinion)')])
ai("whether the session store is used here",{'crates/forge-app/src/hook/scope.rs:81':'owner'})
m("whether this level is applied",status='multi-differ',owner_now='crates/forge-app/src/hook/scope.rs:81',owner_should='forge_app::hook::scope (Scope::applied over a read record)',
  kinds={'crates/forge-app/src/hook/scope.rs:81':'owner','crates/forge-app/src/hook/decide/events.rs:20':'copy','crates/forge-app/src/hook/mod.rs:111':'copy'},
  enforce='one Scope::applied; DR9: applied read from the record, not its existence',
  differences=[D('user-level hook without a user record','crates/forge-app/src/hook/mod.rs:111 keeps_state: true','crates/forge-app/src/hook/scope.rs:81 applied: false; crates/forge-app/src/hook/decide/events.rs:20 applied_project: project level only')])
m("which permissions the guard decides",status='single',owner_now='crates/forge-guard/src/guard.rs:24',owner_should='forge_guard::guard',
  kinds={'crates/forge-guard/src/guard.rs:24':'owner','crates/forge-packs/src/model/items.rs:688':'local'},enforce='Permissions enum taken by Guard::new only')
m("word text without its quotes",status='multi-differ',owner_now='crates/forge-guard/src/line/walk/word.rs:10',owner_should='forge_guard::line::walk::word',
  kinds={'crates/forge-guard/src/line/mod.rs:67':'owner','crates/forge-guard/src/line/walk/word.rs:1':'owner','crates/forge-guard/src/line/walk/word.rs:10':'owner','crates/forge-guard/src/line/walk/word.rs:79':'owner','crates/forge-guard/src/line/lex.rs:105':'copy'},
  enforce='the fallback tokenizer produces raw words and calls the walk\'s unquoting; one escape table',
  differences=[D('a line with a syntax error holding "a\\<newline>b"','crates/forge-guard/src/line/lex.rs:105 tokenizer: a\\\\\\nb (backslash-newline kept)','crates/forge-guard/src/line/walk/word.rs:10 grammar: ab'),
               D("`$'a\\tb'` on a line with a syntax error",'crates/forge-guard/src/line/lex.rs:105: no ANSI-C quoting, $a\\tb','crates/forge-guard/src/line/walk/word.rs:10: a<TAB>b')])
m("words of a simple command that may name a file",status='multi-differ',owner_now='crates/forge-guard/src/behaviour.rs:99',owner_should='forge_guard::line (SimpleCommand::file_words including writing redirect targets)',
  kinds={'crates/forge-guard/src/behaviour.rs:99':'owner','crates/forge-app/src/hook/decide/pre.rs:54':'copy'},enforce='one SimpleCommand method; pre.rs touched and behaviour use it',
  differences=[D('`cat x > forge.lock`','crates/forge-app/src/hook/decide/pre.rs:54 touched: names forge.lock (writing redirect target) for internals','crates/forge-guard/src/behaviour.rs:99 command_names_file: does not name forge.lock for a call matcher\'s files')])

# ---------------- concepts auto-judged single/multi that need a status of their own ----------------
m("Forge hook entries of a settings file",status='multi-differ',owner_now='crates/forge-apply/src/desired/mod.rs:301',owner_should='forge_app::host::hooks (the product writes the entries; the harness reads them back with one reader)',
  kinds={'crates/forge-apply/src/desired/mod.rs:301':'owner','crates/forge-tests/src/fixtures.rs:437':'test','crates/forge-tests/src/fixtures.rs:415':'test','crates/forge-tests/src/session.rs:339':'test','crates/forge-tests/tests/forge/s10_apply/entries.rs:196':'test','crates/forge-tests/tests/forge/s09_session/entries.rs:24':'test'},
  enforce='one harness reader (fixtures::forge_entries) used by session dispatch and s10 tests',
  differences=[D('a settings file whose hooks is not an object / not JSON','crates/forge-tests/src/session.rs:339 dispatch: panics','crates/forge-tests/src/fixtures.rs:437 forge_entries: empty')])
m("a command's arguments read through its option vocabulary",status='multi-differ',owner_now='crates/forge-guard/src/line/args.rs:80',owner_should='forge_guard::line::args (tokens: the one tokenizer)',
  kinds={'crates/forge-guard/src/line/args.rs:1':'owner','crates/forge-guard/src/line/args.rs:80':'owner','crates/forge-guard/src/decider/discard.rs:28':'copy','crates/forge-guard/src/decider/package.rs:239':'copy','crates/forge-guard/src/line/walk/run.rs:193':'copy','crates/forge-check/src/exec/keys/ops/entries.rs:29':'copy'},
  enforce='every option reading goes through args::tokens; CI pattern on hand scans for "--" and starts_with(\'-\') in forge-guard deciders',
  differences=[D('`F=src/app.py; git restore "$F"` with src/app.py changed before the turn','crates/forge-guard/src/decider/discard.rs:28 discarded: takes $F as a literal path -> no cover -> deny guard does not hold, asked instead of denied','the walk: knows F=src/app.py'),
               D('uv project: `python3 -m venv --prompt x /tmp/scratch`','crates/forge-guard/src/decider/package.rs:239: target x (option value) -> denied','crates/forge-guard/src/line/args.rs:80 tokens: x is the value of --prompt, target /tmp/scratch')])
m("capability log line",status='multi-same',owner_now='crates/forge-capabilities/src/log.rs:44',owner_should='forge_capabilities::log',
  kinds={'crates/forge-capabilities/src/log.rs:21':'owner','crates/forge-capabilities/src/log.rs:44':'owner','crates/forge-capabilities/src/log.rs:97':'owner','crates/forge-app/src/report/mod.rs:132':'local','crates/forge-app/src/report/text.rs:92':'local','crates/forge-tests/src/selector.rs:242':'test','crates/forge-tests/src/selector.rs:261':'test','crates/forge-tests/tests/forge/s05_norms_capabilities_setups/selection.rs:465':'test','crates/forge-tests/tests/forge/s05_norms_capabilities_setups/selection.rs:58':'test'},
  enforce='DR9: one reader (LogEntry parse beside LogEntry::line); the harness reads the log through it or through `forge status`')
m("catalogue reading place",status='multi-same',owner_now='crates/forge-app/src/catalogue.rs:33',owner_should='forge_app::catalogue (one Here constructor)',
  kinds={'crates/forge-app/src/catalogue.rs:33':'owner','crates/forge-app/src/capability.rs:61':'copy','crates/forge-app/src/hook/runtime/catalogues.rs:25':'copy','crates/forge-app/src/report/sources/machine.rs:27':'copy'},
  enforce='Here built by one function (active_in + read closure); the three hand assemblies call it')
m("command line as the agent's Bash runs it",status='multi-differ',owner_now='crates/forge-tests/src/session.rs:392',owner_should='forge_tests::session (Session::agent_bash)',
  kinds={'crates/forge-tests/src/session.rs:392':'owner','crates/forge-tests/src/session.rs:421':'copy','crates/forge-tests/tests/forge/s06_tools/provisioning.rs:459':'copy','crates/forge-tests/tests/forge/s09_session/start.rs:211':'copy','crates/forge-tests/tests/forge/s10_apply/entries.rs:261':'copy','crates/forge-tests/tests/forge/s10_apply/tools.rs:246':'copy'},
  enforce='one harness helper; CI pattern on `Command::new("sh")`/"/bin/sh" in forge-tests outside session.rs',
  differences=[D('SessionStart exported PATH to a venv','crates/forge-tests/src/session.rs:421 bash_through: system python (CLAUDE_ENV_FILE not sourced)','crates/forge-tests/src/session.rs:392 agent_bash: the venv python'),
               D('a command needing CLAUDE_PROJECT_DIR','crates/forge-tests/tests/forge/s09_session/start.rs:211 in_shell / s06_102_d inline: unset, stdout trimmed','crates/forge-tests/src/session.rs:392 agent_bash: set')])
m("command models a hook reads",status='single',owner_now='crates/forge-app/src/hook/runtime/planning.rs:221',owner_should='forge_app::hook::cache (the session plan cache holds the project models; bundled models from a build-time index, 06.10)',
  kinds={'crates/forge-app/src/hook/runtime/planning.rs:221':'owner','crates/forge-guard/src/guard.rs:150':'local'},enforce='Planning::models is the only door; Guard::models pub(crate)')
m("compiled guard",status='multi-same',owner_now='crates/forge-guard/src/guard.rs:100',owner_should='forge_guard::guard (Guard holds forge-packs Guard entries, no field copy)',
  kinds={'crates/forge-guard/src/guard.rs:100':'owner','crates/forge-guard/src/guard.rs:1':'owner','crates/forge-guard/src/guard.rs:107':'owner','crates/forge-guard/src/guard.rs:75':'copy','crates/forge-packs/src/model/items.rs:775':'owner','crates/forge-packs/src/load/items/policy.rs:101':'delegate'},
  enforce='CompiledGuard deleted (holds &model::Guard); Guard::new the only constructor')
m("fact name of a command-model field",status='multi-same',owner_now='crates/forge-packs/src/model/command.rs:42',owner_should='forge_packs::model::command (the fact deserializer)',
  kinds={'crates/forge-packs/src/model/command.rs:42':'owner','crates/forge-packs/src/model/command.rs:664':'copy'},enforce='managed_by uses the fact deserializer')
m("gates of a capability",status='multi-differ',owner_now='crates/forge-capabilities/src/gates.rs:1',owner_should='forge_capabilities::gates',
  kinds={'crates/forge-capabilities/src/gates.rs:1':'owner','crates/forge-capabilities/Cargo.toml:3':'local','docs/src/content/docs/guide/capabilities.mdx:13':'local'},
  enforce='spec 05 is the definition (two gates); glossary, docs, README and Cargo description restate it or link to it; docs/scripts/check-pages.ts checks the gate names',
  differences=[D('a capability whose tool is not installed','spec glossary (three gates incl. available): kept from the selector','spec 05 and crates/forge-capabilities/src/gates.rs: a candidate')])
drop("gates of a capability")
m("guard surroundings",status='multi-differ',owner_now='crates/forge-guard/src/context.rs:20',owner_should='forge_guard::context (Surroundings port, no file-system default methods; forge_core::fs answers file questions)',
  kinds={'crates/forge-guard/src/context.rs:1':'owner','crates/forge-guard/src/context.rs:20':'owner','crates/forge-app/src/hook/runtime/mod.rs:181':'delegate','crates/forge-app/src/pack/policy.rs:24':'delegate','crates/forge-check/src/exec/records.rs:120':'delegate','crates/forge-core/src/fs.rs:58':'owner','crates/forge-guard/tests/guard.rs:56':'test'},
  enforce='the port has no default methods touching the file system (INV3); is_executable comes from forge-core fs',
  differences=[D('the session facts fail to build','crates/forge-app/src/hook/runtime/mod.rs:181 Around: has_role false, role_is_empty true','crates/forge-app/src/pack/policy.rs:24 CaseSurroundings: case facts; crates/forge-check/src/exec/records.rs:120 Detached: everything unknown')])
m("hook wrapper command of a hook event",status='multi-differ',owner_now='crates/forge-app/src/host/hooks.rs:122',owner_should='forge_app::host::hooks',
  kinds={'crates/forge-app/src/host/hooks.rs:122':'owner','crates/forge-apply/src/desired/commit.rs:12':'copy','crates/forge-apply/src/desired/commit.rs:18':'copy','crates/forge-tests/src/fixtures.rs:467':'test','crates/forge-tests/src/fixtures.rs:478':'test','crates/forge-tests/src/session.rs:455':'test','crates/forge-tests/tests/forge/s10_apply/entries.rs:221':'test','crates/forge-tests/tests/forge/s10_apply/entries.rs:229':'test'},
  enforce='one wrapper builder from PROGRAM (host) that forge-apply commit checks also use; one harness parser',
  differences=[D('forge_core::PROGRAM renamed','crates/forge-app/src/host/hooks.rs:122: hooks follow','crates/forge-apply/src/desired/commit.rs:12: the commit check keeps the literal'),
               D("command `sh -c '... exec claude-forge hook pre-tool --x'`",'crates/forge-tests/src/fixtures.rs:467 hook_event_of: `pre-tool --x`','crates/forge-tests/src/session.rs:455 forge_hook_of: `pre-tool`'),
               D('`claude-forge hook stop` without exec','crates/forge-tests/src/session.rs:455: runs it','crates/forge-tests/src/fixtures.rs:467: ignores it')])
m("moments that call the selector (disclosure vs triggers)",status='multi-differ',owner_now='crates/forge-capabilities/data/triggers.yaml:4',owner_should='forge_capabilities::triggers (the disclosure generated from triggers.yaml)',
  kinds={'crates/forge-capabilities/src/config.rs:105':'copy'},enforce='the disclosure lists the trigger ids from Triggers::embedded; consent hash covers them',
  differences=[D('a trigger added in triggers.yaml','crates/forge-capabilities/data/triggers.yaml: the selector is called at the new moment','crates/forge-capabilities/src/config.rs:105 disclosure and consent hash unchanged: consent not asked again (05.38)')])
ai("moments that call the selector (disclosure vs triggers)",{'crates/forge-capabilities/data/triggers.yaml:4':'owner'})
m("planning of one hook process",status='multi-differ',owner_now='crates/forge-app/src/project.rs:81',owner_should='forge_app::project (Loaded: one loader for CLI and hook)',
  kinds={'crates/forge-app/src/hook/runtime/planning.rs:1':'owner','crates/forge-app/src/hook/runtime/planning.rs:42':'copy','crates/forge-app/src/hook/runtime/planning.rs:59':'copy','crates/forge-app/src/hook/runtime/planning.rs:244':'local','crates/forge-app/src/project.rs:81':'owner'},
  enforce='the hook Planning wraps project::Loaded lazily; one error rendering',
  differences=[D('pack load errors','crates/forge-app/src/hook/runtime/planning.rs:79 hook: the first 3 joined by "; "','crates/forge-app/src/project.rs:81 CLI: every issue as lines'),
               D('a forge.yaml refused','hook: Issues::to_string','CLI: refused() lines')])
m("reviewer definition",status='multi-same',owner_now='crates/forge-app/src/host/mod.rs:81',owner_should='forge_app::host (REVIEWER and the agents path; forge-apply asks host for the file)',
  kinds={'crates/forge-app/src/host/mod.rs:81':'owner','crates/forge-apply/src/desired/mod.rs:122':'copy','crates/forge-apply/src/desired/mod.rs:232':'delegate','crates/forge-tests/tests/forge/s10_apply/apply.rs:201':'test','crates/forge-tests/tests/forge/s10_apply/remove.rs:158':'test','crates/forge-tests/tests/forge/s10_apply/tools.rs:115':'test'},
  enforce='INV7: the agents path built in host from REVIEWER; forge-apply gets the path as a value')
m("selector state of this machine",status='multi-differ',owner_now='crates/forge-capabilities/src/store.rs:86',owner_should='forge_capabilities::store',
  kinds={'crates/forge-capabilities/src/store.rs:66':'owner','crates/forge-capabilities/src/store.rs:86':'owner','crates/forge-app/src/apply/ask.rs:80':'copy','crates/forge-app/src/hook/runtime/mod.rs:140':'copy','crates/forge-app/src/report/sources/machine.rs:59':'copy'},
  enforce='one function composes load + state; callers render its typed errors',
  differences=[D('selector.yaml with `timeout_ms: 0`','crates/forge-app/src/hook/runtime/mod.rs:140 hook: never consented, no note','crates/forge-app/src/report/sources/machine.rs:59 status: prints the configuration error'),
               D('an unreadable key file','hook: NoConsent','status: the read error')])
m("shipped selector configuration",status='multi-differ',owner_now='crates/forge-capabilities/src/config.rs:61',owner_should='forge_capabilities::config',
  kinds={'crates/forge-capabilities/data/selector.yaml:0':'owner','crates/forge-capabilities/src/config.rs:15':'owner','crates/forge-capabilities/src/config.rs:61':'owner','crates/forge-capabilities/src/config.rs:78':'owner','crates/forge-tests/src/selector.rs:34':'test','crates/forge-tests/src/selector.rs:46':'test'},
  enforce='DR9: the harness reads selector.yaml with the product type (or asks the binary)',
  differences=[D("a value line 'model: x # comment'",'crates/forge-capabilities/src/config.rs:78: x','crates/forge-tests/src/selector.rs:34: "x # comment"')])
m("test cases of a capability",status='single',owner_now='crates/forge-packs/src/wire/capability.rs:12',owner_should='forge_packs::wire::capability (no tests field: capabilities have no test cases, 02.63)',
  enforce='ADR 0014/0015 and CONTRIBUTING amended to the spec (no capability tests); the wire type refuses a tests field')
m("timeout of a hook entry",status='multi-same',owner_now='crates/forge-app/src/host/hooks.rs:51',owner_should='forge_app::host::hooks (ROWS timeouts, read by Budgets)',
  kinds={'crates/forge-app/src/host/hooks.rs:51':'owner','crates/forge-app/src/hook/budgets.rs:91':'copy','crates/forge-app/src/hook/budgets.rs:93':'copy','crates/forge-app/src/host/hooks.rs:84':'owner'},
  enforce='Budgets derives review and post_tool_wait from the ROWS timeouts (one const per entry used by both)')
m("user level settings.json",status='multi-differ',owner_now='crates/forge-core/src/world/env.rs:170',owner_should='forge_core::world::env',
  kinds={'crates/forge-core/src/world/env.rs:170':'owner','crates/forge-tests/src/fixtures.rs:397':'test','crates/forge-tests/src/project.rs:114':'test'},
  enforce='the harness derives the user settings path the product way (CLAUDE_CONFIG_DIR honoured)',
  differences=[D('CLAUDE_CONFIG_DIR set','crates/forge-core/src/world/env.rs:170: $CLAUDE_CONFIG_DIR/settings.json','crates/forge-tests/src/fixtures.rs:397: ~/.claude/settings.json')])
m("what a path is to Forge's internals",status='multi-differ',owner_now='crates/forge-app/src/hook/runtime/mod.rs:463',owner_should='forge_core::world::home (Home::contains, physical, with the PATH and launch roots as Home locations)',
  kinds={'crates/forge-app/src/hook/decide/mod.rs:219':'owner','crates/forge-app/src/hook/decide/mod.rs:94':'owner','crates/forge-app/src/hook/runtime/mod.rs:463':'owner','crates/forge-app/src/hook/runtime/mod.rs:61':'local','crates/forge-core/src/world/home.rs:157':'owner'},
  enforce='one physical classification in forge-core Home; Live::internal asks it once',
  differences=[D('a Read of a launcher under <cache>/launch reached through a symlinked directory','crates/forge-app/src/hook/runtime/mod.rs:463 Live::internal PathDir test (lexical): misses','crates/forge-core/src/world/home.rs:157 Home::contains (physical): Internal::Root -> refused although a PATH directory is readable (09.44)')])
m("whether the plan has a type check",status='multi-same',owner_now='crates/forge-app/src/hook/decide/post.rs:18',owner_should='forge_app::hook::decide::post',
  kinds={'crates/forge-app/src/hook/decide/post.rs:18':'owner','crates/forge-app/src/hook/decide/post.rs:274':'copy'},enforce='kept_for_types called at every site; no inline predicate')

addf("turn held in the session store while a hook decides",F('RACE','crates/forge-app/src/hook/decide/stop.rs:38',"Stop decides on a turn read without the store lock (locks_while_deciding is false for Stop, PostTool, PostToolTypes, SessionStart) and then writes the whole turn with Effect::SetTurn; an Advice, Catalogues or Approve update applied by a PostToolTypes (async rewake) or PostTool hook of the same session between Stop's read and its write is overwritten (DR10: the turn has no transition under the lock).",'defect',
  ev='event.rs:66-68 `!matches!(self, EventName::PostTool | EventName::PostToolTypes | EventName::Stop | EventName::SessionStart)`; mod.rs:134-149 load, decide, then `scope.store.lock()` to perform; stop.rs:38 `effects.push(Effect::SetTurn(step.turn))`; effects.rs:43 `Effect::SetTurn(turn) => store.set_turn(&turn)?` vs :44-45 `update_turn`',
  others=['crates/forge-app/src/hook/event.rs:66','crates/forge-app/src/hook/mod.rs:126','crates/forge-app/src/hook/runtime/effects.rs:43'],
  inp='one session: Stop starts and reads the turn; a PostToolTypes rewake hook approves a test edit (Effect::Approve, update_turn) and returns; Stop then performs SetTurn with its earlier copy: the approval is lost and the next edit of that test is asked again',gap='G1',src=['conv/fresh-r1:22']))
addf("command model",F('DUP','crates/forge-guard/tests/guard.rs:149',"The guard suite reads the bundled command models outside the loader (walks packs/ on disk, parse_strict + serde_json::from_value for any file whose parent is named `commands`, no load checks, no pack merge) and loads its own pack with an empty bundled tree, then chains the two model sets by hand: the guard under test is not the one the binary composes.",'drift',
  ev='guard.rs:136-143 `bundled: FileTree::empty()` ... `CommandModels::new(bundled_commands().iter().cloned().chain(own))`; guard.rs:149-171 walk with `path.parent().is_some_and(|p| p.ends_with("commands"))`, `forge_core::yaml::parse_strict`, `serde_json::from_value`',
  others=['crates/forge-packs/src/source.rs:67','crates/forge-guard/src/model.rs:29','crates/forge-guard/tests/guard.rs:120'],gap='G1',src=['conv/fresh-r1:4'],family='test-harness'))
ai("command model",{'crates/forge-guard/tests/guard.rs:149':'copy','crates/forge-guard/tests/guard.rs:120':'test'})

m("command model",status='multi-differ',owner_now='crates/forge-packs/src/model/command.rs:465',owner_should='forge_packs::model::command (models from the loader only: Catalog -> CommandModels::from_catalog)',
  enforce='the guard suite gets bundled models through Catalog::load with FileTree::bundled (as the binary composes it); no walk of packs/ in tests',
  differences=[D('a command file under packs/ that the loader refuses or merges (a later pack overriding a model)','crates/forge-packs/src/source.rs:67 loader: refused or merged','crates/forge-guard/tests/guard.rs:149 bundled_commands: read as is and chained with the test pack models')])
S("selector key read and replaced",'crates/forge-app/src/apply/ask.rs:99','forge_app::apply::ask (read) over forge_capabilities::store (SelectorStore::store_key)',extra={C+'store.rs:110':'owner',C+'store.rs:31':'delegate'},family='capabilities',
  defn="The selector key is read from the configured variable (or asked) at apply and stored, replacing an earlier one (05.39).")

def P(k,key,**kw): M.setdefault(k,{}).setdefault('patch_findings',{})[key]=kw
P("command models a hook reads","DRIFT spec/06-tools.md (06.10)",at='spec/06-tools.md:187')
P("gates of a capability","DOC docs/src/content/docs/guide/capabilities.mdx:13",input="the docs page guide/capabilities: the heading 'The three gates' stands over a sentence saying a capability passes two tests and a two-row table (active, relevant)")
P("gates of a capability","DUP spec/05-norms-capabilities-setups.md (Definitions: Gates 'The two tests ... active ... relevant'; Candidate capability 'An active capability not yet given')",at='spec/05-norms-capabilities-setups.md:39',others=['spec/01-principles.md:312','spec/01-principles.md:224','spec/05-norms-capabilities-setups.md:45'])
P("safe path component of a host id","ERR crates/forge-app/src/host/wire.rs:61",code='LIT',severity='drift',others=['crates/forge-core/src/ids.rs:122'])
P("command read through its model","INV8 crates/forge-tests/tests/forge/s04_rules/policies/guards.rs:1",others=['crates/forge-guard/tests/guard.rs:1','crates/forge-tests/tests/forge/s04_rules/policies/permissions.rs:95','crates/forge-core/tests/core.rs:1'])
P("timeout of a hook entry","DRIFT spec/09-session.md (Budgets: 'review | the pre-tool timeout less 10 s (170 s)'; 'post-tool wait | the post-tool timeout (60 s)')",at='spec/09-session.md:500',others=['spec/09-session.md:490','crates/forge-app/src/host/hooks.rs:54','crates/forge-app/src/hook/budgets.rs:91'])

# ver g07 F146 refuted: the schema validates non-bundled policy files at load (wire/mod.rs:316-329, items.rs:752 regex)
drop("permission rule read",'p1/p10.f:13','fam/g07:F147')
P("tool of a permission rule","DUP crates/forge-packs/src/load/items/policy.rs:78",severity='drift',
  input="only a bundled pack (trusted, not schema-validated, wire/mod.rs:316) with permissions: [{rule: 'Read(src/**', via: hook}] loads, then PermissionRule::parse refuses it when the hook builds the guard; a project pack is refused by the schema regex at load")
m("tool of a permission rule",status='multi-differ',owner_now='crates/forge-guard/src/permission.rs:53',owner_should='forge_packs::load (PermissionRule parsed once at load)',
  kinds={'crates/forge-guard/src/permission.rs:53':'owner'},
  enforce='one parser at load; the Catalog holds the typed rule; load/items/policy.rs:78 and pack/policy.rs:72 call it',
  differences=[D("a bundled (schema-skipped) pack permission `Read(src/**` via: hook",'crates/forge-packs/src/load/items/policy.rs:78 split_once: tool Read, accepted','crates/forge-guard/src/permission.rs:78 parse: refused when the guard is built (every PreToolUse ends in a GuardError note)')])
ai("tool of a permission rule",{'crates/forge-packs/src/load/items/policy.rs:78':'copy','crates/forge-app/src/pack/policy.rs:72':'copy'})
m("permission rule read",status='multi-differ',owner_now='crates/forge-guard/src/permission.rs:78',owner_should='forge_packs::load (PermissionRule parsed once at load, DR1)',
  enforce='see "permission rule syntax": one parser at load',
  differences=[D('`Bash()` in a bundled (schema-skipped) pack','crates/forge-packs/src/model/items.rs:752 schema regex: refused (for project packs)','crates/forge-guard/src/permission.rs:78 parse: every Bash call')])
ai("permission rule read",{'crates/forge-packs/src/model/items.rs:752':'copy'})
P("permission rule syntax","DUP crates/forge-guard/src/permission.rs:84",severity='drift',input="bundled (trusted) packs only, since non-bundled policy files are schema-validated at load: `Bash()` is every Bash call for parse; `Read(src/**` is accepted by the load split and refused by Guard::new; a pack case `mcp__my-srv__x(arg)` is run as a shell command by text_call")

P("forge use subcommand name","DUP crates/forge-capabilities/src/deliver.rs:17",severity='drift',input='',evidence='deliver.rs:17 `pub const USE: &str = "use";` vs check.rs:53 `const AGENT_COMMANDS: &[&str] = &["activate", "exec", "hook", "internal", "serve", "types", "use", "pack"];`')
m("forge use subcommand name",status='multi-same',owner_now='crates/forge-capabilities/src/deliver.rs:17',owner_should='forge_core (one constant for the use subcommand, read by clap, AGENT_COMMANDS and deliver)',
  enforce='AGENT_COMMANDS and clap name the subcommand through the constant; CI pattern on the "use" literal in forge-cli and forge-app check.rs')
ai("forge use subcommand name",{'crates/forge-app/src/check.rs:53':'copy'})
m("seconds per hour",status='multi-same',owner_now='crates/forge-app/src/hook/budgets.rs:96',owner_should='forge_core::world::clock (time constants and civil-date conversions)',
  enforce='one forge-core time module; pack code reaches it through forge-sdk; CI pattern on 3600/86_400 literals')
ai("seconds per hour",{'crates/forge-app/src/hook/budgets.rs:97':'copy','crates/forge-extensions/src/supply_chain/new_deps/mod.rs:37':'copy','crates/forge-extensions/src/supply_chain/new_deps/mod.rs:205':'copy','crates/forge-extensions/src/supply_chain/new_deps/mod.rs:222':'copy'})
m("disclosure text of the selector",status='multi-differ',owner_now='crates/forge-capabilities/src/config.rs:105',owner_should='forge_capabilities::config (disclosure generated from Triggers::embedded)',
  enforce='the disclosure lists the trigger moments from triggers.yaml; the consent hash changes with them',
  differences=[D('a trigger added to or removed from triggers.yaml','crates/forge-capabilities/data/triggers.yaml: the selector is called at the new set of moments','crates/forge-capabilities/src/config.rs:105 disclosure (and the consent hash): unchanged, consent not asked again (05.38)')])
ai("disclosure text of the selector",{'crates/forge-capabilities/data/triggers.yaml:4':'copy'})
m("unquoted word escapes removed",status='multi-differ',owner_now='crates/forge-guard/src/line/walk/word.rs:79',owner_should='forge_guard::line::walk::word',
  kinds={'crates/forge-guard/src/line/lex.rs:129':'copy'},enforce='the fallback tokenizer calls the walk unescaping',
  differences=[D("`$'a\\tb'` on a line with a syntax error",'crates/forge-guard/src/line/lex.rs:129 tokenizer: no ANSI-C quoting, $a\\tb','crates/forge-guard/src/line/walk/word.rs:79 grammar: a<TAB>b')])
m("ecosystem by id",status='multi-same',owner_now='crates/forge-app/src/servers.rs:329',owner_should='forge_packs::model::ecosystem (EcosystemIndex::get by a typed EcosystemId parsed at load)',
  kinds={'crates/forge-app/src/servers.rs:329':'owner'},enforce='one catalog lookup by typed id; no linear scan comparing as_str')
ai("ecosystem by id",{'crates/forge-app/src/activate.rs:45':'copy'})
m("manager command that installs the project",status='multi-same',owner_now='crates/forge-guard/src/decider/package.rs:170',owner_should='forge_packs::model::command (Manager::sync_command)',
  kinds={'crates/forge-guard/src/decider/package.rs:170':'owner','crates/forge-guard/src/decider/package.rs:221':'copy'},enforce='one method on Manager; both sites call it')
m("limits of the digest",status='multi-same',owner_now='crates/forge-capabilities/src/digest.rs:14',owner_should='forge_app::hook::budgets (Budgets; DigestLimits built from it)',
  kinds={'crates/forge-capabilities/src/digest.rs:14':'owner','crates/forge-capabilities/src/digest.rs:27':'copy'},enforce='DigestLimits::STANDARD deleted; the hook passes Budgets values (DR13)')
ai("limits of the digest",{'crates/forge-app/src/hook/budgets.rs:106':'owner'})
m("hook entries table",status='multi-differ',owner_now='crates/forge-app/src/host/hooks.rs:51',owner_should='forge_app::host::hooks',
  enforce="EventName's strum `claude` props deleted; the event of a hook word read from ROWS only",
  differences=[D('the post-tool-types hook word','crates/forge-app/src/host/hooks.rs:51 ROWS: registered at PostToolBatch','crates/forge-app/src/hook/event.rs:29 EventName claude prop: PostToolUse')])
ai("hook entries table",{'crates/forge-app/src/hook/event.rs:29':'copy'})

addf("which permissions the guard decides",F('DUP','crates/forge-app/src/pack/policy.rs:170',"`forge pack test` builds the case guard with Permissions::All, so via: settings permission rules are judged by forge-guard's own matcher (Spec::Exact string equality for named tools, permission.rs:139-143), while in a session Claude Code matches them with its own grammar (e.g. WebFetch(domain:x) by URL domain): a settings rule's case can pass or fail differently from what the session does.",'drift',
  ev='policy.rs:170 guard built with Permissions::All; permission.rs:139-143 Spec::Exact compares the specifier text',others=['crates/forge-guard/src/permission.rs:139','crates/forge-guard/src/guard.rs:24'],
  inp='a settings permission `WebFetch(domain:example.com)` deny and a case calling `WebFetch(https://example.com/a)`: forge-guard compares the specifier text and does not deny; Claude Code in the session denies by domain',gap='G2',src=['ver/g07:missed1'],family='guard-commands'))
addf("length of a delivery's context",F('DUP','crates/forge-capabilities/src/deliver.rs:144',"section_len and body_len count characters for texts but bytes for BLANK_LINE (BLANK_LINE.len()): a third counting rule beside TextCap (bytes) and the notification cap (chars); harmless while BLANK_LINE is ASCII.",'smell',
  ev='deliver.rs:144-152 len(s) counts chars; BLANK_LINE.len() counts bytes',others=['crates/forge-capabilities/src/deliver.rs:148','crates/forge-app/src/hook/budgets.rs:17'],gap='G2',src=['ver/g07:missed3'],family='capabilities'))

json.dump(M,open('manual.json','w'),indent=1)
print(len(M))
