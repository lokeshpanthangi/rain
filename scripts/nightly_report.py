#!/usr/bin/env python3
"""Turns one night's eval summary into the nightly report.

usage: nightly_report.py SUMMARY_JSON OUT_DIR DATE

OUT_DIR is a checkout of the eval-nightly branch. It gets:
  DATE.md and latest.md     what passed, what drifted since last night, how to fix each failure
  DATE.json and latest.json the same as data, for the next night to compare with
  history.csv               one line a night: date, passed, ran, not run
"""

import csv
import json
import pathlib
import sys
from collections import defaultdict

summary_path, out_dir, date = sys.argv[1], pathlib.Path(sys.argv[2]), sys.argv[3]
out_dir.mkdir(parents=True, exist_ok=True)
now = json.loads(pathlib.Path(summary_path).read_text())
prev_path = out_dir / "latest.json"
prev = json.loads(prev_path.read_text()) if prev_path.exists() else None
prev_by = {t["case"]: t for t in prev["tests"]} if prev else {}

tests = now["tests"]
ran = [t for t in tests if t["result"] != "not run"]
passed = [t for t in ran if t["result"] == "pass"]
not_run = [t for t in tests if t["result"] == "not run"]


def pct(a, b):
    return f"{100 * a / b:.0f}%" if b else "n/a"


lines = [f"# RAIN nightly prompt tests, {date}", ""]
lines.append(
    f"Model {now['model']}, {now['runs_each']} run each. "
    f"**{len(passed)} of {len(ran)} passed ({pct(len(passed), len(ran))}).**"
)
if not_run:
    lines.append(f"{len(not_run)} tests didn't start before the 8 AM stop (the order changes each night, so they run on another night).")
if prev:
    p_ran = [t for t in prev["tests"] if t["result"] != "not run"]
    p_pass = [t for t in p_ran if t["result"] == "pass"]
    lines.append(
        f"Last night ({prev.get('date', '?')}): {len(p_pass)} of {len(p_ran)} ({pct(len(p_pass), len(p_ran))})."
    )
keyless = [t for t in ran if any("didn't accept the key" in f.get("evidence", "") for f in t["fails"])]
if keyless:
    lines.append(
        f"**The model's key was refused for {len(keyless)} tests**, so they never got an answer. "
        "A working key in the RAIN_EVAL_QWEN_KEY secret fixes that; "
        f"of the {len(ran) - len(keyless)} tests that did get answers, "
        f"{len(passed)} passed ({pct(len(passed), len(ran) - len(keyless))})."
    )
lines.append("")

# Drift: tests whose result changed since last night.
broke = [t for t in ran if prev_by.get(t["case"], {}).get("result") == "pass" and t["result"] == "fail" and t not in keyless]
fixed = [t for t in ran if prev_by.get(t["case"], {}).get("result") == "fail" and t["result"] == "pass"]
lines.append("## Drift since last night")
lines.append("")
if not prev:
    lines.append("First night, so nothing to compare with yet.")
elif not broke and not fixed:
    lines.append("No test changed result.")
else:
    if broke:
        lines.append(f"Started failing ({len(broke)}):")
        for t in broke:
            why = "; ".join(f["check"] for f in t["fails"][:2]) or "no reason recorded"
            lines.append(f"- {t['case']} ({t['family']}): {why}")
        lines.append("")
    if fixed:
        lines.append(f"Started passing ({len(fixed)}): " + ", ".join(t["case"] for t in fixed))
lines.append("")

# Families, with last night's rate beside.
fam = defaultdict(lambda: [0, 0])
pfam = defaultdict(lambda: [0, 0])
for t in ran:
    fam[t["family"]][1] += 1
    fam[t["family"]][0] += t["result"] == "pass"
for t in (prev["tests"] if prev else []):
    if t["result"] != "not run":
        pfam[t["family"]][1] += 1
        pfam[t["family"]][0] += t["result"] == "pass"
lines += ["## By kind of ask", "", "| Kind | Passed | Last night |", "|---|---|---|"]
for f in sorted(fam, key=lambda f: fam[f][0] / max(fam[f][1], 1)):
    p, n = fam[f]
    pp, pn = pfam.get(f, [0, 0])
    lines.append(f"| {f} | {p}/{n} ({pct(p, n)}) | {f'{pp}/{pn}' if pn else '-'} |")
lines.append("")

# Failures grouped by how they get fixed, the biggest group first.
groups = defaultdict(list)
for t in ran:
    if t["result"] != "fail":
        continue
    fails = t["fails"] or [{"check": "a run was missing", "evidence": "", "fix": "Look at the run's trace."}]
    # A test the key never reached failed for that alone.
    refused = [f for f in fails if "didn't accept the key" in f.get("evidence", "")]
    for f in refused[:1] or fails:
        groups[f["fix"]].append((t, f))
lines += ["## Failures and how to fix them", ""]
if not groups:
    lines.append("Nothing failed.")
for fix, items in sorted(groups.items(), key=lambda kv: -len(kv[1])):
    cases = sorted({t["case"] for t, _ in items})
    lines.append(f"### {len(cases)} test{'s' if len(cases) != 1 else ''}: {fix}")
    lines.append("")
    for t, f in items[:12]:
        ev = f" ({f['evidence']})" if f.get("evidence") else ""
        lines.append(f"- {t['case']}: {f['check']}{ev}")
    if len(items) > 12:
        lines.append(f"- and {len(items) - 12} more")
    lines.append("")

md = "\n".join(lines) + "\n"
(out_dir / f"{date}.md").write_text(md)
(out_dir / "latest.md").write_text(md)
now["date"] = date
(out_dir / f"{date}.json").write_text(json.dumps(now, ensure_ascii=False, indent=1))
(out_dir / "latest.json").write_text(json.dumps(now, ensure_ascii=False, indent=1))
hist = out_dir / "history.csv"
rows = list(csv.reader(hist.open())) if hist.exists() else [["date", "passed", "ran", "not_run"]]
rows = [r for r in rows if r[0] != date] + [[date, len(passed), len(ran), len(not_run)]]
with hist.open("w", newline="") as fh:
    csv.writer(fh).writerows(rows)
print(md)
