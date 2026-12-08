"""kb: lint and index the record homes (.agents/adrs, plans, research).

The homes resolve through state.homes(): a `hex.md > Pointers` row wins, else
the shipped default `.agents/{adrs,plans,research}`.
"""

import datetime
import json
import math
import re
import tempfile
from pathlib import Path

from hexlib import state

HOMES = ("adrs", "plans", "research")


def home(root, name):
    """The resolved home; only the project's own hex.md is read, never an ancestor's."""
    mem = root / state.MEMORY
    return root / state.homes(root, mem if mem.is_file() else None)[name]["path"]

ADR_STATUS = ("Proposed", "Accepted", "Rejected", "Deprecated", "Superseded")
# Plan State values. Source: the comment in hex/hex-init/assets/templates/plan.md
# ("planning -> plan-approved -> executing -> review -> done; federated plans
# only: review -> landing -> done"). hex-plan, hex-execute and the references
# define no other plan State.
PLAN_STATES = ("planning", "plan-approved", "executing", "review", "landing", "done")
RESEARCH_STATUS = ("current", "record", "superseded-by", "superseded-in-part-by", "archived", "stale")
RESEARCH_FIELDS = ("Date", "Expires", "Status", "Supersedes", "Feeds")
HEADER_FROM = "2026-11-01"  # research dated on or after this carries the full header
CONSTITUTION_MAX_WORDS = 5000  # adr_0024 decision 1
SKILL_MAX_LINES = 500
SKILL_MAX_TOKENS = 5000

ISO = re.compile(r"\d{4}-\d{2}-\d{2}")


def read(path):
    return path.read_text(encoding="utf-8")


def field(lines, name):
    """First `**Name:** value` line -> (value, 1-based line, index) or None."""
    pat = re.compile(r"\*\*" + re.escape(name) + r":\*\*[ \t]*(.*)")
    for i, ln in enumerate(lines):
        m = pat.match(ln)
        if m:
            return m.group(1).strip(), i + 1, i
    return None


def block(lines, idx, first):
    """A field value plus its continuation lines (until blank, `**` or `#`)."""
    parts = [first]
    for ln in lines[idx + 1:]:
        if not ln.strip() or ln.startswith(("**", "#")):
            break
        parts.append(ln.strip())
    return " ".join(parts)


class Report:
    def __init__(self, command):
        self.command = command
        self.errors = []
        self.warnings = []
        self.counts = {}

    def add(self, level, check, path, line, message):
        item = {"check": check, "path": path, "line": line, "message": message}
        (self.errors if level == "error" else self.warnings).append(item)

    def result(self):
        return {"ok": not self.errors, "command": self.command, "errors": self.errors,
                "warnings": self.warnings, "counts": self.counts}


def rel(root, path):
    return path.relative_to(root).as_posix()


# --- adr checks -------------------------------------------------------------

ID_RE = re.compile(r"(?<![\d-])(?:adr_)?(\d{4})(?![\d-])")


def adr_ids(text):
    return set(ID_RE.findall(re.sub(r"\([^)]*\)", " ", text)))


def adr_status(lines):
    for i, ln in enumerate(lines):
        m = re.match(r"\*\*Status:\*\*\s*(.*)", ln) or re.match(r"Status:\s*(.*)", ln)
        if m:
            return m.group(1).strip(), i + 1
    return None


def check_adrs(root, rep):
    ahome = home(root, "adrs")
    files = sorted(ahome.glob("adr_*.md"))
    rep.counts["adrs"] = len(files)
    for f in files:
        p = rel(root, f)
        lines = read(f).splitlines()
        st = adr_status(lines)
        if not st:
            rep.add("error", "adr-status", p, None, "no Status line")
            continue
        value, ln = st
        m = re.search(r"[A-Za-z]+", value)
        word = m.group(0) if m else ""
        if word not in ADR_STATUS:
            rep.add("error", "adr-status", p, ln, "Status %r is not one of %s" % (word, ", ".join(ADR_STATUS)))
            continue
        if f.name.endswith("_system_design.md"):
            # A system design has no Superseded By field; its Status mirrors its companion ADR.
            num = re.search(r"adr_(\d{4})", f.name).group(1)
            comp = [c for c in ahome.glob("adr_%s_*.md" % num) if not c.name.endswith("_system_design.md")]
            cst = adr_status(read(comp[0]).splitlines()) if comp else None
            cm = re.search(r"[A-Za-z]+", cst[0]) if cst else None
            if cm and cm.group(0) != word:
                rep.add("error", "adr-status", p, ln,
                        "Status %s does not mirror %s (%s)" % (word, comp[0].name, cm.group(0)))
            continue
        sb = field(lines, "Superseded By")
        sb_text = block(lines, sb[2], sb[0]) if sb else ""
        sb_ids = adr_ids(sb_text)
        if word != "Superseded":
            if sb_ids and "in part" not in sb_text.lower():
                rep.add("error", "adr-supersession", p, sb[1],
                        "Superseded By names %s but Status is %s and the field lacks 'in part'"
                        % (", ".join(sorted(sb_ids)), word))
            continue
        by = re.search(r"\bby\b(.*)", value, re.I)
        ids = adr_ids(by.group(1)) if by else set()
        if not ids:
            rep.add("error", "adr-supersession", p, ln, "Superseded status names no successor")
            continue
        if not sb or sb[0].upper().startswith("N/A"):
            rep.add("error", "adr-supersession", p, sb[1] if sb else None,
                    "Superseded By field is missing or N/A")
        elif sb_ids != ids:
            rep.add("error", "adr-supersession", p, sb[1],
                    "Superseded By names %s but Status names %s" % (sorted(sb_ids), sorted(ids)))
        me = re.search(r"adr_(\d{4})", f.name).group(1)
        for sid in sorted(ids):
            cands = sorted(ahome.glob("adr_%s_*.md" % sid), key=lambda c: c.name.endswith("_system_design.md"))
            if not cands:
                rep.add("error", "adr-supersession", p, ln, "successor adr_%s has no file" % sid)
                continue
            slines = read(cands[0]).splitlines()
            sup = field(slines, "Supersedes")
            text = block(slines, sup[2], sup[0]) if sup else ""
            if not re.search(r"(?<!\d)%s(?!\d)" % me, text):
                rep.add("error", "adr-supersession", p, ln,
                        "successor %s has no Supersedes line naming adr_%s" % (cands[0].name, me))


# --- plan check -------------------------------------------------------------

def check_plans(root, rep):
    files = sorted(home(root, "plans").glob("*.md"))
    skipped = 0
    for f in files:
        for i, ln in enumerate(read(f).splitlines()[:40]):
            m = re.match(r"-\s+State:\s*(.*)", ln)
            if not m:
                continue
            tok = re.sub(r"<!--.*", "", m.group(1)).split()
            if not tok or tok[0] not in PLAN_STATES:
                rep.add("error", "plan-state", rel(root, f), i + 1,
                        "State %r is not one of %s" % (tok[0] if tok else "", ", ".join(PLAN_STATES)))
            break
        else:
            skipped += 1
    rep.counts["plans"] = len(files)
    rep.counts["plans_without_state"] = skipped


# --- research ---------------------------------------------------------------

def parse_expires(value):
    """-> (date or None, kind). Kinds: date (leading ISO date; trailing text is
    a note), na (starts with N/A), trigger (anything else, e.g. "re-run when")."""
    v = value.strip()
    m = ISO.match(v)
    if m:
        try:
            return datetime.date.fromisoformat(m.group(0)), "date"
        except ValueError:
            return None, "trigger"
    if v.upper().startswith("N/A"):
        return None, "na"
    return None, "trigger"


def row_cells(line):
    return [c.strip() for c in re.split(r"(?<!\\)\|", line.strip().strip("|"))]


def index_rows(index_path):
    """INDEX.md table rows -> {file name: (cells, 1-based line)}; keyed by the first cell."""
    rows = {}
    for i, ln in enumerate(read(index_path).splitlines()):
        if not ln.startswith("|"):
            continue
        cells = row_cells(ln)
        m = re.match(r"\[[^\]]*\]\(([^)]+)\)", cells[0])
        name = m.group(1) if m else cells[0].strip("`")
        if name.endswith(".md"):
            rows[name] = (cells, i + 1)
    return rows


def research_files(root):
    return sorted(f for f in home(root, "research").glob("*.md") if f.name != "INDEX.md")


def check_research(root, rep, today):
    rhome = home(root, "research")
    idx = rhome / "INDEX.md"
    files = research_files(root)
    rows = index_rows(idx) if idx.is_file() else {}
    if idx.is_file():
        for f in files:
            if f.name not in rows:
                rep.add("error", "research-index", rel(root, f), None, "not listed in INDEX.md")
        for name, (_, ln) in rows.items():
            if not (rhome / name).is_file():
                rep.add("error", "research-index", rel(root, idx), ln, "INDEX.md links missing file %s" % name)
    kinds = {"date": 0, "na": 0, "trigger": 0}
    for f in files + ([idx] if idx.is_file() else []):
        p = rel(root, f)
        lines = read(f).splitlines()
        date = field(lines, "Date")
        exp = field(lines, "Expires")
        status = field(lines, "Status")
        d, kind = parse_expires(exp[0]) if exp else (None, None)
        if kind:
            kinds[kind] += 1
        if not (date and ISO.match(date[0]) and date[0][:10] >= HEADER_FROM):
            continue
        for name in RESEARCH_FIELDS:
            if not field(lines, name):
                rep.add("error", "research-header", p, None, "missing header field %s" % name)
        word = (re.match(r"[a-z-]+", status[0]) or [""])[0] if status else ""
        if status and word not in RESEARCH_STATUS:
            rep.add("error", "research-header", p, status[1],
                    "Status %r is not one of %s" % (word, ", ".join(RESEARCH_STATUS)))
        if kind == "date" and d < today and word == "current":
            rep.add("warning", "research-expires", p, exp[1], "Status is current but Expires %s has passed" % d)
    rep.counts["research"] = len(files)
    rep.counts["expires"] = kinds


# --- budgets ----------------------------------------------------------------

# Heuristic: a bare "never" is a sentence with "never" and none of these words,
# which approximates "never with its scope and reason".
REASON = re.compile(r"\b(because|since|so that|otherwise|unless|or else|which|as|when|while|if)\b", re.I)
SENTENCE_END = re.compile(r"(?<=[.!?])\s+|\n{2,}|\n(?=\s*(?:[-*]|\d+\.)\s)")
# The Agent Skills platform caps a description at 1,024 characters; adr_0026
# names no number of its own. hex-loop's 300 is adr_0018.
DESCRIPTION_MAX = 1024
LOOP_DESCRIPTION_MAX = 300
RULE_MAX_LINES = 10  # adr_0026, "Defaults that change": the hex-state rule body
LIST_MAX = 10  # lines or ids a finding names
# C-<n>, S-<3+ digits>, I<2 digits>, not part of a longer token (abc-C-001, I010).
CONTRACT_ID = re.compile(r"(?<![\w-])(?:C-\d+|S-\d{3,}|I\d{2})(?!\w)")


def bare_never_lines(text):
    """-> [(1-based line, sentence)] for each sentence holding a bare "never".
    Code fences are blanked in place, so offsets and line numbers hold."""
    text = re.sub(r"```.*?```", lambda m: re.sub(r"[^\n]", " ", m.group(0)), text, flags=re.S)
    # e.g., i.e. and vs. end no sentence; same-length masks keep offsets and line numbers
    text = re.sub(r"\b(?:e\.g|i\.e|vs)\.", lambda m: m.group(0).replace(".", "_"), text)
    out, pos = [], 0
    for end, nxt in [(m.start(), m.end()) for m in SENTENCE_END.finditer(text)] + [(len(text), len(text))]:
        sentence = text[pos:end]
        m = re.search(r"\bnever\b", sentence, re.I)
        if m and not REASON.search(sentence):
            out.append((text.count("\n", 0, pos + m.start()) + 1, sentence.strip()))
        pos = nxt
    return out


def bare_nevers(text):
    return len(bare_never_lines(text))


def front(lines):
    """-> (front matter lines, index of the first body line); ([], 0) without front matter."""
    if lines and lines[0].strip() == "---":
        for i in range(1, len(lines)):
            if lines[i].strip() == "---":
                return lines[1:i], i + 1
    return [], 0


def front_description(lines):
    """-> (whitespace-collapsed description, 1-based line) or None. Plain, quoted
    and folded or literal block scalars; shortcut: quote escapes are not decoded."""
    fm, _ = front(lines)
    for i, ln in enumerate(fm):
        m = re.match(r"description:[ \t]*(.*)", ln)
        if not m:
            continue
        parts = [] if re.fullmatch(r"[>|][+-]?\d*", m.group(1).strip()) else [m.group(1)]
        for nxt in fm[i + 1:]:
            if nxt.strip() and not nxt[0].isspace():
                break
            parts.append(nxt)
        text = " ".join(" ".join(parts).split())
        if len(text) > 1 and text[0] in "\"'" and text[-1] == text[0]:
            text = text[1:-1]
        return text, i + 2
    return None


def listed(items):
    return ", ".join(items[:LIST_MAX]) + (", ..." if len(items) > LIST_MAX else "")


def check_description(rep, level, p, lines, cap):
    found = front_description(lines)
    if found and len(found[0]) > cap:
        rep.add(level, "budget-description", p, found[1], "description is %d characters, cap %d" % (len(found[0]), cap))
    return len(found[0]) if found else 0


def check_never(rep, level, p, text):
    hits = bare_never_lines(text)
    if hits:
        rep.add(level, "budget-never", p, None, "%d bare 'never' sentences, cap 0 (give scope and reason); lines %s"
                % (len(hits), listed([str(ln) for ln, _ in hits])))
    return len(hits)


def id_readers(hexdir):
    """Contract ids that a test or an eval mentions: those are the readers. Run
    records (hex/evals/records, gitignored) are left out: their transcripts quote
    shipped text, which would make every id look read on a machine that ran evals."""
    seen = set()
    for d in ("tests", "evals"):
        for f in sorted((hexdir / d).rglob("*")) if (hexdir / d).is_dir() else ():
            # test_kb.py quotes ids as lint fixtures; that is not a test reading a contract
            if f.is_file() and f.name != "test_kb.py" and not {"__pycache__", "records"} & set(f.relative_to(hexdir).parts):
                seen.update(CONTRACT_ID.findall(f.read_bytes().decode("utf-8", "ignore")))
    return seen


def shipped_markdown(hexdir):
    # Code files are out of scope: only markdown that a model reads is checked.
    files = set(hexdir.glob("hex-*/**/*.md")) | set(hexdir.glob("agents/*.md"))
    if (hexdir / "hex-state.md").is_file():
        files.add(hexdir / "hex-state.md")
    return sorted(files)


def check_budgets(root, rep, strict=False):
    hexdir = root / "hex"
    if not hexdir.is_dir():
        return
    level = "error" if strict else "warning"  # adr_0026 item 4: report until Phase 5, then fail
    per = {}
    for f in sorted(hexdir.glob("*/SKILL.md")):
        text = read(f)
        lines = text.splitlines()
        n_lines = len(lines)
        tokens = math.ceil(len(text) / 4)  # heuristic: 4 characters per token
        p = rel(root, f)
        per[f.parent.name] = {"lines": n_lines, "tokens": tokens}
        over = []
        if n_lines > SKILL_MAX_LINES:
            over.append("%d lines, budget %d" % (n_lines, SKILL_MAX_LINES))
        if tokens > SKILL_MAX_TOKENS:
            over.append("about %d tokens, budget %d" % (tokens, SKILL_MAX_TOKENS))
        if over:
            rep.add(level, "budget-skill", p, None, "; ".join(over))
        cap = LOOP_DESCRIPTION_MAX if f.parent.name == "hex-loop" else DESCRIPTION_MAX
        per[f.parent.name]["description_chars"] = check_description(rep, level, p, lines, cap)
        per[f.parent.name]["bare_never"] = check_never(rep, level, p, text)
    rep.counts["skills"] = per
    for f in sorted(hexdir.glob("agents/*.md")):
        check_description(rep, level, rel(root, f), read(f).splitlines(), DESCRIPTION_MAX)
    state_md = hexdir / "hex-state.md"
    if state_md.is_file():
        text = read(state_md)
        lines = text.splitlines()
        check_never(rep, level, rel(root, state_md), text)  # its front matter summary is shipped text
        first = front(lines)[1]
        body = [i + 1 for i in range(first, len(lines)) if lines[i].strip() and not lines[i].startswith("#")]
        rep.counts["rule_lines"] = len(body)
        if len(body) > RULE_MAX_LINES:
            rep.add(level, "budget-rule", rel(root, state_md), None, "rule body is %d lines, cap %d; over the cap at lines %s"
                    % (len(body), RULE_MAX_LINES, listed([str(n) for n in body[RULE_MAX_LINES:]])))
    read_ids, unread_total = id_readers(hexdir), 0
    for f in shipped_markdown(hexdir):
        hits = [(m.group(0), n + 1) for n, ln in enumerate(read(f).splitlines()) for m in CONTRACT_ID.finditer(ln)
                if m.group(0) not in read_ids]
        unread_total += len(hits)
        if hits:
            rep.add(level, "budget-contract-id", rel(root, f), None,
                    "%d contract id mentions that no test or eval reads, cap 0: %s"
                    % (len(hits), listed(["%s (line %d)" % h for h in hits])))
    rep.counts["contract_ids"] = unread_total
    design = hexdir / "DESIGN.md"
    if design.is_file():
        words = len(read(design).split())
        rep.counts["constitution_words"] = words
        if words > CONSTITUTION_MAX_WORDS:
            rep.add("error", "constitution-words", rel(root, design), None,
                    "%d words, cap %d" % (words, CONSTITUTION_MAX_WORDS))


# --- entry points -----------------------------------------------------------

def lint(root, today=None, strict_budgets=False):
    rep = Report("kb lint")
    today = today or datetime.date.today()
    check_adrs(root, rep)
    check_plans(root, rep)
    check_research(root, rep, today)
    check_budgets(root, rep, strict_budgets)
    return rep.result()


def header_cells(path):
    lines = read(path).splitlines()
    date, status = field(lines, "Date"), field(lines, "Status")
    d = date[0] if date else None
    return (ISO.match(d).group(0) if d and ISO.match(d) else d), (status[0] if status else None)


def index(root, check=False):
    rows, errors = [], []
    idx = home(root, "research") / "INDEX.md"
    table = index_rows(idx) if idx.is_file() else {}
    for f in research_files(root):
        date, status = header_cells(f)
        rows.append({"file": f.name, "date": date or "(no header)", "status": status or "(no header)"})
        if not (check and status):
            continue
        if f.name not in table:
            errors.append({"check": "index-row", "path": rel(root, idx), "line": None,
                           "message": "no row for %s" % f.name})
            continue
        cells, ln = table[f.name]
        for label, want, got in (("Date", date, cells[1] if len(cells) > 1 else ""),
                                 ("Status", status, cells[2] if len(cells) > 2 else "")):
            if want != got:
                errors.append({"check": "index-row", "path": rel(root, idx), "line": ln,
                               "message": "%s: %s has %r, header says %r" % (f.name, label, got, want)})
    return {"ok": not errors, "command": "kb index", "rows": rows, "errors": errors}


def format_lint(res):
    out = []
    for level, items in (("ERROR", res["errors"]), ("WARN", res["warnings"])):
        for f in items:
            where = f["path"] + (":%d" % f["line"] if f["line"] else "")
            out.append("%s %s %s: %s" % (level, f["check"], where, f["message"]))
    out.append("kb lint: %d errors, %d warnings" % (len(res["errors"]), len(res["warnings"])))
    return out


def format_index(res):
    out = ["| [%s](%s) | %s | %s |" % (r["file"], r["file"], r["date"], r["status"]) for r in res["rows"]]
    for f in res["errors"]:
        out.append("ERROR %s %s:%s: %s" % (f["check"], f["path"], f["line"] or "", f["message"]))
    return out


# --- selftest ---------------------------------------------------------------

def _w(root, rel_path, text):
    p = root / rel_path
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")


def build_corpus(root):
    """A tiny corpus: one valid supersession pair, one broken, a plan, research."""
    adr = "# ADR\n\n**Status:** %s\n**Supersedes:** %s\n**Superseded By:** %s\n"
    _w(root, ".agents/adrs/adr_0001_old.md", adr % ("Superseded by `adr_0002`", "N/A", "`adr_0002`"))
    _w(root, ".agents/adrs/adr_0002_new.md", adr % ("Accepted", "`adr_0001`", "N/A"))
    _w(root, ".agents/adrs/adr_0003_bad.md", adr % ("Superseded by adr_0004", "N/A", "N/A"))
    _w(root, ".agents/adrs/adr_0004_next.md", adr % ("Accepted", "N/A", "N/A"))
    _w(root, ".agents/adrs/adr_0005_odd.md", adr % ("Maybe", "N/A", "N/A"))
    _w(root, ".agents/plans/plan_a.md", "# P\n\n- State:   done <!-- c -->\n")
    _w(root, ".agents/plans/plan_b.md", "# P\n\n- State:   wobbly\n")
    _w(root, ".agents/plans/plan_c.md", "# P\n")
    hdr = "**Date:** %s\n**Expires:** %s\n**Status:** %s\n**Supersedes:** none\n**Feeds:** x\n"
    _w(root, ".agents/research/INDEX.md", "# Index\n\n" + hdr % ("2026-11-27", "N/A", "current") +
       "\n| File | Date | Status |\n|---|---|---|\n"
       "| [a.md](a.md) | 2026-11-27 | current |\n| [old.md](old.md) | 2026-08-01 | record |\n| [gone.md](gone.md) | 2026-11-27 | current |\n")
    _w(root, ".agents/research/a.md", hdr % ("2026-11-27", "2026-11-01", "current"))
    _w(root, ".agents/research/b.md", "**Date:** 2026-11-27\n")
    _w(root, ".agents/research/old.md", "**Date:** 2026-08-01\n")
    # One breach per budget: long skill, long description, bare never, 11-line rule, unread id.
    _w(root, "hex/hex-long/SKILL.md", "---\ndescription: >-\n  %s\n---\n" % ("word " * 250) + "Never skip.\n" * 2 +
       "line\n" * 500 + "C-424 is read by nothing.\n")
    _w(root, "hex/hex-state.md", "---\nsummary: s\n---\n" + "rule line\n" * 11)


def selftest():
    failures = []

    def expect(cond, what):
        if not cond:
            failures.append(what)

    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        build_corpus(root)
        res = lint(root, today=datetime.date(2026, 11, 27))
        seen = {(f["check"], Path(f["path"]).name) for f in res["errors"] + res["warnings"]}
        for want in (("adr-status", "adr_0005_odd.md"), ("adr-supersession", "adr_0003_bad.md"),
                     ("plan-state", "plan_b.md"), ("research-index", "b.md"),
                     ("research-index", "INDEX.md"), ("research-header", "b.md"),
                     ("research-expires", "a.md")):
            expect(want in seen, "expected finding %s %s" % want)
        expect(not any(n in ("adr_0001_old.md", "adr_0002_new.md", "plan_a.md", "old.md") for _, n in seen),
               "valid files must not be flagged")
        expect(res["counts"]["plans_without_state"] == 1, "plan without State is counted")
        expect(not res["ok"], "broken corpus must not be ok")
        idx = index(root, check=True)
        expect(idx["ok"], "matching index rows pass the check")
        _w(root, ".agents/research/a.md", "**Date:** 2026-11-20\n**Status:** record\n")
        expect(len(index(root, check=True)["errors"]) == 2, "mismatched Date and Status are reported")
        expect(json.loads(json.dumps(lint(root))), "lint result is JSON-serializable")
        budgets = ("budget-skill", "budget-description", "budget-never", "budget-rule", "budget-contract-id")
        by = lambda r, level: {f["check"] for f in r[level]}  # noqa: E731
        expect(set(budgets) <= by(res, "warnings") and not set(budgets) & by(res, "errors"),
               "budget findings are warnings by default")
        strict = lint(root, today=datetime.date(2026, 11, 27), strict_budgets=True)
        expect(set(budgets) <= by(strict, "errors") and not set(budgets) & by(strict, "warnings"),
               "budget findings are errors when strict")
    return failures
