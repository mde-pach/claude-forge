C = {}
def c(name, defn, *raws):
    assert name not in C, name
    C[name] = (defn, list(raws))

# ================= identifiers and names =================
c("pack-declared identifier", "a validated name of one kind that packs declare (pack, rule, policy, tool, setup, capability, catalogue, role, command model...): its parse, display and borrow",
  "identifier newtype of a pack-declared name (parse, display, borrow)", "pack-declared name of one kind", "id as written", "id of a text",
  "pack id", "capability id", "catalogue id", "setup id", "tool id", "rule or policy id", "command model id", "child pack id", "role name",
  "name as written", "pack name parsed and validated", "pack name as str reference", "pack name borrowed as str", "display of a pack name",
  "^The names packs give that forge-core does not define")
c("kind of identifier", "which kind of name an identifier is (pack, rule, tool...), used in its messages and schema",
  "kind of identifier", "kind of a pack name that failed")
c("refusal of an identifier", "why a text is refused as an identifier of a kind, and its message",
  "id parse error", "identifier refused", "string refused as an identifier", "refused pack name", "reason an identifier is refused", "message of an id problem")
c("whether a text is one id segment", "whether a text is one id segment [a-z][a-z0-9-]*",
  "whether a string is one id segment", "whether a string is one id segment [a-z][a-z0-9-]*", "whether a text is an id segment",
  "whether a text is one id segment [a-z][a-z0-9-]*", "validity of an id segment")
c("schema pattern of one-line text and of an id segment", "the regular expressions the published schemas give one-line text and an id segment",
  "schema pattern of one-line text and of an id segment")
c("validity of an id path", "whether a slash-separated text is a valid id path of segments", "validity of an id path")
c("validity of a path component", "whether a text is a valid bare path component of an id", "validity of a path component")
c("segments of an id path", "the segments of a slash-separated id path", "segments of an id path")
c("last segment of an id", "the last segment of an id path (a pack's short name, the tool of a setup id)",
  "last segment of an id", "last segment of an id (pack's short name, tool of a setup id)", "last segment of an id path", "pack's short name")
c("file stem of an item id", "the file name stem an item id is written under", "file stem of an item id")
c("pack of an item id", "the pack that owns an item, read from the item's id",
  "pack of an item id", "pack of an item id, as text", "owning pack of an item", "pack owning an item", "pack owning a rule", "who owns an item")
c("owner of a project-layer item", "whether a project-layer item belongs to a pack or the project, read from its id path", "owner of a project-layer item from its id path")
c("depth of an item's owner", "how many packs deep an item's owner sits", "depth of an item's owner", "how deep an item's owner sits")
c("pack and every pack enclosing it", "a pack's parent, ancestors and root pack",
  "pack and every pack enclosing it", "pack and every pack enclosing it (ancestors, parent, root)", "ancestor packs of a pack", "parent pack of a pack", "root pack of a pack id")
c("whether a pack is a root pack", "whether a pack has no enclosing pack", "whether a pack is a root pack")
c("whether an id is within a pack", "whether an id is a pack or names something inside it",
  "whether a pack is within another", "whether an id is a pack or within it", "whether an id names an item or its pack")
c("small validated values shared by item kinds", "the module of small validated values every item kind uses: regular expressions, glob lists, file patterns, places, templates",
  "^Small validated values shared by every item kind", "small validated values")

# ================= pack files, layout, sources =================
c("file kind of a pack file", "which kind of file a pack file is (pack, rule, policy, tool, role, capability, catalogue, setup, ecosystem, forge.yaml), named by schema, directory and replaces class",
  "file kind of a pack file", "kind of a pack file", "item kind of a pack file", "file kind with a schema")
c("pack.yaml as written", "the wire shape of a pack.yaml", "`pack.yaml`", "pack.yaml as written")
c("rule file as written", "the wire shape of a rule file", "`rules/<name>.yaml`", "rule file as written")
c("policy file as written", "the wire shape of a policy file", "`policies/<name>.yaml`", "policy file as written")
c("role file as written", "the wire shape of a role file", "`roles/<name>.yaml`", "role file as written")
c("tool file as written", "the wire shape of a tool file", "`tools/<tool>.yaml`", "tool file as written")
c("capability file as written", "the wire shape of a capability file", "`capabilities/<name>.yaml`", "capability file as written")
c("catalogue file as written", "the wire shape of a catalogue file", "`catalogues/<name>.yaml`", "catalogue file as written")
c("setup file as written", "the wire shape of a setup file", "`setups/<name>/setup.yaml`", "setup file as written")
c("ecosystem file as written", "the wire shape of an ecosystem.yaml", "`ecosystem.yaml`", "ecosystem file as written")
c("item kind directory names", "the directory name of each item kind in a pack and in .forge/, and the reserved names",
  "item kind directory names", "directory names of item kinds in a pack and in .forge/", "reserved directory names of a pack", "reserved pack directories",
  "item kind of a reserved directory name")
c("item kinds listed", "the item kinds a dump or provenance listing goes through", "item kinds listed for dump and provenance")
c(".forge directories the loader reads", "which directories of a repository's .forge/ the loader reads as pack layer",
  ".forge directories the loader reads", "directories of .forge/ the loader reads", "directory read as .forge/packs/", "packs directory loaded beside bundled packs")
c("pack layout", "which file of a pack tree is which (pack directory, item file, layer file) before any is read",
  "The pack layout: which file is which, before any is read", "layout of bundled and project trees", "placing one tree's files", "one file placed in the layout",
  "kind and id path of a layer file", "project layer files placed by kind and id path", "project layer files", "project tree split into packs and layer",
  "every pack directory and the layer", "file directly in a pack directory", "file under a reserved directory", "files of a kind of a pack directory",
  "files of a kind of the project layer", "files of a kind among items and setups", "item files of a kind")
c("tree of pack directories", "one tree of pack directories (packs/ or .forge/packs/): its packs and where each of its files goes",
  "^One tree of pack directories", "one tree of pack directories read", "one tree of pack files", "pack directories of a tree", "pack directories of one tree",
  "one pack directory's files", "files of a tree", "YAML files of a tree", "FileTree accessors", "whether a file tree is empty", "empty project tree",
  "bytes of a tree file by path", "files by path", "empty pack directory")
c("origin of a pack file", "where a pack file comes from: the bundled packs in the binary or the repository's .forge/ layer",
  "^Where pack files come from", "origin of a file tree", "origin of a pack file", "where a pack file comes from", "where an item was read", "provenance of a found item", "file an id comes from")
c("bundled pack files", "the repository's packs/ directory embedded into the binary as a table of files with their JSON",
  "^Embeds the repository's `packs/` directory", "bundled pack files embedded into the binary with their JSON", "bundled pack files embedded into the binary with their json",
  "bundled pack tree from the binary", "one tree file with its JSON", "one tree file with its json", "JSON of a bundled YAML file the loader's reader accepts")
c("bundled packs as dumped", "the bundled packs as `forge pack dump` shows them", "bundled packs as pack dump shows them")
c("project tree from in-memory files", "a project pack tree built from files held in memory", "project tree from files in memory", "project tree from in-memory files")
c("repository .forge/ tree", "the repository's .forge/ tree read as pack files", "repository .forge/ tree")
c("bundled pack directory holding only child packs", "a bundled pack directory that holds child packs and no pack.yaml", "bundled pack directory holding only child packs")
c("whether a project directory is a bundled pack's", "whether a .forge pack directory shadows a bundled pack", "whether a project directory is a bundled pack's")
c("desktop litter file names", "files a desktop leaves in directories that are never part of a pack, shared by the build walk and the loader",
  "desktop litter file names", "^Files a desktop leaves in directories", "files below a pack directory (walk skipping desktop litter)")
c("whether a pack file name is YAML", "whether a pack file name ends in .yaml, and its stem",
  "whether a pack file is YAML", "whether a pack file name is YAML (and its stem)", "stem of a .yaml file name")
c("bytes and text of a pack file", "the bytes or text of one pack file",
  "bytes of a pack file", "text of a pack file")
c("pack file as shown", "a pack file as displayed to the person (path, origin)",
  "display of a pack file", "pack file as shown to the person", "one pack file as shown", "pack file reference")
c("item files found", "item files found in the layout before they are read: their ids, owners and which of two files with one id stands",
  "^Item files found in the layout", "item file found before it is read", "item files found", "item files of a kind with ids, owners and winners",
  "item file of a pack", "how ids of a kind are gathered", "how two files of one id of a kind are gathered", "which of two pack files with one id stands")
c("items of a pack by kind", "the items one pack holds, grouped by kind", "items of a pack by kind")
c("issue of a file under a graft-only directory", "the load issue for a file placed where only grafted packs may stand", "issue of a file under a graft-only directory")
c("issue reported once per directory", "a layout issue reported once for its directory rather than per file", "issue reported once per directory")

# ================= reading pack files (wire) =================
c("reader of pack files", "the reader that turns pack file bytes into parsed values once, and caches them",
  "reader of pack files", "parsed values of every file beforehand", "a file's parsed YAML value, prepared or parsed now", "a file's parsed yaml value, prepared or parsed now",
  "YAML read with its JSON")
c("strict YAML of a pack file", "a pack file's bytes parsed as strict YAML, its problems as load issues",
  "strict YAML of a pack file as load issues", "strict yaml of a pack file as load issues", "strict YAML of a pack file's bytes", "strict yaml of a pack file's bytes",
  "parse problems as load issues")
c("pack file as its wire type", "a parsed pack file as its wire type, checked against its JSON schema",
  "a pack file as its wire type", "a pack file as its wire type with its JSON", "a pack file as its wire type with its json", "a parsed value as its wire type, schema-checked")
c("wire types of pack files", "one serde + schemars type per file kind, exactly the YAML of the spec's formats, every struct closed",
  "^The wire types: one serde", "pack file shape as serde types")
c("model types that are their wire format", "model types that are the file shape itself, deserialised directly instead of built by the loader",
  "model types that are their wire format", "only-true marker / model types as wire types", "wire form of a pack file kind",
  "^An ecosystem's installed packages and environment: the file format and the model are one type",
  "^Where a project root's declaration lists its packages: the file format and the model are one type",
  "^A role's patterns read from tools' configuration: the file format and the model are one type",
  "^The file edits of setup actions: the same types are the file's schema and the model")
c("schema errors of a value", "a value's JSON-schema errors as pointer and message", "schema errors of a value, as pointer and message", "one schema error to report")
c("data files checked against their consumer's schema", "every data entry checked against the schema of the code or engine that reads it, and every data name has a consumer",
  "data files checked against their consumer's schema", "every data name has a consumer and matches its schema")
c("JSON schemas of the file kinds", "the JSON schemas of every file kind and engine data, generated from the wire types and published",
  "^The JSON Schemas of every file kind", "JSON schema of a file kind", "json schema of a file kind", "JSON schemas of every file kind and engine data",
  "json schemas of every file kind and engine data", "published pack JSON schemas", "published pack json schemas")
c("schema of a name glob list", "the JSON schema and its name for a list of name globs", "json schema of a name glob list", "schema name of a name glob list", "schema of a name glob list")
c("schema of a pattern", "the JSON schema and its name for a pack regular expression", "json schema of a pattern", "schema name of a pattern", "schema of a pattern")
c("schema of a template", "the JSON schema and its name for a {name} template", "json schema of a template", "schema name of a template", "schema of a template")
c("schema of an enum of documented words", "the JSON schema of an enum whose words each carry documentation", "schema of an enum of documented words")
c("only-true marker", "a wire field that may only be written `true`, read as a bool, and its schema",
  "only-true marker", "only-true marker value", "wire value `true`", "marker field read as a bool", "marker field read as bool", "marker field read as a unit variant",
  "marker fields of pack files", "schema of the only-true marker", "schema of a marker field without default")
c("one-or-many field", "a wire field written as one value or a list of them, read as a list",
  "one value or a list of them", "one value or a list, as written", "one-or-many field read as a list", "one-or-many field read as list",
  "one-or-many field read as present list", "list of a one-or-many value", "list of one string", "one-string json list collapsed")
c("absent or null field", "how a wire field absent, null or given is told apart and defaulted",
  "absent or null field read as default", "field given even as null")
c("meaning carried by booleans and options in wire types", "wire and apply types where bools or nested options carry meaning an enum should name",
  "meaning carried by booleans and nested options in wire", "booleans for meaning in apply")
c("exactly-one-of file forms", "a wire value written in exactly one of several forms, and the refusal of two",
  "exactly-one-of file forms", "error type of a file-form conversion")
c("JSON pointer of a wire field", "the JSON pointer into a pack file a load issue is placed at", "JSON pointer of a wire field", "JSON pointer segments / dotted key of a pointer")
c("message of an undefined field", "the load message for a field the wire type does not define", "message of an undefined field")
c('file shape of a behaviour', 'the wire shape of behaviour as a support file writes it', 'file shape of a behaviour')
c('file shape of a block', 'the wire shape of block as a support file writes it', 'file shape of a block')
c('file shape of a call matcher', 'the wire shape of call matcher as a support file writes it', 'file shape of a call matcher')
c('file shape of a candidate', 'the wire shape of candidate as a support file writes it', 'file shape of a candidate')
c('file shape of a command matcher', 'the wire shape of command matcher as a support file writes it', 'file shape of a command matcher')
c('file shape of a command model', 'the wire shape of command model as a support file writes it', 'file shape of a command model')
c('file shape of a field', 'the wire shape of field as a support file writes it', 'file shape of a field')
c('file shape of a files enforcement', 'the wire shape of files enforcement as a support file writes it', 'file shape of a files enforcement')
c('file shape of a JSON field', 'the wire shape of JSON field as a support file writes it', 'file shape of a JSON field', "file shape of a json field")
c('file shape of a location', 'the wire shape of location as a support file writes it', 'file shape of a location')
c('file shape of a package pin', 'the wire shape of package pin as a support file writes it', 'file shape of a package pin')
c('file shape of a release pin', 'the wire shape of release pin as a support file writes it', 'file shape of a release pin')
c('file shape of a shell script option', 'the wire shape of shell script option as a support file writes it', 'file shape of a shell script option')
c('file shape of a wrapper', 'the wire shape of wrapper as a support file writes it', 'file shape of a wrapper')
c('file shape of a written file', 'the wire shape of written file as a support file writes it', 'file shape of a written file')
c('file shape of an example', 'the wire shape of example as a support file writes it', 'file shape of an example')
c('file shape of base copy', 'the wire shape of base copy as a support file writes it', 'file shape of base copy')
c('file shape of example config', 'the wire shape of example config as a support file writes it', 'file shape of example config')
c('file shape of example config entry', 'the wire shape of example config entry as a support file writes it', 'file shape of example config entry')
c('file shape of example word', 'the wire shape of example word as a support file writes it', 'file shape of example word')
c('file shape of expose', 'the wire shape of expose as a support file writes it', 'file shape of expose')
c('file shape of json read', 'the wire shape of json read as a support file writes it', 'file shape of json read')
c('file shape of kept blocks', 'the wire shape of kept blocks as a support file writes it', 'file shape of kept blocks')
c('file shape of native candidate', 'the wire shape of native candidate as a support file writes it', 'file shape of native candidate')
c('file shape of nested commands', 'the wire shape of nested commands as a support file writes it', 'file shape of nested commands')
c('file shape of option classes', 'the wire shape of option classes as a support file writes it', 'file shape of option classes')
c('file shape of platform names', 'the wire shape of platform names as a support file writes it', 'file shape of platform names')
c('file shape of project candidate', 'the wire shape of project candidate as a support file writes it', 'file shape of project candidate')
c('file shape of provision', 'the wire shape of provision as a support file writes it', 'file shape of provision')
c('file shape of quiet', 'the wire shape of quiet as a support file writes it', 'file shape of quiet')
c('file shape of report', 'the wire shape of report as a support file writes it', 'file shape of report')
c('file shape of script candidate', 'the wire shape of script candidate as a support file writes it', 'file shape of script candidate')
c('file shape of stdin reading', 'the wire shape of stdin reading as a support file writes it', 'file shape of stdin reading')
c('file shape of tool candidate', 'the wire shape of tool candidate as a support file writes it', 'file shape of tool candidate')
c('file shape of what a command interprets', 'the wire shape of what a command interprets as a support file writes it', 'file shape of what a command interprets')

# ================= load and catalog =================
c("catalog", "every loaded pack and item, validated and resolved, by id (the Catalog)",
  "^The Catalog: every loaded pack and item", "every loaded pack and item, checked", "^Layer 1 of Forge: pack files")
c("catalog loaded from pack inputs", "the loader: inputs to Catalog in one pass that collects every issue",
  "^The loader: inputs → Catalog", "catalog loaded from inputs", "catalog loaded from pack files")
c("forge-packs crate root", "the lib.rs of forge-packs: what the loader crate exports", "crate root of the loader")
c("catalog of a level", "the Catalog a command or hook loads for a level: bundled packs plus the repository's .forge/, and what happens to its issues",
  "catalog of a level", "catalog of a level (bundled packs plus the project's .forge/)", "catalog of a level (pack inputs of a command and their load)",
  "catalog of the repository's packs", "packs a pack command loads", "call of an engine function over the repository's packs")
c("pack inputs of a load", "what a load reads: bundled packs alone or with a repository's .forge/, and whether bundled files are trusted",
  "what a load reads", "inputs of bundled packs and a repository", "inputs of the bundled packs alone", "inputs trusting the bundled files")
c("whether bundled files skip the load-issue checks", "whether the bundled files are trusted and get only load-only checks",
  "whether bundled files get load-only checks", "whether bundled files skip the load-issue checks")
c("level loaded before its plan", "what a command loads for a level before planning: catalog, forge.yaml, personal file, decisions, facts, places",
  "loading a level", "loading a level (catalog, configs, decisions, facts, plan)", "what a command loaded before its plan", "what a command loaded before its plan (catalog, forge.yaml, personal file, places)",
  "a level's bases and repository id", "^The project's inputs: `forge.yaml` and `.forge/personal/forge.yaml`, read against a Catalog")
c("forge.yaml and the personal file", "the project's forge.yaml and .forge/personal/forge.yaml as pack-format files", "`forge.yaml` and `.forge/personal/forge.yaml`")
c("shared state of a load", "the load context: what is loaded so far, its issues and name resolution", "shared state of a load", "name resolved in the load context")
c("item compiled at load", "an item file being compiled into its model, and the compiled items",
  "compiled items", "item being compiled", "rules, policies, capabilities, catalogues and setups compiled",
  "^Rules and policies, capabilities and setups: compiled, then checked")
c("load issues", "every problem found while loading packs or forge.yaml, each with file, JSON pointer, message and severity; the list and its accessors",
  "^Load issues: every problem found while loading", "every issue of one load", "every load issue", "load issue accessors", "number of load issues",
  "iteration over load issues", "item type of the issue list iterator", "iterator type of the issue list", "load issues owned", "load issues of pack and config files",
  "whether a load found nothing")
c("one load issue", "one load problem in one file at a JSON pointer, recorded as error or warning",
  "one load problem in one file", "load issue recorded", "load error recorded at a file pointer", "load warning recorded at a file pointer")
c("load issues sorted and deduplicated", "the issue list put in order with duplicates dropped", "load issues sorted and deduplicated")
c("whether an issue stops a command", "whether a load issue is an error that stops the command or a warning",
  "whether an issue stops a command", "load errors among issues", "load warnings among issues", "whether a load found an error", "warnings of a load")
c("load issue as JSON", "a load issue written as JSON for `forge pack validate --json`", "load issue as JSON", "load issue as json")
c("packs do not load", "the failure a command or hook gives when the packs do not load, and which issues it prints", "packs do not load")
c("content lints of items", "advice-level lints over an item's texts, such as naming tools it does not list",
  "content lints of items", "issue text of an item naming tools it does not list", "tools an item's text talks about without naming")
c("every name an item may reference", "the set of names an item may reference in its conditions", "every name an item may reference")
c("name an item references", "a reference by name from an item to a role, tool, data, code entry or other item, parsed and resolved against what is loaded",
  "name an item references", "name an item references, parsed", "name of a referenced item parsed", "referenced name resolved against what is loaded",
  "every referenced name of a list resolved")
c("whether a referenced name is loaded", "whether a name an item references is loaded, and the sentence when it is not",
  "whether a referenced name is loaded", "whether a referenced name is loaded (02.54)", "whether a named item is loaded (trait declaration)", "whether a named role is loaded")
c("name of an item kind parsed from text", "an item kind's name parsed from a reference's text", "name of an item kind parsed from text (trait declaration)")
c("cycle in a named graph", "a cycle among named nodes (packs' whens, item references) and its rendering",
  "cycle in a named graph, with its rendering", "cycle detection over item references")
c("domain built from the wire types", "what the loader produces from the wire types, once (design rule 1)", "^The domain: what the loader produces from the wire types")
c("packs and the items they hold", "packs and the items they hold that the plan decides: rules, policies, capabilities, setups (model/items.rs)",
  "packs and the items they hold", "^Packs and the items they hold that the plan decides")

# ================= packs =================
c("pack", "a compiled pack: composition, condition, norms, settings shape, tool_off", "pack", "one pack compiled", "packs compiled",
  "^Packs compiled from their `pack.yaml`s")
c("packs each pack composes", "the packs one pack composes (code and replaces), and whether it composes another",
  "packs each pack composes", "pack composes another pack", "whether a pack composes another (code and replaces)")
c("child packs of each pack", "the child packs a pack directory holds, and their lineage check",
  "child packs of each pack", "child pack lineage check", "child pack's root and parent are loaded")
c("packs' whens name no own subtree and form no cycle", "the check that a pack's when names no pack of its own subtree and whens form no cycle",
  "packs' whens name no own subtree and form no cycle")
c("two packs nest two names in opposite orders", "the check refusing a/b and b/a style nestings", "two packs nest two names in opposite orders")
c("pack settings shape", "the settings shape a pack declares, as JSON schema, and the settings handed to its extensions",
  "pack settings schema", "settings shape of a pack", "settings shape as JSON Schema", "settings shape as json schema")
c("tool_off entry", "a pack's tool diagnostic switched off, as written and compiled", "tool_off entry as written", "tool diagnostic a pack switches off")
c("ids never collide across kinds", "pack, rule/policy and capability/catalogue ids never collide", "pack, rule/policy and capability/catalogue ids never collide")

# ================= conditions =================
c("when condition", "the one Condition: a tree of all/any/not over atoms, one wire type for every site, compiled once at load and typed by when it may be judged",
  "^The `when:` Condition, one wire type for every site", "^The one Condition: a tree of `all`", "when: condition as written",
  "^Compiling a wire condition at its site")
c("conditions nested in a wire condition", "the conditions under a wire condition, with whether each is under a not", "conditions nested in a wire condition, with whether each is under a not")
c("content atom as written", "the wire form of a content condition atom", "content atom as written")
c("dep atom as written", "the wire form of a dependency condition atom", "dep atom as written")
c("env atom as written", "the wire form of an environment condition atom", "env atom as written")
c("files atom as written", "the wire form of a files condition atom, with or without places", "files atom as written", "files atom with places, as written")
c("key atom as written", "the wire form of a key condition atom", "key atom as written")
c("local_file atom as written", "the wire form of a local_file condition atom", "local_file atom as written")

# ================= code entries, engine built-ins, inventory =================
c("pack-code boundary", "code entries binding pack extensions compiled into Forge to packs, and items referencing them through typed references",
  "^The pack ↔ code boundary", "Code entries and the settings Shape")
c("code entry", "a pack.yaml `code:` entry binding a compiled extension to the pack, declared once, with its data, roles and tools",
  "code: entry as written", "code entries declared by pack.yaml files", "one code entry declared once", "code entry declared once", "pack extension bound to a pack",
  "code entry's raw references awaiting names")
c("code entry by kind and name", "a loaded code entry looked up by its kind and name, and the list of all of them",
  "code entry by kind and name", "every code entry")
c("code entry data, roles and tools resolved", "the check that a code entry's data names, roles and tools exist",
  "code entry data, roles and tools exist", "code entry data, roles and tools resolved")
c("shape error of a code entry", "the refusal of a code entry whose settings shape does not hold", "shape error of a code entry")
c("pack extensions compiled into this Forge", "the inventory of pack extensions and built-ins compiled into the binary and what each declares",
  "pack extensions compiled into this Forge", "code entries an inventory holds (trait declaration)", "builtins an inventory holds (trait declaration)",
  "built-ins compiled into this Forge", "ast-grep grammars an inventory knows (trait declaration)", "ast-grep rule check an inventory offers (trait declaration)",
  "schema of a data name an inventory knows (trait declaration)", "JSON Schema of a data name from compiled code")
c("code entry compiled into Forge", "the check that a code entry names an extension compiled in, and that every compiled extension is declared by a bundled entry",
  "code entry compiled into forge", "compiled extension declared by a bundled entry")
c("kinds of pack extension code", "the kinds of extension code (check, action, setup action, sandbox value...) as marker types, sealed",
  "kinds of pack extension code", "code kind (macro impl)", "code kind (trait)", "code kind as a type", "seal of code kind marker types", "seal of the code-kind types")
c("typed reference to pack extension code", "a reference of kind K to an extension, with its pack, name, kind, equality, clone and debug text",
  "typed reference to pack extension code", "code reference of kind K", "code reference of kind k", "clone of a code reference", "pack binding a code reference",
  "kind of a code reference", "name of a code reference", "equality of code references", "debug text of a code reference")
c("engine built-in", "an engine function or decider compiled into Forge: its declaration and a reference to it",
  "engine built-in declaration", "engine function and decider declaration", "reference to an engine built-in", "built-in reference",
  "declaration of a built-in reference", "name of a built-in reference", "built-in function or decider by name")
c("engine decider a guard names", "the engine decider a policy guard calls by name", "engine decider a guard names")
c("engine function call as written", "the wire form of a rule action calling an engine function", "engine function call as written")
c("code rename as written", "a tool code's rename across versions as written", "code rename as written")
c("code since as written", "a tool code's first version as written", "code since as written")
c("tool codes as written", "a tool file's diagnostic codes as written", "tool codes as written")
c("trigger a check extension runs at", "the triggers a code check runs at", "trigger a check extension runs at", "triggers a check runs at", "triggers a code check runs at")
c("grammars this Forge parses sources with", "the ast-grep grammars compiled into the binary", "grammars this Forge parses sources with")

# ================= pack data and engine data =================
c("merged pack data", "data files read and merged by top-level key into entries by data name",
  "^Data files: read and merged by top-level key", "data entries merged by top-level key", "data files by name as read", "merged data entries by name",
  "merged data name", "merged entries of a data name", "one data file's name and entries")
c("data name read by an item", "a data name an item reads, marked consumed at load", "data name read by an item")
c("data entry <data>.<key>", "a `<data>.<key>` reference an item reads, validated at load and split again at run",
  "data entry <data>.<key> read by an item", "value of a data entry <data>.<key>")
c("engine data", "the data names the engine itself reads, each read once at load into its type, with their schemas",
  "^The engine data: the data names the engine itself reads", "engine data by name", "engine data of the catalog", "engine data of the merged data",
  "typed entries of one engine data name", "schemas of the engine data names")
c("why an engine data entry does not read as its type", "the message for an engine data entry that does not deserialise", "why an engine data entry does not read as its type")
c("hook manager engine data", "the hook-managers engine data: a manager's files, block form, install signs, hooks path", "hook manager engine data")
c("related-file rules of files_via data", "the related-file rules a files_via data names, keyed in data, and the files related to a file",
  "related-file rule of files_via data", "related-file rules of a data", "related-file rules of a files_via data", "related-file rules of files_via data",
  "related entries of a files_via data are related-file rules", "key of related-file rules in data", "related files of a file", "files_via data related key")
c("files_via as written", "the wire form of files_via: a data key or a tool word", "files_via as written", "files_via data key as written", "files_via tool word")

# ================= values: patterns, globs, file patterns =================
c("pack regular expression compiled at load", "a regular expression a pack field writes, compiled once at load (deserialise and compile)",
  "regular expression of a pack field compiled at load", "pattern deserialised and compiled", "pattern field compiled at load",
  "compiled pattern field", "compiled pattern list field", "compiled optional pattern field")
c("match of a pack regular expression", "whether and where a pack regular expression matches a text, with the backtracking-limit policy (error counts as no match)",
  "match of a pack regular expression", "whether a pattern matches a text", "regex captures with an engine error counted as no match", "end of the single match of a pattern")
c("glob list of written patterns", "a list of glob patterns as written, `!` entries excluding", "glob list of written patterns (with ! exclusion)", "Compiling glob lists and file-pattern lists")
c("file pattern list with roles", "a file list mixing globs and @role entries, roles checked as loaded, as a rule scope or guard reads it",
  "globs and @role entries of a file list", "file-pattern list of an item with its issue", "guard files vs scope patterns")
c("{name} placeholders of a template", "the {name} placeholders a template holds, and which a companion template accepts",
  "{name} placeholders of a template", "placeholders a companion template accepts", "reader placeholder names")
c("placeholders of a table pattern", "the {field} placeholders of a grep table pattern, regex quantifiers excluded", "placeholders of a table pattern (regex quantifiers excluded)")
c("key path of pack data", "a key path a pack writes, as segments: built, extended, joined and shown with dots",
  "key path of pack data", "key path from segments", "key path into a structured file as segments", "key path joined for display", "key path shown with dots",
  "key path with one more segment", "segments of a key path", "segments of a dotted key / TOML table path", "text of an edited key path shown with dots",
  "code member of a dotted key path")

# ================= rules =================
c("rule", "a compiled rule: scope, actions, enforcements, fix and tests", "rule", "rule compiled",
  "^A rule file: its scope, actions, enforcements, fix and tests")
c("rule scope", "which files a rule judges, as written and compiled", "rule scope", "files a rule judges, as written", "which files a rule judges")
c("one literal path a rule scope names", "the single literal path a rule scope names, if it names one", "one literal path a rule scope names")
c("whether a rule judges scratch files", "whether a rule also judges untracked scratch files", "whether a rule judges scratch files")
c("how bad a rule's finding is", "a rule's severity", "how bad a rule's finding is")
c("rule action", "an action a rule, enforcement or fix runs: a tool operation, an extension or an engine function",
  "rule action", "run/fix action as written", "actions a rule runs", "actions an enforcement runs", "actions of a fix", "actions of a run enforcement",
  "what a run or fix executes", "a tool operation or extension call as written", "extension call as written", "tool operation call as written",
  "shell action as written")
c("tools an action calls", "the tools a rule's actions and enforcements call or are about",
  "tools an action calls", "tools an enforcement calls", "tools a rule runs or is about", "tools a rule's enforcements run", "tool operations an enforcement's actions call")
c("rule fix", "a rule's fix: its actions, as written and compiled", "rule fix", "fix as written")
c("base: branch excludes a rule fix", "the check that a rule comparing with the branch base has no fix", "base: branch excludes a rule fix")
c("cross-field checks of a rule file", "a rule's checks where one field's allowed values depend on another or on the tools and data it names",
  "cross-field checks of a rule file", "^A rule's cross-field checks", "rule being cross-checked")
c("enforcement", "one enforcement of a rule by kind: ast-grep, grep, tool, keys, run, files; as written and compiled",
  "enforcement as written", "one enforcement of a rule", "one enforcement by its kind", "^A rule's enforcements by kind", "variant accessors of an enforcement or setup step",
  "written name of an enforcement kind")
c("ast-grep enforcement", "an ast-grep enforcement and its rule object (rule, constraints, utils)",
  "ast-grep enforcement", "ast-grep enforcement as written", "ast-grep rule object (rule, constraints, utils)", "ast-grep rule object of rule, constraints and utils")
c("ast-grep rules compile", "the load check that every ast-grep rule compiles for its grammar",
  "ast-grep rule to compile at load", "ast-grep rules compile", "whether an ast-grep rule compiles for a grammar")
c("where/needs/mode combinations of an ast-grep enforcement", "the load check of which where, needs and mode an ast-grep enforcement may combine",
  "where/needs/mode combinations of an ast-grep enforcement")
c("type question of an ast-grep metavariable", "the type a where test asks of an ast-grep metavariable",
  "type question of an ast-grep metavariable", "type a where test names")
c("whether a metavariable is written in an ast-grep rule", "whether an ast-grep rule text writes a given metavariable", "whether a metavariable is written in an ast-grep rule")
c("what a pattern enforcement counts", "whether a pattern enforcement counts matches, lines or files", "what a pattern enforcement counts")
c("grep enforcement", "a grep enforcement: line patterns written or rendered per data record, its shape and table placeholders",
  "grep enforcement", "grep enforcement as written", "^A `grep` enforcement", "grep patterns entry", "grep entry unless",
  "grep enforcement shape and table placeholders", "shape and table references of a grep enforcement")
c("tool enforcement", "a tool enforcement of a rule", "tool enforcement", "tool enforcement as written", "tool enforcement of an enforcement")
c("keys enforcement", "a keys enforcement: the configuration files it reads and its assertions",
  "keys enforcement", "keys enforcement as written", "keys enforcement of an enforcement", "^A `keys` enforcement", "keys assertion as written", "keys assertion of its file form")
c("run enforcement", "a run enforcement: its actions, phase and the files action it uses",
  "run enforcement", "run enforcement as written", "run enforcement of an enforcement", "action a run uses on changed files")
c("default run enforcement timeout", "the timeout a run enforcement gets when it writes none", "default run enforcement timeout")
c("files enforcement", "a files enforcement: its one form (pair, forbidden, related, copy) and the file sets it reads",
  "files enforcement", "^A `files` enforcement", "files enforcement of its text form", "form of a files enforcement")
c("pair form", "the pair form of a files enforcement: groups, companion, file set and how it reports",
  "pair form", "pair groups", "pair companion", "file set of a pair", "how a pair reports")
c("forbidden form", "the forbidden form of a files enforcement and where its finding is placed", "forbidden form", "where a forbidden finding is placed")
c("related form", "the related form of a files enforcement", "related form")
c("copy name and original", "the copy form of a files enforcement: a copy's name and its original", "copy name and original")
c("file set selection", "which files a file set covers", "file set selection", "files a file set covers")
c("phase of a run or file check", "the phase (lint, test...) a run or files enforcement belongs to, and whether an enforcement runs in a phase",
  "phase of a run or file check", "whether an enforcement is a run of a phase")
c("base a check compares against", "the base (head, branch) an enforcement compares against", "base an enforcement compares against", "what a check compares against")
c("whether an enforcement compares with its base", "whether an enforcement or files form compares with its base",
  "whether an enforcement compares with its base", "whether a files form compares with its base", "whether a keys enforcement compares with its base")
c("whether a files form judges across files", "whether a files form judges several files together", "whether a files form judges across files")
c("whether a files action can receive files", "whether a run's files action can be handed the changed files", "whether a files action can receive files", "files a run's files action gets")
c("check-run step of an enforcement", "the step of a check run an enforcement is, and the run order of the steps",
  "check-run step of an enforcement", "step of a check run", "run order of check steps", "step run order")
c("run-time condition of an enforcement", "the condition an enforcement is judged under at run time", "run-time condition of an enforcement")
c("whether an enforcement reads every role", "whether an enforcement reads every file role", "whether an enforcement reads every role")
c("whether an enforcement reads unit data", "whether an enforcement reads its unit's data", "whether an enforcement reads unit data")
c("whether an enforcement is a stand-in", "whether an enforcement stands in for a tool, and the check that stand_in needs a tool enforcement",
  "whether an enforcement is a stand-in", "stand_in needs a tool enforcement")
c("whether a rule calls a served operation", "whether a rule's enforcements call an operation a server answers", "whether a rule calls a served operation")
c("at most one ast-grep, grep and tool enforcement per tool in a rule", "the load check limiting a rule to one enforcement of each kind per tool", "at most one ast-grep, grep and tool enforcement per tool in a rule")
c("files enforcements of a rule share phase and base", "the load check that a rule's files enforcements agree on phase and base", "files enforcements of a rule share phase and base")
c("reports needs a lint files run", "the load check that `reports` comes with a lint files run", "reports needs a lint files run")
c("whether a rule's review rests on a review function", "the load check that a rule reviewing edits uses a review function", "whether a rule's review rests on a review function")
c("whether a rule needs match test cases", "whether a rule must carry match test cases, and the exemption for run-time whens",
  "whether a rule needs match test cases", "rule tests requirement exception")
c("dependency an enforcement needs", "the packages an enforcement needs installed, as written",
  "dependency an enforcement needs, as written", "package an enforcement needs installed", "packages an enforcement needs installed")
c("comment-line prefixes of a language's files", "the comment line prefixes per language in test-block data", "comment-line prefixes of a language's files")
c("ast-grep rule naming a test block", "the test-block data: the ast-grep rule that names a test block and what it matches",
  "ast-grep rule naming a test block", "what a test block rule matches")

# ================= rule tests, policy tests, fixtures =================
c("rule tests", "a rule's test cases (match, no_match, failing), their fixtures and dependencies, as written and compiled",
  "rule tests", "rule tests as written", "rule test cases", "rule test case", "rule test case as written", "failing rule test case as written", "rule test fixture as written")
c("dependency a rule's tests install", "a package a rule's test cases install (tests.deps)", "dependency a rule's tests install", "rule test dependency as written")
c("policy tests", "a policy's test cases, command cases among files", "policy tests", "policy test case", "command test case among files")
c("catalogue test case, as written", "a catalogue's test case as written", "catalogue test case, as written")
c("rule fixture of the test suite", "test-suite fixtures building a rule or policy item", "grep rule fixture with match and no_match cases", "policy fixture denying rm", "texts restated from their fixtures")
c("assertion about load issues", "test assertions that packs load, or that a load issue is at a pointer, in a file or says a text",
  "assertion a load issue at a pointer", "assertion a load issue in a file saying a text", "assertion a load issue saying a text", "assertion the packs load", "load issues that make validate exit 1")

# ================= policies =================
c("policy", "a compiled policy: a behaviour, or permissions, guards and sandbox entries", "policy", "what a policy holds",
  "^A policy file: a behaviour, or permissions, guards and sandbox entries")
c("what a permission, guard or behaviour decides", "the decision (allow, ask, deny) a permission, guard or behaviour gives", "what a permission, guard or behaviour decides")
c("permission rule", "a policy's permission rule for Claude Code", "permission rule")
c("command guard", "a policy's command guard: command, decider or fact, as written and compiled", "command guard", "command guard as written")
c("command and call matchers of a guard", "what a policy's command guards and behaviours match: command matchers, call matchers and behaviours, read once",
  "^What a policy's command guards and behaviours match")
c("sandbox setting", "a policy's sandbox setting: key, value, and the sandbox keys policies set together", "sandbox setting", "sandbox setting value", "sandbox entry as written")
c("operating system of a sandbox entry", "the OS a sandbox entry applies to (none: every OS), and a policy's OS note",
  "operating system of a sandbox entry", "OS a sandbox entry applies to", "OS note of a policy", "os note of a policy")

# ================= support: roles, tools, command models =================
c("what items stand on", "the support items rules and setups use: file roles, tools, command models and pack data, loaded and resolved",
  "what items stand on", "^What items stand on: file roles, tools, command models", "Roles, tools and command models", "what rule checks need from elsewhere")
c("tool", "a compiled tool file: its sections, readers and provision",
  "^Tools: a tool file's sections, its readers and its provision")
c("tool by id", "a loaded tool looked up by id, and every tool (Catalog and the tool specs index)",
  "tool by id", "tool by id (tool specs of a catalog)", "tools by id", "every tool spec", "tool specs of a catalog", "tool specs of given tools")
c("home pack of a bundled tool", "the check that a bundled tool named after a pack lives in that pack",
  "home pack of a bundled tool", "bundled tool named after a pack is in that pack", "tool file placement in its pack")
c("tool's pack is the item's pack or above it", "the check that an item's tools belong to its pack or an enclosing one", "tool's pack is the item's pack or above it")
c("operations of a tool", "a tool's operations and version ranges, and the templates the ranges give, and references to them",
  "^A tool's operations and version ranges", "tool versions as written", "tool version range as written", "operation reference in a tool file")
c("tool readers", "how one operation's output becomes findings", "^A tool's readers: how one operation's output becomes findings")
c("tool diagnostics forms", "how a tool's plain output names files, locations, summaries, fixes and unresolved imports", "^A tool's diagnostics forms")
c("tool audit", "whether the project's tool, as configured, reports what a rule expects", "^A tool's audit")
c("how a tool's failure reads", "the error lines of a tool's output, as written and compiled", "how a tool's failure reads", "tool error lines as written")
c("how a tool's version is read", "the way a tool's version is read from its output", "^How a tool's version is read")
c("Forge's own pin of a tool", "the single release of a tool that Forge supplies, and its provision", "^Forge's own pin of a tool")
c("tool usage signature as written", "a tool's usage signature as written", "tool usage signature as written")
c("tool substitute as written", "a tool's substitute as written", "tool substitute as written")
c("tool's needed dependency as written", "a dependency a tool needs, as written", "tool's needed dependency as written")
c("tool source", "where a tool comes from (a word, path or project source) as written",
  "tool source entry as written", "tool source word", "path source entry as written", "path source options as written",
  "project source entry as written", "project source options as written")
c("tool Forge prefers", "the tool Forge prefers over one the project uses, and the move to it with its migration guide and condition",
  "tool forge prefers", "preferred tool as written", "move to what forge prefers", "05.107: a move to what Forge prefers", "migration as written", "migration guide", "migration move condition")
c("command model", "what the guard knows about a command beyond the shell grammar: its options, subcommands and what each interprets; wire to domain",
  "command model (wire to domain)", "^Command models: what the guard knows about a command", "the bundled command models")
c("files of a role a setup names", "the files of a role a setup names, parsed at proposal time", "files of a role a setup names")

# ================= ecosystems =================
c("merged ecosystem declarations", "the merged ecosystem.yaml files of every loaded pack: ecosystems, facts and ranked signals, dependency sources, locks, languages",
  "^The merged `ecosystem.yaml`s of every loaded pack", "^`ecosystem.yaml`s: read whether their pack is active or not", "merged ecosystem declarations of the catalog")
c("ecosystem by id", "an ecosystem declaration looked up by id", "ecosystem by id")
c("ecosystem entry as written", "an ecosystem entry of ecosystem.yaml as written", "ecosystem entry as written")
c("fact declaration as written", "a fact declaration and its signals as written", "fact declaration as written", "fact signal as written")
c("dependency source as written", "a dependency source and its read steps as written", "dependency source as written", "dependency source read step as written")
c("lock files of a package manager", "the lock files of a package manager (engine data locks and ecosystem locks)",
  "lock files of a package manager", "lock declaration as written", "package manager lock files and command")
c("environment entry as written", "an ecosystem environment entry as written", "environment entry as written")
c("workspaces section as written", "an ecosystem workspaces section as written", "workspaces section as written")
c("language declaration as written", "a language declaration and its type-tool binding as written", "language declaration as written", "language type-tool binding as written")
c("language of a path by its extension", "a source file's language decided by its extension", "language of a path by extension", "language of a path by its extension")
c("evidence of a library as written", "the library and publishing evidence an ecosystem writes", "library evidence as written", "publishing evidence as written")

# ================= replaces =================
c("what an item file replaces", "the ids an item file replaces, read with the file",
  "what an item file replaces", "item file with replaces", "item files read with their replaces noted", "replaced ids of an item (trait declaration)",
  "replaces of a capability file", "replaces of a catalogue file", "replaces of a policy file", "replaces of a rule file", "replaces of a setup file")
c("replaces targets exist and are composed", "the check that a replaces target exists in a pack the replacing pack composes, and its namespace",
  "replaces targets exist and are composed", "replaces to check", "namespace a replaces target lives in")

# ================= capabilities and catalogues =================
c("capability and setup files compiled", "the loader module compiling capability and setup files", "Capabilities and setups")
c("catalogue", "a compiled catalogue: scope, entry rule, reach and tests", "catalogue compiled", "^Catalogues: scope, entry rule, reach, tests")
c("catalogue entry", "one entry a catalogue lists from the project, and the order of entries", "catalogue entry", "order of catalogue entries")
c("ast-grep rule naming a catalogue entry, as written", "the ast-grep rule a catalogue uses to name its entries", "ast-grep rule naming a catalogue entry, as written")
c("files a catalogue reads, as written", "a catalogue's file scope as written", "files a catalogue reads, as written")
c("entry names a catalogue case lists", "the entry names in reach of a catalogue case's `at`", "entry names a catalogue case lists")

# ================= keys setup references =================
c("keys setup reference", "a keys enforcement's reference to a setup action's keys, as written, and the check that it exists",
  "keys setup reference as written", "key reference as written", "keys setup reference to check", "keys enforcement setup references exist", "setup actions keys enforcements name")

# ================= setups (model) =================
c("setup", "a compiled setup: its needs and actions", "setup", "setup compiled")
c("setup action", "one setup action: its step kind, unique id and ordering after earlier actions; as written and compiled",
  "setup action", "setup action as written", "one setup action with unique id and earlier after", "step kind of a setup action", "setup action ordering",
  "setup add action as written", "setup template action as written", "setup tool operation as written", "setup extension call as written")
c("setup action by id", "a setup's action looked up by its id", "setup action by id")
c("setup needs", "the dependencies and packages a setup needs, as written and compiled",
  "setup needs as written", "dependencies a setup needs", "what a setup's packages are")
c("setup directory with templates", "a setup's directory and the template files it holds", "setup directory with templates", "setup directories and their templates")
c("what one setup action does", "the effect of one setup action", "what one setup action does")

# ================= setups (proposing and accepting) =================
c("setups proposed", "what Forge proposes to change in the project's own files: each open setup's actions run on an overlay in each unit it is active in",
  "^Setups: what Forge proposes to change in the project's own files", "^Proposing setups: each one's actions run on an overlay",
  "setup proposals of a plan", "open setups of a project plan", "what proposing setups reads", "one open setup", "a setup's actions in one unit", "a setup's proposal so far")
c("setup proposal", "one setup's proposal: its file changes, question and failure",
  "setup proposal", "proposal question of a setup", "an action's line in the proposal", "files a setup proposal changes", "setup proposal failed")
c("setup proposed again on current files", "a setup proposed again on the files as they are now, before it is accepted",
  "setup proposed again on current files", "one setup proposed again")
c("overlay of the repository", "the repository as earlier setup actions left it: texts, existence and files set on the overlay",
  "repository with earlier actions' edits", "text of a file on the overlay", "whether a file exists on the overlay", "file set on the overlay")
c("one setup step on the overlay", "one setup action's step performed on the overlay and the files it changes",
  "one setup step on the overlay", "one action's edit of the overlay", "file changed by an action")
c("overlay edits as changes", "the overlay's edits turned into proposed changes", "overlay edits as changes")
c("file a setup step edits", "the file a setup action's step edits", "file a setup step edits", "file a setup action edits")
c("edit of a file-editing setup step", "what a toml, json, yaml or ini setup step adds to a file: only what it lacks",
  "edit of a file-editing setup step", "^What a file-editing setup step (`toml`, `json`, `yaml`, `ini`) adds to a file",
  "keys a setup step's file lacks", "keys and values a file-editing setup step adds", "setup action's value of each key", "setup edit of a file that does not parse")
c("file edit a setup action proposes", "the file edit a setup-action extension returns", "file edit a setup action proposes")
c("accepted setup", "an accepted setup written and run, put back on failure",
  "accepted setup written and run, put back on failure", "accepted setup put back on failure", "a setup's unrecorded write as a change")
c("accepted setup that failed", "the failure of an accepted setup and its text", "accepted setup that failed", "failure text of an accepted setup")
c("setup action's file edit written", "one setup action's file edit written to disk now", "one setup action's edit written", "one setup action's file edit written now")
c("command an accepted setup runs", "the command an accepted setup runs and the files it may change", "command an accepted setup runs", "files a setup command may change")
c("setup runner port", "what runs setups: the port running a setup's tool operations and setup-action extensions",
  "setup runner port", "what runs setups", "a setup's tool operation run", "a setup-action extension called")
c("files a setup in a unit touches", "the repository paths a setup touches in one unit", "files a setup in a unit touches")
c("setup edits before a run", "setup edits made before a hook's run", "setup edits before a run")
c("setups proposed and accepted in a round", "the setups apply proposes and the person accepts in one round", "setups proposed and accepted in a round")
c("level a setup command works on", "the level (project or user) a setup command works on", "level a setup command works on")

# ================= desired state =================
c("desired state of a level", "every artifact a level wants, each with its ownership and audience, built from its plan, decisions and this machine's facts",
  "^The desired state of a level: every artifact it wants", "^Building a level's desired state from its plan", "desired state of a level",
  "everything a level wants", "desired state under construction", "what a desired state is built from", "desired state with warnings")
c("desired state that cannot be built", "the failure of building a desired state", "desired state that cannot be built", "desired state not built")
c("empty desired state", "the desired state with nothing in it, which remove applies", "empty desired state")
c("desired state and change set", "a command's desired state and the change set it gives", "desired state and change set")
c("this machine's side of the desired state", "the machine facts a desired state is built with (home, host, sandbox values, reviewer settings)",
  "this machine's side of the desired state", "forge-apply inputs of a machine side")
c("what Forge may do to an artifact", "one thing Forge places (owned file, block, settings entry, include, runtime directory) with what Forge may do to it and who it is for",
  "what forge may do to an artifact")
c("who an artifact is for", "the audience of an artifact (shared or this machine)", "who an artifact is for")
c("artifact path invalid", "the refusal of an artifact path that is not a clean relative path", "artifact path invalid")
c("whole file Forge owns", "an owned file artifact Forge writes whole", "whole file forge owns", "whole file of forge's", "owned file pushed to the desired state")
c("server runtime directory", "the runtime directory a server artifact gets", "server runtime directory")
c("owned files and runtime directories diffed", "the diff of owned files and runtime directories, wanted and stale",
  "Owned files and runtime directories", "changes of wanted and stale owned files", "change and drift of a wanted owned file", "removal of an unwanted owned file", "runtime directory changes")
c("places Forge writes owned files", "where artifacts live: a level's base, Claude Code's configuration directory, and the places Forge writes owned files",
  "places forge writes owned files", "^Where artifacts live: a level's base", "places of the actual state", "base directory of a level")
c("plan level", "whether a plan is the project's or the user's, and the level and settings target of a command target",
  "project or user plan level", "plan level of a target", "settings target of a target")
c("Forge's own file names", "the names of Forge's own files in a project (forge.yaml, forge.lock, .forge, the norms glob)",
  "Forge's own file names", "Forge's directory in a repository", "project file names Forge protects (forge.yaml, forge.lock, .forge, norms glob)")
c("permission asks protecting Forge's files", "the permission asks Forge writes so Claude Code asks before touching Forge's files",
  "permission asks protecting forge's files", "asks protecting forge's files", "project-level asks always written")
c("reviewer definition file", "the Claude Code agent file defining Forge's reviewer, and its path", "reviewer definition file", "reviewer definition path")
c("personal directory ignore file", "the ignore file Forge writes in .forge/personal", "personal directory ignore file")
c("artifacts of tool config facets", "the artifacts a tool config's include lines and owned keys give", "artifacts of tool config facets", "one tool at the repository")

# ================= actual state =================
c("actual state of a level", "the files as they are on disk, read once each, lazily, by path",
  "^The actual state: the files as they are on disk", "actual state of a level")
c("current text of a file", "the text of a file apply touches as it is now, before a write",
  "current text of a file apply touches", "current text of a file before a write")
c("file apply cannot read", "the failure of reading a file apply touches", "file apply cannot read", "file unreadable at a path", "io failure at a path")
c("whether anything exists at an artifact path", "whether a file or a directory exists at an artifact path",
  "whether anything exists at an artifact path", "whether a directory exists at an artifact path")
c("catalogue entry reader", "how a catalogue reads its entries out of a project file", "catalogue entry reader", "entry reader of a catalogue", "entries of a file")
c("records counted after a record", "how many data records a grep table pattern counts after one record", "records counted after a record")

# ================= record =================
c("record", "what the last apply put in place, in one format and two stores (the shared forge.lock, this machine's record.toml): its tables and entries",
  "^The record: what the last apply put in place", "^The record's version keys and tables", "record entries (reader of forge.lock / record.toml)",
  "entries of a record file", "entries of one record table", "one [[table]] entry of a record")
c("record version keys and plan fingerprint", "the record's Forge version key and the fingerprint of the plan it was written for", "record version keys and plan fingerprint")
c("Forge version pinned in the record", "the Forge version a project's record pins (first key of forge.lock)",
  "Forge version pinned in the record", "Forge version pinned in a lock", "Forge version pinned in the project lock")
c("shared record file name", "the file name of the shared record (forge.lock) and its header line", "shared record file name", "shared record header line")
c("this machine's record file", "the user record file name and this machine's record file of a repository",
  "user record file name", "this machine's record file of a repository")
c("Claude Code config dir prefix in records", "the prefix the record writes for paths under Claude Code's configuration directory", "Claude Code config dir prefix in records")
c("record unreadable or refused", "the failure of reading a record: unreadable, or refused with its problems",
  "record unreadable", "record refused", "record file refused or unreadable")
c("recorded artifacts", "the recorded artifacts with their audience, filtered by a predicate", "recorded artifacts with audience", "recorded artifacts a predicate keeps")
c("record ops of a change", "the record additions and removals a change carries, and the record items they give",
  "record change carried by a change", "record items after record ops", "record ops replacing a recorded artifact", "edits and record ops of one change")
c("record after the changes done", "the record a change set gives once its done changes are applied to the record before it",
  "record after the changes done", "record before a change set", "record once every change is written", "record update")
c("whether the record's bytes change", "whether writing the change set would change the record's bytes", "whether the record's bytes change")
c("record stores written", "the shared and machine record stores written after the changes", "record stores written", "record not written")
c("this machine's other records", "the records of this machine's other repositories, and the files they keep that remove must leave",
  "this machine's other records", "files another record keeps", "files kept because another record lists them", "changes released to another record")
c("committed applied project", "a test fixture: a project committed, applied and committed again", "committed applied project")

# ================= diff and change set =================
c("the one diff", "a desired state against the actual state and the record gives the change set",
  "^The one diff: a desired state against the actual state", "change set of a desired state", "diff in progress", "files of wanted and recorded artifacts")
c("diff that cannot be computed", "the failure of the diff", "diff that cannot be computed")
c("change set", "the changes one diff found, the drift, notices and the record that results",
  "^The change set: the changes one diff found", "changes, drift and resulting record of one diff", "changes of a change set", "drift of a change set",
  "notices of a change set", "what a change set says besides changes", "level of a change set")
c("change set of a level", "the change set a command computes for a level", "change set of a level")
c("artifact change", "one artifact change: what it does to its file and what it leaves at its path",
  "artifact change", "one artifact change", "what a change does to its file", "what a change leaves at its path", "text a change leaves")
c("difference between actual state and record", "the drift: how the actual state departs from the record, and why a block counts as modified",
  "difference between actual state and record", "why a block counts as modified")
c("stuck change", "a change that drift stops from being written, how a drift makes it stuck, and whether stuck changes are written",
  "stuck changes of a change set", "whether a drift makes its change stuck", "whether stuck changes are written", "stuck change and created flags")
c("whether a change set has nothing to write", "whether a change set is up to date", "whether a change set has nothing to write")
c("consent a change needs", "the consent an artifact change needs before it is written", "consent a change needs", "consent a settings entry change needs", "change asked on its own")
c("change set without unaccepted proposals", "the change set kept after the person's answers",
  "change set without unaccepted proposals", "changes kept by the person's answers")
c("confirmation of changes needing a yes", "the yes the person gives to shared changes before they are written", "confirmation of changes needing a yes")
c("forge diff text of a change set", "the unified diffs of a change set as `forge diff` shows them", "forge diff text of a change set", "diffs of a change set")

# ================= hook manager blocks and the commit-time check =================
c("commit-time check", "git's pre-commit hook where the project uses no hook manager, else a block in the first hook manager's file",
  "^The commit-time check: git's pre-commit hook where the project uses no hook manager", "commit-time check artifact", "commit-time check artifact of a repository",
  "commit check unless")
c("commit-time check command", "the command the commit-time check runs, in a manager block or git's hook, and the marker that a file already checks commits",
  "commit-time check command", "commit-time check command and git hook file name", "commit-time check command marker in manager files",
  "commit-time check command of a manager block", "command a manager block runs", "command that marks a file already checking commits", "command the commit-time check runs")
c("git pre-commit hook", "the git pre-commit hook file: its name, its script, and where git runs hooks",
  "git commit hook file name", "git commit hook name", "git pre-commit hook script", "git pre-commit hook text", "where git runs hooks")
c("whether the commit check is git's hook", "whether a commit-time check artifact is git's hook rather than a manager block", "whether the commit check is git's hook")
c("hook manager Forge adds its commit check to", "a hook manager in engine data: its files, how it is seen installed, its hooks path and pre-commit pattern",
  "hook manager forge adds its commit check to", "how a hook manager is seen installed", "core.hookspath values of a manager", "pre-commit hook pattern of a manager")
c("hook manager block form", "the block a hook manager's file gets: shell word, YAML wrapper and where it goes",
  "hook manager block form", "block a hook manager's file gets", "shell hook block word", "yaml hook block wrapper", "where a yaml hook block goes", "where a hook manager block goes")
c("commit-time check block", "the commit-time check's marked block in a hook manager's file, added between Forge's markers and recorded with its hash",
  "^The commit-time check's marked block in a hook manager's file", "commit-time check block", "hook manager block lines of the commit-time check")
c("block markers", "the begin and end marker lines of a Forge-managed block", "block begin marker", "block end marker", "managed block opening line", "managed block closing line")
c("block found by its markers", "a Forge block located in a text by its markers", "block found by its markers")
c("block lines as written with markers", "a block's lines rendered between its markers", "block lines as written with markers")
c("hash of a block's lines", "the hash of a block's lines, and the hash it gets once written", "hash of a block's lines", "hash a block gets once written")
c("text with the block added", "a text with a block inserted, replaced or removed",
  "text with the block added", "text with the found block replaced", "text without the found block")
c("blocks diffed", "the diff of hook manager blocks: change and drift of a wanted block, removal of a stale one, whether remove leaves one in place",
  "Hook managers' blocks", "changes of wanted and stale blocks", "change and drift of a wanted block", "removal of an unwanted recorded block", "whether remove leaves a block in place")
c("structural edits of hook managers' files", "the edits of hook managers' files apply shares with the project",
  "structural edits of hook managers' files", "^Structural edits of the hook managers' files apply shares")
c("sha256 checksum text", "a sha256 hex text: parsed, checked, computed of a text", "sha256 checksum text", "sha256 hex of a text")
c("lines of a yaml list item", "the lines of a YAML list item and of the items of a top-level list",
  "lines of a yaml list item", "lines of the items of a top-level yaml list")
c("indentation of a text", "a line's indentation and a text's indentation unit", "indentation of a line", "indentation unit of a text")

# ================= structural document edits =================
c("JSON document edited in place", "a JSON/JSONC document edited keeping its formatting: parse, tree, get, set, put, insert, remove, prune, text",
  "json document edited in place", "JSON document edited in place keeping its formatting", "json object document of a text", "jsonc tree of a text for editing",
  "jsonc tree of an edited document", "node at a key path of a jsonc tree", "spans of a container children", "deepest existing object on a key path",
  "insertion of a child in a json container", "removal of a json container child", "removal of emptied json containers", "text of an edited json document",
  "json text of a value", "json value put at an absent path")
c("JSON value set", "a JSON value set at a key path, always or only when absent", "json value set", "json value set when absent")
c("JSON array item added or removed", "an item appended to a JSON array, removed from it, or a member removed by value",
  "json array append", "json array item removal", "json member removal by value")
c("whether a JSON array holds an item", "whether a JSON array already holds an item", "whether a json array holds an item")
c("whether a JSON object is empty", "whether a JSON object at a path is empty", "whether a json object is empty")
c("value at a key path of a document", "the value a key path reaches in a JSON document", "value at a key path", "value at a key path of a json document")
c("JSON edit failure", "the failure of a JSON structural edit", "json edit failure")
c("JSON text with keys inserted", "JSON text with keys (and a first array item) inserted after an opening bracket",
  "JSON text with keys inserted", "JSON text with keys and a first item inserted", "json text with keys and a first item inserted", "members inserted after an opening bracket")
c("JSON string literal", "a text written as a JSON string literal", "json string literal")
c("TOML table at a dotted path", "the TOML table a dotted path reaches, created on the way", "toml table at a dotted path")
c("TOML value of a JSON value", "a JSON value converted to a TOML value", "toml value of a json value")
c("TOML text with keys added", "a TOML text with the keys it lacks added (setup steps, pytest settings, runner configs)",
  "TOML text with settings added", "TOML table with keys added", "TOML table with options added", "TOML table with the keys it lacks added",
  "TOML text with a step's keys added", "toml text with a step's keys added")
c("INI text with keys added", "an INI text with the keys a section lacks added", "INI text with settings added", "INI with the keys a section lacks")
c("YAML text with a key added", "a YAML text with a key added at the top or per list item", "YAML with a key added at the top or per list item", "yaml with a key added at the top or per list item")
c("settings file text with settings added", "a test tool's settings file with Forge's settings added, by format", "settings file text with settings added")
c("test runner config edit", "a test runner's config file edited by kind: JSON, TOML or JS code",
  "runner config edit", "runner config edit by kind", "JSON runner config edit", "TOML runner config edit", "JS config code edit (text)", "js config code edit (text)", "JS config edited",
  "members to add and what they do")
c("file-editing setup step", "a setup step editing one file format (toml, json, yaml, ini) or an ignore file, as compiled",
  "toml setup edit", "json setup edit", "yaml setup edit", "ini setup edit", "ignore setup edit")
c("ignore file with patterns added", "an ignore file with the patterns it lacks added, and which ignore files an edit reaches",
  "ignore file with patterns added", "ignore files of an ignore edit", "ignore patterns an ignore file lacks, added")
c("text as the project's formatter leaves it", "a written text run through the project's formatter, and whether it gets formatted",
  "text as the project's formatter leaves it", "whether a written text is formatted")
c("entry added once", "a list item pushed only when not already present", "entry added once", "dedupe push of a list item")

# ================= settings entries (Claude Code settings) =================
c("settings entry", "one entry Forge puts into a Claude Code settings file, and how it is put there (set if absent, append item)",
  "one settings entry", "how an entry is put into its file", "settings entries of a value", "entries target by whom an item binds")
c("settings entries of policies", "the settings entries permission and sandbox policies give", "settings entries of permission and sandbox policies", "sandbox setting entry of a policy")
c("hook entries in settings", "the hooks.<event> entries Forge writes into Claude Code settings", "hook entries in settings")
c("how a permission reaches Claude Code", "whether a policy's permission becomes a settings entry or a guard", "how a permission reaches claude code")
c("Claude Code permission rules", "Claude Code's tool names and permission-rule syntax as Forge writes them, including the on-demand capability command",
  "Claude Code permission rules", "permission for capability on-demand command")
c("Claude Code settings layout", "Claude Code's settings files and keys (hooks, permissions, sandbox, MCP servers, plugins) and its rules directory",
  "Claude Code settings layout", "Claude Code settings files and keys", "Claude Code's MCP entry", "claude code rules directory")
c("settings file of an audience at a level", "which Claude Code settings file holds an item's entries for an audience at a level, and its inverse in the record",
  "settings file and audience of an item's entries (and its inverse in the record)", "settings file and audience of shared entries", "settings file of an audience at a level",
  "settings file of this machine's entries", "where shared settings entries go", "settings file of a level", "user settings file")
c("settings entries diffed", "the diff of settings entries by settings file: wanted entries added, unwanted recorded ones removed",
  "Settings entries, by settings file", "changes of settings entries by file", "change of one settings file", "one settings file during the entry diff",
  "wanted settings entry added", "unwanted recorded settings entry removed")
c("settings file not editable", "the failure of a settings file that is not editable JSON", "settings error of a file", "settings file not editable json")
c("plugins the person's user settings enable", "the Claude Code plugins enabled in the user's settings, read to switch off a conflicting one",
  "plugins the person's user settings enable", "user plugins")
c("permissions of an owned file", "the file mode an owned file is written with", "permissions of an owned file")

# ================= tool configs (include lines, owned keys) =================
c("tool configs apply writes", "Forge's layer .forge/tools/<file> and, at each location, the include line or owned keys in the project's tool config",
  "^Tool configs: Forge's layer `.forge/tools/<file>`", "^Include lines and owned keys in the project's tool configs", "tool config artifacts of a plan",
  "tool configs of one rule", "what apply writes for a rule's tool configs", "tool include line or owned keys")
c("where the project configures a tool", "where the project configures a tool and how Forge's settings reach it (pack model)",
  "^Where the project configures a tool and how Forge's settings reach it")
c("Forge's layer of a tool", "the path of Forge's own layer file of a tool, and its include lines",
  "Forge's include layer path of a tool", "Forge's layer and the include lines of a tool", "forge's own layer of an owned-keys tool")
c("include of keys in a project's config", "the include line Forge proposes in a project's config for a tool", "include of keys in a project's config")
c("owned keys in a project's config", "the keys Forge owns in a project's config for a tool", "owned keys in a project's config")
c("personal layers of a tool", "a tool's personal config layers", "personal layers of a tool")
c("include setup of a tool", "the setup that proposes a tool's include line, and its id", "include setup id of a tool", "include setup of a tool")
c("tool config apply cannot plan", "the failure of planning a tool config: not rendered, or a project tool include without a pack",
  "tool config apply cannot plan", "tool config not rendered", "project tool include needs a pack")
c("includes diffed", "the diff of tool config includes by config file: wanted include written as its setup proposes, stale one removed, whether keys hold",
  "changes of includes by config file", "change of one tool config for includes", "one config file during the include diff",
  "wanted include written as its setup proposes", "unwanted recorded include removed", "whether an include's keys hold")
c("removal of an unwanted recorded artifact", "the removal of a recorded artifact the desired state no longer wants", "removal of an unwanted recorded artifact")
c("whether tool settings write where codes are configured", "the load check that a tool's settings go where its codes are configured", "whether tool settings write where codes are configured")
c("tools a setup adds or runs", "the tools a setup adds or runs", "tools a setup adds or runs")
c("packages a setup action needs", "the packages a setup action waits for and a unit does not declare yet, and the add command they need",
  "packages an action waits for", "packages a unit does not declare yet", "package add: {tool} needs")
c("pack of the extension an action runs", "the pack whose extension an action runs", "pack of the extension an action runs")

# ================= norms files =================
c("norm of a pack", "a norm text a pack declares, as written and compiled", "norm as written", "norm text of a pack", "pack norm appended whole")
c("norms files", "one norms file per active pack for the norms holding in all its units, one per distinct narrower unit set, and their content",
  "^Norms files: one file per active pack", "norms files of a project plan", "one norms file", "content of a norms file", "whether a norms file is scoped", "norms defaults line")
c("norms that hold per pack", "the norms of a plan that hold for each pack, by norms file", "norms that hold per pack", "norms of a plan by file")
c("norms file name", "the file name of a pack's norms file and of its unit-set variant: prefix, stem and hash suffix",
  "norms file name", "norms file name of a pack (and its unit-set variant)", "norms file name prefix", "file name stem of a pack's norms files",
  "path of a pack's norms file for a unit set", "hex digits of a unit-set suffix", "norms file unit-set hash length")
c("norms files as written in a repository", "the norms files found in the repository and the norm texts a pack's files hold",
  "norms files as written", "norms files as written in a repository", "project's norms files as written", "norm texts a pack's written files hold")

# ================= paths =================
c("repository path of a unit-relative path", "a unit-relative path joined onto its unit into a repository path", "repository path of a unit-relative path")
c("whether a path is at or under a directory", "whether a relative path is a directory or lies below it", "whether a path is at or under a directory")
c("text of a repository file by repository path", "the current text of a repository file read by its repository path", "text of a repository file by repository path")

# ================= the one writer =================
c("the one writer", "it performs a change set's changes, each atomically and in order, then writes the record",
  "^The one writer (design rule 11, ARCHITECTURE.md)", "change set written", "changes performed in order", "one change's after performed", "removal tolerant of absence",
  "^Layer 4 of Forge: the only writer of the files Forge owns")
c("what a write did", "what one write performed and why it stopped", "what a write did")
c("why a write stopped", "why the writer stopped (a file changed while writing) and its text",
  "why a write stopped", "why a write stopped (text)", "file changed while writing")
c("emptied .forge directories removed", "the writer's pruning of .forge directories a deletion emptied", "emptied .forge directories removed", "pruning emptied directories")
c("writing a change set", "a change set written as apply and remove both do: consent for shared changes, stuck changes, the write and how it ended",
  "writing a change set", "^Writing a change set as apply and remove both do", "how a write ended", "writing a confirmed change set in a round")
c("rewrite of a file other processes read", "a project file rewritten non-atomically while other processes read it", "rewrite of a file other processes read")
c("forge-apply crate root", "the lib.rs of forge-apply: what the writer crate exports", "crate root of the one writer")
c("file a fix rewrote with its bytes before", "a file a rule fix rewrote, with its bytes before, to put back", "file a fix rewrote with its bytes before")

# ================= apply: tour and rounds =================
c("forge apply", "`forge apply`: decisions asked, the change set written with consent, setups proposed in rounds, the plan's tools provisioned",
  "^`forge apply`: decisions asked", "forge apply command", "what forge apply was asked")
c("one apply round", "one round of apply: proposals, consent, the write, the setups, provisioning, the notes; how it ended and how many rounds",
  "^One round of apply: the change set's proposals", "one apply round", "apply plan-write-setup rounds", "how an apply round ended", "most apply rounds")
c("what an apply wrote and was told", "the summary of an apply: what it wrote and the notes, and its summary line", "what an apply wrote and was told", "summary line of an apply")
c("what apply refuses or asks before it plans", "the gates before apply plans: Claude Code's and Forge's versions, the selector's consent, undecided rules",
  "^What apply refuses or asks before it plans", "apply stopped on unowned files")
c("whether this Claude Code is new enough", "the minimum Claude Code version and whether the running one meets it",
  "whether this Claude Code is new enough", "minimum Claude Code version", "Claude Code minimum version")
c("apply's tour", "apply's tour at a terminal: the Rules stage built from the plan, the Your files stage, and its answers",
  "apply's tour", "^Apply's tour at a terminal", "tour sidebar width")
c("Rules stage", "the tour's Rules stage: its packs, their rules and what each answer binds",
  "pack of the rules stage", "packs of the tour's rules stage", "rule of a tour pack", "rules stage answers", "tour binding answers", "tour binding answer effects text", "tour off answer default reason")
c("Your files stage", "the tour's Your files stage: its steps and how each is answered",
  "a your files step", "steps of the tour's Your files stage", "how a step is answered", "a step's answer", "what a tour step stands for")
c("tour answers of a round", "what the person answered in a round, ended with declined entries",
  "tour answers of a round", "what the person answered in a round", "round end with declined entries")
c("decision entries from the tour's answers", "the forge.yaml decision entries the tour's answers give, the entry deciding each decision and the files it goes to",
  "decision entries from the tour's answers", "decision entry and the files it goes to", "entry deciding a decision", "a decision as the tour shows it")
c("who an answer binds", "who an answer or binding binds (the project, everyone, the person)", "who an answer binds")
c("whether a binding binds everyone", "whether an item's binding binds the whole project", "whether a binding binds everyone", "whether an item binds the project")
c("rules and policies new since the last apply", "the active rules and policies the record does not yet hold",
  "rules and policies new since the last apply", "active rules and policies new since the last apply")
c("whether the person accepts at the terminal", "the yes/no asking policy at a terminal, attended or not, and the decline reason of a setup",
  "whether the person accepts at the terminal (yes/no asking policy)", "asking a yes/no at the terminal", "asking a yes/no proposal at the terminal",
  "asking to accept a setup with a decline reason", "whether the person accepts a change's proposal")
c("whether apply asks the person", "whether apply asks questions or runs unattended", "whether apply asks the person")
c("whether a proposal's files changed since it was made", "whether files a proposal changes moved since it was shown", "whether a proposal's files changed since it was made")

# ================= forge.yaml decisions =================
c("decisions recorded into forge.yaml", "decision entries added to the block-style decisions mapping of forge.yaml and the personal file",
  "^Recording decisions in `forge.yaml` and the personal file", "decisions recorded into a file", "decisions recorded into forge.yaml and the personal file", "writing forge.yaml's decisions")
c("decision of an item as forge.yaml writes it", "the decision vocabulary forge.yaml writes for an item (project, personal, off with a reason)", "decision of an item as forge.yaml writes it")

# ================= remove =================
c("forge remove", "`forge remove`: the change set of the empty desired state, read from the record and the disk alone, never the packs",
  "^`forge remove`: the change set of the empty desired state", "forge remove command", "what forge remove was asked", "what remove keeps")

# ================= forge pack commands and pack test =================
c("forge pack commands", "`forge pack validate | test | dump` and the published schemas", "^`forge pack validate | test | dump` and the published schemas")
c("forge pack validate", "`forge pack validate`: load the packs and report every issue, as text or JSON",
  "forge pack validate", "forge pack validate --json run", "load issues of a pack validate run")
c("forge pack dump", "`forge pack dump`: the loaded packs and items with each file's provenance as JSON",
  "forge pack dump", "provenance file as JSON")
c("forge pack test", "`forge pack test`: every case run, each line reported as its case ends, the type services started and stopped",
  "forge pack test", "^`forge pack test`: every case run")
c("case line", "one line of pack test output for a case, as text or JSON, counted, including a case that did not run",
  "case line as JSON", "case line of a case that did not run", "case line printed and counted", "cases reported so far", "one case's result")
c("context of a pack test's cases", "what every case of a pack test shares: catalog, places, installs", "context of a pack test's cases")
c("rule cases of pack test", "the rule cases of `forge pack test`: each prepared, grouped into the repositories they share, run on a pool of workers",
  "^The rule cases of `forge pack test`", "rule case made ready to run", "rule cases run on a pool", "a pool worker's job", "work items run on rayon, lines emitted here")
c("case repository", "a case repository several rule cases share: its files written, what the previous case left removed, how many cases it runs",
  "case repository shared by cases", "case repositories of prepared cases", "cases one case repository runs", "cases of one repository run", "cases per pack-test repository",
  "^A case repository's files: written", "a case's head, change and installs")
c("rule case judged", "a rule case judged as `forge check` judges a change, the findings its run reported, and its verdict",
  "rule case judged as forge check judges", "^A rule case judged as `forge check` judges a change", "verdict of a rule case", "findings a case's run reported",
  "^a rule case's run with retries and the served comparison")
c("rule case project", "what a rule case's project holds besides the case: its forge.yaml, the type service's test project, the ecosystems and tools it names",
  "^What a rule case's project holds besides the case", "tools and ecosystems a pack case names", "test project hash length", "test project install-complete marker",
  "wait for type services to load in a case", "poll interval of a pack test's type wait")
c("rule case declared packages", "a rule case's tests.deps declared in its manifests, installed once per set of manifests",
  "^A rule case's declared packages (`tests.deps`, 04.83)", "installed environment of case packages", "pack-test case package install timeout")
c("tool configs written in a case project", "the tool configs and include edits apply would write, written into a case project",
  "tool configs written in a case project", "tool configs apply writes, written in a case project", "files apply would write in a case project")
c("policy cases", "a policy's cases: its decider alone, run from a directory holding the case's files, and call-list cases",
  "^A policy's cases: its decider alone", "one call of a call-list case")
c("catalogue cases", "a catalogue's cases: the case's files written to a directory, the entries in reach of `at` listed, as case lines",
  "^A catalogue's cases: the case's files written", "case lines of a catalogue")
c("records grep", "a grep over data records and which installs it reports", "records grep", "which installs a records grep reports", "installs reporting of a records grep")

# ================= sandbox values =================
c("this machine's sandbox values", "the sandbox values pack code finds on this machine, through the sandbox value port",
  "this machine's sandbox values", "sandbox values found by pack code", "sandbox value port", "value a sandbox-value extension finds")

# ================= misc model =================
c("session word of quiet", "the session word of a guard's quiet setting", "session word of quiet")
c("what the running Forge is built with", "the build facts of the running Forge (version, grammars) the loader checks against", "what the running forge is built with")
c("JSON schema accepted for code input", "the JSON schema keys and types a code entry's input schema may use",
  "JSON schema keys accepted for code input", "JSON schema types accepted for code input")
c("launch candidates of a tool's serve section", "one way each to obtain a file or command a server needs, checked when the tool file is loaded",
  "^The launch candidates of a tool's `serve` section")
c("project's active formatters", "a tool's formatting operation a rule binding everyone calls, run over what apply writes",
  "^The project's active formatters")
c("whether a plan item is active", "whether a rule or policy is active in the plan (placement), re-derived in apply",
  "whether a plan item is active", "rule activity re-derived from placement")
c("replacing the installed forge binary", "the self-update that replaces the installed binary while other processes run it", "replacing the installed forge binary")
c("project items written into .forge/", "a test fixture writing project items into .forge/", "project items written into .forge/")
c("fields of a bundled tool file", "a test fixture building a bundled tool file", "fields of a bundled tool file")
c("owned files a record lists", "a test helper listing the owned files a record holds", "owned files a record lists")

# ================= cross-cutting code-shape concepts =================
c("failure of a library function", "library functions that return Result<_, String> instead of a typed error", "failure of a library function")
c("catch-all arms", "match arms `_ =>` over enums the code should match exhaustively", "catch-all arms")
c("domain names in engine crates", "tool, operation and language names written as literals in engine crates", "domain names in engine crates")
c("homonym type names inside forge-packs", "types of one crate sharing a name with different meanings (Installed, Lock, Reader, Written...)",
  "model type names", "homonym types inside forge-packs", "two types named Written")
c("public surface of forge-packs", "what forge-packs exports, and items exported pub but used only inside it",
  "public surface of forge-packs", "public path of an item of forge-packs", "crate-internal helpers exported pub")
c("public surface of forge-apply", "what forge-apply exports, the paths its items are reachable at, and pub items used only inside it",
  "public surface of forge-apply", "public surface of forge-apply edits", "public path of an item of forge-apply", "pub items used only in forge-apply")

# ================= type names across crates =================
c('type name `Audience` across crates', 'what the type name Audience means in each crate that declares it', 'name `Audience` across crates')
c('type name `Block` across crates', 'what the type name Block means in each crate that declares it', 'name `Block` across crates')
c('type name `Built` across crates', 'what the type name Built means in each crate that declares it', 'name `Built` across crates')
c('type name `Change` across crates', 'what the type name Change means in each crate that declares it', 'name `Change` across crates')
c('type name `Codes` across crates', 'what the type name Codes means in each crate that declares it', 'name `Codes` across crates')
c('type name `Command` across crates', 'what the type name Command means in each crate that declares it', 'name `Command` across crates')
c('type name `Copies` across crates', 'what the type name Copies means in each crate that declares it', 'name `Copies` across crates')
c('type name `Entry` across crates', 'what the type name Entry means in each crate that declares it', 'name `Entry` across crates')
c('type name `Format` across crates', 'what the type name Format means in each crate that declares it', 'name `Format` across crates')
c('type name `Include` across crates', 'what the type name Include means in each crate that declares it', 'name `Include` across crates')
c('type name `Inputs` across crates', 'what the type name Inputs means in each crate that declares it', 'name `Inputs` across crates')
c('type name `KeyPath` across crates', 'what the type name KeyPath means in each crate that declares it', 'name `KeyPath` across crates')
c('type name `Language` across crates', 'what the type name Language means in each crate that declares it', 'name `Language` across crates')
c('type name `Pack` across crates', 'what the type name Pack means in each crate that declares it', 'name `Pack` across crates')
c('type name `Package` across crates', 'what the type name Package means in each crate that declares it', 'name `Package` across crates')
c('type name `Place` across crates', 'what the type name Place means in each crate that declares it', 'name `Place` across crates')
c('type name `Provenance` across crates', 'what the type name Provenance means in each crate that declares it', 'name `Provenance` across crates')
c('type name `Run` across crates', 'what the type name Run means in each crate that declares it', 'name `Run` across crates')
c('type name `Runtime` across crates', 'what the type name Runtime means in each crate that declares it', 'name `Runtime` across crates')
c('type name `SandboxValue` across crates', 'what the type name SandboxValue means in each crate that declares it', 'name `SandboxValue` across crates')
c('type name `SandboxValues` across crates', 'what the type name SandboxValues means in each crate that declares it', 'name `SandboxValues` across crates')
c('type name `Served` across crates', 'what the type name Served means in each crate that declares it', 'name `Served` across crates')
c('type name `Signal` across crates', 'what the type name Signal means in each crate that declares it', 'name `Signal` across crates')
c('type name `WriteError` across crates', 'what the type name WriteError means in each crate that declares it', 'name `WriteError` across crates')
c('type name `Written` across crates', 'what the type name Written means in each crate that declares it', 'name `Written` across crates')

# ================= module dependency directions =================
c('module dependency direction in forge-app::apply', 'which modules of forge-app::apply depend on which', 'module dependency direction in forge-app::apply')
c('module dependency direction in forge-apply::(root)', 'which modules of forge-apply::(root) depend on which', 'module dependency direction in forge-apply::(root)')
c('module dependency direction in forge-packs::(root)', 'which modules of forge-packs::(root) depend on which', 'module dependency direction in forge-packs::(root)')
c('module dependency direction in forge-packs::load::items', 'which modules of forge-packs::load::items depend on which', 'module dependency direction in forge-packs::load::items')
c('module dependency direction in forge-packs::model', 'which modules of forge-packs::model depend on which', 'module dependency direction in forge-packs::model')

c("packs a condition names outside a not", "the packs a when condition names affirmatively (not under a not), on the wire and compiled forms", "packs a condition names outside a not")
c("whether files may stand under a directory", "whether a directory of a pack tree may hold files directly", "whether files may stand under a directory")
