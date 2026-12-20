import csv, json

TSV = '/private/tmp/claude-503/s/086674814698/scratchpad/inv/lists/p07.tsv'
OUT = '/private/tmp/claude-503/s/086674814698/scratchpad/inv/p1/p07.jsonl'
C = 'crates/forge-core/src/'

# id -> (concept, family, kind, same_as, rules, note)
E = {}
def e(i, concept, family, kind, same_as=(), rules=(), note=''):
    E[i] = (concept, family, kind, list(same_as), list(rules), note)

# archive.rs
e(1578, 'archive kind of a release asset name', 'tool-resolution-provision', 'owner', [], [], 'only caller release::fetch; tests elsewhere re-check .tar.gz/.zip suffixes in forge-tests only')
e(1579, 'executables extracted from a release asset', 'tool-resolution-provision', 'owner', [], ['VIS'], 'pub but only release::fetch calls it; names fixed so archive paths never decide placement')
e(1580, 'regular files of a tar.gz asset', 'tool-resolution-provision', 'local')
e(1581, 'regular files of a zip asset', 'tool-resolution-provision', 'local', [], [], 'last component split on / or \\')
e(1582, 'write of one archive member', 'tool-resolution-provision', 'local', [], [], 'plain File::create into the stage dir; atomicity comes from the stage rename')
# failure.rs
e(1583, 'reason a failed process gives', 'notes-text-output', 'owner', ['crates/forge-check/src/exec/action/check.rs:15'], ['DUP'], 'check.rs excerpt renders a run output as its FIRST N lines and "(it printed nothing)"; reason keeps the LAST 5 and "it printed nothing"')
e(1584, 'test: declared error lines win', 'test', 'test', [], ['INV8'], 'unit test inside library crate forge-core')
e(1585, 'test: tail of the errors stream', 'test', 'test', [], ['INV8'], 'unit test inside library crate forge-core')
# file_uri.rs
e(1586, 'file uri of a path', 'servers', 'owner', [], ['ERR'], 'canonicalize failure silently falls back to the path as given (documented)')
e(1587, 'path of a file uri', 'servers', 'owner', ['crates/forge-ecosystems/src/python/modules.rs:61'], ['DUP'], 'modules.rs unescape re-decodes %XX of a file:// URL into a lossy String; %FF gives U+FFFD there, byte 0xFF here')
# fs.rs
e(1588, 'atomic write of a file', 'paths-files', 'delegate', [], [], 'Mode::Keep over write_atomic_mode')
e(1589, 'atomic write of a file', 'paths-files', 'owner', ['crates/forge-model/src/ports.rs:107', 'crates/forge-app/src/self_update.rs:86', 'crates/forge-core/src/world/http.rs:282', 'crates/forge-services/src/socket.rs:32', 'crates/forge-tools/src/provision/path.rs:45'], ['DUP'], 'MemoryFile::keep writes aside+rename by hand (errors swallowed); self_update copies then renames; http writes temp+persist itself')
e(1590, 'whether a path is an executable file', 'paths-files', 'owner', ['crates/forge-app/src/exec.rs:123', 'crates/forge-guard/src/context.rs:30'], ['DUP'], 'two verbatim copies (metadata is_file && mode & 0o111)')
e(1591, 'copy of a file with texts replaced', 'paths-files', 'owner', [], [], 'only forge-tools ops.rs calls it; non-atomic fs::write')
e(1592, 'byte replacement in a buffer', 'paths-files', 'local')
# glob.rs
e(1593, 'compiled glob of a pattern', 'paths-files', 'owner', [], ['ERR'], 'process-wide cache; poisoned mutex silently skips the cache')
e(1594, 'compiled glob of a pattern', 'paths-files', 'local', [], [], 'plain regex + guarded fancy regex; literal tail precheck')
e(1595, 'glob anchored under a directory', 'paths-files', 'owner')
e(1596, 'whether a path matches a glob', 'paths-files', 'owner', [], ['ERR'], 'fancy-regex backtrack-limit error counted as no match (documented)')
e(1597, 'glob as written', 'paths-files', 'owner')
e(1598, 'whether a glob names one path', 'paths-files', 'owner', [], [], 'Matcher::Literal iff !has_wildcard')
e(1599, 'whether a glob matches a directory holding a path', 'paths-files', 'owner')
e(1600, 'whether a path has a hidden segment', 'paths-files', 'local')
e(1601, 'whether a pattern has a wildcard', 'paths-files', 'owner', ['crates/forge-packs/src/model/environment.rs:77', 'crates/forge-tools/src/launch.rs:136'], ['DUP'], 'copies test only * ? [ (no {): "{a,b}" is a literal there but alternatives for Glob')
e(1602, 'glob list with exclusions of patterns', 'paths-files', 'owner')
e(1603, 'glob list of entries', 'paths-files', 'owner')
e(1604, 'entries of a glob list', 'paths-files', 'owner')
e(1605, 'whether a path matches a glob list', 'paths-files', 'owner')
e(1606, 'whether a glob list has an including entry', 'paths-files', 'owner')
e(1607, 'patterns of a glob list as written', 'paths-files', 'owner')
e(1608, 'hidden-segment guard of a wildcard', 'paths-files', 'local')
e(1609, 'regex of a non-hidden segment', 'paths-files', 'local')
e(1610, 'regex source of a glob', 'paths-files', 'local')
e(1611, 'regex of a star run', 'paths-files', 'local')
e(1612, 'regex of a character class', 'paths-files', 'local')
e(1613, 'regex of brace alternatives', 'paths-files', 'local', [], [], 'a "," inside a [class] within braces splits the alternative')
e(1614, 'regex of a literal character', 'paths-files', 'local')
# hash.rs
e(1615, 'lowercase hex of bytes', 'tool-resolution-provision', 'owner', [], [], 'also used by forge-services socket.rs/server.rs')
e(1616, 'sha256 checksum of a text', 'tool-resolution-provision', 'owner', ['crates/forge-apply/src/record.rs:237'], ['DUP'], 'record.rs is_hash accepts only lowercase hex; parse accepts either case')
e(1617, 'sha256 checksum of a digest', 'tool-resolution-provision', 'local')
e(1618, 'sha256 checksum of bytes', 'tool-resolution-provision', 'owner')
e(1619, 'sha256 checksum of a file', 'tool-resolution-provision', 'owner', ['crates/forge-core/src/world/http.rs:283'], ['DUP', 'LIT'], 'same streamed 64 KiB hashing loop as download_verified/copy_limited; 64*1024 bare')
e(1620, 'sha256 checksum as text', 'tool-resolution-provision', 'owner')
e(1621, 'sha256 checksum as text', 'tool-resolution-provision', 'glue')
# ids.rs
e(1622, 'message of an id problem', 'packs-loading-model', 'owner', [], ['DOC'], 'Component text lists "." even for SessionId which refuses it')
e(1623, 'whether a text is an id segment', 'packs-loading-model', 'owner', ['crates/forge-packs/src/ids.rs:55'], ['DUP'], 'forge-packs is_segment is a verbatim copy')
e(1624, 'validity of an id path', 'packs-loading-model', 'owner', [], [], 'call graph says uncalled: it is called through the id_type! closures (not dead)')
e(1625, 'validity of an id segment', 'packs-loading-model', 'owner', [], [], 'call graph says uncalled: called through id_type! closures (not dead)')
e(1626, 'validity of a path component', 'packs-loading-model', 'owner', [], ['LIT'], '128 bare (spec 12)')
e(1627, 'id of a text', 'packs-loading-model', 'owner', ['crates/forge-packs/src/ids.rs:62'], ['DUP'], 'forge-packs name_type! macro re-implements the same newtype (Arc<str>, parse, Display, AsRef, Borrow) with its own NameError')
e(1628, 'id as written', 'packs-loading-model', 'owner')
e(1629, 'id as written', 'packs-loading-model', 'glue')
e(1630, 'id as written', 'packs-loading-model', 'glue')
e(1631, 'id as written', 'packs-loading-model', 'glue')
e(1632, 'id of a text', 'packs-loading-model', 'delegate')
e(1633, 'id of a text', 'packs-loading-model', 'delegate')
e(1634, 'id as written', 'packs-loading-model', 'glue')
e(1635, 'segments of an id path', 'packs-loading-model', 'owner')
e(1636, 'last segment of an id path', 'packs-loading-model', 'owner')
e(1637, 'pack of an item id', 'packs-loading-model', 'owner')
e(1638, 'file stem of an item id', 'packs-loading-model', 'delegate')
e(1639, 'whether a pack is a root pack', 'packs-loading-model', 'owner')
e(1640, 'parent pack of a pack', 'packs-loading-model', 'owner')
e(1641, 'ancestor packs of a pack', 'packs-loading-model', 'owner')
e(1642, 'whether a pack is within another', 'packs-loading-model', 'owner')
e(1643, 'child pack id', 'packs-loading-model', 'owner')
e(1644, 'exact release version of a text', 'tool-resolution-provision', 'owner', ['crates/forge-packs/src/model/tool_provision.rs:130'], ['NAME'], 'derived Ord compares (text, Version): text first, so 1.10.0 < 1.9.0 although doc says compared as a version')
e(1645, 'release version as written', 'tool-resolution-provision', 'owner')
e(1646, 'version of a release version', 'tool-resolution-provision', 'owner')
e(1647, 'release version as written', 'tool-resolution-provision', 'glue')
e(1648, 'exact release version of a text', 'tool-resolution-provision', 'delegate')
e(1649, 'release version as written', 'tool-resolution-provision', 'glue')
# ini.rs
e(1650, 'ini document of a text', 'documents-config', 'owner')
e(1651, 'section names of an ini document', 'documents-config', 'owner')
e(1652, 'whether an ini section exists', 'documents-config', 'owner')
e(1653, 'items of an ini section', 'documents-config', 'owner')
e(1654, 'value of an ini key', 'documents-config', 'dead', [], ['DEAD'], 'only forge-core/tests/core.rs calls it; no product caller')
e(1655, 'ini document as json', 'documents-config', 'owner')
e(1656, 'reading of one ini line', 'documents-config', 'local')
e(1657, 'ini value being read', 'documents-config', 'local')
e(1658, 'ini section header read', 'documents-config', 'local')
e(1659, 'ini key line read', 'documents-config', 'local')
# json_edit.rs
e(1660, 'jsonc tree of a text for editing', 'apply-writing', 'local')
e(1661, 'node at a key path of a jsonc tree', 'apply-writing', 'local', [], [], 'segment walk; not the keypath language')
e(1662, 'indentation of a line', 'apply-writing', 'local')
e(1663, 'indentation unit of a text', 'apply-writing', 'local')
e(1664, 'json text of a value', 'apply-writing', 'local', [], ['ERR'], 'serialize error falls back to compact to_string')
e(1665, 'spans of a container children', 'apply-writing', 'local')
e(1666, 'json object document of a text', 'apply-writing', 'owner', [], ['DR4'], 'Option<&str> None means an absent file')
e(1667, 'text of an edited json document', 'apply-writing', 'owner')
e(1668, 'jsonc tree of an edited document', 'apply-writing', 'local', [], [], 're-parses the whole text on every call')
e(1669, 'value at a key path of a json document', 'apply-writing', 'owner', [], ['ERR'], 'parse error turned into None')
e(1670, 'whether a json array holds an item', 'apply-writing', 'owner')
e(1671, 'whether a json object is empty', 'apply-writing', 'owner', [], ['ERR'], 'parse error turned into false')
e(1672, 'insertion of a child in a json container', 'apply-writing', 'local')
e(1673, 'deepest existing object on a key path', 'apply-writing', 'local')
e(1674, 'json value put at an absent path', 'apply-writing', 'local')
e(1675, 'json array append', 'apply-writing', 'owner')
e(1676, 'json value set when absent', 'apply-writing', 'delegate')
e(1677, 'json value set', 'apply-writing', 'owner')
e(1678, 'removal of a json container child', 'apply-writing', 'local')
e(1679, 'removal of emptied json containers', 'apply-writing', 'local')
e(1680, 'json array item removal', 'apply-writing', 'owner')
e(1681, 'json member removal by value', 'apply-writing', 'owner')
e(1682, 'one-string json list collapsed', 'apply-writing', 'owner', [], ['ERR'], 'parse error turned into false')
# jsonc.rs
e(1683, 'start offset of a jsonc node', 'documents-config', 'owner')
e(1684, 'end offset of a jsonc node', 'documents-config', 'owner')
e(1685, 'json value of a jsonc node', 'documents-config', 'owner')
e(1686, 'member of a jsonc object', 'documents-config', 'owner')
e(1687, 'jsonc tree of a text', 'documents-config', 'owner')
e(1688, 'json value of a jsonc text', 'documents-config', 'delegate')
e(1689, 'error at the parser position', 'documents-config', 'local')
e(1690, 'rest of the jsonc input', 'documents-config', 'local')
e(1691, 'blanks and comments skipped', 'documents-config', 'local', [], [], 'unterminated /* at end accepted; BOM skipped between any tokens')
e(1692, 'jsonc value parsed', 'documents-config', 'local')
e(1693, 'jsonc object parsed', 'documents-config', 'local')
e(1694, 'jsonc array parsed', 'documents-config', 'local')
e(1695, 'jsonc scalar parsed', 'documents-config', 'local')
e(1696, 'jsonc string parsed', 'documents-config', 'local')
# keypath.rs
e(1697, 'text of a json value', 'documents-config', 'owner', ['crates/forge-tools/src/read/json.rs:26', 'crates/forge-check/src/exec/pattern.rs:24', 'crates/forge-check/src/exec/keys.rs:166', 'crates/forge-apply/src/setup/edit.rs:135', 'crates/forge-tools/src/served.rs:189', 'crates/forge-core/src/yaml.rs:276'], ['DUP'], 'copies differ: 1.0 is "1" here, "1.0" in keys.rs/edit.rs/read json; null is "" here, "null" in keys.rs, None in read json/pattern')
e(1698, 'whether a key path segment is a wildcard', 'documents-config', 'local')
e(1699, 'key path of a text', 'documents-config', 'owner', ['crates/forge-packs/src/model/values.rs:259'], [], 'forge-packs KeyPath keeps the text only (validated here at use)')
e(1700, 'whether a key path ends in a wildcard', 'documents-config', 'owner')
e(1701, 'whether a key path has a wildcard', 'documents-config', 'owner')
e(1702, 'value a key path reaches', 'documents-config', 'owner')
e(1703, 'matches a key path reaches', 'documents-config', 'owner')
e(1704, 'split of a key path at top level', 'documents-config', 'local')
e(1705, 'whether a slash opens a regex segment', 'documents-config', 'local')
e(1706, 'key path segment of a text', 'documents-config', 'local', [], [], '"/re/[k=v]" becomes the literal name "/re/[k=v]": a regex segment cannot carry the filter the module doc allows')
e(1707, 'matches of key path segments', 'documents-config', 'local')
e(1708, 'match extended by one key', 'documents-config', 'local')
e(1709, 'matches of one key path step', 'documents-config', 'local', [], ['ERR'], 'regex error (backtrack limit) counted as no match')
e(1710, 'matches through a segment filter', 'documents-config', 'local')
e(1711, 'matches a filter keeps', 'documents-config', 'local')
e(1712, 'inherited value at keys', 'documents-config', 'owner')
# lib.rs
e(1713, 'whether a command name runs forge', 'guard-commands', 'owner', [], [], '"forge" alias literal beside PROGRAM')
# lines.rs
e(1714, 'changed line hunks of two texts', 'git-change-turn', 'owner', ['crates/forge-check/src/change.rs:396'], [], 'change.rs added_lines delegates; report/unified.rs runs imara_diff itself for a unified printer (other concept)')
e(1715, 'lines a change removed', 'git-change-turn', 'owner')
# output.rs
e(1716, 'location of a whole file', 'notes-text-output', 'owner')
e(1717, 'location at a line', 'notes-text-output', 'owner')
e(1718, 'text of a location', 'notes-text-output', 'owner')
e(1719, 'json of a location', 'notes-text-output', 'owner')
e(1720, 'finding of a rule', 'notes-text-output', 'owner')
e(1721, 'finding at a location', 'notes-text-output', 'owner')
e(1722, 'finding with a related location', 'notes-text-output', 'owner')
e(1723, 'paths a finding is about', 'notes-text-output', 'owner')
e(1724, 'finding with a tool code', 'notes-text-output', 'owner')
e(1725, 'agent text of a finding', 'notes-text-output', 'owner', [], ['DOC'], 'rendering in layer 0 while ARCHITECTURE says Output is rendered at the edge (forge-app, forge-cli)')
e(1726, 'person text of a finding', 'notes-text-output', 'owner')
e(1727, 'json of a finding', 'notes-text-output', 'owner')
e(1728, 'id of a note subject', 'notes-text-output', 'owner')
e(1729, 'id of a note subject', 'notes-text-output', 'glue')
e(1730, 'id of a note subject', 'notes-text-output', 'glue')
e(1731, 'text of a next step', 'notes-text-output', 'owner')
e(1732, 'note of a kind', 'notes-text-output', 'owner')
e(1733, 'note with a next step', 'notes-text-output', 'owner')
e(1734, 'note about a subject', 'notes-text-output', 'owner')
e(1735, 'identity of a note', 'notes-text-output', 'owner')
e(1736, 'person line of a note', 'notes-text-output', 'owner')
e(1737, 'finding added to an output', 'notes-text-output', 'owner')
e(1738, 'note added to an output', 'notes-text-output', 'owner')
e(1739, 'outputs merged', 'notes-text-output', 'owner')
e(1740, 'whether an output has an error finding', 'notes-text-output', 'owner', [], [], 'disposition owns blocking; this only counts severity')
e(1741, 'whether an output is empty', 'notes-text-output', 'owner')
# platform.rs
e(1742, 'platform of this machine', 'tool-resolution-provision', 'owner', ['crates/forge-app/src/environments.rs:335', 'crates/forge-core/src/world/git.rs:70', 'crates/forge-app/src/pipeline.rs:108'], ['DUP'], 'environments.rs and git.rs test cfg!(target_os) themselves; pipeline.rs maps an unknown platform to Linux by a catch-all')
e(1743, 'target triple of forge release', 'tool-resolution-provision', 'owner')
e(1744, 'os name of a platform', 'tool-resolution-provision', 'owner')
e(1745, 'arch name of a platform', 'tool-resolution-provision', 'owner')
e(1746, 'text of a platform', 'tool-resolution-provision', 'owner', ['crates/forge-tools/src/provision.rs:45'], [], 'provision platform_keys formats "<os>-<arch>[-musl]" itself; Display "<os>-<arch> (musl)"')
e(1747, 'whether linux uses musl', 'tool-resolution-provision', 'local', [], ['LIT'], '/lib and ld-musl- literal probe')
# release.rs
e(1748, 'lock file of a release', 'tool-resolution-provision', 'owner', ['crates/forge-services/src/lock.rs:23', 'crates/forge-app/src/hook/store.rs:184'], ['DUP'], 'services StartLock and hook StoreLock open create/truncate(false)/write lock files themselves, dir creation too')
e(1749, 'pinned release fetched into a stage', 'tool-resolution-provision', 'owner')
# relpath.rs
e(1750, 'repository path of an absolute path', 'paths-files', 'owner', ['crates/forge-check/src/exec/mod.rs:180'], [], 'exec UnitData::relative strips a unit dir prefix (unit-relative, other concept)')
e(1751, 'normal form of a relative path', 'paths-files', 'owner')
e(1752, 'path a shell word names', 'paths-files', 'owner')
e(1753, 'lexical normal form of a path', 'paths-files', 'owner', ['crates/forge-tools/src/served.rs:138'], ['DUP'], 'served.rs normal pops on .. with nothing to pop: "../a" gives "a" there, "../a" here')
e(1754, 'directory of a relative path', 'paths-files', 'owner', ['crates/forge-check/src/catalogue.rs:67', 'crates/forge-model/src/files.rs:231', 'crates/forge-tools/src/config/mod.rs:45', 'crates/forge-apply/src/desired/tools.rs:109'], ['DUP'], 'copies do not trim a trailing /: "a/b/" is "a/b" there, "a" here')
e(1755, 'directories at and above a directory', 'paths-files', 'owner', ['crates/forge-model/src/units.rs:242', 'crates/forge-check/src/exec/files/forbidden.rs:161'], ['DUP'], 'units.rs omits dir itself (nearest first); forbidden.rs gives shallowest first without root or self')
e(1756, 'join of relative paths', 'paths-files', 'owner')
# shell.rs
e(1757, 'shell quoting of a word', 'tool-run', 'owner', ['crates/forge-app/src/servers.rs:441', 'crates/forge-app/src/exec.rs:93', 'crates/forge-app/src/activate.rs:171'], ['DUP'], 'servers.rs safe set lacks %: "50%" quoted there, bare here; exec.rs/activate.rs always quote')
e(1758, 'shell command line of words', 'tool-run', 'owner')
# template.rs
e(1759, 'pieces of a template', 'documents-config', 'owner')
e(1760, 'placeholder names of a template', 'documents-config', 'owner', ['crates/forge-packs/src/model/values.rs:240'], ['DUP'], 'values.rs copy does not skip {{...}}: "{{name}}" gives ["name"] there, [] here')
e(1761, 'template filled by a fallible lookup', 'documents-config', 'owner')
e(1762, 'template filled by a lookup', 'documents-config', 'delegate')
e(1763, 'template filled by pairs', 'documents-config', 'owner', ['crates/forge-app/src/servers.rs:435', 'crates/forge-app/src/audit.rs:299', 'crates/forge-app/src/environments.rs:340', 'crates/forge-app/src/pack/project.rs:57', 'crates/forge-app/src/pack/project.rs:165', 'crates/forge-check/src/exec/files/pair.rs:173', 'crates/forge-tools/src/config/mod.rs:354', 'crates/forge-apply/src/desired/commit.rs:45', 'crates/forge-apply/src/setup/propose.rs:118', 'crates/forge-apply/src/setup/propose.rs:186', 'crates/forge-apply/src/setup/propose.rs:212'], ['DUP'], 'copies chain str::replace: a value is re-read for later placeholders and {{...}} is not literal')
e(1764, 'template lines repeated per value', 'documents-config', 'owner')
# toml_doc.rs
e(1765, 'toml table at a dotted path', 'apply-writing', 'owner', ['crates/forge-ecosystems/src/python/mod.rs:209', 'crates/forge-tools/src/config/dialect.rs:690'], ['DUP'], 'ecosystems walks [project] with entry().or_insert_with(Table::new) (not implicit); dialect.rs walks its own toml_remove path')
e(1766, 'toml value of a json value', 'apply-writing', 'owner', [], ['ERR'], 'any serialize error is None, documented only for null')
e(1767, 'json value of a toml text', 'documents-config', 'owner', ['crates/forge-app/src/self_update.rs:30'], ['DUP'], 'self_update parses install.toml with toml::from_str and .ok() (error swallowed)')
e(1768, 'json value of a toml value', 'documents-config', 'owner', ['crates/forge-core/src/yaml.rs:360'], [], 'keeps 1.0 as float 1.0; yaml float() turns 1.0 into integer 1')
# version.rs
e(1769, 'semver version of a text', 'project-facts', 'owner')
e(1770, 'version coerced from a text', 'project-facts', 'owner', ['crates/forge-sdk/src/version.rs:22', 'crates/forge-packs/src/load/support/versions.rs:15', 'crates/forge-check/src/exec/keys/ops/versions.rs:65'], ['DUP'], 'versions.rs full_version reads v?N[.N[.N]] with 9999 for missing parts; packs versions accepts dotted then coerces')
e(1771, 'major number of a version', 'project-facts', 'owner')
e(1772, 'minor number of a version', 'project-facts', 'owner')
e(1773, 'version as text', 'project-facts', 'glue')
e(1774, 'semver version of a text', 'project-facts', 'delegate')
e(1775, 'version as text', 'project-facts', 'glue')
e(1776, 'version range of a text', 'project-facts', 'owner')
e(1777, 'whether a version is in a range', 'project-facts', 'owner', ['crates/forge-model/src/deps.rs:30', 'crates/forge-sdk/src/version.rs:35'], ['DUP'], 'two DepVersion enums (forge-model Unreadable, forge-sdk Unknown) each re-decide satisfies')
e(1778, 'lowest version of a range', 'project-facts', 'owner', ['crates/forge-check/src/exec/keys/ops/versions.rs:16'], [], 'versions.rs lowest filters 0.0.0 itself')
e(1779, 'whether a range is within another', 'project-facts', 'owner')
e(1780, 'whether two ranges overlap', 'project-facts', 'owner')
e(1781, 'range as written', 'project-facts', 'owner')
e(1782, 'range as written', 'project-facts', 'glue')
e(1783, 'version range of a text', 'project-facts', 'delegate')
e(1784, 'range as written', 'project-facts', 'glue')
e(1785, 'order of two version texts', 'project-facts', 'copy', ['crates/forge-core/src/version.rs:33', 'crates/forge-check/src/exec/keys/ops/versions.rs:43'], ['DUP'], 'second ordering beside Version::coerce+cmp: "v1.2" vs "1.0" is Less here (v1 reads 0), Greater by coerce')
# world/clock.rs
e(1786, 'wall clock time now', 'other', 'owner')
e(1787, 'wall clock time since epoch', 'other', 'owner', [], ['ERR'], 'clock before 1970 is zero')
# world/debug.rs
e(1788, 'debug log line appended', 'report-status', 'owner', ['crates/forge-app/src/hook/runtime/effects.rs:30', 'crates/forge-capabilities/src/log.rs:91', 'crates/forge-services/src/server.rs:129'], ['DUP', 'ERR'], 'each log appends one line with its own OpenOptions create+append; write errors ignored here (documented)')
# world/env.rs
e(1789, 'environment snapshot of the process', 'cli-composition', 'owner')
e(1790, 'environment snapshot of values', 'cli-composition', 'dead', [], ['DEAD'], 'no caller anywhere (product or tests) though doc names child processes and fixtures')
e(1791, 'executable of this process', 'cli-composition', 'owner')
e(1792, 'raw value of a variable', 'cli-composition', 'owner')
e(1793, 'value of a variable', 'cli-composition', 'owner')
e(1794, 'variables of the environment', 'cli-composition', 'owner')
e(1795, 'working directory at start', 'cli-composition', 'owner')
e(1796, 'path held by a variable', 'cli-composition', 'local')
e(1797, 'absolute path held by a variable', 'cli-composition', 'owner')
e(1798, 'directories of PATH', 'tool-resolution-provision', 'owner')
e(1799, 'executable named on PATH', 'tool-resolution-provision', 'owner', ['crates/forge-app/src/exec.rs:113'], ['DUP', 'VIS'], 'exec.rs on_path repeats the PATH walk + is_executable copy, skipping launcher dirs')
e(1800, 'caller of this process', 'hooks-session', 'owner', [], ['INV7'], 'CLAUDECODE known outside host module')
e(1801, 'claude code entrypoint', 'hooks-session', 'owner', [], ['INV7'])
e(1802, 'scratch directories of the session', 'hooks-session', 'owner', [], ['INV7'], 'CLAUDE_CODE_TMPDIR literal')
e(1803, 'temporary directory', 'servers', 'owner', [], ['DOC'], 'doc says only for sockets; pack/test.rs:56 uses it as scratch root')
e(1804, 'terminal program', 'hooks-session', 'owner')
e(1805, 'project directory of claude code', 'hooks-session', 'owner', [], ['INV7', 'DR4'], 'None means the working directory')
e(1806, 'home directory', 'state-cache', 'owner')
e(1807, 'claude config directory', 'hooks-session', 'owner', ['crates/forge-app/src/project.rs:63'], ['INV7'], '~/.claude layout decided in forge-core; project.rs delegates')
e(1808, 'session environment file', 'hooks-session', 'owner', [], ['INV7'])
e(1809, 'forge home of the environment', 'state-cache', 'owner', [], ['VIS'], 'only Home::from_env reads it')
e(1810, 'xdg cache home', 'state-cache', 'owner', [], ['VIS'])
e(1811, 'xdg config home', 'state-cache', 'owner', ['crates/forge-app/src/environments.rs:337'])
e(1812, 'xdg state home', 'state-cache', 'owner', [], ['VIS'])
e(1813, 'read-only tool cache', 'state-cache', 'owner')
e(1814, 'whether downloads are allowed', 'tool-resolution-provision', 'owner')
e(1815, 'download url of forge releases', 'tool-resolution-provision', 'owner')
e(1816, 'version the launcher ran', 'tool-resolution-provision', 'owner')
e(1817, 'switch of a variable', 'cli-composition', 'local')
e(1818, 'whether capabilities are switched off', 'capabilities', 'owner')
e(1819, 'whether servers are switched off', 'servers', 'owner')
e(1820, 'reviewer model', 'hooks-session', 'owner')
e(1821, 'reviewer effort', 'hooks-session', 'owner')
e(1822, 'forced choice of a variable', 'cli-composition', 'local', [], ['ERR'], 'EnvError built but every caller discards it (hook/mod.rs:61-62)')
e(1823, 'forced ask routing', 'hooks-session', 'owner', [], ['ERR'])
e(1824, 'forced edit typecheck', 'hooks-session', 'owner', [], ['ERR'])
e(1825, 'snapshot budget of the environment', 'hooks-session', 'owner', [], ['KNOB', 'ERR'], 'u64::parse accepts "+5"; spec 09.53 wants decimal digits alone; error discarded by hook/mod.rs:95')
e(1826, 'proxy of downloads', 'tool-resolution-provision', 'owner', [], ['VIS'])
e(1827, 'hosts reached without proxy', 'tool-resolution-provision', 'owner', [], ['VIS'])
# world/git.rs
e(1828, 'git port of the environment', 'git-change-turn', 'owner')
e(1829, 'git executable', 'git-change-turn', 'owner')
e(1830, 'real git behind the macos shim', 'git-change-turn', 'local', ['crates/forge-core/src/platform.rs:45'], ['LIT', 'ERR'], 'cfg!(target_os) and /usr/bin/git literals; fact write error ignored (documented)')
e(1831, 'git invocation with forge flags', 'git-change-turn', 'owner', ['crates/forge-app/src/hook/snapshot.rs:186'], ['DUP'], 'snapshot.rs repeats -c core.quotePath=false -c maintenance.auto=false and GIT_OPTIONAL_LOCKS=0')
e(1832, 'stdout of a git run', 'git-change-turn', 'local')
e(1833, 'repository root of a directory', 'git-change-turn', 'owner', [], ['ERR'], 'any git failure (dubious ownership, corrupt repo) becomes NotARepository')
e(1834, 'repository by its root', 'git-change-turn', 'owner')
e(1835, 'paths of nul-separated output', 'git-change-turn', 'owner', ['crates/forge-app/src/hook/snapshot.rs:60', 'crates/forge-app/src/hook/snapshot.rs:238', 'crates/forge-check/src/base_tree.rs:195', 'crates/forge-check/src/exec/files.rs:169'], ['DUP', 'DOC'], 'module doc says NUL output is parsed here and nowhere else')
e(1836, 'root of a repository', 'git-change-turn', 'owner')
e(1837, 'stdout of a git command in a repository', 'git-change-turn', 'owner')
e(1838, 'stdout of a git command fed input', 'git-change-turn', 'owner', [], ['VIS'])
e(1839, 'repository files listed by git', 'git-change-turn', 'owner')
e(1840, 'paths a diff changes', 'git-change-turn', 'owner')
e(1841, 'changed paths of the working tree', 'git-change-turn', 'owner', ['crates/forge-app/src/hook/snapshot.rs:49'], ['DUP'], 'snapshot.rs reads status --porcelain=v2 -z itself with other flags (--ignore-submodules=all)')
e(1842, 'object id a revision names', 'git-change-turn', 'owner', ['crates/forge-app/src/pack/judge.rs:166'], ['ERR', 'VIS'], 'any failure is None; judge.rs runs rev-parse HEAD itself')
e(1843, 'head commit', 'git-change-turn', 'delegate', ['crates/forge-app/src/pack/judge.rs:166'], ['DUP'])
e(1844, 'merge base of two revisions', 'git-change-turn', 'owner')
e(1845, 'file content at a revision', 'git-change-turn', 'owner', [], ['ERR'], 'any git failure reads as file absent at rev')
e(1846, 'file contents at a revision', 'git-change-turn', 'owner', [], ['ERR'], 'unparsable size read as 0')
e(1847, 'blob ids of working tree files', 'git-change-turn', 'owner')
e(1848, 'whether head is on a branch', 'git-change-turn', 'owner', [], ['ERR'], 'git failure is false')
e(1849, 'default branch of a repository', 'git-change-turn', 'owner', [], ['LIT'], 'main/master/origin literals')
# world/home.rs
e(1850, 'repository id of a root', 'state-cache', 'owner')
e(1851, 'repository id of a physical path', 'state-cache', 'owner', ['crates/forge-services/src/socket.rs:26'], [], 'socket.rs hashes a path the same way (sha256, 8 bytes hex) for its socket name')
e(1852, 'repository id as text', 'state-cache', 'owner')
e(1853, 'repository id as text', 'state-cache', 'glue')
e(1854, 'root of a tool cache layer', 'state-cache', 'owner')
e(1855, 'access of a tool cache layer', 'state-cache', 'owner')
e(1856, 'directory of a tool release', 'state-cache', 'owner')
e(1857, 'lock of a tool release', 'state-cache', 'owner')
e(1858, 'path of a forge release binary', 'state-cache', 'owner')
e(1859, 'lock of a forge release', 'state-cache', 'owner')
e(1860, 'cache and state roots of the environment', 'state-cache', 'owner', ['crates/forge-app/src/environments.rs:332'], ['VIS'], 'only World::new calls it; environments.rs decides another per-user config dir')
e(1861, 'cache and state roots normalised', 'state-cache', 'local')
e(1862, 'config root', 'state-cache', 'owner')
e(1863, 'cache root', 'state-cache', 'dead', [], ['DEAD'], 'no product caller')
e(1864, 'state root', 'state-cache', 'owner')
e(1865, 'whether a path is inside forge roots', 'state-cache', 'owner', ['crates/forge-app/src/hook/runtime/mod.rs:404'], ['DUP'], 'outside_area re-decides lexical-or-physical containment for temp dirs')
e(1866, 'tool cache layers in lookup order', 'state-cache', 'owner')
e(1867, 'writable tool cache layer', 'state-cache', 'owner')
e(1868, 'shared directory of an installer tool', 'state-cache', 'owner')
e(1869, 'root of path directories', 'state-cache', 'owner')
e(1870, 'path directory of a tool', 'state-cache', 'owner')
e(1871, 'root of launcher directories', 'state-cache', 'owner')
e(1872, 'launcher directory of a tool', 'state-cache', 'owner')
e(1873, 'socket of the type service', 'state-cache', 'owner', ['crates/forge-services/src/socket.rs:21'], [], 'socket.rs address decides the too-long fallback')
e(1874, 'home of a tool server', 'state-cache', 'owner')
e(1875, 'directory of a test project', 'state-cache', 'owner')
e(1876, 'state directory of a repository', 'state-cache', 'owner')
e(1877, 'memory file of a repository', 'state-cache', 'owner')
e(1878, 'state directory of a level', 'state-cache', 'owner', [], ['VIS', 'DR4'], 'Option<&RepoId> None means user level')
e(1879, 'notes directory of a level', 'state-cache', 'owner')
e(1880, 'machine record of a repository', 'state-cache', 'owner')
e(1881, 'plan cache directory of a level', 'state-cache', 'owner')
e(1882, 'verdicts log of a level', 'state-cache', 'owner')
e(1883, 'session directory', 'state-cache', 'owner')
e(1884, 'capability log of a repository', 'state-cache', 'owner')
e(1885, 'server log of a repository', 'state-cache', 'owner')
e(1886, 'facts directory', 'state-cache', 'owner')
e(1887, 'user state directory', 'state-cache', 'owner', [], ['VIS'])
e(1888, 'selector directory', 'state-cache', 'owner')
e(1889, 'selector configuration file', 'state-cache', 'owner')
e(1890, 'downloads configuration file', 'state-cache', 'owner', [], ['VIS'])
e(1891, 'install marker file', 'state-cache', 'owner')
e(1892, 'physical form of a path', 'paths-files', 'local', ['crates/forge-app/src/hook/runtime/mod.rs:61'], ['DUP'], 'canonical_parent resolves only the direct parent: a path under a missing directory stays unresolved there')
# world/http.rs
e(1893, 'http error of a ureq error', 'tool-resolution-provision', 'local', [], [], 'Timeout not mapped here; post_json maps it, reader does not')
e(1894, 'transport of a url', 'tool-resolution-provision', 'local')
e(1895, 'http client of the environment', 'tool-resolution-provision', 'owner')
e(1896, 'release mirror base url', 'tool-resolution-provision', 'local')
e(1897, 'url a download goes to', 'tool-resolution-provision', 'local')
e(1898, 'proxy of the http client', 'tool-resolution-provision', 'local', [], ['ERR'], 'an unparsable HTTPS_PROXY is silently dropped: downloads go direct')
e(1899, 'http agent of a transport', 'tool-resolution-provision', 'copy', ['crates/forge-core/src/lib.rs:35', 'crates/forge-core/src/lib.rs:38'], ['DUP'], 'user agent concat!("claude-forge/", CARGO_PKG_VERSION) re-spells PROGRAM and FORGE_VERSION')
e(1900, 'body reader of a download', 'tool-resolution-provision', 'local', [], ['ERR'], 'timeout surfaces as Network, never TimedOut')
e(1901, 'reply to a json post', 'capabilities', 'owner')
e(1902, 'bytes at a url', 'tool-resolution-provision', 'owner')
e(1903, 'verified download into a file', 'tool-resolution-provision', 'copy', ['crates/forge-core/src/fs.rs:34', 'crates/forge-core/src/hash.rs:51'], ['DUP', 'VIS'], 'own temp+persist and own streamed sha256 beside fs::write_atomic and Sha256Hex::of_file; only release::fetch calls it')
e(1904, 'body copied within a limit', 'tool-resolution-provision', 'local', [], ['LIT'], '64*1024 bare')
# world/interrupt.rs
e(1905, 'signal flags of the process', 'tool-run', 'local')
e(1906, 'whether a run was interrupted', 'tool-run', 'owner')
e(1907, 'hold of the signals with cleanup', 'tool-run', 'owner')
e(1908, 'guard of the signals for a run', 'tool-run', 'owner', [], ['NAME'], 'doc calls it a commit run, module doc a check run')
e(1909, 'watcher of the signals', 'tool-run', 'local')
e(1910, 'signals given back', 'tool-run', 'local')
# world/mod.rs
e(1911, 'world of this process', 'cli-composition', 'owner')
e(1912, 'world of an environment', 'cli-composition', 'owner', [], ['VIS'], 'only from_process calls it (from_vars dead)')
# world/proc.rs
e(1913, 'invocation of a program', 'tool-run', 'owner')
e(1914, 'invocation with an argument', 'tool-run', 'owner')
e(1915, 'invocation with arguments', 'tool-run', 'owner')
e(1916, 'invocation in a directory', 'tool-run', 'owner')
e(1917, 'invocation with a variable set', 'tool-run', 'owner')
e(1918, 'invocation with a variable removed', 'tool-run', 'owner')
e(1919, 'invocation with stdin bytes', 'tool-run', 'owner')
e(1920, 'timeout of a tool run', 'tool-run', 'owner')
e(1921, 'colour policy of a run', 'tool-run', 'owner')
e(1922, 'program of an invocation', 'tool-run', 'owner')
e(1923, 'command line of an invocation for a person', 'tool-run', 'delegate')
e(1924, 'whether a process succeeded', 'tool-run', 'owner', [], [], 'Proc::run line 377 re-tests != Exited(0) inline')
e(1925, 'stdout text of a run', 'tool-run', 'owner')
e(1926, 'stderr text of a run', 'tool-run', 'owner')
e(1927, 'captured stream of a child', 'tool-run', 'local')
e(1928, 'bytes captured so far', 'tool-run', 'local')
e(1929, 'process runner of an environment', 'tool-run', 'owner')
e(1930, 'running process groups killed', 'tool-run', 'owner', [], ['VIS'])
e(1931, 'command of an invocation', 'tool-run', 'local', ['crates/forge-core/src/world/proc.rs:583'], [], 'Watcher::start builds a second Command with env_clear/envs/process_group itself')
e(1932, 'spawn error of an invocation', 'tool-run', 'local')
e(1933, 'start of a child', 'tool-run', 'local', [], ['LIT'], 'ETXTBSY retry 20 times, 10 ms * tries: bare numbers')
e(1934, 'output of a finished run', 'tool-run', 'owner', [], ['SIZE'], '76 code lines: spawn, stdin thread, capture, deadline, stream wait and debug log in one function')
e(1935, 'detached child start', 'tool-run', 'owner')
e(1936, 'long-lived child start', 'tool-run', 'owner')
e(1937, 'process replaced by a program', 'tool-run', 'owner')
e(1938, 'id of a long-lived child', 'tool-run', 'owner')
e(1939, 'stdin of a long-lived child', 'tool-run', 'owner')
e(1940, 'stdout of a long-lived child', 'tool-run', 'owner')
e(1941, 'stderr of a long-lived child', 'tool-run', 'owner')
e(1942, 'end of a long-lived child', 'tool-run', 'owner')
e(1943, 'kill of a long-lived child', 'tool-run', 'owner')
e(1944, 'kill of a long-lived child', 'tool-run', 'glue')
e(1945, 'kill of a process group', 'tool-run', 'owner', [], ['VIS'], 'pub; no caller outside forge-core')
e(1946, 'kill and reap of a child', 'tool-run', 'local')
e(1947, 'wait for a child until a deadline', 'tool-run', 'local', [], ['LIT'], '200 us backoff up to 10 ms bare')
e(1948, 'exit status of a process status', 'tool-run', 'local')
e(1949, 'process group watcher set up', 'tool-run', 'owner')
e(1950, 'line told to the group watcher', 'tool-run', 'local')
e(1951, 'start of the group watcher', 'tool-run', 'copy', ['crates/forge-cli/src/cli.rs:70'], ['DUP'], '"reap" subcommand literal here must match clap Command::Reap in forge-cli')
e(1952, 'process group watched', 'tool-run', 'local')
e(1953, 'process group unwatched', 'tool-run', 'local')
e(1954, 'process groups reaped at exit', 'tool-run', 'owner')
# yaml.rs
e(1955, 'json value of a strict yaml text', 'documents-config', 'owner')
e(1956, 'json values of a lenient yaml text', 'documents-config', 'owner')
e(1957, 'lines of the items of a top-level yaml list', 'apply-writing', 'owner')
e(1958, 'yaml documents of a text', 'documents-config', 'local')
e(1959, 'name of a yaml tag', 'documents-config', 'local')
e(1960, 'yaml event built into values', 'documents-config', 'local')
e(1961, 'yaml problem in strict mode', 'documents-config', 'local')
e(1962, 'yaml anchor remembered', 'documents-config', 'local')
e(1963, 'yaml collection opened', 'documents-config', 'local')
e(1964, 'yaml anchor and tag check', 'documents-config', 'local')
e(1965, 'yaml node attached', 'documents-config', 'local', ['crates/forge-core/src/keypath.rs:11'], [], 'key naming re-decides value text (null "", others to_string); collection keys all named "?" in lenient')
e(1966, 'json value of a plain yaml scalar', 'documents-config', 'owner', [], ['VIS'], 'pub; only Builder::event calls it')
e(1967, 'number of a plain yaml scalar', 'documents-config', 'local')
e(1968, 'whether text is a core-schema float', 'documents-config', 'local')
e(1969, 'number of radix digits', 'documents-config', 'local')
e(1970, 'json number of a whole float', 'documents-config', 'copy', ['crates/forge-core/src/keypath.rs:16', 'crates/forge-core/src/toml_doc.rs:50'], ['DUP'], 'whole float -> integer up to 2^53 here; keypath::text up to 1e15; toml_doc keeps it a float')

TYPES = [
 ('ArchiveKind', 'archive.rs', 15, 'archive kind of a release asset', 'tool-resolution-provision', 'owner', [], ''),
 ('ArchiveError', 'archive.rs', 39, 'extraction failure', 'tool-resolution-provision', 'owner', [], ''),
 ('Keep', 'archive.rs', 82, 'archive member taker', 'tool-resolution-provision', 'local', [], ''),
 ('TAIL', 'failure.rs', 4, 'lines a failure shows', 'notes-text-output', 'owner', ['crates/forge-check/src/policy.rs:413'], 'excerpt_lines of PhaseTraits is the other count for run output'),
 ('MATCHED', 'failure.rs', 6, 'declared error lines a failure shows', 'notes-text-output', 'owner', [], ''),
 ('ENCODED', 'file_uri.rs', 10, 'bytes percent-encoded in a file uri', 'servers', 'owner', [], ''),
 ('WriteError', 'fs.rs', 11, 'file write failure', 'paths-files', 'owner', [], ''),
 ('Mode', 'fs.rs', 21, 'permissions of a written file', 'paths-files', 'owner', [], ''),
 ('Hidden', 'glob.rs', 22, 'whether wildcards reach hidden segments', 'paths-files', 'owner', [], ''),
 ('Dialect', 'glob.rs', 31, 'glob dialect', 'paths-files', 'owner', [], 'FILES is the only const; Hidden::Matched used only for the plain regex'),
 ('GlobError', 'glob.rs', 44, 'glob compile failure', 'paths-files', 'owner', [], ''),
 ('Matcher', 'glob.rs', 52, 'glob matcher', 'paths-files', 'local', [], ''),
 ('Glob', 'glob.rs', 64, 'compiled glob', 'paths-files', 'owner', [], ''),
 ('COMPILED', 'glob.rs', 77, 'process cache of compiled globs', 'paths-files', 'local', [], ''),
 ('Polarity', 'glob.rs', 174, 'include or exclude entry', 'paths-files', 'owner', [], ''),
 ('GlobEntry', 'glob.rs', 183, 'one glob of a list', 'paths-files', 'owner', [], ''),
 ('Globs', 'glob.rs', 193, 'glob list with exclusions', 'paths-files', 'owner', [], ''),
 ('GUARD', 'glob.rs', 244, 'hidden segment guard regex', 'paths-files', 'local', [], ''),
 ('Compiler', 'glob.rs', 246, 'glob to regex compiler', 'paths-files', 'local', [], ''),
 ('Piece', 'glob.rs', 341, 'compiled glob piece', 'paths-files', 'local', [], ''),
 ('DIGITS', 'hash.rs', 12, 'hex digits', 'tool-resolution-provision', 'local', [], ''),
 ('Sha256Error', 'hash.rs', 24, 'not a sha256 text', 'tool-resolution-provision', 'owner', [], ''),
 ('Sha256Hex', 'hash.rs', 29, 'sha256 checksum', 'tool-resolution-provision', 'owner', ['crates/forge-apply/src/record.rs:237'], 'record.rs keeps hashes as String with its own is_hash'),
 ('IdKind', 'ids.rs', 18, 'kind of identifier', 'packs-loading-model', 'owner', ['crates/forge-packs/src/ids.rs:15'], 'forge-packs NameKind is the parallel enum'),
 ('IdProblem', 'ids.rs', 56, 'reason an identifier is refused', 'packs-loading-model', 'owner', [], ''),
 ('IdError', 'ids.rs', 84, 'identifier refused', 'packs-loading-model', 'owner', ['crates/forge-packs/src/ids.rs:45'], 'forge-packs NameError parallel'),
 ('PackId', 'ids.rs', 229, 'pack id', 'packs-loading-model', 'owner', [], 'generated by id_type!'),
 ('RuleId', 'ids.rs', 267, 'rule or policy id', 'packs-loading-model', 'owner', [], ''),
 ('CapabilityId', 'ids.rs', 276, 'capability id', 'packs-loading-model', 'owner', [], ''),
 ('CatalogueId', 'ids.rs', 285, 'catalogue id', 'packs-loading-model', 'owner', [], ''),
 ('SetupId', 'ids.rs', 294, 'setup id', 'packs-loading-model', 'owner', [], ''),
 ('ToolId', 'ids.rs', 303, 'tool id', 'packs-loading-model', 'owner', [], ''),
 ('RoleName', 'ids.rs', 310, 'role name', 'packs-loading-model', 'owner', [], ''),
 ('CommandId', 'ids.rs', 317, 'command model id', 'packs-loading-model', 'owner', [], ''),
 ('SessionId', 'ids.rs', 324, 'session id', 'hooks-session', 'owner', [], ''),
 ('ReleaseVersion', 'ids.rs', 333, 'exact release version', 'tool-resolution-provision', 'owner', [], 'derived Ord orders by text first'),
 ('PathComponent', 'ids.rs', 377, 'name used as a path component', 'state-cache', 'owner', [], ''),
 ('IniError', 'ini.rs', 8, 'not ini', 'documents-config', 'owner', [], ''),
 ('Ini', 'ini.rs', 43, 'ini document', 'documents-config', 'owner', [], ''),
 ('DEFAULT', 'ini.rs', 48, 'ini default section name', 'documents-config', 'local', [], ''),
 ('Raw', 'ini.rs', 106, 'ini section being read', 'documents-config', 'local', [], ''),
 ('Reader', 'ini.rs', 109, 'ini reader state', 'documents-config', 'local', [], ''),
 ('JsonEditError', 'json_edit.rs', 10, 'json edit failure', 'apply-writing', 'owner', [], 'Shape(String) carries prose'),
 ('JsonDoc', 'json_edit.rs', 21, 'json document edited in place', 'apply-writing', 'owner', [], ''),
 ('Node', 'jsonc.rs', 9, 'jsonc node with span', 'documents-config', 'owner', [], ''),
 ('Member', 'jsonc.rs', 41, 'jsonc object member', 'documents-config', 'owner', [], ''),
 ('JsoncProblem', 'jsonc.rs', 92, 'jsonc parse problem', 'documents-config', 'owner', [], ''),
 ('JsoncError', 'jsonc.rs', 118, 'not jsonc', 'documents-config', 'owner', [], ''),
 ('MAX_DEPTH', 'jsonc.rs', 142, 'jsonc nesting limit', 'documents-config', 'local', [], ''),
 ('Parser', 'jsonc.rs', 144, 'jsonc parser state', 'documents-config', 'local', [], ''),
 ('Sel', 'keypath.rs', 25, 'key path selector', 'documents-config', 'local', [], ''),
 ('Filter', 'keypath.rs', 34, 'key path filter', 'documents-config', 'local', [], ''),
 ('Seg', 'keypath.rs', 42, 'key path segment', 'documents-config', 'local', [], ''),
 ('KeyPath', 'keypath.rs', 56, 'key path', 'documents-config', 'owner', ['crates/forge-packs/src/model/values.rs:259'], 'forge-packs has its own KeyPath(String) of the same name, unparsed'),
 ('Match', 'keypath.rs', 62, 'value a key path reaches', 'documents-config', 'owner', [], ''),
 ('FORGE_VERSION', 'lib.rs', 35, 'version of this build', 'cli-composition', 'owner', ['crates/forge-core/src/world/http.rs:215'], 'user agent re-spells it'),
 ('PROGRAM', 'lib.rs', 38, 'program name of forge', 'cli-composition', 'owner', ['crates/forge-core/src/world/http.rs:215', 'crates/forge-apply/src/desired/commit.rs:12'], 'user agent and the commit hook script re-spell claude-forge'),
 ('Severity', 'output.rs', 17, 'weight of a finding', 'notes-text-output', 'owner', [], ''),
 ('Position', 'output.rs', 26, 'line and column', 'notes-text-output', 'owner', [], ''),
 ('Location', 'output.rs', 36, 'location of a finding', 'notes-text-output', 'owner', [], ''),
 ('Finding', 'output.rs', 82, 'finding', 'notes-text-output', 'owner', [], ''),
 ('NoteKind', 'output.rs', 191, 'kind of note', 'notes-text-output', 'owner', [], ''),
 ('NoteSubject', 'output.rs', 208, 'subject of a note', 'notes-text-output', 'owner', [], ''),
 ('NextBy', 'output.rs', 246, 'who takes a next step', 'notes-text-output', 'owner', [], ''),
 ('NextStep', 'output.rs', 255, 'next step of a note', 'notes-text-output', 'owner', [], ''),
 ('Note', 'output.rs', 273, 'note', 'notes-text-output', 'owner', [], ''),
 ('Output', 'output.rs', 323, 'findings and notes of a piece of work', 'notes-text-output', 'owner', [], ''),
 ('Os', 'platform.rs', 7, 'operating system', 'tool-resolution-provision', 'owner', ['crates/forge-app/src/pipeline.rs:108'], 'policies have their own Os enum (Macos/Linux) mapped by a catch-all'),
 ('Arch', 'platform.rs', 16, 'processor architecture', 'tool-resolution-provision', 'owner', [], ''),
 ('Libc', 'platform.rs', 25, 'c library', 'tool-resolution-provision', 'owner', [], ''),
 ('Platform', 'platform.rs', 34, 'platform', 'tool-resolution-provision', 'owner', [], ''),
 ('MAX_DOWNLOAD', 'release.rs', 18, 'largest release download', 'tool-resolution-provision', 'owner', [], ''),
 ('FetchError', 'release.rs', 22, 'release fetch failure', 'tool-resolution-provision', 'owner', [], ''),
 ('Part', 'template.rs', 8, 'template piece', 'documents-config', 'owner', [], ''),
 ('TomlError', 'toml_doc.rs', 31, 'not toml', 'documents-config', 'owner', [], ''),
 ('VersionError', 'version.rs', 12, 'not a version or range', 'project-facts', 'owner', [], ''),
 ('Version', 'version.rs', 23, 'semver version', 'project-facts', 'owner', [], ''),
 ('Prerelease', 'version.rs', 87, 'prerelease admission', 'project-facts', 'owner', [], ''),
 ('VersionRange', 'version.rs', 96, 'semver range', 'project-facts', 'owner', [], ''),
 ('YamlProblem', 'yaml.rs', 14, 'yaml problem', 'documents-config', 'owner', [], ''),
 ('YamlError', 'yaml.rs', 70, 'yaml refused', 'documents-config', 'owner', [], ''),
 ('Frame', 'yaml.rs', 75, 'yaml collection being built', 'documents-config', 'local', [], ''),
 ('Builder', 'yaml.rs', 80, 'yaml value builder', 'documents-config', 'local', [], ''),
 ('ListItem', 'yaml.rs', 107, 'lines of a yaml list item', 'apply-writing', 'owner', [], ''),
 ('SAFE', 'yaml.rs', 361, 'largest exact integer float', 'documents-config', 'local', ['crates/forge-core/src/keypath.rs:16'], 'keypath uses 1e15 for the same question'),
 ('Clock', 'world/clock.rs', 8, 'wall clock port', 'other', 'owner', [], ''),
 ('DEFAULT_DOWNLOAD_URL', 'world/env.rs', 15, 'default release download url', 'tool-resolution-provision', 'owner', [], ''),
 ('EnvError', 'world/env.rs', 20, 'invalid variable value', 'cli-composition', 'dead', [], 'every Err is discarded by callers: never rendered'),
 ('Caller', 'world/env.rs', 31, 'who started forge', 'hooks-session', 'owner', [], ''),
 ('Switch', 'world/env.rs', 41, 'feature switched off', 'cli-composition', 'owner', [], ''),
 ('Forced', 'world/env.rs', 50, 'forced choice', 'hooks-session', 'owner', [], ''),
 ('Snapshot', 'world/env.rs', 60, 'environment snapshot', 'cli-composition', 'local', [], ''),
 ('Env', 'world/env.rs', 68, 'environment port', 'cli-composition', 'owner', [], ''),
 ('GitError', 'world/git.rs', 16, 'git failure', 'git-change-turn', 'owner', [], ''),
 ('Inner', 'world/git.rs', 39, 'git port state', 'git-change-turn', 'local', [], ''),
 ('Git', 'world/git.rs', 48, 'git port', 'git-change-turn', 'owner', [], ''),
 ('Listed', 'world/git.rs', 132, 'files ls-files lists', 'git-change-turn', 'owner', [], ''),
 ('Diff', 'world/git.rs', 144, 'what a name-only diff compares', 'git-change-turn', 'owner', [], ''),
 ('GitRepo', 'world/git.rs', 153, 'repository', 'git-change-turn', 'owner', [], ''),
 ('HomeError', 'world/home.rs', 20, 'no cache root', 'state-cache', 'owner', [], ''),
 ('RepoId', 'world/home.rs', 24, 'repository id', 'state-cache', 'owner', [], ''),
 ('LayerAccess', 'world/home.rs', 52, 'tool cache layer access', 'state-cache', 'owner', [], ''),
 ('ToolCacheLayer', 'world/home.rs', 61, 'tool cache layer', 'state-cache', 'owner', [], ''),
 ('Home', 'world/home.rs', 100, 'cache and state roots', 'state-cache', 'owner', [], ''),
 ('HttpError', 'world/http.rs', 22, 'download failure', 'tool-resolution-provision', 'owner', [], 'TimedOut only produced by post_json'),
 ('CONNECT_TIMEOUT', 'world/http.rs', 70, 'connect timeout', 'tool-resolution-provision', 'owner', [], ''),
 ('STALL_TIMEOUT', 'world/http.rs', 72, 'body stall timeout', 'tool-resolution-provision', 'owner', [], ''),
 ('DOWNLOAD_TIMEOUT', 'world/http.rs', 74, 'download timeout', 'tool-resolution-provision', 'owner', [], ''),
 ('MAX_REDIRECTS', 'world/http.rs', 76, 'redirects followed', 'tool-resolution-provision', 'owner', [], ''),
 ('Transport', 'world/http.rs', 80, 'transport of a url', 'tool-resolution-provision', 'local', [], ''),
 ('JsonPost', 'world/http.rs', 100, 'json post request', 'capabilities', 'owner', [], ''),
 ('HttpReply', 'world/http.rs', 115, 'post reply', 'capabilities', 'owner', [], ''),
 ('DownloadsFile', 'world/http.rs', 125, 'release mirror configuration', 'tool-resolution-provision', 'local', [], 'a wire type read in forge-core, outside forge-packs'),
 ('Http', 'world/http.rs', 131, 'http port', 'tool-resolution-provision', 'owner', [], ''),
 ('SIGNALS', 'world/interrupt.rs', 18, 'interrupting signals', 'tool-run', 'local', [], ''),
 ('POLL', 'world/interrupt.rs', 21, 'signal poll interval', 'tool-run', 'local', [], ''),
 ('Flags', 'world/interrupt.rs', 25, 'signal state', 'tool-run', 'local', [], ''),
 ('FLAGS', 'world/interrupt.rs', 31, 'signal state of the process', 'tool-run', 'local', [], ''),
 ('Guard', 'world/interrupt.rs', 58, 'run signal guard', 'tool-run', 'owner', [], ''),
 ('HELD', 'world/interrupt.rs', 67, 'whether a guard holds the signals', 'tool-run', 'local', [], ''),
 ('Cleanup', 'world/interrupt.rs', 70, 'cleanup on signal', 'tool-run', 'owner', [], ''),
 ('Hold', 'world/interrupt.rs', 75, 'long command signal hold', 'tool-run', 'owner', [], ''),
 ('World', 'world/mod.rs', 23, 'ports of the process', 'cli-composition', 'owner', [], ''),
 ('ProcError', 'world/proc.rs', 22, 'process run failure', 'tool-run', 'owner', [], ''),
 ('Stdin', 'world/proc.rs', 45, 'child stdin', 'tool-run', 'owner', [], ''),
 ('Colour', 'world/proc.rs', 54, 'colour policy', 'tool-run', 'owner', [], ''),
 ('Invocation', 'world/proc.rs', 63, 'program run description', 'tool-run', 'owner', [], ''),
 ('ExitStatus', 'world/proc.rs', 163, 'how a process ended', 'tool-run', 'owner', [], ''),
 ('ProcOutput', 'world/proc.rs', 181, 'finished run output', 'tool-run', 'owner', [], ''),
 ('Group', 'world/proc.rs', 206, 'process group of a child', 'tool-run', 'local', [], ''),
 ('Proc', 'world/proc.rs', 215, 'process port', 'tool-run', 'owner', [], ''),
 ('Capture', 'world/proc.rs', 222, 'captured stream', 'tool-run', 'local', [], ''),
 ('PipedChild', 'world/proc.rs', 442, 'long-lived child', 'tool-run', 'owner', [], ''),
 ('WATCHER', 'world/proc.rs', 545, 'process group watcher', 'tool-run', 'local', [], ''),
 ('Watcher', 'world/proc.rs', 548, 'process group watcher', 'tool-run', 'local', [], ''),
 ('Pipe', 'world/proc.rs', 555, 'watcher pipe state', 'tool-run', 'local', [], ''),
 ('Watched', 'world/proc.rs', 606, 'watched process group', 'tool-run', 'local', [], ''),
]

rows = list(csv.DictReader(open(TSV), delimiter='\t'))
missing = []
with open(OUT, 'w') as out:
    for r in rows:
        i = int(r['id'])
        if i not in E:
            missing.append(i)
            continue
        concept, family, kind, same_as, rules, note = E[i]
        out.write(json.dumps({'id': i, 'label': r['label'], 'file': r['file'], 'line': int(r['line']), 'concept': concept,
                              'family': family, 'kind': kind, 'same_as': same_as, 'rules': rules, 'note': note[:200]}) + '\n')
    for name, f, line, concept, family, kind, same_as, note in TYPES:
        out.write(json.dumps({'type': name, 'file': C + f, 'line': line, 'concept': concept, 'family': family,
                              'kind': kind, 'same_as': same_as, 'note': note[:200]}) + '\n')
print('missing', missing, 'extra', sorted(set(E) - {int(r['id']) for r in rows}))
