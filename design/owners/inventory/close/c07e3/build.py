import json,re
R='/Users/maximedepachtere/project/claude-forge/.claude/worktrees/forge-ui/'
INV='/private/tmp/claude-503/s/086674814698/scratchpad/inv/'
lines=[l.rstrip('\n') for l in open(INV+'gaps/err-03.txt')]
L='legit'
A='absence is the documented meaning: an Option/missing value (field, file, entry) read as none/empty; no error is lost'
U='cannot fail or the fallback is unreachable for the inputs that reach it (constant regex, split first item, saturating conversion)'
F='flatten of an Option/iterator of Options or of read_dir entries: absent values are skipped, nothing reported elsewhere is lost'
C='send/recv on a channel or socket whose other side left: nothing left to tell; best-effort shutdown/notify'
P='poisoned mutex (only after a panic, already reported) or best-effort cleanup/log/cache write whose failure only costs a recomputation'
T='tree-sitter/JSON shape: a node or field that is not there reads as none, which the caller treats as no match'
V={}
def s(key,verdict,why): V[key]=(verdict,why)
# forge-extensions
for k,w in [('import_linter.rs:66','a chain with no links has no first importer: empty text'),
 ('import_linter.rs:105','a link whose module maps to no file: the finding has no file path (absence)'),
 ('import_linter.rs:109',F),('import_linter.rs:117','a link without line numbers: line 0 is the no-line value of Located'),
 ('import_linter.rs:218','position fallback: no changed and no mapped file -> the first link'),
 ('import_linter.rs:225','call.read errors propagate (?); None = the contracts file is deleted now: no contracts'),
 ('import_linter.rs:226','call.before errors propagate; None = file new in the change: no contracts before'),
 ('import_linter.rs:257','digits matched by \\d+ only fail to parse on u32 overflow: such a line number is dropped'),
 ('mentions.rs:185','Coverage::Whole has no change: no deleted files (documented Call::change)'),
 ('text.rs:26','saturating usize->u32 conversion; unreachable for real line counts'),
 ('fk_index.rs:72','the regex guard ensures args start with a quote; an unterminated string yields no column name'),
 ('fk_index.rs:175','strip_suffix of CR: a line without CR is itself'),
 ('test_runners/edit.rs:59','None = the config does not exist (documented); the only JSON runner (package.json) has create: false so plan() returns before; an absent file never reaches here'),
 ('test_runners/edit.rs:62','an absent bunfig.toml (create: true) is an empty TOML document, which parses; the table is then created'),
 ('test_runners/edit.rs:113','a config that does not parse is not edited (None = no safe edit, documented); the tool itself reports its broken config'),
 ('test_runners/edit.rs:141','same: package.json that does not parse is not edited; npm/jest report it'),
 ('test_runners/edit.rs:187','self-check of the edit: an edit whose result does not parse is refused'),
 ('test_runners/edit.rs:221','serde_json::to_string of a &str cannot fail'),
 ('type_server.rs:172','spans come from the same text; out of range is unreachable'),('type_server.rs:256',U),
 ('npm.rs:37','npm:<name> without a range means any version: "*" is the npm meaning'),('npm.rs:62',F),('npm.rs:84',U),
 ('npm.rs:108',F),('npm.rs:112',F),('npm.rs:123','registry versions that are not semver are not candidates of a semver range'),
 ('snapshot_stale.rs:110',U),('env_template.rs:61','read errors propagate; a template deleted in the change has no keys'),
 ('env_template.rs:99','count of a class never listed: 0'),('env_template.rs:100','count of a class never listed: 0'),
 ('docker/socket.rs:55','no contexts/meta directory: no named context socket (documented None)'),
 ('docker/socket.rs:79','non-unix cfg: the unused argument; a socket cannot be a file type there'),
 ('docker/socket.rs:100','probe read: an error ends the read; the head check then answers false (not docker)'),
 ('test_runners/mod.rs:208','an installed package.json that does not parse is no installed version: the declared range answers (documented fallback)'),
 ('openapi/specs.rs:69','text shorter than HEAD_BYTES (or a cut inside a char): the whole text'),
 ('openapi/specs.rs:137','read errors propagate; a spec deleted now has empty text'),('openapi/specs.rs:167',F),
 ('pyast.rs:44',T),('pyast.rs:47',T),('pyast.rs:58',T),('pyast.rs:78','documented: "" without a name'),('pyast.rs:145',T),('pyast.rs:146',T),('pyast.rs:147',T),('pyast.rs:188',T),
 ('new_deps/mod.rs:102','not swallowed: becomes Lookup::Unreachable with the reason, reported'),
 ('new_deps/mod.rs:145','the registry env var unset: the data URL (documented default registry)'),
 ('new_deps/mod.rs:183','documented: empty when there is none'),('new_deps/mod.rs:209','groups are \\d+ of fixed width: parse cannot fail'),
 ('new_deps/mod.rs:214',U),('new_deps/mod.rs:215','offset without minutes (+05): 0 minutes'),('new_deps/mod.rs:218','documented: None before the epoch'),('new_deps/mod.rs:223',U),
 ('reach.rs:72',F),('reach.rs:98',U),('reach.rs:124','an unreadable file: None, read by walk as "could reach anything" (conservative)'),
 ('reach.rs:172','an unreadable site-packages: no distributions, every package then counts as reachable (conservative)'),
 ('reach.rs:178','a dist-info without METADATA requires nothing'),('reach.rs:184',U),('reach.rs:206',F),('reach.rs:218',U),
 ('reach.rs:242','no top_level.txt: RECORD is read next (documented)'),('reach.rs:252','no RECORD either: no top-level modules'),('reach.rs:268',F),
 ('probe.rs:34','documented: None when the path holds no interpreter that answers; the caller reports the environment as not found'),
 ('names.rs:114',U),('whole.rs:77','no base hits under that key: 0'),('whole.rs:111','Coverage::Whole: no deleted files'),
 ('prisma_drops.rs:43','read errors propagate; a migration deleted now has no text'),('prisma_drops.rs:115','a table with no known columns'),
 ('prisma_drops.rs:148','to_uppercase can change byte offsets of non-ASCII text: the matched uppercase text is shown instead'),('prisma_drops.rs:209','name to the end of the statement'),
 ('pypi.rs:29',U),('pypi.rs:69','explicit absent = false (uv default)'),('pypi.rs:87',F),('pypi.rs:127',U),('pypi.rs:146','yanked absent/false = not yanked (PyPI JSON)'),
 ('pypi.rs:171','a base that does not parse has no deps: every dep is checked as new (fails loud, not open)'),
 ('support/mod.rs:160','a file deleted by the change has no added lines'),('support/mod.rs:175','a new file has no base lines'),('support/mod.rs:176','a deleted file: every base line removed (documented)'),('support/mod.rs:284',F),
 ('registry.rs:269',F),('kubernetes/manifests.rs:73','a kube-linter finding without a file: located at no file; the reader gives a file for every object it reads from files'),
]: s(k,L,w)
s('test_runners/edit.rs:226','swallowed','the pattern is pack data (the action value edit.object); an invalid regex is never refused at load and silently gives no edit')
s('python/alembic/squawk.rs:87','defaulted','a squawk hit read without a line is shown as "line 0"')
s('test_runners/mod.rs:133','defaulted','a network package spec not written <name>@<range> gives an empty version: the package is installed unpinned, no refusal')
s('pypi.rs:168','swallowed','a changed pyproject.toml that does not parse is skipped without a note: the supply-chain check fails open')
# forge-services
for k,w in [('start.rs:61','documented: a missing or unreadable record is a server never started; records are written atomically (save_record), so a torn record cannot happen'),
 ('start.rs:62','same: an undecodable record is a never-started server (records are Forge-written, atomic)'),
 ('start.rs:201','a socket that does not answer ping is not running; the record then tells why'),
 ('rpc.rs:43','unreachable: the header loop only breaks once len is Some; a bad Content-Length keeps reading headers'),
 ('rpc.rs:127',P),('rpc.rs:128',C),('connections.rs:92',P),('connections.rs:101','no unit: the service itself, named ""'),('connections.rs:106',P),
 ('connections.rs:204',C),('connections.rs:213',C),('connections.rs:246',C),
 ('proxy.rs:75',C),('proxy.rs:120',C),('proxy.rs:126','a server line that is not JSON answers no call'),('proxy.rs:127','a message with a method is no answer'),
 ('proxy.rs:168','the stored handshake is the client line already parsed as a request; it always parses'),
 ('proxy.rs:239','ReadyCheckPassed is never refused (only StartRequested is)'),
 ('lifecycle.rs:120',U),('client.rs:125','a failure without text: empty why (the failure kind still says what)'),
 ('client.rs:192','an absent verdicts list fails the length check below: reported as an incomplete answer'),
 ('client.rs:294',C),('client.rs:305',C),('server.rs:127','log file: best effort; the open that follows returns None and logging is off'),('server.rs:147',P),
 ('service/mod.rs:121',C),('service/mod.rs:126',C),('service/mod.rs:137',C),
 ('service/mod.rs:168','start_all warms servers; a start that fails is kept in the slot supervisor and published, asked again at the next question'),
 ('service/mod.rs:356','unreachable default: the guard checked is_some (not_by computed twice)'),
 ('service/mod.rs:492','None verdicts are dropped; the client checks the count and reports an incomplete answer'),
 ('child.rs:50','documented: None at the end or on an error; the server is then treated as exited and supervised'),('child.rs:53','a read error ends the stream (documented)'),
 ('socket.rs:39','a stale temp link from an earlier crash; symlink() reports real errors'),('socket.rs:46','documented: None when gone'),
 ('socket.rs:93','wakes a blocked accept; failure means nobody waits'),('socket.rs:94','the socket file is gone already'),
 ('socket.rs:119','set_write_timeout fails only for a zero duration'),('socket.rs:147','same'),('socket.rs:181',C),
 ('types/config.rs:165','render of an object always gives Some (missing values drop their key, documented 06.152): Null unreachable'),
 ('types/config.rs:217',F),('launch.rs:84','a resolved tool always has argv[0]'),('launch.rs:96','no version: the placeholder is empty in the template text'),
 ('running.rs:61','not serving: the command line runs instead (06.155 fallback)'),
 ('docs.rs:22','LSP requires text on didOpen; absent = empty'),('docs.rs:33',F),('docs.rs:84','clamped to the text (documented)'),('docs.rs:85','clamped (documented)'),
 ('host.rs:164',C),('host.rs:170',C),('host.rs:175','no unit: the repository, named ""'),('host.rs:186',C),('host.rs:193',C),('host.rs:199',C),
 ('host.rs:285','a failed preparation is retried only when a fingerprint is wanted (06.124)'),('host.rs:314','failed units start no instance'),('host.rs:346','failed units are not published as prepared'),
 ('host.rs:364','label for the log'),('host.rs:392','failed units have no environment to watch'),('host.rs:403',C),('host.rs:414',C),('host.rs:418',C),
 ('relay.rs:64',C),('relay.rs:79','a message without method is an answer or ignored'),('relay.rs:80','absent params = null (JSON-RPC)'),('relay.rs:98','didClose without uri releases nothing'),
 ('relay.rs:156','no docs for the slot'),('relay.rs:182','a server that does not start: its supervisor keeps and publishes why'),
 ('mcp/mod.rs:116',None),
]: 
  if w: s(k,L,w)
s('types/config.rs:139','defaulted','a type service with no package and no unversioned server: the launch fails with an empty reason')
s('running.rs:65','swallowed','every TypesError of a served ask (Loading, Timeout, Failed) becomes None: the command line runs, or with an overlay the note says only "its server did not answer"')
s('proxy.rs:197','duplicate','the Refusal drive returns is dropped and the reason re-derived from the state by ended()')
s('proxy.rs:222','duplicate','same as 197: Refusal discarded, ended(config, state) re-derives why')
s('client.rs:203','defaulted','an answer without diagnostics (and no failure) is read as no diagnostics, while verdicts (192) are checked for completeness')
s('client.rs:209','defaulted','same for served files: absent = none')
s('host.rs:177','swallowed','a unit whose preparation failed (Err(why)) answers a relay open with "no server serves <language> here" (UnknownLanguage); route() answers the same unit with Failed(why)')
s('host.rs:271','swallowed','keys() of a unit whose preparation failed is empty: Restart answers success having restarted nothing')
s('mcp/mod.rs:116','swallowed','a provider tool that is not a valid tool id is skipped, so the language counts as available and Forge\'s lsp is written into the settings')
s('mcp/mod.rs:181','defaulted','an unreadable settings file (not UTF-8, unreadable) is read as empty and replaced by Forge\'s text')
# forge-sdk
for k,w in [('types.rs:180','a declaration without module: ""'),('types.rs:219','no binding text: empty'),('types.rs:314','default trait method: unused argument'),
 ('types.rs:474','a folder without a final name (/): empty name'),('types.rs:485',F),('types.rs:486','LSP: an unknown configuration section is answered null'),
 ('types.rs:512','JSON-RPC: absent params = null'),('types.rs:519','an error without message keeps an error, worded "error"'),('types.rs:520','JSON-RPC: absent result = null'),
 ('types.rs:524','absent params = null'),('types.rs:543','default trait method: unused argument'),
 ('action.rs:261','documented: None when the file does not parse; config readers then treat the place as not holding the settings'),
 ('action.rs:266','same, TOML'),('action.rs:268','same, JSON'),('files.rs:80',F),
 ('lsp.rs:36',F),('lsp.rs:83','serverInfo is optional in LSP: the configured name'),('lsp.rs:84','serverInfo.version optional: no version'),
 ('lsp.rs:254','documented: None when an edit falls outside'),('lsp.rs:260','same'),('lsp.rs:351','a file without extension'),
 ('lsp.rs:352','no language for the extension and no "*": empty language id; files are opened only for the server\'s watched extensions'),
 ('registry.rs:269',F)]: s(k,L,w)
s('lsp.rs:312','swallowed','sync of an open file that exists but cannot be read: the error is dropped and the server keeps the old text')
# forge-tools
for k,w in [('provided.rs:109',F),('resolve.rs:364','no version: no version word'),('resolve.rs:421','canonicalize failure: the plain path'),
 ('resolve.rs:568','offline and not installed: the pin is missing, recorded as PinMissing below (06.24, 06.25)'),
 ('resolve.rs:630','a version that cannot be asked: None, reported as VersionUnreadable by resolve_one'),
 ('resolve.rs:702','the other Unavailable kinds are not version problems: filtered out'),
 ('versions.rs:27','documented: None when it cannot be read; the version is asked, not cached'),('versions.rs:28','same'),('versions.rs:29','same'),
 ('versions.rs:93',P),('versions.rs:98','a cached text that does not parse: a cache miss'),('versions.rs:109',P),('versions.rs:143',P),('versions.rs:144',P),
 ('versions.rs:152','constant regex: never fails'),('versions.rs:155','digits only: parses'),
 ('launch.rs:48',F),('launch.rs:57','a path without file name'),('launch.rs:105','no flagged word found: insert at 0'),('launch.rs:135',U),
 ('dialect.rs:107','documented: None when absent or the text does not read'),('dialect.rs:334','to_string of a Value cannot fail'),
 ('dialect.rs:411','a removal error is handed to the person (manual_removal), not lost'),('dialect.rs:415','a collapse that does not apply keeps the text'),
 ('dialect.rs:525',T),('dialect.rs:651','documented None'),
 ('read/json.rs:37',U),('read/json.rs:69',F),('read/json.rs:128','default join of the data format'),('read/json.rs:144','a lookup without its field matches no entry'),('read/json.rs:154','no path holds values: none'),
 ('served.rs:63','stdin that is not UTF-8: no server ask, the command line runs (06.155 fallback)'),('served.rs:70',F),('served.rs:85','a path outside the repository is not the server\'s'),
 ('served.rs:110','no formatted text: the file was already formatted'),('served.rs:129','a file outside the repository: no server answer, the command line runs'),
 ('served.rs:130','a write failure falls back to the command line, which writes the same files and reports the error itself'),
 ('served.rs:188','LSP ranges are required; 0 never reached'),('served.rs:194','message required by LSP'),('served.rs:214',F),('served.rs:273','documented: no severity is an error, as LSP says'),
 ('unit.rs:39','a root outside the repository is shown whole'),('unit.rs:40','same'),
 ('config/mod.rs:96','a tool without config has no places'),('config/mod.rs:172','documented: the root layer when no location'),('config/mod.rs:327','a segment that is no index is a key'),
 ('config/mod.rs:382',F),('config/mod.rs:524','no file text: the settings go on an empty document'),
 ('format.rs:79','a path outside the unit is kept as is'),('audit.rs:161','no code group: the whole match is the code (documented reader form)'),
 ('serve.rs:78','unreadable entries are skipped'),('serve.rs:103',F),('serve.rs:143','no runtime resolves: no script launch; the candidate\'s missing text reports it'),
 ('ops.rs:162','an earlier run\'s copies: absent is fine; create_dir_all errors propagate'),('ops.rs:164','no cwd: relative to the process directory, as the command line'),
 ('ops.rs:168','an absolute path always has a file name'),('ops.rs:285',U),('ops.rs:296','unreachable default: guarded by is_some'),
 ('ops.rs:325','a provided value with no items gives no words (06.150)'),('ops.rs:462','an op declared null in this span is unavailable: reported as Cannot below'),
 ('sdk.rs:91','no read dir: the copies root'),
 ('provision/path.rs:69',F),('provision/path.rs:73',F),('provision/path.rs:75',P),('provision/path.rs:79',P),
 ('diagnostics.rs:24','a line group that is not a number: no line'),('diagnostics.rs:25','same for column'),
 ('provision.rs:398','an install whose executable is not found is not complete: reinstalled'),('provision.rs:436',P),
 ('provision.rs:568','cleanup of a failed install; the error is returned'),('provision.rs:601','same'),('provision.rs:612','same'),('provision.rs:652','progress only; the result is matched below'),
 ('read/mod.rs:55','default note text when the reader gives none'),('read/mod.rs:196','no file: empty placeholder'),('read/mod.rs:197','no dir: empty'),
 ('lines.rs:24','a field not matched renders empty'),('lines.rs:35','annotation without message'),('lines.rs:54','an unreadable file: no line'),
 ('lines.rs:160','annotation without message'),('lines.rs:187','default on text'),('lines.rs:218','a non-number: no line'),('lines.rs:228','default message template'),
]: s(k,L,w)
s('resolve.rs:410','swallowed','pin_exe drops the ProvisionError: an install failure of the pin is not reported; pin_search reports the same failure as InstallFailed / from_provision')
s('resolve.rs:461','swallowed','the launcher tool\'s Unavailable is dropped; without a pin the launch candidate silently gives way')
s('dialect.rs:460','defaulted','no including key: create() gives empty text (an empty config is created) while include() on an existing file answers Manual')
s('served.rs:116','defaulted','a changed file outside the run directory is dropped from the check lines, so the check passes')
s('serve.rs:71','swallowed','an invalid glob segment in a candidate path (pack data, not checked at load) is read as no match')
s('sdk.rs:200','defaulted','an entry without "." reads the key "" of the data: Null (see 202)')
s('sdk.rs:202','defaulted','a data entry whose key is absent is Null: a reader keep then keeps no code, a written file holds "null"')
s('sdk.rs:211','defaulted','a keep entry that is not a list keeps no code: every finding dropped')
s('diagnostics.rs:91','swallowed','a fancy_regex runtime error (backtrack limit) is read as no match: the line is not read')
s('lines.rs:13','swallowed','same as diagnostics.rs:91: a regex runtime error is no match')
out=[];miss=[]
for l in lines:
    f,n,code=l.split(':',2)
    key=None
    for k in V:
        kf,kn=k.rsplit(':',1)
        if kn==n and f.endswith(kf): key=k;break
    if not key: miss.append(l); continue
    v,w=V[key]
    out.append({"item":l,"verdict":v,"why":w,"evidence":f"{f}:{n} `{code.strip()}`"})
print('missing',len(miss)); [print(m) for m in miss]
json.dump(out,open(INV+'close/c07e3/items.json','w'))
