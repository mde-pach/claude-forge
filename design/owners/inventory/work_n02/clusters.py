C = {}
def c(name, defn, *raws): C[name] = (defn, list(raws))

# ---- key paths
c("key path", "the parsed key-path language over a document read as a value (segments, wildcards, alternatives); every typed key path into a structured document",
  "key path", "The one key-path language over a document read as a value: dot-separated segments, each a name, `\"a quoted.name\"`, `*`,",
  "dot path into hook input", "key path into a structured file as segments")
c("key path segment", "one segment of a parsed key path: what it selects and its [k=v]/[k=*] filter",
  "key path segment", "key path selector", "key path filter")
c("key path parsed from text", "a key path (or its segments) parsed from the text a pack, tool file, setup or trigger writes",
  "key path of a text", "key path of pack data, parsed", "key paths parsed from pack data", "key paths of keys assertions",
  "parse of a dot path", "key path segment of a text", "split of a key path at top level", "whether a slash opens a regex segment",
  "segments of a dotted key", "segments of a dotted key path", "segments of a TOML table path", "segments of a tool file key path")
c("key path as written", "a key path kept as its unparsed text in the catalog, and its display",
  "key path as written", "key path in a configuration file, as written", "key path text", "display of a key path")
c("whether a key path has a wildcard", "whether a key path or one of its segments matches keys it does not name",
  "whether a key path has a wildcard", "whether a key path segment is a wildcard")
c("whether a key path ends in a wildcard", "whether the last segment of a key path is a wildcard",
  "whether a key path ends in a wildcard")
c("first alternative of the first key path", "the first alternative of an assertion's first key, used to place a finding",
  "first alternative of the first key path")
c("value at a key path of a document", "the value(s) a key path (dotted, table or pointer-like) reaches in a document read as JSON, or in a config text",
  "value a key path reaches", "value at a key path", "value at a key path of a document", "value at a key path of a config text",
  "value at a table path of a document", "table holding the settings at a dotted path", "table/setting at a dotted path",
  "values at a dotted key with * wildcards", "values a key path gives", "value at a source's keys", "strings at a dotted JSON path",
  "value at a dot path", "value at a dot path of a hook's input", "value at a key path of a file, format by its extension",
  "value at a key of an ESLint flat config", "object at a key or empty", "empty JSON object for a missing table")
c("inherited value at a key path", "the value at keys, a text met on the way holding for every key below it (inherit)",
  "inherited value at keys")
c("match of a key path", "one value a key path reaches with what its wildcards captured and the keys it went through",
  "a match of a key path (captures, keys, value)", "match extended by one key")
c("matches of a key path in a document", "every match a key path (or several) reaches in a document",
  "matches a key path reaches", "every match of key paths in a document", "matches of key path segments")
c("matches of one key path segment", "the matches one segment (with its filter) gives from the current matches",
  "matches of one key path step", "matches through a segment filter", "matches a filter keeps")
c("key path under the table a config is found in", "the key path of a setting below the table a tool's config location is found in",
  "key path under the table a config is found in", "key path of a table location")
c("leaf key paths of a JSON object", "the key paths of every leaf of a JSON object",
  "leaf key paths of a JSON object")
# ---- JSON pointer
c("key segments of a JSON pointer", "the keys a JSON pointer names (RFC 6901 unescape, or its dotted form)",
  "segments of a JSON pointer", "dotted key of a JSON pointer")
c("JSON pointer of key segments", "a JSON pointer built from keys with RFC 6901 escaping",
  "JSON pointer with one escaped segment", "pointer template filled with a code")
c("value put at a JSON pointer", "a document with a value set at a JSON pointer, and what the pointer does at its end",
  "value put at a JSON pointer", "what a pointer does at its end")
# ---- text of values
c("text of a JSON value", "the text a JSON value (scalar) reads as",
  "text of a JSON scalar", "text of a json value", "text of a JSON value", "text at a dot path")
c("texts of a value", "the list of texts a value holds (a string, or an array's strings, or an object's keys)",
  "texts of a value", "a string or an array's strings", "value as a list", "items of a value", "names a match of a set key gives")
c("JSON number of a whole float", "how a whole float becomes a JSON number, and the largest exact integer a float holds",
  "json number of a whole float", "JSON number of a whole float", "largest exact integer float", "largest exact integer in f64")
c("JSON text of a value", "a JSON value serialised to JSON text",
  "JSON text of a value", "JSON text of a value (pretty)")
c("double-quoted string of a text", "a text written as a double-quoted JSON/YAML string",
  "double-quoted string of a text", "double-quoted string of a text for YAML")
c("number from a value or a text", "the number a JSON value or its text holds",
  "number from a value or a text")
c("whether a value reads as on", "whether a setting value is truthy (true/1/yes/on)",
  "whether a value reads as on", "whether a setting reads as on")
c("whether a value is on (switch)", "whether a value is on for stays-on/stays-off: equal to value, set to anything but unless, or true",
  "whether a value is on (switch)", "on/off reading of a value")
c("whether a value is not empty", "whether a document value counts as present and not empty",
  "whether a value is not empty")
c("whether a value is of a kind", "whether a document value is of a JSON kind",
  "whether a value is of a kind")
c("deep merge of JSON values", "a JSON value merged deeply over another",
  "deep merge of JSON values")
c("object with fields set over it (shallow merge)", "a JSON object with fields set over it, one level",
  "object with fields set over it (shallow merge)")
# ---- formats
c("format of a file by its name", "the data format or config dialect a file name or extension implies",
  "data format a file name implies", "format of a config file by its name", "format of a file by its name",
  "format of a file by the config-formats data", "config dialect a file name implies", "dialect of a config file")
c("data format", "the data formats Forge reads into JSON values",
  "data format Forge reads")
c("JSON value of a text in a data format", "a text read into a JSON value by its data format",
  "JSON value of a text in a data format")
c("key atom with its file format", "a condition key atom together with the format of the file it reads",
  "key atom with its file format")
# ---- TOML
c("JSON value of a TOML text", "a TOML text read into a JSON value",
  "json value of a toml text", "JSON value of a TOML text", "TOML document as JSON",
  "TOML read as JSON values, so every configuration format is navigated the same way; and the one walk of a TOML document b")
c("JSON value of a TOML value", "a TOML value converted to a JSON value",
  "json value of a toml value")
c("TOML value of a JSON value", "a JSON value converted to a TOML value",
  "TOML value of a JSON value")
c("TOML table at a dotted path", "the TOML table at a dotted key path of a document (made if missing)",
  "TOML table at a dotted path", "TOML table at a key path")
c("TOML text invalid", "the error of a text that is not TOML",
  "not toml", "toml text invalid")
# ---- YAML
c("JSON value of a YAML text", "a YAML text read into JSON values by the one reader, strict or lenient, and its builder",
  "json value of a strict yaml text", "json values of a lenient yaml text", "yaml documents of a text", "YAML document as JSON",
  "YAML read into JSON values, by one reader in two modes", "YAML value of a text, blank as null",
  "yaml anchor and tag check", "yaml anchor remembered", "yaml collection being built", "yaml collection opened",
  "yaml event built into values", "yaml node attached", "yaml value builder", "name of a yaml tag")
c("JSON value of a plain YAML scalar", "the JSON value a plain YAML scalar is (core schema numbers, booleans, null)",
  "json value of a plain yaml scalar", "JSON value of a plain YAML scalar", "number of a plain yaml scalar",
  "number of radix digits", "whether text is a core-schema float")
c("YAML text invalid", "the problem of a YAML text the reader refuses",
  "yaml problem", "yaml problem in strict mode", "yaml refused", "yaml text invalid")
c("YAML merge keys applied", "a YAML mapping with << merge keys applied",
  "compose service mapping with YAML merge keys applied", "YAML merge keys")
c("lines of a YAML key's block", "the lines of a YAML key's block found by line scanning (end, key line, child indentation, top-level blocks)",
  "end of a YAML key's block", "YAML block of a key", "lines of a YAML key's block", "line of a YAML key at an indentation",
  "indentation of a YAML key's children", "top-level YAML blocks kept by key", "text without a top-level YAML section")
c("indentation width of a line", "the width of a line's leading indentation",
  "indentation width of a line")
# ---- INI
c("INI sections and keys of a text", "an INI text read as configparser reads it: sections, keys, their lines",
  "ini document", "INI files as Python's `configparser` reads them (no interpolation): the one INI reader", "ini document of a text",
  "INI sections and keys of a text", "INI section location and keys", "keys of an INI section with their line spans",
  "line span of an INI section", "ini reader state", "ini section being read", "ini section header read", "ini key line read",
  "ini value being read", "reading of one ini line")
c("JSON value of an INI text", "an INI document read as a JSON value",
  "ini document as json")
c("INI default section name", "the name of INI's default section",
  "ini default section name", "INI default section name")
c("section names of an ini document", "the section names of an INI document", "section names of an ini document")
c("whether an ini section exists", "whether an INI document has a section", "whether an ini section exists")
c("items of an ini section", "the key/value items of an INI section", "items of an ini section")
c("value of an ini key", "the value of a key in an INI section", "value of an ini key")
c("INI text invalid", "the error of a text that is not INI", "not ini", "ini text invalid")
# ---- JSONC
c("JSONC tree of a text", "a JSON-with-comments text parsed into a positional tree by the one parser",
  "JSON with comments and trailing commas (`tsconfig.json`, `.vscode/settings.json`, Claude Code's settings), read by one p",
  "jsonc tree of a text", "jsonc parser state", "jsonc array parsed", "jsonc object parsed", "jsonc scalar parsed",
  "jsonc string parsed", "jsonc value parsed", "rest of the jsonc input", "error at the parser position", "blanks and comments skipped")
c("JSON value of a JSONC text", "a JSON-with-comments text or node read as a JSON value",
  "json value of a jsonc text", "json value of a jsonc node", "JSONC document as JSON")
c("JSONC node with its span", "a JSONC node and its start and end offsets",
  "jsonc node with span", "start offset of a jsonc node", "end offset of a jsonc node")
c("member of a JSONC object", "a member of a JSONC object node", "jsonc object member", "member of a jsonc object")
c("JSONC nesting limit", "the deepest nesting the JSONC parser accepts", "JSONC max nesting depth", "jsonc nesting limit")
c("JSONC text invalid", "the problem of a text that is not JSONC", "jsonc parse problem", "jsonc text invalid", "not jsonc")
c("JSON(C) document edited in place", "a JSON(C) object document edited span by span so comments and order are kept, and its error",
  "A JSON(C) object document edited in place: each edit changes one span of the positional parse, so comments, key order an",
  "settings file not editable json")
c("0-based line of a byte offset", "the 0-based line a byte offset of a text is on", "0-based line of a byte offset")
c("next code offset past whitespace and comments", "the next offset of code in a JS/TS text past whitespace and comments",
  "next code offset past whitespace and comments")
c("syntax tree of a JS module", "a JS module text parsed into a syntax tree", "syntax tree of a JS module")
c("exported config array of a JS module", "the span of the config array a JS module exports", "exported config array span of a module")
# ---- config dialects
c("config dialect", "which dialect a tool's config is read and edited in (TOML, JSON, YAML, ESLint flat)",
  "config dialect")
c("config dialect of a tool", "the dialect of a tool's config files (and its config with it)",
  "config and dialect of a tool", "dialect of a tool's config files")
c("config dialect implementation", "how Forge reads and edits one config format: the dialect trait and its implementations",
  "config format read and edited", "Config dialects: how Forge reads and edits one config format by its syntax tree, never by searching the text",
  "config dialect editing", "implementation of a config dialect", "implementation of a config dialect kind", "implementation of a dialect kind",
  "JSON dialect", "TOML dialect", "YAML dialect", "ESLint flat config dialect")
c("config dialect error", "why a dialect cannot read or edit a config (invalid text, set by hand, unwritable value)",
  "dialect error", "tool config set by hand", "tool config text invalid", "tool config value unwritable")
c("JSON value of an ESLint flat config", "an ESLint flat config module read as a JSON value", "ESLint flat config as JSON")
c("config text of a value", "a value written as config text in a dialect",
  "TOML text of a value", "YAML text of a value", "ESLint flat config text of a value")
c("config text with keys set", "a config text (TOML, JSON, YAML, INI, ESLint) with keys set or added",
  "document with owned keys set", "JSON config with keys set", "JSON config with owned keys set", "TOML config with owned keys set",
  "TOML table with keys set", "YAML config with owned keys set", "ESLint flat config with owned keys set", "INI text with keys added",
  "TOML table filled from a JSON map")
c("manual edit text of a key", "the text telling a person to change a key by hand", "manual removal text of a key")
c("config text made to include a path", "a config text edited to include Forge's layer, and the include value written",
  "edit of a config for an include", "JSON config made to include a path", "TOML config made to include a path",
  "YAML config made to include a path", "ESLint flat config made to include a path", "where an include goes",
  "include list form", "include list form of a list flag", "include value of a path in a list form")
c("config text with an include taken out", "a config text with Forge's include removed, back to its text before",
  "removal of an include", "taking an include out of a config", "JSON config with an include taken out",
  "TOML config with an include taken out", "YAML config with an include taken out", "ESLint flat config with an include taken out",
  "TOML key or include path removed", "include removal input", "text before an include was added",
  "texts a module had before its include", "TOML one-string list collapsed to the string")
c("new config document holding only an include", "a new config file holding only Forge's include",
  "new config document holding only an include", "new config document holding only the include",
  "new ESLint flat config holding only an include", "new YAML document holding only an include")
c("include paths a config names", "the include/import paths a project config text names",
  "include paths a config text names", "include paths a project config names", "include paths of a value",
  "include paths of an ESLint flat config", "import paths of a module", "whether a module imports a path",
  "whether a module line imports a path")
c("spread line the ESLint dialect adds", "the `...forge,` spread line the ESLint dialect writes",
  "spread line the ESLint dialect adds", "config spread line")
c("whether a config value holds a recorded value", "whether a config value still holds the value Forge recorded",
  "whether a config value holds a recorded value")
# ---- tool config locations and layers
c("config location", "a place a tool's config may be (file, part of it) as a tool file declares it",
  "config location", "config location of its file form", "part of a file a location is")
c("config location found", "the config location found for a directory",
  "config location found")
c("config location of a tool for a directory", "where the project configures a tool for a directory: the first config location holding its part",
  "config location of a tool for a directory", "config place a tool reads and whether a file holds it", "file pick: first reads on a side",
  "Where the project configures a tool and how Forge's settings reach it: config locations found by one function, Forge's l")
c("config places of a tool", "the config places a tool reads, as handed to pack code or keys",
  "a tool's config places", "a tool's config places and where its config is", "config places of a tool for pack code")
c("whether a file holds a config location's part", "whether a config file holds the table/section/key a location names",
  "whether a config text holds a location's part", "whether a file holds a config place", "whether a file holds a place for pick: first")
c("whether the project configures a tool for a directory", "whether a tool's config is found (or counts as configured) for a directory",
  "whether the project configures a tool for a directory", "whether a tool counts as configured for a directory")
c("tool settings as the project has them", "a tool's settings read from the project's config places by pack code",
  "tool settings as the project has them", "tool settings from the first config place holding them", "settings a config place's text holds",
  "file holding tool settings", "settings of a table or section as read", "how a TOML table holds settings",
  "contracts of a config place as compared text", "project condor config", "project's condor config", "project's condor config (paths, exclude)")
c("tool config section", "the config section of a tool file", "tool config section")
c("config place of a code", "the config place a finding code's setting lives in", "config place of a code")
c("config file a tool run is given", "the config file a tool's run is given (project's, Forge's layer, personal layer)",
  "config file a tool run is given")
c("path of Forge's layer of a tool", "the repository path of Forge's layer file of a tool (.forge/tools/<file>)",
  "path of Forge's layer of a tool", "path of Forge's own layer of a tool", "path of Forge's include layer of a tool", "file name of a tool's layers")
c("Forge's layers directory", "the directory Forge's tool layers live in", "Forge's layers directory", "Forge's tool layers directory")
c("personal layers directory", "the directory personal tool layers live in", "personal layers directory", "personal tool layers directory")
c("personal layer of a tool", "the personal layer file of a tool for a directory, and which exist",
  "path of the personal layer for a directory", "personal layer applying to a run", "root personal layers that exist")
c("personal layer reach", "how far a tool's personal layer applies", "personal layer reach")
c("content of Forge's layer of a tool", "the text of Forge's layer of a tool (merged settings or owned keys alone) and its input",
  "content of Forge's layer", "file of owned keys alone", "enforcement as Forge's layer receives it")
c("content of the personal layer", "the text of a tool's personal layer", "content of the personal layer")
c("tool config artifacts of a plan", "the tool config files a plan writes (Forge's layer and include lines)",
  "tool config artifacts of a plan", "Forge's layer and the include lines of a tool")
c("config edits of each config location", "the include and owned-key edits apply makes to each directory's project config",
  "include edits of each config location", "owned key edits of each config location", "config write apply should make", "config files each directory edits")
c("how Forge settings reach a tool", "the layering by which Forge's settings reach a tool (include or owned keys)",
  "how Forge settings reach a tool", "include layering", "owned-keys layering")
c("whether Forge gives its runs its own layer", "whether Forge can give its runs its own layer of a tool", "whether Forge gives its runs its own layer")
c("keys of a project config that replace Forge's settings", "the keys a project config sets that replace Forge's layered settings",
  "keys of a project config that replace Forge's settings")
c("config render error", "why a tool's config layer cannot be rendered", "config render error")
# ---- forge.yaml and the personal file
c("forge.yaml wire shape", "forge.yaml's and the personal file's file shape and its key names",
  "forge.yaml as written", "personal forge.yaml as written", "forge.yaml packs section as written", "forge.yaml entry shape",
  "decisions key", "forge.yaml decisions key", "forge.yaml decisions writer")
c("project config read", "forge.yaml or the personal file read and checked against the catalog",
  "forge.yaml read", "forge.yaml read against the catalog", "personal file read", "personal file read against the catalog",
  "project YAML read with empty as absent", "top-level null keys read as absent", "project file being parsed", "forge.yaml as read",
  "empty project config", "empty personal config")
c("forge.yaml and personal file of a level", "a level's forge.yaml and personal file read together",
  "forge.yaml and personal file of a level", "forge.yaml and personal file of a project")
c("refusal of forge.yaml or the personal file", "the error when forge.yaml or the personal file is refused",
  "project config refused", "refused input file as an error")
c("forge.yaml path", "the repository path of forge.yaml", "forge.yaml path", "project file name")
c("personal directory and file path", "the path of the personal directory and the personal file", "personal file path", "personal directory")
c("decisions recorded into forge.yaml", "decisions written into forge.yaml or the personal file (text editor or value writer)",
  "decisions added to forge.yaml", "decisions added to forge.yaml text", "decisions recorded into a file",
  "decisions recorded into forge.yaml and the personal file", "what recording decisions did", "decision entry as a YAML line",
  "id a decision entry decides", "07.27 flow-style decisions mapping printed, not edited", "a case project's forge.yaml")
c("forge.yaml written by a test", "a forge.yaml or personal file a test writes",
  "forge.yaml written", "personal file written", "forge.yaml removing every bundled pack")
c("decision of an item as forge.yaml writes it", "who an item binds as forge.yaml writes it (project, personal, off with reason), and its copies",
  "who an item binds", "who an item binds as forge.yaml writes it", "project's decision on an item as forge.yaml writes it",
  "who an answer binds", "one decision to record", "decision of an item as forge.yaml writes it", "personal decision word", "bind of a choice")
c("binding of an item", "who an item binds: the nearest deciding entry of it or an enclosing pack",
  "binding of an item (nearest deciding entry)", "answer of a pack with inheritance", "answer of a tour pack with inheritance",
  "answer of a tour rule", "answer confirmed in focus", "whether a setup is decided off", "whether forge.yaml decides a setup off")
c("decisions of a level", "the decisions a level's forge.yaml and personal file make", "decisions of a level")
c("decisions checked against setups", "decisions refused against setups, and why they cannot apply",
  "decisions checked against setups", "why decisions cannot apply")
c("default reason of an off decision", "the reason written when an item or setup is turned off without one",
  "a declined setup's default reason", "declined setup's default reason", "default reason of an off answer")
c("decidable item a forge.yaml id names", "the decidable item a forge.yaml id names, else a not-loaded note",
  "decidable item a forge.yaml id names", "item a forge.yaml decision applies to", "decidable id lookup with a not-loaded note", "one forge.yaml decision")
c("id of a decidable as written in forge.yaml", "the id a decidable item has in forge.yaml, and its display",
  "id of a decidable as written in forge.yaml", "display of a decidable")
c("note of a config entry naming nothing loaded", "the note (and its line) for a forge.yaml or personal-file id naming nothing loaded, and refusing them",
  "config entry naming nothing loaded", "note of a config entry naming nothing loaded", "config note line of an unknown id",
  "unknown ids of forge.yaml and personal file", "refusing unknown ids")
c("packs forge.yaml adds and removes", "the packs forge.yaml adds and removes",
  "packs added and removed by forge.yaml", "packs forge.yaml adds")
c("accept entry", "an accept entry of forge.yaml, as written and as read", "accept entry", "accept entry as written", "one accept entry")
c("loaded rule an accept entry names", "the loaded rule an accept entry names", "loaded rule an accept entry names")
c("role change", "a forge.yaml change to a role's patterns, as written and as read",
  "change to a role's patterns", "one role change", "role change as written")
c("pack's settings section", "a pack's settings section in forge.yaml and its shape",
  "one pack's settings section", "shape of a pack's settings section")
c("allowed subset of a settings Shape", "whether a pack's settings Shape uses only the allowed JSON-schema subset",
  "settings Shape subset", "whether a settings Shape uses the allowed subset", "one key of a settings Shape",
  "object with properties takes only type: object and description")
# ---- tour
c("default answers of the rest of a stage", "the answers the tour gives the items of a stage left unanswered", "default answers of the rest of a stage")
c("rules stage of the tour", "which packs count as answered and which opens first in the tour's rules stage",
  "rules stage of the tour", "tour stage decisions in the edge")
c("effect of a key in the tour", "what a key press does in the tour", "effect of a key in the tour")
# ---- keys enforcement
c("keys enforcement", "a keys enforcement and its operation as the catalog holds them", "keys enforcement", "keys operation")
c("keys enforcement run", "one run of a keys enforcement and what judging it gave",
  "keys enforcement run", "one keys enforcement run", "what judging keys gave", "keys doc helpers")
c("keys assertion", "a keys assertion, what it checks, and its form ready to judge",
  "keys assertion", "what a keys assertion checks", "assertion ready to judge")
c("places a keys enforcement reads", "the config places a keys enforcement (and the rule's earlier ones) reads",
  "which places a keys enforcement reads", "places of a keys enforcement", "places of the rule's earlier keys enforcements",
  "place of settings", "place of a keys files entry", "file a keys enforcement reads")
c("files a keys enforcement reads", "the files a keys enforcement's places resolve to",
  "files a keys enforcement reads", "files keys assertions read", "files a glob place may match")
c("whether a place is a literal path", "whether a keys place names one literal path", "whether a place is a literal path")
c("whether a place matches a unit-relative path", "whether a keys place matches a unit-relative path", "whether a place matches a unit-relative path")
c("file read on one side", "a file read and parsed on one side (now or base) of a keys check",
  "file read on one side", "whole repository file parsed on a side", "whole unit-relative file parsed on a side", "file of a place read on a side")
c("how a missing file is read", "how a keys enforcement reads a file that does not exist", "how a missing file is read")
c("document an in-set set reads", "the document(s) an in-set or satisfies requirement reads its set from",
  "documents an in-set set reads", "document an in-set or satisfies requirement reads")
c("names of an in-set set", "the names an in-set requirement holds entries to, and their label",
  "names an in-set holds entries to", "names of an in-set set", "names of a set and their label")
c("requirement of each side", "the requirement asked of each side, now and at base",
  "requirement of each side", "requirement asked now and at base")
c("requirement dispatch", "which requirement check a keys assertion runs", "requirement dispatch")
c("what fails on a side", "what a requirement found failing on a side", "what fails on a side", "what a requirement found failing")
c("presence requirement", "a requirement that a key is present (required) or absent (forbidden)",
  "key presence requirement", "present requirement", "present requirement (required/forbidden)")
c("contains-any requirement", "a requirement that a value contains any of the given entries", "contains-any requirement")
c("in-set requirement", "a requirement that a value's entries are in a set", "in-set requirement")
c("satisfies requirement", "a requirement that a version satisfies a range", "satisfies requirement")
c("version-at-least requirement", "a requirement that a version is at least a value, and its parameters",
  "version-at-least requirement", "version-at-least parameters", "version a version-at-least holds values to")
c("at-least requirement on a duration", "a requirement that a duration is at least a value, and its parameters",
  "at-least parameters", "at-least requirement on a duration")
c("same-major requirement", "a requirement that a key's matches share a major version, and its hit",
  "same-major requirement with with", "same-major among the key's matches", "hit of a same-major mismatch")
c("comparison of a changed file with its base copy", "a changed file compared with its base copy under a keys comparison",
  "comparison with base", "comparison of changed files with their base copy", "changed file compared with both settings",
  "both sides' settings of a compared file", "changed files a comparison reads")
c("comparison dispatch with preconditions", "which comparison runs, after its preconditions", "comparison dispatch with preconditions")
c("no-loosen comparison", "whether a value did not loosen, by rank on its levels",
  "no-loosen comparison", "no-loosen parameters", "rank of a value on loosen levels", "which numbers are stricter")
c("new or removed entries comparison", "the entries one side has and the other has not (no-new-entries, no-removed-entries)",
  "no-new-entries parameters", "no-removed-entries comparison", "entries one side has and the other has not")
c("stays-on / stays-off comparison", "whether a value stays on or off, and its direction",
  "stays-on / stays-off comparison", "direction of stays-on/stays-off")
c("unchanged comparison", "whether a value is unchanged from base", "unchanged comparison")
c("coverage-by-prefix comparison", "whether entries are covered by prefix", "coverage-by-prefix comparison")
c("entries of a value as the assertion reads them", "the entries a value holds as a keys assertion reads and selects them",
  "entries of a value as the assertion reads them", "how entries of a value are read", "entries a value holds as written",
  "entry of a value", "raw entry text and value", "text as an entry", "entry as matching keeps it", "whether an entry counts (by)",
  "by selection", "whether entries are a value's wildcard matches", "whether an assertion compares matches")
c("text split as the assertion splits", "a text value split into entries (words or lines, value flags kept with their value)",
  "text split as the assertion splits", "text entry split on each", "how a text value splits", "words of a text with value flags kept with their value")
c("capture of a pattern (first group else match)", "the text a pattern captures: its first group, else the whole match",
  "capture of a pattern (first group else match)", "capture of a pattern (first group else match, trimmed)", "entries patterns capture (first group else match)")
c("matches of both sides paired", "matches of now and base paired by path and wildcards",
  "matches of both sides paired", "matches of both sides paired by path and wildcards")
c("keys finding", "a keys hit and the finding written from it",
  "hit of a key match", "hit of a named unset key", "hit of a new or removed match", "hit of an entry", "hit with one more variable",
  "keys finding before it is written", "finding of a keys hit")
c("finding about two files placed where the change touched", "where a finding about two files is placed", "finding about two files placed where the change touched")
c("changed file that no longer parses, said once", "the one finding for a changed file that no longer parses", "changed file that no longer parses, said once")
c("value read at the assertion's object_key", "the value a keys assertion reads at its object_key", "value read at the assertion's object_key")
c("precondition on a document", "whether an assertion's if holds on a document (a key holding one of the values)",
  "precondition on a document", "whether a key holds one of the if values", "whether an assertion's if holds on a document")
c("keys and values a setup step writes", "the keys and values a file-editing setup step writes",
  "keys and values a file-editing setup step writes", "setup action's value of each key", "setup action's value of each key it writes")
c("seconds of a duration", "the seconds a duration text or unit stands for",
  "duration text in seconds", "duration units in seconds", "seconds of a duration unit")
c("unit of a bare duration number", "the unit a duration number without one is read in", "unit of a bare duration number")
c("version a partial text names", "the version a partial version text names (missing parts filled)",
  "version a partial text names", "version from a partial text (newest of its line)", "partial version newest part")
c("lowest version a range names", "the lowest version a version range admits", "lowest version a range names")
c("line of a key in a config text", "the line a key is on in a config text", "line of a key in a config text")
# ---- files job
c("block of lines", "a block of lines as a pack writes it and how it ends",
  "block of lines", "block of its text form", "how a block of lines ends")
c("line ranges of a block", "the line ranges a block spans in a text (where it opens, closes, nests)",
  "line ranges of a block", "line ranges a block spans", "line ranges of a block's occurrences", "depth of a block opened at a line",
  "whether a line closes an open block", "whether a line is inside an open block", "occurrences of a character in a line")
c("comment prefixes of a path", "the comment line prefixes of a file by its path, as engine data",
  "comment line prefixes of a path", "comment prefixes of a path", "comments engine data for a comparison", "comments engine data when read")
c("text without comment-only lines", "a text with its comment-only lines dropped, as compare reads it",
  "text without comment-only lines", "text without its comment-only lines", "lines of a file that count for compare", "compare reading of a file")
c("whether a path or its file name matches name globs", "whether a path or its file name matches name globs", "whether a path or its file name matches name globs")
c("content test of a file set", "a file set's content test and its result on a text", "content test of a file set", "content test result on a text")
c("names a file declares", "the names a file declares by a name source (new ones only against base)",
  "a source of names", "how a file's names are read", "names a name source captures in lines", "names a file declares, new ones only",
  "names a base copy had", "name a within block declares")
c("change of a file a files job reads", "what counts as a change of a file and the change a files job reads",
  "change read by a files job", "what counts as a change of a file")
c("entries of a data name", "the entries of a pack data name, by key", "entries of a data name", "data entries by key")
c("data entry <data>.<key>", "the value of a data entry named <data>.<key> (a reader's keep, written-from data)",
  "data entry <data>.<key>", "data entry <data>.<key> of a reader", "value of a data entry <data>.<key>", "codes a reader's keep entry names")
c("record syntax of a data's entries", "the record syntax a data gives its entries", "record syntax a data gives", "record syntax of a data's entries")
c("row tests of a data record", "whether a data record passes its selector and presence row tests",
  "record selector test", "presence row test", "whether a data record passes row tests")
c("data file values checked against their schema", "pack data values checked against the consumer's schema", "data file values checked against their schema")
c("JSON of key=value lines", "key=value lines read as a JSON object", "JSON of key=value lines", "one key=value line")
c("block a hook manager's file gets", "the block Forge writes into a hook manager's file", "block a hook manager's file gets")
c("whether one need holds for a group", "whether one need of a pair holds for a group", "whether one need holds for a group")
c("logical records and stages of a Dockerfile", "a Dockerfile's logical records (continuations joined, comments dropped) and FROM stages",
  "logical records and stages of a Dockerfile", "logical records of a Dockerfile (continuations joined, comments dropped)",
  "stages of a Dockerfile (image, name, user)", "Dockerfile build stage")
c("compose services a language's code uses", "the compose services a language's code uses when the service pack is active",
  "compose services a language's code uses (service pack active)")
# ---- MCP
c("MCP server's settings file", "the text of an MCP server's settings file with Forge's section, and writing it",
  "text of an MCP server's settings file", "writing an MCP server's settings file", "the settings section Forge owns")
c("an MCP server's .mcp.json entry", "an MCP server's entry in .mcp.json", "an MCP server's .mcp.json entry")
c("an MCP server's project files", "the project files an MCP server's setup writes", "an MCP server's project files")
# ---- selector and user config files
c("selector configuration in effect", "the selector configuration: shipped default, the person's file, its shape and parse",
  "selector configuration", "selector configuration file shape", "selector configuration in effect", "parse of the selector configuration",
  "shipped selector configuration", "shipped selector configuration text", "name of the shipped configuration", "selector configuration file written")
c("optional user YAML configuration file", "an optional per-user strict YAML file read into a typed shape, else the default",
  "optional user YAML configuration file", "release mirror configuration file (downloads.yaml)")
c("origin of a configuration text", "where a configuration text came from, and its display",
  "origin of a configuration text", "display of a configuration origin")
# ---- launcher pin
c("Forge version a repository pins", "the Forge version forge.lock pins and why it cannot be read",
  "Forge version a repository pins", "pin line of the shared record", "pinned key of the shared record",
  "value of a forge = \"<v>\" line", "what the lock pins", "why the lock's pin cannot be read")
# ---- templates
c("pieces of a template", "a {name} template split into literal and placeholder pieces", "pieces of a template", "template piece")
c("placeholder names of a template", "the placeholder names a template holds",
  "placeholder names of a template", "placeholders of a template", "name of a lone placeholder", "role placeholders of a shell script")
c("template filled", "a {name} template filled in one pass from a lookup or pairs",
  "template filled by a fallible lookup", "template filled by a lookup", "template filled by pairs", "filling {name} placeholders",
  "placeholder filled in a test file text", "placeholders filled in a JSON test file", "a configuration value rendered with values")
c("template filled with every value combination", "a template filled once per combination of its placeholders' values", "template filled with every value combination")
c("template lines repeated per value", "template lines repeated once per value", "template lines repeated per value")
c("value of a shell placeholder", "the value a shell placeholder stands for", "value of a shell placeholder")
c("values a test project is filled with", "the values a pack test project's templates are filled with", "values a test project is filled with")
# ---- other
c("a command's arguments read through its option vocabulary", "a command's arguments read through its option vocabulary", "a command's arguments read through its option vocabulary")
c("a level's bases and repository id", "a level's bases and repository id", "a level's bases and repository id")
c("asks protecting Forge's files", "the permission asks that protect Forge's files", "asks protecting Forge's files", "permission asks protecting Forge's files")
c("catalogue reading place (Here assembly)", "the read closure, active units and Here assembled for catalogue reading", "catalogue reading place (Here assembly)")
c("one ast-grep match", "one ast-grep match", "one ast-grep match")
c("platform names with release names", "a tool's platform names with their release names", "platform names with release names")
c("path of a machine input", "the path of a machine input", "path of a machine input")
c("session plan from cache or planned", "the session plan taken from cache or planned", "session plan from cache or planned")
c("what a permission, guard or behaviour decides", "what a permission, guard or behaviour item decides", "what a permission, guard or behaviour decides")
c("files written for an audit test", "the files an audit test writes", "files written for an audit test")
c("whether a config value is unchanged since recorded", "placeholder", )
del C["whether a config value is unchanged since recorded"]
c("line of a load issue", "the text line a load issue (of forge.yaml, the personal file or a pack) is rendered as", "rendering of a load issue line")
