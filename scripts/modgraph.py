#!/usr/bin/env python3
"""Module-level dependency graph of the putiacnc core crate (src/) and the GUI's use of core modules.

Method (reproducible):
  * Every .rs file under src/ (except src/bin) belongs to the top-level module named by its first path component
    (src/toolpath/strategy/pocket.rs -> toolpath, src/model.rs -> model, src/lib.rs -> lib).
  * Comments (// and /* */) and string/char literals are stripped first; `#[cfg(test)] mod x { ... }` blocks are removed
    (brace-matched) for the PRODUCTION graph, kept for the ALL graph.
  * An edge A -> B is recorded for every `crate::B` path token (covers `use crate::B::..`, `use crate::{B, C::..}` groups,
    and inline `crate::B::f()`), plus `super::B` in files directly under src/ (super == crate root there).
    Intra-module edges (A == B) are dropped.
  * SCCs by Tarjan. One example edge (file:line) is kept per edge.
  * GUI: counts `putiacnc_core::X` tokens (and `use putiacnc_core::{X, ..}` groups) per top-level core module X, in
    gui/src/**/*.rs, production code only (cfg(test) mod blocks removed).
Usage: python3 -I scripts/modgraph.py <repo root> [edges.json]
"""
import os, re, sys, glob, collections

root = sys.argv[1]
GROUP_DELIMITERS = re.compile(r"[{},;]")

def strip(text):
    out = []; i = 0; n = len(text)
    while i < n:
        c = text[i]
        if text.startswith("//", i):
            j = text.find("\n", i); j = n if j < 0 else j
            i = j; continue
        if text.startswith("/*", i):
            depth = 1; j = i + 2
            while j < n and depth:
                if text.startswith("/*", j): depth += 1; j += 2
                elif text.startswith("*/", j): depth -= 1; j += 2
                else: j += 1
            out.append("\n" * text.count("\n", i, j)); i = j; continue
        m = re.match(r'r(#*)"', text[i:i+10])
        if m and (i == 0 or not (text[i-1].isalnum() or text[i-1] == '_')):
            hashes = m.group(1); end = '"' + hashes
            j = text.find(end, i + len(m.group(0))); j = n if j < 0 else j + len(end)
            out.append('""' + "\n" * text.count("\n", i, j)); i = j; continue
        if c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == '\\' else 1
            out.append('""' + "\n" * text.count("\n", i, j)); i = j + 1; continue
        if c == "'":
            m = re.match(r"'(\\.|[^'\\])'", text[i:i+6]) or re.match(r"'\\u\{[0-9a-fA-F]+\}'", text[i:i+12])
            if m: out.append("' '"); i += len(m.group(0)); continue
        out.append(c); i += 1
    return "".join(out)

def drop_tests(text):
    # remove `#[cfg(test)]` followed by `mod name {` ... matching `}` (keeps line count)
    res = text
    while True:
        m = re.search(r"#\[cfg\(test\)\]\s*(pub(\([^)]*\))?\s+)?mod\s+\w+\s*\{", res)
        if not m: break
        j = m.end(); depth = 1
        while j < len(res) and depth:
            if res[j] == '{': depth += 1
            elif res[j] == '}': depth -= 1
            j += 1
        res = res[:m.start()] + "\n" * res.count("\n", m.start(), j) + res[j:]
    return res

def top(rel):
    parts = rel.split("/")
    if len(parts) == 1: return parts[0][:-3]
    return parts[0]

def group_names(text, start):
    """Yield the first component of each entry, skipping nested subpaths."""
    depth = 0
    entry = start
    for token in GROUP_DELIMITERS.finditer(text, start):
        ch = token.group()
        if ch == ";":
            break
        if depth == 0 and ch in ",}":
            end = token.start()
            name = re.match(r"\s*(\w+)", text[entry:end])
            if name and name.group(1) != "self":
                yield name.group(1)
            if ch == "}":
                break
            entry = end + 1
        elif ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1

def path_refs(text, prefix):
    """Yield (module, line) for qualified paths and top-level use entries."""
    for m in re.finditer(rf"\b{re.escape(prefix)}\s*::\s*(\{{|\w+)", text):
        line = text.count("\n", 0, m.start()) + 1
        if m.group(1) == "{":
            for name in group_names(text, m.end()):
                yield name, line
        else:
            yield m.group(1), line

def crate_refs(text, under_root):
    yield from path_refs(text, "crate")
    if under_root:
        yield from path_refs(text, "super")

files = [f for f in glob.glob(os.path.join(root, "src/**/*.rs"), recursive=True) if "/src/bin/" not in f]
mods = sorted({top(os.path.relpath(f, os.path.join(root, "src"))) for f in files})
modset = set(mods)

def graph(prod):
    edges = collections.defaultdict(dict)  # a -> b -> (file, line, count)
    for f in sorted(files):
        rel = os.path.relpath(f, os.path.join(root, "src"))
        a = top(rel)
        t = strip(open(f, encoding="utf-8").read())
        if prod: t = drop_tests(t)
        for b, line in crate_refs(t, "/" not in rel):
            if b not in modset or b == a: continue
            if b == "lib": continue
            e = edges[a].get(b)
            edges[a][b] = (e[0], e[1], e[2] + 1) if e else ("src/" + rel, line, 1)
    return edges

def tarjan(edges):
    index = {}; low = {}; st = []; on = set(); out = []; c = [0]
    sys.setrecursionlimit(10000)
    def sc(v):
        index[v] = low[v] = c[0]; c[0] += 1; st.append(v); on.add(v)
        for w in edges.get(v, {}):
            if w not in index: sc(w); low[v] = min(low[v], low[w])
            elif w in on: low[v] = min(low[v], index[w])
        if low[v] == index[v]:
            comp = []
            while True:
                w = st.pop(); on.discard(w); comp.append(w)
                if w == v: break
            out.append(sorted(comp))
    for v in mods:
        if v not in index: sc(v)
    return [c for c in out if len(c) > 1]

def short_cycle(edges, comp, a, b):
    """shortest path b -> a inside comp (BFS) to close a->b."""
    from collections import deque
    prev = {b: None}; q = deque([b])
    while q:
        v = q.popleft()
        if v == a: break
        for w in edges.get(v, {}):
            if w in comp and w not in prev: prev[w] = v; q.append(w)
    if a not in prev: return None
    path = [a]
    while path[-1] != b: path.append(prev[path[-1]])
    return [a] + list(reversed(path))[:-1] if False else list(reversed(path))

for label, prod in (("PRODUCTION (cfg(test) mods removed)", True), ("ALL (tests included)", False)):
    E = graph(prod)
    nedges = sum(len(v) for v in E.values())
    print(f"## {label}: {len(mods)} modules, {nedges} edges")
    sccs = tarjan(E)
    for comp in sorted(sccs, key=len, reverse=True):
        print(f"SCC size {len(comp)}: {' '.join(comp)}")
    # 2-cycles
    two = sorted({tuple(sorted((a, b))) for a in E for b in E[a] if a in E.get(b, {})})
    print(f"mutual (2-cycles): {len(two)}")
    for a, b in two:
        ea, eb = E[a][b], E[b][a]
        print(f"  {a} <-> {b}: {a}->{b} {ea[0]}:{ea[1]} (x{ea[2]}); {b}->{a} {eb[0]}:{eb[1]} (x{eb[2]})")
    fanin = collections.Counter()
    for a in E:
        for b in E[a]: fanin[b] += 1
    fanout = {a: len(E[a]) for a in E}
    print("fan-in top 20 (distinct importing modules):", ", ".join(f"{m}={n}" for m, n in fanin.most_common(20)))
    print("fan-out top 12:", ", ".join(f"{m}={n}" for m, n in sorted(fanout.items(), key=lambda x: -x[1])[:12]))
    if prod:
        importers = sorted(a for a in E if "model" in E[a])
        print(f"modules importing model: {len(importers)} of {len(mods)}")
        pd = []
        for f in files:
            t = drop_tests(strip(open(f, encoding='utf-8').read()))
            if re.search(r"\bProjectData\b", t): pd.append(os.path.relpath(f, root))
        pdm = sorted({top(os.path.relpath(os.path.join(root, p), os.path.join(root, 'src'))) for p in pd})
        print(f"files naming ProjectData: {len(pd)}; modules: {len(pdm)}: {' '.join(pdm)}")
        print("EDGES:")
        for a in sorted(E):
            print(f"  {a} -> " + ", ".join(f"{b}" for b in sorted(E[a])))
        json_out = {a: {b: list(v) for b, v in E[a].items()} for a in E}
        import json
        if len(sys.argv) > 2:  # optional: write every edge with its example file:line as JSON
            json.dump(json_out, open(sys.argv[2], "w"), indent=1)

# GUI
gfiles = glob.glob(os.path.join(root, "gui/src/**/*.rs"), recursive=True)
gc = collections.Counter(); gf = collections.defaultdict(set)
for f in gfiles:
    t = drop_tests(strip(open(f, encoding="utf-8").read()))
    for nm, _ in path_refs(t, "putiacnc_core"):
        gc[nm] += 1; gf[nm].add(os.path.relpath(f, root))
print("## GUI -> core (production): module, token count, files")
for nm, n in gc.most_common():
    print(f"  {nm}\t{n}\t{len(gf[nm])}")
