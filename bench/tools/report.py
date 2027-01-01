"""Prints the numbers of one or more result sets as tables, computed from the rows on disk.

    report.py <flow folder> [<flow folder> ...] [--variant baseline] [--cases]

A flow folder is `.claude/hillclimb/<flow>`. Each number comes from `results.jsonl`, `errors.jsonl` and
`traces/`: nothing is typed in. Runs that gave nothing to grade are counted apart from the scores.
"""

from __future__ import annotations

import argparse
import collections
import json
import math
import re
import statistics
from pathlib import Path


def wilson(k: int, n: int) -> tuple[float, float]:
    """The 95% interval of a pass rate."""
    if n == 0:
        return (0.0, 1.0)
    z, p = 1.96, k / n
    centre = (p + z * z / (2 * n)) / (1 + z * z / n)
    half = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / (1 + z * z / n)
    return (max(0.0, centre - half), min(1.0, centre + half))


def med(values) -> float:
    values = [v for v in values if v is not None]
    return statistics.median(values) if values else float("nan")


def fmt(value: float) -> str:
    return "-" if value != value else (f"{value:,.0f}" if abs(value) >= 100 or value == int(value) else f"{value:.1f}")


def load(flow: Path, variant: str) -> tuple[list[dict], list[dict], dict]:
    folder = flow / variant
    rows = [json.loads(line) for line in (folder / "results.jsonl").read_text().splitlines()] if (folder / "results.jsonl").is_file() else []
    errors = [json.loads(line) for line in (folder / "errors.jsonl").read_text().splitlines()] if (folder / "errors.jsonl").is_file() else []
    tools = collections.Counter()
    messages = collections.Counter()
    for row in rows:
        trace = folder / "traces" / f"{row['prompt_id']}_rep{row['rep']}.json"
        if not trace.is_file():
            continue
        for turn in json.loads(trace.read_text()):
            name = (turn.get("name") or "").split("__")[-1]
            if turn["role"] == "tool_call":
                tools[name] += 1
            elif turn["role"] == "tool_result" and name == "run_script":
                found = re.search(r"(?:^|\n)(Error in script: [^\n]*)", turn["content"])
                if found:
                    text = re.sub(r"/\S+", "<path>", found.group(1))
                    messages[re.sub(r" \(line \d+\)$", "", text)[:110]] += 1
    return rows, errors, {"tools": tools, "messages": messages}


def tokens(row: dict) -> int:
    usage = row.get("usage") or {}
    return sum(usage.get(k, 0) for k in ("input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"))


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("flows", nargs="+")
    parser.add_argument("--variant", default="baseline")
    parser.add_argument("--cases", action="store_true", help="also print one line for each case")
    args = parser.parse_args()

    loaded = []
    print("| result set | model | scored | pass | 95% interval | not scored | tool calls | runs with a tool error | turns | input chars | output tokens | tokens read | time s | cost |")
    print("| - | - | - | - | - | - | - | - | - | - | - | - | - | - |")
    for name in args.flows:
        flow = Path(name)
        rows, errors, extra = load(flow, args.variant)
        loaded.append((flow, rows, errors, extra))
        n = len(rows)
        k = sum(1 for row in rows if row["grade"]["pass"] == 1.0)
        low, high = wilson(k, n)
        scored = {(row["prompt_id"], row["rep"]) for row in rows}
        lost = collections.Counter(e["class"] for e in errors if (e["prompt_id"], e["rep"]) not in scored)
        with_error = sum(1 for row in rows if row.get("tool_errors"))
        cost = sum(row.get("cli_cost_usd") or 0 for row in rows) + sum(e.get("cli_cost_usd") or 0 for e in errors)
        models = sorted({row["model"] for row in rows})
        print(f"| {flow.name}/{args.variant} | {', '.join(models)} | {n} | {k} ({k / n:.0%}) | {low:.0%} to {high:.0%} | "
              f"{dict(lost) if lost else 0} | {fmt(med(r['tool_calls'] for r in rows))} | {with_error} ({with_error / n:.0%}) | "
              f"{fmt(med(r['turns'] for r in rows))} | {fmt(med(r['tool_input_chars'] for r in rows))} | "
              f"{fmt(med((r.get('usage') or {}).get('output_tokens') for r in rows))} | {fmt(med(tokens(r) for r in rows))} | "
              f"{fmt(med(r['latency_s'] for r in rows))} | ${cost:.2f} |" if n else f"| {flow.name} | - | 0 | - | - | {dict(lost)} | | | | | | | | |")
    print("\nMedians for each run. \"Tokens read\" is input with cache reads and cache writes. Cost is the command line's own figure at API prices.")

    for flow, rows, errors, extra in loaded:
        print(f"\n### {flow.name}")
        total = sum(extra["tools"].values()) or 1
        print("Tool calls by tool: " + ", ".join(f"{name} {count} ({count / total:.0%})" for name, count in extra["tools"].most_common()))
        if extra["messages"]:
            print("Script errors that the tool returned:")
            for text, count in extra["messages"].most_common(8):
                print(f"- {count}x `{text}`")
        failed = [row for row in rows if row["grade"]["pass"] != 1.0]
        if failed:
            print("Failed runs:")
            for row in failed:
                print(f"- {row['prompt_id']} rep {row['rep']}: {row['explanation']['pass'][:230]}")
        if errors:
            print("Attempts that gave nothing to grade:")
            for e in errors:
                print(f"- {e['prompt_id']} rep {e['rep']} attempt {e['attempt']}: {e['class']}: {e['detail'][:160]}")
        groups = collections.defaultdict(list)
        for row in rows:
            groups[row["tags"][0]].append(row)
        print("\n| group | runs | pass | tool calls | runs with a tool error | input chars | output tokens | time s |")
        print("| - | - | - | - | - | - | - | - |")
        for group, items in sorted(groups.items()):
            k = sum(1 for r in items if r["grade"]["pass"] == 1.0)
            print(f"| {group} | {len(items)} | {k} | {fmt(med(r['tool_calls'] for r in items))} | {sum(1 for r in items if r.get('tool_errors'))} | "
                  f"{fmt(med(r['tool_input_chars'] for r in items))} | {fmt(med((r.get('usage') or {}).get('output_tokens') for r in items))} | {fmt(med(r['latency_s'] for r in items))} |")
        if args.cases:
            cases = collections.defaultdict(list)
            for row in rows:
                cases[row["prompt_id"]].append(row)
            print("\n| case | pass | tool calls | tool errors | input chars | output tokens | time s |")
            print("| - | - | - | - | - | - | - |")
            for case, items in sorted(cases.items()):
                k = sum(1 for r in items if r["grade"]["pass"] == 1.0)
                print(f"| {case} | {k}/{len(items)} | {fmt(med(r['tool_calls'] for r in items))} | {sum(r.get('tool_errors') or 0 for r in items)} | "
                      f"{fmt(med(r['tool_input_chars'] for r in items))} | {fmt(med((r.get('usage') or {}).get('output_tokens') for r in items))} | {fmt(med(r['latency_s'] for r in items))} |")


if __name__ == "__main__":
    main()
