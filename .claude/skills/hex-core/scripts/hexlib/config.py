"""config: resolve and check the `hex.md > Preferences` config block.

Source of truth: hex/hex-core/references/config.md (Carrier and placement,
Key vocabulary v1-v6, Dotted keys C-222, Perspectives C-205 and the glob
semantics C-217, Merge rules 1-10, Workflows: node schema C-208, Count
grammar C-221, the seven checks C-209). Departure by ADR 0022 decision 9:
`limits.max-workers` defaults to `auto` and is no longer clamped to 8; it
accepts `auto` or an int >= 1.

The YAML reader (`parse_yaml`) is a minimal tolerant reader for exactly the
shipped vocabulary: block mappings by indentation, `# comments`, block lists
(`- scalar`, `- key: value` list items holding a mapping), flow lists
`[a, b]` and the empty flow map `{}`, plain, single- and double-quoted
scalars, ints, `~`/`null`. Anything else (anchors, tags, block scalars,
non-empty flow maps, multi-line scalars, tabs for indent, a list item where
a key belongs) raises YamlError(line, message) -> merge rule 10: the whole
block is skipped. `on`/`off`/`true` stay strings. Each parsed key remembers
its 1-based line in hex.md.

Functions
    block(memory_text) -> {"present": bool, "text": str or None, "line": first line of the
                           block body in hex.md, "reason": None|"no-section"|"no-block"}
        The first fenced ```yaml block that is the first content under ## Preferences
        (blank lines may precede it). A yaml block later in the section is not the carrier;
        an unterminated fence is "no-block".
    parse_yaml(text, line_offset=0) -> (data, lines, dups)
        data: nested dicts/lists/scalars with the keys as written. lines: {tuple of keys as
        written (list items by index): 1-based line + line_offset}. dups: [(key tuple, line)]
        for a key written twice in one mapping (the later wins). Raises YamlError.
    resolve(root) -> {
        "ok": true, "command": "config resolve", "memory": rel path or None,
        "block": "absent"|"present"|"unparseable",
        "vocabulary": {"written": int or None (from `# hex config, vocabulary vN`), "reader": 6},
        "values": {dotted key: {"value": ..., "source": "default"|"block"|"clamped"|"legacy",
                                "line": int or None, "note": str or None}},
        "warnings": [{"key", "line", "message", "check", "level": "error"|"warning"}],
        "announcements": [str]                       # tier shift (v<=3), model rename (v<=4), clamps
      }
      message: the Error:/Fix: texts of config.md. `check` is the id `config check` reports.
      Keys and defaults (every key always present in "values"):
        models.light/standard/standard-high/deep      None (shipped class prose)
        models.overrides                               {}   (role[:focus] -> class)
        adversary                                      None (the adversary contract's per-tier default)
        finder                                         None (no finder, the panel runs); else
                                                       {"skill", "high", "xhigh"} (v6)
        limits.max-workers                             "auto" (ADR 0022); int >= 1 or "auto"
        limits.loop-rounds                             2 (loop.md cap: 2 fix rounds); ceiling 2
        limits.artifact-loop-rounds                    1; no ceiling
        limits.adversary-timeout                       5; floor 1, ceiling 5
        perspectives.always                            []   (rule objects: role, when, skills, phase, line)
        perspectives.never                             []   (refused entries are dropped)
        perspectives.security-sensitive-paths          None ("none" is the only legal value)
        research-axes                                  []
        tiers                                          {}   (skill -> tier -> {inherits, counts, overlays};
                                                             counts keyed "<Phase>.<role[:focus]>")
        workflows                                      {}   (skill -> tier -> path)
      Rules applied: dotted-key normalization before merge (C-222; duplicate leaf: later
      wins + the Error text; scalar vs map: map kept); rule 8 unknown key with a
      did-you-mean from difflib and the reader's v5 key list; rule 9 malformed value
      (wrong type, below a floor, unparseable glob, unknown role/skill/tier/phase, a
      workflows path naming no readable file): ignore that key, keep the default, warn; a
      well-formed value above a ceiling clamps (source "clamped"); rule 10 unparseable
      block -> block "unparseable", defaults, one announcement. Legacy: written v<=3
      shifts every tier segment of tiers.* / workflows.* one step up (low->medium,
      medium->high, high->xhigh; `inherits` values are not shifted); written v<=4 reads
      models.fast-balanced as models.standard and models.deep-reasoning as models.deep;
      `review` and `limits.heavy` are unknown keys. `finder` (v6) is a map of three string leaves:
      `skill` (a name, validated like an adversary name), `high` and `xhigh` (argument strings of
      letters, digits, space and - _ . =, at most 200 characters, no control character). Any
      malformed leaf, a non-map `finder`, a `skill` without both argument leaves, or an argument
      leaf without `skill` degrades the whole key to unset and warns (rule 9). A block written
      at v5 or lower reads under the v6 reader with no announcement: `finder` is only added.
      Never writes hex.md.
    check(root) -> {"ok", "command": "config check", "errors": [...], "warnings": [...], "counts"}
      Items use kb's shape {check, path, line, message} (+ "key" for config items). Ids:
        config-yaml        unparseable block (rule 10)
        config-key         unknown key (rule 8), duplicate leaf (C-222)
        config-value       malformed value (rule 9), incl. an unparseable glob (C-217), a
                           scalar-vs-map conflict, a missing workflow file; a clamp is a warning
        config-never-spec  `never` lists reviewer:spec (rule 4: refused)
        config-security    `never` lists reviewer:security without
                           `security-sensitive-paths: none` (rule 5, static half; error).
                           With the attestation it is a warning (honoured).
        config-role        a role in always/never/overrides/counts that is neither in
                           hex-core/references/workers.md's role index nor a
                           .agents/workers/<role>.md file
        workflow-1..workflow-7  the seven C-209 checks on every workflows.* file, in order:
                           unique Phase ids; Depends on targets exist; no cycle (full path);
                           Roles resolve; Count is an int >= 1 or `—` (a range is a
                           warning, read as its lower bound; `—` needs Roles `—`); the
                           required phase set (intersection, over the skill's shipped
                           tier files found beside hex-core (../<skill>/tier-*.md), of their
                           `## Phase N:` identifiers, skipped phases left out) each present
                           as a row and a non-empty `## Phase: <id>` section (Stage 1 and
                           Review also need a `reviewer` role unless Roles is `—`),
                           forbidden phases absent (hex-architect: Decompose), the stamp
                           `Forked from <file> @ hex <version>` present; no Gate cell asks the
                           user (a `?` or "ask"/"approve"/"confirm" -> error).
                           The security-reviewer and fold-safety invariants of check 6 are
                           judgment about prose and are not checked here.
                           A missing or unreadable workflow file is config-value.
      Exit 1 when errors is non-empty. Shipped files are read only, never written.

    classes(values) -> {class: {"model": str or None, "effort": str, "source": "block"|"example"|"none",
                                "line": int or None}}   also in resolve()'s result as "classes"
      model: models.<class> from the block, else the class-to-model example of
      hex-core/references/models.md (`light` -> Haiku ...; read, never copied here), lowercased,
      else None. effort: the example's `effort:` for that class, else EFFORT (light low,
      standard medium, standard-high and deep high), so every spawn can set one.

CLI
    hex.py config resolve [--json]      exit 0 (degrades, never fails)
    hex.py config resolve --announce [--plan PLAN] [--json]
                                        the announce block, rendered by brief.announce (exit 0;
                                        exit 1 only when --plan names an unreadable plan graph)
    hex.py config check [--json]        exit 1 on any error
"""

import difflib
import json
import re
from pathlib import Path

CORE_DIR = Path(__file__).resolve().parents[2]   # .../hex-core
HEX_DIR = Path(__file__).resolve().parents[3]    # the directory holding the sibling skills
MEMORY = ".agents/memory/hex.md"
READER_VERSION = 6
TOP_KEYS = ("models", "adversary", "finder", "limits", "perspectives", "research-axes", "tiers", "workflows")
TIERS = ("low", "medium", "high", "xhigh", "max")
SKILLS = ("hex-plan", "hex-review", "hex-architect")
CLASSES = ("light", "standard", "standard-high", "deep")
SCHEMA = {
    "models": ("light", "standard", "standard-high", "deep", "overrides"),
    "finder": ("skill", "high", "xhigh"),
    "limits": ("max-workers", "loop-rounds", "artifact-loop-rounds", "adversary-timeout"),
    "perspectives": ("always", "never", "security-sensitive-paths"),
}
LOOP_CAP = 2
TIMEOUT_CAP = 5
FALLBACK_ROLES = ("explorer", "architecture-explorer", "researcher", "builder", "tester", "reviewer",
                  "doc-reviewer", "architect", "simulator")
SHIFT = {"low": "medium", "medium": "high", "high": "xhigh"}
FORBIDDEN = {"hex-architect": ("decompose",)}
NONE_CELL = "\u2014"  # em dash


EFFORT = {"light": "low", "standard": "medium", "standard-high": "high", "deep": "high"}
_EXAMPLE_RE = re.compile(r"`(light|standard|standard-high|deep)`\s*\u2192\s*([A-Za-z](?:[\w.-]*\w)?)"
                         r"(?:\s+at\s+`effort:\s*(\w+)`)?")


def _model_example():
    """The "on a Claude harness, for example" mapping in models.md -> {class: (model, effort or None)}."""
    try:
        text = (CORE_DIR / "references" / "models.md").read_text(encoding="utf-8")
    except OSError:
        return {}
    return {c: (m.lower(), e) for c, m, e in _EXAMPLE_RE.findall(re.sub(r"\s+", " ", text))}


def classes(values):
    ex = _model_example()
    out = {}
    for c in CLASSES:
        v = values.get("models." + c, {})
        model, effort = ex.get(c, (None, None))
        src, line = ("example" if model else "none"), None
        if v.get("source") not in (None, "default") and v.get("value"):
            model, src, line = str(v["value"]), "block", v.get("line")
        out[c] = {"model": model, "effort": effort or EFFORT[c], "source": src, "line": line}
    return out


class YamlError(ValueError):
    def __init__(self, line, message):
        ValueError.__init__(self, "line %s: %s" % (line, message))
        self.line = line
        self.message = message


# --- block extraction ----------------------------------------------------------

_FENCE_RE = re.compile(r"^(`{3,}|~{3,})\s*([A-Za-z0-9_-]*)\s*$")
_FENCE_OPEN_RE = re.compile(r"^ {0,3}(`{3,}|~{3,})")


def block(memory_text):
    """The first fenced yaml block, if it is the first content under `## Preferences`."""
    lines = (memory_text or "").splitlines()
    start, fence = None, None
    for i, ln in enumerate(lines):
        if fence:
            if re.match(r"^ {0,3}" + re.escape(fence[0]) + "{%d,}\\s*$" % len(fence), ln):
                fence = None
        elif _FENCE_OPEN_RE.match(ln):
            fence = _FENCE_OPEN_RE.match(ln).group(1)
        elif re.match(r"^##\s+Preferences\s*$", ln):
            start = i + 1
            break
    if start is None:
        return {"present": False, "text": None, "line": None, "reason": "no-section"}
    j = start
    while j < len(lines) and not lines[j].strip():
        j += 1
    m = _FENCE_RE.match(lines[j]) if j < len(lines) else None
    if not m or m.group(2).lower() not in ("yaml", "yml"):
        return {"present": False, "text": None, "line": None, "reason": "no-block"}
    fence = m.group(1)
    body = []
    for k in range(j + 1, len(lines)):
        ln = lines[k]
        if re.match(r"^\s*" + re.escape(fence[0]) + "{%d,}\\s*$" % len(fence), ln):
            return {"present": True, "text": "\n".join(body), "line": j + 2, "reason": None}
        body.append(ln)
    return {"present": False, "text": None, "line": None, "reason": "no-block"}


# --- the tolerant YAML reader --------------------------------------------------

def _strip_comment(s):
    q = None
    i = 0
    while i < len(s):
        c = s[i]
        if q:
            if c == "\\" and q == '"':
                i += 1
            elif c == q and q == "'" and s[i + 1:i + 2] == "'":
                i += 1  # '' is an escaped quote
            elif c == q:
                q = None
        elif c in "'\"" and (i == 0 or s[i - 1] in " \t[,"):
            q = c
        elif c == "#" and (i == 0 or s[i - 1] in " \t"):
            return s[:i].rstrip()
        i += 1
    return s.rstrip()


def _split_key(c):
    """`key: rest` -> (key, rest); None when `c` is not a mapping entry."""
    if not c or c[0] in "[{":
        return None
    q, skip = None, False
    for i, ch in enumerate(c):
        if skip:
            skip = False
        elif q:
            if ch == "'" and q == "'" and c[i + 1:i + 2] == "'":
                skip = True
            elif ch == q:
                q = None
        elif ch in "'\"" and i == 0:
            q = ch
        elif ch == ":" and (i + 1 == len(c) or c[i + 1] == " "):
            return c[:i].strip(), c[i + 1:].strip()
    return None


def _flow_items(inner, ln):
    items, cur, q, skip = [], [], None, False
    for n, c in enumerate(inner):
        if skip:
            skip = False
            cur.append(c)
        elif q:
            cur.append(c)
            if c == "'" and q == "'" and inner[n + 1:n + 2] == "'":
                skip = True
            elif c == q:
                q = None
        elif c in "'\"" and not "".join(cur).strip():
            q = c
            cur.append(c)
        elif c == ",":
            items.append("".join(cur).strip())
            cur = []
        elif c in "[]{}":
            raise YamlError(ln, "nested flow collections are not supported")
        else:
            cur.append(c)
    last = "".join(cur).strip()
    if last:
        items.append(last)
    if any(not x for x in items):
        raise YamlError(ln, "empty item in a flow list")
    return items


def _scalar(s, ln):
    if s[0] == '"':
        try:
            val, end = json.JSONDecoder().raw_decode(s)
        except ValueError:
            raise YamlError(ln, "bad double-quoted scalar")
        if end != len(s) or not isinstance(val, str):
            raise YamlError(ln, "bad double-quoted scalar")
        return val
    if s[0] == "'":
        if len(s) < 2 or s[-1] != "'" or "'" in s[1:-1].replace("''", ""):
            raise YamlError(ln, "bad single-quoted scalar")
        return s[1:-1].replace("''", "'")
    if s[0] == "[":
        if s[-1] != "]":
            raise YamlError(ln, "unterminated flow list")
        return [_scalar(x, ln) for x in _flow_items(s[1:-1], ln)]
    if s[0] == "{":
        if s.replace(" ", "") == "{}":
            return {}
        raise YamlError(ln, "flow maps are not supported")
    if s[0] in "&*!|>%@`":
        raise YamlError(ln, "unsupported YAML construct '%s'" % s[0])
    if re.match(r"^[+-]?\d+$", s):
        return int(s)
    if s in ("~", "null"):
        return None
    return s


def _is_dash(content):
    return content == "-" or content.startswith("- ")


class _Reader:
    def __init__(self, toks):
        self.t = toks
        self.i = 0
        self.lines = {}
        self.dups = []

    def peek(self):
        return self.t[self.i] if self.i < len(self.t) else None

    def value(self, indent, path):
        return self.lst(indent, path) if _is_dash(self.peek()[1]) else self.mapping(indent, path)

    def mapping(self, indent, path):
        out = {}
        while True:
            tok = self.peek()
            if tok is None or tok[0] < indent:
                break
            ind, content, ln = tok
            if ind > indent:
                raise YamlError(ln, "unexpected indentation")
            if _is_dash(content):
                raise YamlError(ln, "list item where a key was expected")
            kv = _split_key(content)
            if kv is None:
                raise YamlError(ln, "expected 'key: value'")
            key, rest = kv
            if key[:1] in "'\"" and len(key) > 1 and key[-1] == key[0]:
                key = key[1:-1]
            if not key:
                raise YamlError(ln, "empty key")
            self.i += 1
            kp = path + (key,)
            self.lines[kp] = ln
            if rest == "":
                nxt = self.peek()
                if nxt and nxt[0] > indent:
                    val = self.value(nxt[0], kp)
                elif nxt and nxt[0] == indent and _is_dash(nxt[1]):
                    val = self.lst(indent, kp)
                else:
                    val = None
            else:
                val = _scalar(rest, ln)
                nxt = self.peek()
                if nxt and nxt[0] > indent:
                    raise YamlError(nxt[2], "multi-line values are not supported")
            if key in out and isinstance(out[key], dict) and isinstance(val, dict):
                self.merge(out[key], val, kp)  # a key written twice merges per leaf (C-222)
            else:
                if key in out:
                    self.dups.append((kp, ln))
                out[key] = val
        return out

    def merge(self, a, b, path):
        for k, v in b.items():
            if k in a and isinstance(a[k], dict) and isinstance(v, dict):
                self.merge(a[k], v, path + (k,))
            else:
                if k in a:
                    self.dups.append((path + (k,), self.lines.get(path + (k,), 0)))
                a[k] = v

    def lst(self, indent, path):
        out = []
        while True:
            tok = self.peek()
            if tok is None or tok[0] < indent:
                break
            ind, content, ln = tok
            if ind > indent:
                raise YamlError(ln, "unexpected indentation")
            if not _is_dash(content):
                break
            after = content[1:].lstrip()
            off = len(content) - len(after)
            ip = path + (len(out),)
            self.lines[ip] = ln
            if after == "":
                self.i += 1
                nxt = self.peek()
                val = self.value(nxt[0], ip) if nxt and nxt[0] > indent else None
            elif _split_key(after) is not None:
                self.t[self.i] = (indent + off, after, ln)
                val = self.mapping(indent + off, ip)
            else:
                self.i += 1
                val = _scalar(after, ln)
                nxt = self.peek()
                if nxt and nxt[0] > indent:
                    raise YamlError(nxt[2], "multi-line values are not supported")
            out.append(val)
        return out


def parse_yaml(text, line_offset=0):
    toks = []
    for n, raw in enumerate(text.splitlines(), 1):
        ln = n + line_offset
        body = raw.lstrip(" ")
        if body.startswith("\t"):
            raise YamlError(ln, "tabs are not allowed for indentation")
        body = _strip_comment(body)
        if body:
            toks.append((len(raw) - len(raw.lstrip(" ")), body, ln))
    if not toks:
        return {}, {}, []
    rd = _Reader(toks)
    if _is_dash(toks[0][1]):
        raise YamlError(toks[0][2], "the block must be a mapping")
    data = rd.mapping(toks[0][0], ())
    if rd.peek() is not None:
        raise YamlError(rd.peek()[2], "unexpected indentation")
    return data, rd.lines, rd.dups


# --- shipped files -------------------------------------------------------------

def _role_index():
    try:
        text = (CORE_DIR / "references" / "workers.md").read_text(encoding="utf-8")
    except OSError:
        return set(FALLBACK_ROLES)
    roles, on = set(), False
    for ln in text.splitlines():
        if ln.startswith("## "):
            on = ln.strip() == "## Role index"
            continue
        m = on and re.match(r"^\|\s*`([A-Za-z0-9_-]+)`\s*\|", ln)
        if m:
            roles.add(m.group(1))
    return roles or set(FALLBACK_ROLES)


def _norm_id(s):
    return " ".join(s.split()).lower()


def _phase_ids(skill, tier):
    """[(identifier, skipped)] of a shipped tier file in file order; None when the file is absent."""
    try:
        text = (HEX_DIR / skill / ("tier-%s.md" % tier)).read_text(encoding="utf-8")
    except OSError:
        return None
    out = []
    for ln in text.splitlines():
        m = re.match(r"^##\s+Phase\s+\d+:\s*(.*)$", ln)
        if m:
            rest = m.group(1)
            ident = re.split(r"\(| \u2014 ", rest, maxsplit=1)[0].strip()
            out.append((ident, bool(re.search(r"\bskip", rest[len(ident):], re.I))))
    return out


def _required_phases(skill):
    """Intersection over the skill's tier files of their non-skipped identifiers -> {norm: ident}."""
    sets = []
    for t in TIERS:
        ids = _phase_ids(skill, t)
        if ids is not None:
            sets.append({_norm_id(i): i for i, skipped in ids if not skipped})
    if not sets:
        return None
    common = set(sets[0])
    for s in sets[1:]:
        common &= set(s)
    return {k: sets[0][k] for k in common}


def _glob_problem(g):
    if not g.strip():
        return "is empty"
    if g.startswith("/"):
        return "is absolute"
    if g.startswith("./"):
        return "starts with './'"
    if g.startswith("!"):
        return "negates with '!'"
    if any(seg == ".." for seg in g.split("/")):
        return "has a '..' segment"
    if g.count("[") != g.count("]"):
        return "has an unterminated character class"
    if g.count("{") != g.count("}"):
        return "has an unterminated alternation"
    return None


# --- the resolver --------------------------------------------------------------

class _Leaf:
    def __init__(self, value, line, raw):
        self.value, self.line, self.raw = value, line, raw


class _Map(dict):
    line = None


def _dot(path):
    return ".".join(str(p) for p in path)


def _first_leaf(node, path):
    if isinstance(node, _Leaf):
        return path, node.line
    for k, v in node.items():
        return _first_leaf(v, path + (k,))
    return path, node.line


class _Ctx:
    def __init__(self, root, written):
        self.root = Path(root)
        self.written = written
        self.values = {}
        self.warnings = []
        self.announcements = []
        self.forks = {}  # (skill, tier) -> (workflow path, [phase ids]) for each valid fork
        self.lines = {}
        self._roles = None
        for k in ("models.light", "models.standard", "models.standard-high", "models.deep", "adversary",
                  "finder", "perspectives.security-sensitive-paths"):
            self.values[k] = self._v(None)
        self.values["models.overrides"] = self._v({})
        self.values["limits.max-workers"] = self._v("auto")
        self.values["limits.loop-rounds"] = self._v(LOOP_CAP)
        self.values["limits.artifact-loop-rounds"] = self._v(1)
        self.values["limits.adversary-timeout"] = self._v(TIMEOUT_CAP)
        for k in ("perspectives.always", "perspectives.never", "research-axes"):
            self.values[k] = self._v([])
        self.values["tiers"] = self._v({})
        self.values["workflows"] = self._v({})

    @staticmethod
    def _v(value, source="default", line=None, note=None):
        return {"value": value, "source": source, "line": line, "note": note}

    def set(self, key, value, line, source="block", note=None):
        self.values[key] = self._v(value, source, line, note)

    def warn(self, check, key, line, message, level="error"):
        self.warnings.append({"key": key, "line": line, "message": message, "check": check, "level": level})

    def bad(self, key, line, what, fix, check="config-value"):
        self.warn(check, key, line, "Error: %s. Fix: %s" % (what, fix))

    def role_ok(self, spec):
        base = spec.split(":", 1)[0]
        if self._roles is None:
            self._roles = _role_index()
        if base in self._roles:
            return True
        return bool(re.match(r"^[A-Za-z0-9_-]+$", base)) and (self.root / ".agents" / "workers" / (base + ".md")).is_file()

    def unknown(self, path, node, valid, where):
        leaf, line = _first_leaf(node, path)
        tail = leaf[len(path):]
        near = difflib.get_close_matches(path[-1], valid, n=1, cutoff=0.6)
        if near:
            fix = "did you mean '%s'?" % _dot(path[:-1] + (near[0],) + tail)
        else:
            fix = "remove it."
        self.bad(_dot(leaf), line, "unknown key '%s'" % _dot(leaf),
                 "%s Valid %s keys: %s." % (fix, where, ", ".join(valid)), check="config-key")


def _insert(ctx, tree, segs, value, line, raw):
    node = tree
    for i, seg in enumerate(segs[:-1]):
        child = node.get(seg)
        if isinstance(child, _Leaf):
            ctx.bad(_dot(segs[:i + 1]), child.line, "key '%s' is declared as both a scalar and a map" % _dot(segs[:i + 1]),
                    "keep one shape; the map (line %s) was kept and the scalar dropped." % line)
            child = None
        if child is None:
            child = _Map()
            child.line = line
            node[seg] = child
        node = child
    last = segs[-1]
    cur = node.get(last)
    if isinstance(cur, _Map):
        ctx.bad(_dot(segs), line, "key '%s' is declared as both a scalar and a map" % _dot(segs),
                "keep one shape; the map was kept and the scalar (line %s) dropped." % line)
        return
    if isinstance(cur, _Leaf) and cur.value != value:
        how = "both nested and flat" if cur.raw != raw else "twice"
        ctx.warn("config-key", _dot(segs), line,
                 "Error: duplicate key '%s' declared as %s. Fix: keep one spelling; the later one (line %s) was used."
                 % (_dot(segs), how, line))
    node[last] = _Leaf(value, line, raw)


def _build(ctx, data, lines, dups):
    for kp, ln in dups:
        ctx.warn("config-key", _dot(kp), ln, "Error: duplicate key '%s' declared twice. Fix: keep one; the later one "
                 "(line %s) was used." % (_dot(kp), ln))
    legacy_tiers, legacy_models = [False], {}
    decls, conts = [], []

    def fix(segs):
        segs = list(segs)
        if ctx.written is not None and ctx.written <= 3 and segs[0] in ("tiers", "workflows") and len(segs) > 2 \
                and segs[2] in SHIFT:
            segs[2] = SHIFT[segs[2]]
            legacy_tiers[0] = True
        if ctx.written is not None and ctx.written <= 4 and len(segs) == 2 and segs[0] == "models":
            new = {"fast-balanced": "standard", "deep-reasoning": "deep"}.get(segs[1])
            if new:
                legacy_models[("models", new)] = segs[1]
                segs[1] = new
        return tuple(segs)

    # a nested key's own segments are prefixed by its parents' segments
    def walk_full(d, raw, prefix):
        for k, v in d.items():
            rp = raw + (k,)
            segs = prefix + tuple(k.split("."))
            if isinstance(v, dict) and v:
                conts.append((segs, lines.get(rp, 0)))
                walk_full(v, rp, segs)
            else:
                decls.append((lines.get(rp, 0), len(decls), rp, segs, v))

    walk_full(data, (), ())
    tree = _Map()
    for ln, _, rp, segs, v in sorted(decls, key=lambda d: (d[0], d[1])):
        _insert(ctx, tree, fix(segs), v, ln, rp)
    for segs, ln in conts:  # a map's line is its own key's, not its first child's
        node = tree
        for seg in fix(segs):
            node = node.get(seg) if isinstance(node, _Map) else None
        if isinstance(node, _Map):
            node.line = ln
    if legacy_tiers[0]:
        ctx.announcements.append(
            "hex.md config is vocabulary v%d: every tier segment of tiers.* and workflows.* is read one step up "
            "(low -> medium, medium -> high, high -> xhigh); the block is not rewritten." % ctx.written)
    return tree, legacy_models


def _scalar_leaf(ctx, key, node):
    """The leaf, or None after warning when a map sits where a scalar belongs."""
    if isinstance(node, _Leaf):
        return node
    ln = _first_leaf(node, ())[1]
    ctx.bad(key, ln, "key '%s' is a map, not a value" % key, "write a single value; the default stands.")
    return None


def _str_list(ctx, key, leaf, what):
    v = leaf.value
    if isinstance(v, list) and all(isinstance(x, (str, int)) and not isinstance(x, bool) for x in v):
        return [str(x) for x in v]
    ctx.bad(key, leaf.line, "%s must be a list of strings" % key, "write %s; the default stands." % what)
    return None


def _do_limits(ctx, node):
    if not isinstance(node, _Map):
        ctx.bad("limits", node.line, "'limits' must be a map", "nest its keys under it; defaults stand.")
        return
    for name in SCHEMA["limits"]:
        n = node.get(name)
        if n is None:
            continue
        key = "limits." + name
        leaf = _scalar_leaf(ctx, key, n)
        if leaf is None:
            continue
        v = leaf.value
        isint = isinstance(v, int) and not isinstance(v, bool)
        if name == "max-workers":
            if v == "auto" or (isint and v >= 1):
                ctx.set(key, v, leaf.line)
            else:
                ctx.bad(key, leaf.line, "%s '%s' is neither 'auto' nor an integer >= 1" % (key, v),
                        "write 'auto' or a whole number from 1 up; the default 'auto' stands.")
            continue
        ceiling = {"loop-rounds": LOOP_CAP, "adversary-timeout": TIMEOUT_CAP}.get(name)
        if not isint or v < 1:
            ctx.bad(key, leaf.line, "%s '%s' is not an integer >= 1" % (key, v),
                    "write a whole number from 1 up; the default (%s) stands." % ctx.values[key]["value"])
        elif ceiling is not None and v > ceiling:
            ctx.set(key, ceiling, leaf.line, "clamped", "ceiling %d; %d written" % (ceiling, v))
            ctx.announcements.append("%s %d (clamped from %d \u00b7 hex.md preference)"
                                     % (name.replace("-", " "), ceiling, v))
            ctx.warn("config-value", key, leaf.line, "%s: %d is above the ceiling and was clamped to %d." %
                     (key, v, ceiling), "warning")
        else:
            ctx.set(key, v, leaf.line)


def _do_models(ctx, node, legacy):
    if not isinstance(node, _Map):
        ctx.bad("models", node.line, "'models' must be a map", "nest its keys under it; defaults stand.")
        return
    renamed = []
    for name in SCHEMA["models"][:4]:
        n = node.get(name)
        if n is None:
            continue
        key = "models." + name
        leaf = _scalar_leaf(ctx, key, n)
        if leaf is None:
            continue
        if isinstance(leaf.value, str) and leaf.value.strip():
            old = legacy.get(("models", name))
            if old:
                ctx.set(key, leaf.value, leaf.line, "legacy", "read from models.%s (vocabulary v%d)" % (old, ctx.written))
                renamed.append("models.%s as models.%s" % (old, name))
            else:
                ctx.set(key, leaf.value, leaf.line)
        elif leaf.value is not None:
            ctx.bad(key, leaf.line, "%s must be a model name string" % key, "write the literal model name; unset stands.")
    if renamed:
        ctx.announcements.append("%s read (vocabulary v%d); the block is not rewritten."
                                 % (" and ".join(renamed), ctx.written))
    ov = node.get("overrides")
    if ov is None:
        return
    if isinstance(ov, _Leaf):
        if ov.value == {}:
            ctx.set("models.overrides", {}, ov.line)
        elif ov.value is not None:
            ctx.bad("models.overrides", ov.line, "models.overrides must be a map of role to class",
                    "write `role: class` pairs; the default {} stands.")
        return
    kept = {}
    for role, n in ov.items():
        key = "models.overrides." + role
        leaf = _scalar_leaf(ctx, key, n)
        if leaf is None:
            continue
        if not ctx.role_ok(role):
            ctx.bad(key, leaf.line, "unknown role '%s' in models.overrides" % role,
                    "use a role from workers.md's role index or add .agents/workers/%s.md." % role, "config-role")
        elif leaf.value not in CLASSES:
            ctx.bad(key, leaf.line, "'%s' is not a model class" % leaf.value,
                    "use one of %s; this override was ignored." % ", ".join(CLASSES))
        else:
            kept[role] = leaf.value
    if kept:
        ctx.set("models.overrides", kept, ov.line)


def _do_adversary(ctx, node):
    leaf = _scalar_leaf(ctx, "adversary", node)
    if leaf is None:
        return
    v = leaf.value
    if isinstance(v, str) and v.strip():
        ctx.set("adversary", v, leaf.line)
    elif isinstance(v, list) and v and all(isinstance(x, str) and x.strip() for x in v):
        ctx.set("adversary", v, leaf.line)
    elif v is not None:
        ctx.bad("adversary", leaf.line, "adversary must be a skill name, a list of skill names, or 'none'",
                "write one of those; the per-tier default stands.")


_FINDER_ARG_RE = re.compile(r"[A-Za-z0-9 _.=-]*")
FINDER_ARG_MAX = 200


def _do_finder(ctx, node):
    if not isinstance(node, _Map):
        ctx.bad("finder", node.line, "finder must be a map of skill, high and xhigh",
                "write `skill`, `high` and `xhigh` under it; no finder is used.")
        return
    got, ok = {}, True
    for name in SCHEMA["finder"]:
        key = "finder." + name
        n = node.get(name)
        if n is None:
            continue
        leaf = _scalar_leaf(ctx, key, n)
        v = leaf.value if leaf is not None else None
        if leaf is None:
            ok = False
        elif not isinstance(v, str) or not (v.strip() if name == "skill" else
                                            len(v) <= FINDER_ARG_MAX and _FINDER_ARG_RE.fullmatch(v)):
            ok = False
            what = ("a skill name" if name == "skill" else
                    "an argument string of letters, digits, space and - _ . = (at most %d characters)" % FINDER_ARG_MAX)
            ctx.bad(key, leaf.line, "%s must be %s" % (key, what), "write one; no finder is used.")
        else:
            got[name] = v
    if not ok:
        return
    if not got:
        return  # `finder: {}`: unset
    missing = [n for n in SCHEMA["finder"] if n not in got]
    if missing:
        ctx.bad("finder", node.line or _first_leaf(node, ())[1], "finder is missing %s" % ", ".join(missing),
                "write all of skill, high and xhigh; no finder is used.")
        return
    ctx.set("finder", got, node.line or _first_leaf(node, ())[1])


def _skill_phase_idents(skills, forks=None):
    """Normalized identifiers over the skills' tiers; a valid fork in `forks` replaces its shipped tier."""
    idents, found = set(), False
    for sk in skills:
        for t in TIERS:
            fork = (forks or {}).get((sk, t))
            ids = [(i, False) for i in fork[1]] if fork else _phase_ids(sk, t)
            if ids is not None:
                found = True
                idents.update(_norm_id(i) for i, _ in ids)
    return idents if found else None


def _do_perspectives(ctx, node):
    if not isinstance(node, _Map):
        ctx.bad("perspectives", node.line, "'perspectives' must be a map", "nest its keys under it; defaults stand.")
        return
    sp = node.get("security-sensitive-paths")
    attested = False
    if sp is not None:
        leaf = _scalar_leaf(ctx, "perspectives.security-sensitive-paths", sp)
        if leaf is not None and leaf.value is not None:
            if leaf.value == "none":
                attested = True
                ctx.set("perspectives.security-sensitive-paths", "none", leaf.line)
            else:
                ctx.bad("perspectives.security-sensitive-paths", leaf.line,
                        "security-sensitive-paths '%s' is not the literal 'none'" % leaf.value,
                        "write 'none' to attest the project has no security-sensitive path, or drop the key.")
    al = node.get("always")
    if al is not None:
        _do_always(ctx, al)
    nv = node.get("never")
    if nv is not None:
        _do_never(ctx, nv, attested)


def _do_always(ctx, node):
    if not isinstance(node, _Leaf) or not isinstance(node.value, list):
        ctx.bad("perspectives.always", _first_leaf(node, ())[1] if isinstance(node, _Map) else node.line,
                "perspectives.always must be a list of rule objects", "write `- role: ...` items; the default [] stands.")
        return
    kept = []
    for idx, item in enumerate(node.value):
        key = "perspectives.always[%d]" % idx
        line = ctx.lines.get(node.raw + (idx,), node.line)
        if not isinstance(item, dict) or not isinstance(item.get("role"), str) or not item["role"].strip():
            ctx.bad(key, line, "%s needs a 'role'" % key, "write `- role: role[:focus]`; this rule was ignored.")
            continue
        extra = [k for k in item if k not in ("role", "when", "skills", "phase")]
        if extra:
            ctx.bad("%s.%s" % (key, extra[0]), line, "unknown key '%s.%s'" % (key, extra[0]),
                    "valid rule keys: role, when, skills, phase.", check="config-key")
        role, when, skills, phase = item["role"].strip(), item.get("when"), item.get("skills"), item.get("phase")
        if not ctx.role_ok(role):
            ctx.bad(key, line, "unknown role '%s' in %s" % (role, key),
                    "use a role from workers.md's role index or add .agents/workers/%s.md; this rule was ignored."
                    % role.split(":", 1)[0], "config-role")
            continue
        if when is not None:
            problem = _glob_problem(when) if isinstance(when, str) else "is not a string"
            if problem:
                ctx.bad(key + ".when", line, "glob %r in %s.when %s" % (when, key, problem),
                        "write a repository-relative glob (C-217); this rule was ignored.")
                continue
        if skills is not None and not (isinstance(skills, list) and skills and all(s in SKILLS for s in skills)):
            ctx.bad(key + ".skills", line, "%s.skills must be a list drawn from %s" % (key, ", ".join(SKILLS)),
                    "fix the list; this rule was ignored.")
            continue
        if phase is not None:
            scope = skills or SKILLS
            idents = _skill_phase_idents(scope, ctx.forks) if isinstance(phase, str) else None
            if isinstance(phase, str) and idents is not None and _norm_id(phase) not in idents:
                shipped = _skill_phase_idents(scope)
                files = sorted({f[0] for (sk, _), f in ctx.forks.items() if sk in scope})
                if files and shipped and _norm_id(phase) in shipped:
                    ctx.warn("config-value", key + ".phase", line,
                             "Error: phase '%s' in %s.phase was removed by workflow fork %s. Fix: drop the rule or "
                             "restore the phase in the fork; the rule was ignored." % (phase, key, ", ".join(files)),
                             "warning")
                    continue
            if not isinstance(phase, str) or (idents is not None and _norm_id(phase) not in idents):
                ctx.bad(key + ".phase", line, "unknown phase %r in %s.phase" % (phase, key),
                        "name a `## Phase N:` identifier of a shipped tier file; this rule was ignored.")
                continue
        kept.append({"role": role, "when": when, "skills": skills, "phase": phase, "line": line})
    ctx.set("perspectives.always", kept, node.line)


def _security_glob(ctx):
    """The `when:` glob of the first kept always rule that names reviewer:security, else None."""
    for r in ctx.values["perspectives.always"]["value"]:
        if r["role"] == "reviewer:security" and r["when"]:
            return r["when"]
    return None


def _do_never(ctx, node, attested):
    leaf = _scalar_leaf(ctx, "perspectives.never", node)
    items = leaf and _str_list(ctx, "perspectives.never", leaf, "`- role[:focus]` entries")
    if items is None:
        return
    kept = []
    for idx, role in enumerate(items):
        key = "perspectives.never[%d]" % idx
        line = ctx.lines.get(leaf.raw + (idx,), leaf.line)
        if role == "reviewer:spec":
            ctx.bad(key, line, "never [reviewer:spec] refused \u2014 the traceability check is a contract gate",
                    "drop the entry.", "config-never-spec")
        elif role == "reviewer:security" and not attested:
            ctx.bad(key, line, "never [reviewer:security] refused \u2014 no perspectives.security-sensitive-paths attestation",
                    "add 'security-sensitive-paths: none' to assert this project has no security-sensitive path, "
                    "or drop the never entry.", "config-security")
        elif role == "reviewer:security" and _security_glob(ctx):
            ctx.bad(key, line, "never [reviewer:security] refused \u2014 %s matched, contradicting "
                    "security-sensitive-paths: none" % _security_glob(ctx),
                    "narrow the always rule's when: glob, or drop the attestation and the never entry.",
                    "config-security")
        elif not ctx.role_ok(role):
            ctx.bad(key, line, "unknown role '%s' in %s" % (role, key),
                    "use a role from workers.md's role index; this entry was ignored.", "config-role")
        else:
            if role == "reviewer:security":
                ctx.warn("config-security", key, line, "never [reviewer:security] honoured under the "
                         "security-sensitive-paths: none attestation.", "warning")
            kept.append(role)
    ctx.set("perspectives.never", kept, leaf.line)


def _do_tiers(ctx, node):
    if not isinstance(node, _Map):
        ctx.bad("tiers", node.line, "'tiers' must be a map", "nest <skill>.<tier> under it; the default {} stands.")
        return
    out = {}
    for skill, sn in node.items():
        if skill not in SKILLS:
            ctx.bad("tiers." + skill, _first_leaf(sn, ())[1], "unknown skill '%s' in tiers" % skill,
                    "valid skills are %s." % ", ".join(SKILLS))
            continue
        if isinstance(sn, _Leaf) and sn.value in ({}, None):
            continue
        if not isinstance(sn, _Map):
            ctx.bad("tiers." + skill, sn.line, "tiers.%s must be a map of tiers" % skill, "nest the tier names under it.")
            continue
        for tier, tn in sn.items():
            tkey = "tiers.%s.%s" % (skill, tier)
            if tier not in TIERS:
                ctx.bad(tkey, _first_leaf(tn, ())[1], "unknown tier '%s' in %s" % (tier, tkey),
                        "valid tiers are %s." % ", ".join(TIERS))
                continue
            if isinstance(tn, _Leaf) and tn.value in ({}, None):
                continue  # an empty tier map is valid and changes nothing
            if not isinstance(tn, _Map):
                ctx.bad(tkey, tn.line, "%s must be a map" % tkey, "write inherits, counts or overlays under it.")
                continue
            ent = {"inherits": None, "counts": {}, "overlays": {}}
            for fld, fn in tn.items():
                if fld not in ("inherits", "counts", "overlays"):
                    ctx.unknown(("tiers", skill, tier, fld), fn,
                                ("inherits", "counts", "overlays"), "tier")
            inh = tn.get("inherits")
            if inh is not None and _scalar_leaf(ctx, tkey + ".inherits", inh) is not None:
                if inh.value in TIERS and inh.value != tier:
                    ent["inherits"] = inh.value
                elif inh.value is not None:
                    ctx.bad(tkey + ".inherits", inh.line, "inherits '%s' in %s is not a shipped tier other than itself"
                            % (inh.value, tkey), "write one of %s; the shipped baseline stands." % ", ".join(TIERS))
            eff = ent["inherits"] or tier
            cn = tn.get("counts")
            if cn is not None:
                _do_counts(ctx, cn, tkey, skill, tier, eff, ent)
            ov = tn.get("overlays")
            if ov is not None:
                if isinstance(ov, _Leaf):
                    if ov.value not in (None, {}):
                        ctx.bad(tkey + ".overlays", ov.line, "%s.overlays must be a map of axis to value" % tkey,
                                "write `axis: value` pairs.")
                else:
                    for axis, an in ov.items():
                        leaf = _scalar_leaf(ctx, "%s.overlays.%s" % (tkey, axis), an)
                        if leaf is not None and leaf.value is not None:
                            ent["overlays"][axis] = leaf.value
            if ent["inherits"] or ent["counts"] or ent["overlays"]:
                out.setdefault(skill, {})[tier] = ent
    if out:
        ctx.set("tiers", out, node.line)


def _do_counts(ctx, cn, tkey, skill, tier, eff, ent):
    key = tkey + ".counts"
    if isinstance(cn, _Leaf):
        if cn.value not in (None, {}):
            ctx.bad(key, cn.line, "%s must be a map of <Phase>.<role> to a count" % key, "write `Phase.role: n` pairs.")
        return
    ids = _phase_ids(skill, eff)
    valid = {_norm_id(i) for i, _ in ids} if ids is not None else None
    for phase, pn in cn.items():
        if not isinstance(pn, _Map):
            ctx.bad("%s.%s" % (key, phase), pn.line, "count key '%s' in %s has no role" % (phase, key),
                    "write <Phase>.<role[:focus]>: <int>.")
            continue
        fork = ctx.forks.get((skill, tier))
        if fork:  # the fork is the phase index (config.md "Phase identifiers")
            if _norm_id(phase) not in {_norm_id(i) for i in fork[1]}:
                if valid is None or _norm_id(phase) in valid:
                    ctx.warn("config-value", "%s.%s" % (key, phase), _first_leaf(pn, ())[1],
                             "Error: phase '%s' in %s was removed by workflow fork %s. Fix: drop the entry or restore "
                             "the phase in the fork; the entry was ignored." % (phase, key, fork[0]), "warning")
                else:
                    ctx.bad("%s.%s" % (key, phase), _first_leaf(pn, ())[1], "unknown phase '%s' in %s" % (phase, key),
                            "valid phases for the fork %s are %s." % (fork[0], ", ".join(fork[1])))
                continue
        elif valid is not None and _norm_id(phase) not in valid:
            ctx.bad("%s.%s" % (key, phase), _first_leaf(pn, ())[1], "unknown phase '%s' in %s" % (phase, key),
                    "valid phases for %s %s are %s." % (skill, eff, ", ".join(i for i, _ in ids)))
            continue
        for role, rn in pn.items():
            rkey = "%s.%s.%s" % (key, phase, role)
            leaf = _scalar_leaf(ctx, rkey, rn)
            if leaf is None:
                continue
            if not ctx.role_ok(role):
                ctx.bad(rkey, leaf.line, "unknown role '%s' in %s" % (role, key),
                        "use a role from workers.md's role index.", "config-role")
            elif not isinstance(leaf.value, int) or isinstance(leaf.value, bool) or leaf.value < 0:
                ctx.bad(rkey, leaf.line, "count '%s' at %s is not an integer >= 0" % (leaf.value, rkey),
                        "write a whole number from 0 up; this entry was ignored.")
            elif role == "reviewer:spec" and leaf.value == 0:
                ctx.bad(rkey, leaf.line, "%s: 0 refused \u2014 reviewer:spec cannot be removed (the traceability "
                        "check is a contract gate)" % rkey, "drop the entry or write a count >= 1.", "config-never-spec")
            else:
                ent["counts"]["%s.%s" % (phase, role)] = leaf.value


def _do_workflows(ctx, node):
    if not isinstance(node, _Map):
        ctx.bad("workflows", node.line, "'workflows' must be a map", "nest <skill>.<tier> under it.")
        return
    out = {}
    for skill, sn in node.items():
        if skill not in SKILLS:
            ctx.bad("workflows." + skill, _first_leaf(sn, ())[1], "unknown skill '%s' in workflows" % skill,
                    "valid skills are %s." % ", ".join(SKILLS))
            continue
        if isinstance(sn, _Leaf) and sn.value in ({}, None):
            continue
        if not isinstance(sn, _Map):
            ctx.bad("workflows." + skill, sn.line, "workflows.%s must be a map of tiers" % skill, "nest the tier names.")
            continue
        for tier, tn in sn.items():
            key = "workflows.%s.%s" % (skill, tier)
            if tier not in TIERS:
                ctx.bad(key, _first_leaf(tn, ())[1], "unknown tier '%s' in %s" % (tier, key),
                        "valid tiers are %s." % ", ".join(TIERS))
                continue
            leaf = _scalar_leaf(ctx, key, tn)
            if leaf is None:
                continue
            if not isinstance(leaf.value, str) or not leaf.value.strip():
                ctx.bad(key, leaf.line, "%s must be a path to a markdown file" % key, "write the workflow file path.")
            elif not (ctx.root / leaf.value).is_file():
                ctx.bad(key, leaf.line, "%s names no readable file ('%s')" % (key, leaf.value),
                        "point it at an existing workflow file; the shipped tier file stands.")
            else:
                out.setdefault(skill, {})[tier] = leaf.value
                errs = []
                wf = _check_workflow(ctx, skill, tier, leaf.value, errs, [])
                if wf is not None and not errs and wf["rows"]:  # a failed fork falls back to the shipped file
                    ctx.forks[(skill, tier)] = (leaf.value, [r["phase"] for r in wf["rows"]])
    if out:
        ctx.set("workflows", out, node.line)


def _interpret(ctx, tree, legacy):
    for k in ("models", "finder", "limits", "perspectives", "tiers", "workflows"):
        n = tree.get(k)
        if isinstance(n, _Leaf) and n.value in ({}, None):
            tree[k] = _Map()  # `limits: {}` or an empty `limits:` is an empty map, not an error
    for k, n in tree.items():
        if k not in TOP_KEYS:
            ctx.unknown((k,), n, TOP_KEYS, "top-level")
        elif k in SCHEMA and isinstance(n, _Map):
            for k2, n2 in n.items():
                if k2 not in SCHEMA[k] and not (k == "models" and (k, k2) in legacy):
                    ctx.unknown((k, k2), n2, SCHEMA[k], "'%s'" % k)
    if "workflows" in tree:  # first: its valid forks are the phase index for always[].phase and counts
        _do_workflows(ctx, tree["workflows"])
    if "models" in tree:
        _do_models(ctx, tree["models"], legacy)
    if "limits" in tree:
        _do_limits(ctx, tree["limits"])
    if "adversary" in tree:
        _do_adversary(ctx, tree["adversary"])
    if "finder" in tree:
        _do_finder(ctx, tree["finder"])
    if "perspectives" in tree:
        _do_perspectives(ctx, tree["perspectives"])
    if "research-axes" in tree:
        leaf = _scalar_leaf(ctx, "research-axes", tree["research-axes"])
        if leaf is not None and leaf.value is not None:
            axes = _str_list(ctx, "research-axes", leaf, "a list of strings")
            if axes is not None:
                ctx.set("research-axes", axes, leaf.line)
    if "tiers" in tree:
        _do_tiers(ctx, tree["tiers"])


def _run(root, text, memory_rel):
    """-> (result dict, ctx)."""
    b = block(text) if text is not None else {"present": False, "reason": "no-section"}
    written = None
    if b["present"]:
        m = re.search(r"#\s*hex config,?\s+vocabulary\s+v(\d+)", b["text"])
        written = int(m.group(1)) if m else None
    ctx = _Ctx(root, written)
    state = "absent"
    if b["present"]:
        try:
            data, lines, dups = parse_yaml(b["text"], b["line"] - 1)
            ctx.lines = lines
            state = "present"
        except YamlError as e:
            state = "unparseable"
            ctx.warn("config-yaml", "(block)", e.line, "Error: the config block is not parseable (line %s: %s). "
                     "Fix: use only the shipped vocabulary's YAML subset; the whole block was skipped." % (e.line, e.message))
            ctx.announcements.append("hex.md config block skipped (unparseable at line %s: %s); shipped defaults apply."
                                     % (e.line, e.message))
    if state == "present":
        tree, legacy = _build(ctx, data, lines, dups)
        _interpret(ctx, tree, legacy)
    result = {"ok": True, "command": "config resolve", "memory": memory_rel, "block": state,
              "vocabulary": {"written": written, "reader": READER_VERSION},
              "values": ctx.values, "warnings": ctx.warnings, "announcements": ctx.announcements}
    return result, ctx


def _read_memory(root):
    p = Path(root) / MEMORY
    if p.is_file():
        return p.read_text(encoding="utf-8", errors="replace"), MEMORY
    return None, None


def resolve(root):
    text, rel = _read_memory(root)
    res = _run(root, text, rel)[0]
    res["classes"] = classes(res["values"])
    return res


# --- workflow files ------------------------------------------------------------

def _cells(line):
    parts = line.strip().strip("|").split("|")
    return [c.strip().strip("`").strip() for c in parts]


def _parse_workflow(text):
    """-> {"rows": [{phase, depends, roles, count, gate, line}], "sections": {norm: body}, "stamp": bool}."""
    lines = text.splitlines()
    rows, cols = [], None
    for i, ln in enumerate(lines):
        if not ln.lstrip().startswith("|"):
            if rows:
                break  # the header table ended
            cols = None
            continue
        cells = _cells(ln)
        if cols is None:
            if cells and cells[0].lower() == "phase":
                cols = {c.lower(): n for n, c in enumerate(cells)}
        elif not re.match(r"^[\s|:-]+$", ln):
            def cell(name):
                n = cols.get(name)
                return cells[n] if n is not None and n < len(cells) else ""
            rows.append({"phase": cell("phase"), "depends": cell("depends on"), "roles": cell("roles"),
                         "count": cell("count"), "gate": cell("gate"), "line": i + 1})
    sections, cur = {}, None
    for ln in lines:
        m = re.match(r"^##\s+Phase:\s*(.+?)\s*$", ln)
        if m:
            cur = _norm_id(m.group(1))
            sections[cur] = []
        elif ln.startswith("## "):
            cur = None
        elif cur is not None:
            sections[cur].append(ln)
    return {"rows": rows, "sections": {k: "\n".join(v).strip() for k, v in sections.items()},
            "stamp": bool(re.search(r"Forked from\s+\S+\s+@\s+hex\s+\S+", text))}


def _list_cell(c):
    return [] if c in ("", NONE_CELL) else [x.strip().strip("`") for x in c.split(",") if x.strip()]


_WHO = r"(?:the\s+)?(?:user|owner|human|operator)"
_GATE_ASKS = re.compile(
    r"\?"
    r"|\bask(?:s)?\s+(?:for\s+)?(?:" + _WHO + r"|approval|confirmation|sign-?off)\b"
    r"|\b(?:user|owner|human|operator)\s+(?:(?:must|should|to)\s+)?(?:approve|confirm|decide|sign\s+off)s?\b"
    r"|\bawait(?:s|ing)?\s+" + _WHO + r"\b"
    r"|\bconfirm\s+with\s+" + _WHO + r"\b"
    r"|\b(?:approval|sign-?off)\b", re.I)


def _check_workflow(ctx, skill, tier, rel, errors, warnings):
    path = ctx.root / rel
    try:
        wf = _parse_workflow(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:  # ValueError covers UnicodeDecodeError
        errors.append({"check": "config-value", "path": rel, "line": None, "key": "workflows.%s.%s" % (skill, tier),
                       "message": "Error: workflow file %s is unreadable (%s). Fix: point workflows.%s.%s at a readable "
                                  "UTF-8 file." % (rel, getattr(e, "strerror", None) or e, skill, tier)})
        return None

    def item(n, line, msg, bag=errors):
        bag.append({"check": "workflow-%d" % n, "path": rel, "line": line, "message": msg})

    rows = wf["rows"]
    seen, ids = {}, {}
    for r in rows:
        k = _norm_id(r["phase"])
        if k in seen:
            item(1, r["line"], "Error: duplicate Phase id '%s' (first at line %s). Fix: keep one row per phase."
                 % (r["phase"], seen[k]))
        else:
            seen[k] = r["line"]
            ids[k] = r
    for r in rows:
        for d in _list_cell(r["depends"]):
            if _norm_id(d) not in ids:
                item(2, r["line"], "Error: phase '%s' depends on unknown phase '%s'. Fix: name a declared Phase id."
                     % (r["phase"], d))
    # cycles: depth-first over the declared edges, one report per back edge
    state, stack = {}, []

    def dfs(k):
        state[k] = 1
        stack.append(k)
        for d in _list_cell(ids[k]["depends"]):
            dk = _norm_id(d)
            if dk not in ids:
                continue
            if state.get(dk) == 1:
                cyc = stack[stack.index(dk):] + [dk]
                item(3, ids[k]["line"], "Error: dependency cycle %s (each phase depends on the next). Fix: remove one edge."
                     % " -> ".join(ids[c]["phase"] for c in cyc))
            elif dk not in state:
                dfs(dk)
        stack.pop()
        state[k] = 2

    for k in ids:
        if k not in state:
            dfs(k)
    for r in rows:
        for role in _list_cell(r["roles"]):
            if not ctx.role_ok(role):
                item(4, r["line"], "Error: role '%s' in phase '%s' is not in workers.md's role index and has no "
                     ".agents/workers/%s.md. Fix: use a known role or add the persona file."
                     % (role, r["phase"], role.split(":", 1)[0]))
    for r in rows:
        c = r["count"]
        if c == NONE_CELL:
            if _list_cell(r["roles"]):
                item(5, r["line"], "Error: phase '%s' has Count '\u2014' but Roles are set. Fix: set Roles to '\u2014' "
                     "or write an integer Count." % r["phase"])
        elif re.match(r"^\d+$", c) and int(c) >= 1:
            pass
        elif re.match(r"^\d+\s*[-\u2013\u2014]\s*\d+$", c):
            low = int(re.match(r"\d+", c).group(0))
            item(5, r["line"], "Error: Count '%s' in phase %s is a range, not a count. Fix: write one integer; %d was used."
                 % (c, r["phase"], low), warnings)
        else:
            item(5, r["line"], "Error: Count '%s' in phase %s is not an integer >= 1 or '\u2014'. Fix: write one integer "
                 "(delete the row instead of 0)." % (c, r["phase"]))
    req = _required_phases(skill)
    for k, ident in sorted((req or {}).items()):
        if k not in ids:
            item(6, None, "Error: required phase '%s' has no row. Fix: restore it (it is in every shipped %s tier file)."
                 % (ident, skill))
        elif not wf["sections"].get(k):
            item(6, ids[k]["line"], "Error: required phase '%s' has no non-empty '## Phase: %s' section. Fix: write "
                 "the section." % (ident, ident))
        elif k in ("stage 1", "review") and \
                not any(r.split(":", 1)[0] == "reviewer" for r in _list_cell(ids[k]["roles"])):
            item(6, ids[k]["line"], "Error: phase '%s' needs at least one reviewer role. Fix: add reviewer." % ident)
    for k in FORBIDDEN.get(skill, ()):
        if k in ids:
            item(6, ids[k]["line"], "Error: phase '%s' is forbidden in a %s fork. Fix: delete it." % (ids[k]["phase"], skill))
    if not wf["stamp"]:
        item(6, None, "Error: the stamp 'Forked from <file> @ hex <version>' is missing. Fix: add it under the title.")
    for r in rows:
        if _GATE_ASKS.search(r["gate"]):
            item(7, r["line"], "Error: the Gate of phase '%s' asks the user. Fix: state a machine-checkable condition; "
                 "the meta-plan gate is the only approval point." % r["phase"])
    return wf


def check(root):
    text, rel = _read_memory(root)
    res, ctx = _run(root, text, rel)
    errors, warnings = [], []
    for w in res["warnings"]:
        it = {"check": w["check"], "path": rel, "line": w["line"], "key": w["key"], "message": w["message"]}
        (errors if w["level"] == "error" else warnings).append(it)
    for skill, tiers in sorted(res["values"]["workflows"]["value"].items()):
        for tier, path in sorted(tiers.items()):
            _check_workflow(ctx, skill, tier, path, errors, warnings)
    return {"ok": not errors, "command": "config check", "memory": rel, "errors": errors, "warnings": warnings,
            "counts": {"errors": len(errors), "warnings": len(warnings)}}


# --- CLI ------------------------------------------------------------------------

def format_resolve(res):
    out = ["config: memory %s, block %s (written v%s, reader v%d)" % (
        res["memory"] or "-", res["block"], res["vocabulary"]["written"] or "?", READER_VERSION)]
    for k, v in sorted(res["values"].items()):
        if v["source"] != "default":
            out.append("  %s = %s (%s%s)" % (k, json.dumps(v["value"]), v["source"],
                                              ", line %s" % v["line"] if v["line"] else ""))
    out.extend("  warning: [%s] %s" % (w["check"], w["message"]) for w in res["warnings"])
    out.extend("  note: " + a for a in res["announcements"])
    return out


def format_check(res):
    if res["ok"] and not res["warnings"]:
        return ["config check: ok"]
    out = ["config check: %d error(s), %d warning(s)" % (res["counts"]["errors"], res["counts"]["warnings"])]
    for tag, items in (("error", res["errors"]), ("warning", res["warnings"])):
        for it in items:
            out.append("  %s %s:%s [%s] %s" % (tag, it["path"], it["line"] or "-", it["check"], it["message"]))
    return out


def cli_resolve(args, root):
    if getattr(args, "announce", False):
        from hexlib import brief  # brief imports config and width; a top-level import would cycle
        return brief.cli_announce(args, root)
    res = resolve(root)
    return res, format_resolve(res), 0


def cli_check(args, root):
    res = check(root)
    return res, format_check(res), 0 if res["ok"] else 1


def register(sub):
    p = sub.add_parser("config", help="resolve and check the Preferences config block").add_subparsers(
        dest="config_cmd", required=True)
    for name, func in (("resolve", cli_resolve), ("check", cli_check)):
        x = p.add_parser(name)
        x.add_argument("--json", action="store_true")
        x.set_defaults(func=func)
        if name == "resolve":
            x.add_argument("--announce", action="store_true", help="render the announce block")
            x.add_argument("--plan", help="with --announce: add the plan, width, branches and runtime lines")


def selftest():
    fails = []
    data, lines, dups = parse_yaml("a:\n  b: [x, 'y z']  # c\n  c:\n    - k: 1\n      m: two\n")
    if data != {"a": {"b": ["x", "y z"], "c": [{"k": 1, "m": "two"}]}} or lines[("a", "b")] != 2 or dups:
        fails.append("config: parse_yaml shape")
    try:
        parse_yaml("a: {b: 1}")
        fails.append("config: flow map must raise")
    except YamlError:
        pass
    res = _run(Path("/nonexistent-hex-selftest"), "## Preferences\n\n```yaml\nlimits:\n  loop-rounds: 9\n```\n", "x")[0]
    v = res["values"]["limits.loop-rounds"]
    if (v["value"], v["source"], v["line"]) != (LOOP_CAP, "clamped", 5):
        fails.append("config: loop-rounds clamp")
    r = resolve(Path("/nonexistent-hex-selftest"))
    if r["values"]["limits.max-workers"]["value"] != "auto":
        fails.append("config: max-workers default")
    if r["classes"]["standard-high"]["effort"] != "high" or not r["classes"]["standard"]["model"]:
        fails.append("config: classes from the models.md example")
    return fails
