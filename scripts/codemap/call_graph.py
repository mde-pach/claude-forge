"""The call graph: every call site counted as resolved, ambiguous or unresolved, per function and per crate pair."""

from collections import Counter, defaultdict

from calls import call_sites

# Methods of the standard library's common types and traits. A `.name(` call with one of these names may be on a
# std type even when the workspace defines a method of that name, so it is never counted as resolved.
STD_METHODS = set("""
len is_empty push push_str pop insert remove get get_mut contains contains_key iter iter_mut into_iter next map
map_err and_then or_else ok err ok_or ok_or_else unwrap unwrap_or unwrap_or_else unwrap_or_default expect clone
cloned copied to_string to_owned as_str as_ref as_mut as_deref as_slice as_bytes as_path borrow borrow_mut into
from try_from try_into collect extend filter filter_map find find_map any all count sum max min max_by min_by
max_by_key min_by_key sort sort_by sort_by_key sort_unstable dedup retain truncate clear drain entry or_insert
or_insert_with or_default and_modify keys values values_mut first last split splitn rsplit split_once
rsplit_once trim trim_start trim_end starts_with ends_with strip_prefix strip_suffix replace lines chars bytes
parse join display fmt write write_str write_all flush read read_to_string read_line lock take skip zip chain rev
enumerate peekable fold flat_map flatten position windows chunks get_or_insert_with is_some is_none is_ok is_err
eq ne cmp partial_cmp hash default to_vec to_lowercase to_uppercase to_ascii_lowercase exists is_file is_dir
file_name extension parent join_path with_extension to_path_buf to_str to_string_lossy canonicalize send recv
spawn wait kill status output stdout stderr stdin finish build new_line deref deref_mut drop with_capacity
reserve resize split_off append is_char_boundary find_iter captures is_match matches char_indices last_mut
first_mut get_or_init set swap replace_range ends contains_str cmp_by step_by by_ref rposition rfind next_back
inspect for_each try_for_each sum_by copied_from to_le_bytes from_str update finalize digest
""".split())
# What CallGraph.fan counts, per function id: `fan[measure, id]` call sites.
FAN = ("out_sites", "out_resolved", "out_ambiguous", "out_unresolved", "in_sites", "in_ambiguous")


def side(f) -> str:
    return "product" if f.role == "product" else "tests"


def own_bodies(f, code: str) -> list[str]:
    """A function's body without its nested functions' bodies, as the pieces between them."""
    start, end = f.body
    inner = sorted(f.children, key=lambda c: c.body[0])
    bounds = [start, *(b for c in inner for b in (c.body[0], c.body[1] + 1)), end]
    return [code[a:b] for a, b in zip(bounds[0::2], bounds[1::2])]


class CallGraph:
    def __init__(self, resolver):
        self.resolver = resolver
        self.stats = Counter()
        self.fan = Counter()
        self.callees, self.callers = defaultdict(set), defaultdict(set)
        self.edges, self.amb_edges = Counter(), Counter()
        self.matrix = {"product": Counter(), "tests": Counter()}
        self.matrix_amb = {"product": Counter(), "tests": Counter()}  # ambiguous calls whose candidates share a crate

    def read(self, caller, code: str) -> None:
        """Counts the call sites and match arms of `caller`'s own body."""
        bodies = own_bodies(caller, code)
        caller.match_arms = sum(body.count("=>") for body in bodies)
        for call in (call for body in bodies for call in call_sites(body)):
            self.site(caller, call)

    def site(self, caller, call) -> None:
        if call.name[0].isupper():
            self.stats["constructor_sites"] += 1  # a tuple struct or enum variant
            return
        self.stats["sites"] += 1
        self.stats[call.kind] += 1
        self.fan["out_sites", caller.id] += 1
        cands = self.resolver.candidates(caller, call)
        if call.dot and cands and call.name in STD_METHODS:
            self.stats["ambiguous_std_name_sites"] += 1
            self.ambiguous(caller, cands)
        elif len(cands) == 1:
            self.resolved(caller, cands[0])
        elif cands:
            self.ambiguous(caller, cands)
            self.ambiguous_crates(caller, cands)
        else:
            self.stats["unresolved_sites"] += 1
            self.fan["out_unresolved", caller.id] += 1

    def resolved(self, caller, callee) -> None:
        self.stats["resolved_sites"] += 1
        self.fan["out_resolved", caller.id] += 1
        self.fan["in_sites", callee.id] += 1
        self.callees[caller.id].add(callee.id)
        self.callers[callee.id].add(caller.id)
        self.edges[caller.id, callee.id] += 1
        self.matrix[side(caller)][caller.crate, callee.crate] += 1

    def ambiguous(self, caller, cands: list) -> None:
        self.stats["ambiguous_sites"] += 1
        self.fan["out_ambiguous", caller.id] += 1
        for f in cands:
            self.fan["in_ambiguous", f.id] += 1
            self.amb_edges[caller.id, f.id] += 1

    def ambiguous_crates(self, caller, cands: list) -> None:
        crates = {f.crate for f in cands}
        if len(crates) == 1:
            self.matrix_amb[side(caller)][caller.crate, crates.pop()] += 1
        else:
            self.stats["ambiguous_cross_crate_sites"] += 1

    def row(self, f) -> dict:
        """A function's fan-in and fan-out columns."""
        row = {k: self.fan[k, f.id] for k in FAN}
        row.update(out_distinct=len(self.callees[f.id]), in_callers=len(self.callers[f.id]))
        return row
