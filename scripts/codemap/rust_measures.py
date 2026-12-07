"""The `rust` section of a snapshot, from every function's row: per-crate counts, lengths, tops and matrices."""

from collections import Counter

LENGTH_BINS = [(1, 5), (6, 10), (11, 20), (21, 30), (31, 50), (51, 75), (76, 100), (101, 150), (151, 200),
               (201, 300), (301, None)]
TOP_N = 30
ROLES = ("product", "test", "test-support")
FN_COLUMNS = ["id", "crate", "file", "line", "end", "name", "label", "type", "trait", "parent", "vis", "role", "self",
              "span", "code_lines", "match_arms", "out_sites", "out_resolved", "out_ambiguous", "out_unresolved",
              "out_distinct", "in_sites", "in_callers", "in_ambiguous", "uncalled"]
ITEM_KEYS = ("structs", "enums", "traits", "impls", "trait_impls", "match_exprs", "match_arms", "unsafe")
# per-crate counts of product functions
PRODUCT_COUNTS = {
    "pub_fns": lambda f: f["vis"].startswith("pub"),
    "private_fns": lambda f: not f["vis"].startswith("pub"),
    "methods": lambda f: f["parent"] in ("impl", "trait"),
    "free_fns": lambda f: f["parent"] == "module",
    "nested_fns": lambda f: f["parent"] == "fn",
    "uncalled": lambda f: f["uncalled"],
}
IN_KEYS = ("in_sites", "in_callers", "in_ambiguous")
OUT_KEYS = ("out_sites", "out_resolved", "out_ambiguous", "out_unresolved", "out_distinct")


def quantile(sorted_values, q):
    if not sorted_values:
        return 0
    k = (len(sorted_values) - 1) * q
    lo = int(k)
    hi = min(lo + 1, len(sorted_values) - 1)
    return round(sorted_values[lo] + (sorted_values[hi] - sorted_values[lo]) * (k - lo), 1)


def histogram(values):
    counts = [0] * len(LENGTH_BINS)
    for v in values:
        i = next(i for i, (lo, hi) in enumerate(LENGTH_BINS) if v >= lo and (hi is None or v <= hi))
        counts[i] += 1
    return counts


def lengths(spans) -> dict:
    spans = sorted(spans)
    return {"count": len(spans), "median": quantile(spans, 0.5), "p90": quantile(spans, 0.9),
            "p95": quantile(spans, 0.95), "max": spans[-1] if spans else 0,
            "mean": round(sum(spans) / len(spans), 1) if spans else 0, "hist": histogram(spans)}


def crate_row(fs: list[dict], items: Counter, allows: Counter) -> dict:
    roles = Counter(f["role"] for f in fs)
    product = [f for f in fs if f["role"] == "product"]
    spans = sorted(f["span"] for f in product)
    row = {"fns": len(fs), "product_fns": roles["product"], "test_fns": roles["test"],
           "test_support_fns": roles["test-support"], "allow": dict(sorted(allows.items())),
           "allow_total": sum(allows.values()), "median_span": quantile(spans, 0.5), "p95_span": quantile(spans, 0.95),
           "hist": {r: histogram([f["span"] for f in fs if f["role"] == r]) for r in ROLES}}
    row.update({k: items[k] for k in ITEM_KEYS})
    row.update({k: sum(1 for f in product if test(f)) for k, test in PRODUCT_COUNTS.items()})
    return row


def brief(fn: dict, *keys: str) -> dict:
    return {k: fn[k] for k in ("id", "crate", "file", "line", "label", "role", "span", *keys)}


def top(rows: list[dict], order, *keys: str, n: int = TOP_N) -> list[dict]:
    return [brief(f, *keys) for f in sorted(rows, key=order)[:n]]


def rust_measures(functions: list[dict], graph, per_crate: dict, allows: dict, crates: list[str]) -> dict:
    per_crate_out = {c: crate_row([f for f in functions if f["crate"] == c], per_crate.get(c, Counter()), allows[c])
                     for c in sorted(set(crates) | set(per_crate))}
    totals = Counter()
    for row in per_crate_out.values():
        totals.update({k: v for k, v in row.items() if type(v) is int and not k.endswith("_span")})
    product = [f for f in functions if f["role"] == "product"]

    def by(*keys):
        return lambda f: (*(-f[k] for k in keys), f["id"])

    def mat(counter):
        return [[counter.get((a, b), 0) for b in crates] for a in crates]

    return {
        "functions": {"columns": FN_COLUMNS, "rows": [[f[c] for c in FN_COLUMNS] for f in functions]},
        "edges": {"columns": ["caller", "callee", "sites"],
                  "resolved": [[a, b, n] for (a, b), n in sorted(graph.edges.items())],
                  "ambiguous": [[a, b, n] for (a, b), n in sorted(graph.amb_edges.items())]},
        "per_crate": per_crate_out,
        "totals": dict(sorted(totals.items())),
        "lengths": {**{r: lengths(f["span"] for f in functions if f["role"] == r) for r in ROLES},
                    "all": lengths(f["span"] for f in functions)},
        "length_bins": [f"{lo}-{hi}" if hi else f"{lo}+" for lo, hi in LENGTH_BINS],
        "longest": {"product": top(product, by("span"), "end", "code_lines"),
                    "all": top(functions, by("span"), "end", "code_lines")},
        "fan_in_top": top(functions, by("in_sites", "in_callers"), *IN_KEYS),
        "fan_in_callers_top": top(functions, by("in_callers", "in_sites"), *IN_KEYS),
        "fan_out_top": top(functions, by("out_sites"), *OUT_KEYS),
        "fan_out_product_top": top(product, by("out_sites"), *OUT_KEYS),
        "match_arms_top": top(functions, by("match_arms"), "match_arms", n=15),
        "uncalled": [brief(f, "vis") for f in product if f["uncalled"]],
        "calls": dict(sorted(graph.stats.items())),
        "matrix": {"crates": crates, "product": mat(graph.matrix["product"]), "tests": mat(graph.matrix["tests"]),
                   "product_ambiguous_one_crate": mat(graph.matrix_amb["product"]),
                   "tests_ambiguous_one_crate": mat(graph.matrix_amb["tests"])},
    }
