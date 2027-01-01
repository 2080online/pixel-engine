"""Runs the benchmark: one agent, one case, one fresh work folder at a time, then an exact check.

    run.py --agent claude --model claude-haiku-5-5 --reps 3            the cases, with a real agent
    run.py --agent oracle                                              the reference solutions (must all pass)
    run.py --agent null                                                no work at all (must all fail)
    run.py --list                                                      write cases.md for a review of the cases

Results go to `.claude/hillclimb/<flow>/<variant>/` in the layout that the eval report builder reads:
`results.jsonl` (one row for each case and repeat), `traces/` (the full exchange), `raw/` (the agent's own
event stream) and `errors.jsonl` (attempts that gave no result to grade: they are never scored as failures).
A run that stops can start again: finished rows are kept, and only the missing ones run.
"""

from __future__ import annotations

import argparse
import asyncio
import hashlib
import json
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import stack  # noqa: E402
import rule_cases  # noqa: E402
from tasks import CASES as EXACT, grade, rule_results  # noqa: E402

CASES = EXACT + rule_cases.CASES
BY_ID = {case.id: case for case in CASES}
GROUPS = {"all": CASES, "exact": EXACT, "rules": rule_cases.CASES}

PROJECT = HERE.parent
CLAUDE = os.environ.get("BENCH_CLAUDE", str(Path.home() / ".local/bin/claude"))
LOCK = threading.Lock()


def harness_sha() -> str:
    """One hash for the files that decide what a result means: cases, checker, runner, stack settings."""
    digest = hashlib.sha256()
    for path in sorted([*HERE.glob("*.py"), *(HERE / "stacks").glob("*.json")]):
        digest.update(path.name.encode() + b"\0" + path.read_bytes() + b"\0")
    return digest.hexdigest()[:12]


def clean_env() -> dict:
    """The environment of an agent run: the user's own, without the variables of the session that starts it."""
    return {k: v for k, v in os.environ.items() if not k.startswith(("CLAUDE", "ANTHROPIC", "MCP_", "OTEL"))}


# --- Agents ---------------------------------------------------------------------------------------------

class NotScored(Exception):
    """An attempt that gave nothing to grade. It goes to errors.jsonl with a class, never to the scores."""

    def __init__(self, kind: str, detail: str, extra: dict | None = None):
        super().__init__(detail)
        self.kind, self.detail, self.extra = kind, detail, extra or {}


def agent_oracle(args, case, built, work: Path) -> dict:
    scripts = built.oracle.get(stack.STACKS[args.stack].get("oracle", args.stack))
    if not scripts:
        raise NotScored("harness_error", f"no reference solution for the stack {args.stack}")
    start = time.monotonic()
    texts = asyncio.run(stack.run_scripts(args.stack, scripts))
    reply = built.oracle_reply(texts).strip() if built.oracle_reply else "DONE"
    trace = [{"role": "user", "content": built.prompt}]
    for script, text in zip(scripts, texts):
        trace.append({"role": "tool_call", "name": "run_script", "content": script})
        trace.append({"role": "tool_result", "content": text})
    trace.append({"role": "assistant", "content": reply})
    errors = sum(1 for text in texts if stack.is_tool_error(args.stack, "run_script", text, text.flagged))
    return {"reply": reply, "trace": trace, "model": "oracle", "usage": {}, "turns": len(scripts) + 1,
            "tool_calls": len(scripts), "tool_errors": errors, "tool_input_chars": sum(map(len, scripts)),
            "latency_s": round(time.monotonic() - start, 2), "stop_reason": "end_turn", "raw": []}


def agent_null(args, case, built, work: Path) -> dict:
    """Does nothing and says DONE: the result of an agent that claims success with no work."""
    return {"reply": "DONE", "trace": [{"role": "user", "content": built.prompt}, {"role": "assistant", "content": "DONE"}],
            "model": "null", "usage": {}, "turns": 1, "tool_calls": 0, "tool_errors": 0, "tool_input_chars": 0,
            "latency_s": 0.0, "stop_reason": "end_turn", "raw": []}


def _text_of(content) -> str:
    if isinstance(content, str):
        return content
    parts = []
    for block in content or []:
        if isinstance(block, dict):
            if block.get("type") == "text":
                parts.append(block.get("text", ""))
            elif block.get("type") == "image":
                parts.append("[image]")
    return "\n".join(parts)


def read_stream(stack_name: str, prompt: str, events: list[dict]) -> dict:
    """The trace and the counts of one agent run, from the events that Claude Code printed."""
    trace = [{"role": "user", "content": prompt}]
    models, names, tool_calls, tool_errors, input_chars, plan = set(), {}, 0, 0, 0, {}
    for event in events:
        message = event.get("message") or {}
        if event.get("type") == "rate_limit_event":
            windows = (event.get("rate_limit_info") or {}).get("unifiedWindows") or {}
            plan = {name: window.get("utilization") for name, window in windows.items()}
        elif event.get("type") == "assistant":
            if message.get("model"):
                models.add(message["model"])
            for block in message.get("content") or []:
                if block.get("type") == "text" and block.get("text"):
                    trace.append({"role": "assistant", "content": block["text"]})
                elif block.get("type") == "tool_use":
                    tool_calls += 1
                    names[block.get("id")] = block.get("name", "")
                    body = block.get("input") or {}
                    input_chars += sum(len(v) if isinstance(v, str) else len(json.dumps(v)) for v in body.values())
                    shown = body.get("script") if set(body) == {"script"} else json.dumps(body, indent=2)
                    trace.append({"role": "tool_call", "name": block.get("name", ""), "content": shown})
        elif event.get("type") == "user" and isinstance(message.get("content"), list):
            for block in message["content"]:
                if block.get("type") == "tool_result":
                    text = stack.result_text(_text_of(block.get("content")))
                    name = names.get(block.get("tool_use_id"), "")
                    if stack.is_tool_error(stack_name, name, text, bool(block.get("is_error"))):
                        tool_errors += 1
                    trace.append({"role": "tool_result", "name": name, "content": text})
    return {"trace": trace, "models": models, "tool_calls": tool_calls, "tool_errors": tool_errors,
            "tool_input_chars": input_chars, "plan_use": plan}


def forget_project_folder(work: Path) -> None:
    """Claude Code makes a folder in its project store for each work folder. Remove it when it holds no file."""
    folder = Path.home() / ".claude" / "projects" / re.sub(r"[^A-Za-z0-9]", "-", str(work))
    if not folder.is_dir() or any(p.is_file() for p in folder.rglob("*")):
        return
    for path in sorted(folder.rglob("*"), reverse=True):
        path.rmdir()
    folder.rmdir()


def agent_claude(args, case, built, work: Path) -> dict:
    """One fresh Claude Code agent with the stack's MCP tools only."""
    allowed = stack.allowed_tools(args.stack)
    command = [
        CLAUDE, "-p", built.prompt,
        "--model", args.model,
        "--effort", args.effort,
        "--output-format", "stream-json", "--verbose",
        "--mcp-config", str(stack.STACKS[args.stack]["config"]), "--strict-mcp-config",
        "--tools", "",
        "--allowedTools", ",".join(allowed),
        "--permission-prompts", "none",
        "--setting-sources", "project",
        "--no-session-persistence",
        "--exclude-dynamic-system-prompt-sections",
        "--disable-slash-commands",
        "--max-budget-usd", str(args.budget_usd),
    ]
    start = time.monotonic()
    try:
        done = subprocess.run(command, cwd=str(work), env=clean_env(), stdin=subprocess.DEVNULL,
                              capture_output=True, timeout=args.timeout_s)
    except subprocess.TimeoutExpired as stopped:
        raise NotScored("timeout", f"no result within {args.timeout_s} s",
                        {"raw": (stopped.stdout or b"").decode(errors="replace").splitlines()}) from None
    finally:
        forget_project_folder(work)
    wall = time.monotonic() - start
    lines = done.stdout.decode(errors="replace").splitlines()
    events = []
    for line in lines:
        try:
            events.append(json.loads(line))
        except ValueError:
            pass
    result = next((e for e in reversed(events) if e.get("type") == "result"), None)
    init = next((e for e in events if e.get("type") == "system" and e.get("subtype") == "init"), {})
    if result is None:
        raise NotScored("harness_error", f"the agent ended with code {done.returncode} and no result: "
                        + (done.stderr.decode(errors="replace")[-400:] or "".join(lines)[-400:]), {"raw": lines})
    usage = result.get("usage") or {}
    extra = {"raw": lines, "model": args.model, "usage": usage, "cli_cost_usd": result.get("total_cost_usd")}

    extra_tools = [name for name in init.get("tools", []) if name not in allowed]
    if extra_tools:
        raise NotScored("harness_error", f"the agent had tools outside the stack: {extra_tools[:6]}", extra)
    failed = [s.get("name") for s in init.get("mcp_servers", []) if s.get("status") not in ("connected", None)]
    if failed:
        raise NotScored("harness_error", f"MCP server not connected: {failed}", extra)

    seen = read_stream(args.stack, built.prompt, events)
    trace, models = seen["trace"], seen["models"]
    wrong = [m for m in models if not m.startswith(args.model) and m != "<synthetic>"]
    if wrong:
        raise NotScored("served_model_mismatch", f"asked for {args.model}, served by {sorted(models)}", extra)
    subtype = result.get("subtype")
    if subtype != "success" or result.get("is_error"):
        kind = "budget_cap" if "budget" in str(subtype) else "harness_error"
        raise NotScored(kind, f"the agent ended with {subtype}: {str(result.get('result'))[:300]}", extra)
    return {"reply": result.get("result") or "", "trace": trace, "model": sorted(models)[0] if models else args.model,
            "usage": {k: usage.get(k, 0) for k in ("input_tokens", "output_tokens", "cache_read_input_tokens",
                                                   "cache_creation_input_tokens")},
            "turns": result.get("num_turns"), "tool_calls": seen["tool_calls"], "tool_errors": seen["tool_errors"],
            "tool_input_chars": seen["tool_input_chars"], "plan_use": seen["plan_use"],
            "latency_s": round((result.get("duration_ms") or wall * 1000) / 1000, 2),
            "api_s": round((result.get("duration_api_ms") or 0) / 1000, 2), "wall_s": round(wall, 2),
            "cli_cost_usd": result.get("total_cost_usd"), "stop_reason": result.get("stop_reason") or subtype,
            "raw": lines}


AGENTS = {"claude": agent_claude, "oracle": agent_oracle, "null": agent_null}


# --- One case and repeat ---------------------------------------------------------------------------------

PLAN = {"five_hour": 0.0}


def run_one(args, out: Path, case, rep: int, sha: str) -> str:
    key = f"{case.id}_rep{rep}"
    if PLAN["five_hour"] >= args.stop_at_plan_use:
        return f"{key}: not started (the plan's five-hour window is at {PLAN['five_hour']:.0%})"
    attempts, last = 0, None
    while attempts < args.attempts:
        attempts += 1
        work = Path(tempfile.mkdtemp(prefix=f"{case.id}-r{rep}-", dir=args.work_root))
        try:
            built = case.build(work)
            outcome = AGENTS[args.agent](args, case, built, work)
            passed, explanation = grade(built, work, outcome["reply"])
            by_rule = {name: not text for name, text in rule_results(built).items()}
        except NotScored as failure:
            last = failure
            row = {"prompt_id": case.id, "rep": rep, "class": failure.kind, "detail": failure.detail,
                   "attempt": attempts, "model": failure.extra.get("model"), "usage": failure.extra.get("usage"),
                   "cli_cost_usd": failure.extra.get("cli_cost_usd")}
            with LOCK:
                with open(out / "errors.jsonl", "a") as f:
                    f.write(json.dumps(row) + "\n")
                if failure.extra.get("raw"):
                    (out / "raw").mkdir(exist_ok=True)
                    (out / "raw" / f"{key}_attempt{attempts}_error.jsonl").write_text("\n".join(failure.extra["raw"]) + "\n")
            shutil.rmtree(work, ignore_errors=True)
            if failure.kind in ("timeout", "budget_cap", "served_model_mismatch") or attempts >= args.attempts:
                break
            time.sleep(5 + random.random() * 10)
            continue
        raw = outcome.pop("raw")
        trace = outcome.pop("trace")
        PLAN["five_hour"] = max(PLAN["five_hour"], (outcome.get("plan_use") or {}).get("five_hour") or 0.0)
        reply = outcome.pop("reply")
        row = {
            "prompt_id": case.id, "prompt": built.prompt, "tags": case.tags, "rep": rep, "status": "ok",
            "grade": {"pass": 1.0 if passed else 0.0}, "explanation": {"pass": explanation},
            **outcome,
            "meta": {"stack": args.stack, "agent": args.agent, "effort": args.effort, "harness": sha,
                     "attempts": attempts, "reply": reply[:2000], "checked": built.checked, "rules": by_rule,
                     "work": None if passed and not args.keep_work else str(work)},
        }
        if args.agent == "claude":
            missing = [k for k in ("turns", "latency_s") if not row.get(k)] + \
                      [k for k in ("input_tokens", "output_tokens") if not row["usage"].get(k)]
            if missing:  # A zero here is a broken runner, not a measurement.
                raise RuntimeError(f"{key}: the agent's result has no value for {missing}")
        with LOCK:
            (out / "traces").mkdir(exist_ok=True)
            (out / "traces" / f"{key}.json").write_text(json.dumps(trace, indent=1))
            if raw:
                (out / "raw").mkdir(exist_ok=True)
                (out / "raw" / f"{key}.jsonl").write_text("\n".join(raw) + "\n")
            with open(out / "results.jsonl", "a") as f:
                f.write(json.dumps(row) + "\n")
        # The work folder of a failed case stays, so that the failure can be looked at.
        if passed and not args.keep_work:
            shutil.rmtree(work, ignore_errors=True)
        return f"{key}: {'pass' if passed else 'FAIL'}" + ("" if passed else f" ({explanation[:160]}) [{work}]")
    return f"{key}: not scored ({last.kind}: {last.detail[:160]})"


def write_cases_md() -> Path:
    """All cases in one file for a review: a table, then each prompt in full."""
    work = Path(tempfile.mkdtemp(prefix="cases-"))
    lines = ["# Benchmark cases", "", f"{len(CASES)} cases. Each prompt is shown as the agent gets it, "
             "with `/work` for the path of its work folder.", "", "| id | group | task | what is checked |", "| - | - | - | - |"]
    bodies = []
    for case in CASES:
        folder = work / case.id
        folder.mkdir()
        built = case.build(folder)
        lines.append(f"| {case.id} | {case.tags[0]} | {case.title} | {built.checked} |")
        bodies += ["", f"## {case.id}", "", "`````text", built.prompt.replace(str(folder), "/work"), "`````"]
    shutil.rmtree(work, ignore_errors=True)
    target = HERE / "cases.md"
    target.write_text("\n".join(lines + bodies) + "\n")
    return target


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--agent", choices=sorted(AGENTS), default="claude")
    parser.add_argument("--stack", choices=sorted(stack.STACKS), default="libresprite")
    parser.add_argument("--model", default="claude-haiku-5-5")
    parser.add_argument("--effort", default="medium")
    parser.add_argument("--variant", default="baseline")
    parser.add_argument("--flow", default=None, help="folder name under .claude/hillclimb (default: from the agent and model)")
    parser.add_argument("--cases", default="all", help="all, exact (each pixel is given), rules (the agent chooses pixels), or case ids separated by commas")
    parser.add_argument("--reps", type=int, default=1)
    parser.add_argument("--concurrency", type=int, default=1)
    parser.add_argument("--attempts", type=int, default=2, help="tries for a case that gave no result to grade")
    parser.add_argument("--timeout-s", type=float, default=600)
    parser.add_argument("--budget-usd", type=float, default=1.0, help="cost cap of one agent run")
    parser.add_argument("--stop-at-plan-use", type=float, default=0.6,
                        help="start no new run when the plan's five-hour window is used this far (0 to 1)")
    parser.add_argument("--work-root", default=None)
    parser.add_argument("--keep-work", action="store_true")
    parser.add_argument("--new-harness", action="store_true", help="accept that the cases or the checker changed")
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--reparse", default=None, help="a results folder: count its saved streams again")
    args = parser.parse_args()

    if args.list:
        print(write_cases_md())
        return
    if args.reparse:
        folder = Path(args.reparse)
        rows = [json.loads(line) for line in (folder / "results.jsonl").read_text().splitlines()]
        for row in rows:
            raw = folder / "raw" / f"{row['prompt_id']}_rep{row['rep']}.jsonl"
            if not raw.is_file():
                continue
            events = [json.loads(line) for line in raw.read_text().splitlines() if line.startswith("{")]
            seen = read_stream(row["meta"]["stack"], row["prompt"], events)
            row.update({k: seen[k] for k in ("tool_calls", "tool_errors", "tool_input_chars", "plan_use")})
            (folder / "traces" / f"{row['prompt_id']}_rep{row['rep']}.json").write_text(json.dumps(seen["trace"], indent=1))
        (folder / "results.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows))
        print(f"read {len(rows)} rows again from their saved streams")
        return
    cases = GROUPS[args.cases] if args.cases in GROUPS else [BY_ID[name] for name in args.cases.split(",")]
    flow = args.flow or ("art-tool-" + (args.model.replace("claude-", "") if args.agent == "claude" else f"selftest-{args.agent}"))
    root = PROJECT / ".claude" / "hillclimb" / flow
    out = root / args.variant
    out.mkdir(parents=True, exist_ok=True)
    args.work_root = args.work_root or str(Path(tempfile.gettempdir()) / "art-bench")
    Path(args.work_root).mkdir(parents=True, exist_ok=True)

    sha = harness_sha()
    state_path = root / "_state.json"
    state = json.loads(state_path.read_text()) if state_path.is_file() else {}
    if state.get("harness") not in (None, sha) and not args.new_harness:
        sys.exit(f"The cases or the checker changed since this flow started (harness {state['harness']} -> {sha}). "
                 "Results of different harnesses do not compare. Use another --flow, or pass --new-harness.")
    state.update({
        "harness": sha,
        "metrics": [{"id": "pass", "label": "Pass", "kind": "binary"}],
        "perf_fields": [{"id": "turns", "label": "Turns"}, {"id": "tool_calls", "label": "Tool calls"},
                        {"id": "tool_errors", "label": "Tool errors"}, {"id": "tool_input_chars", "label": "Input chars"},
                        {"id": "latency_s", "label": "Time", "unit": "s"}, {"id": "cost_usd", "label": "Cost"}],
    })
    state_path.write_text(json.dumps(state, indent=1) + "\n")

    done = set()
    results = out / "results.jsonl"
    if results.is_file():
        for line in results.read_text().splitlines():
            row = json.loads(line)
            done.add((row["prompt_id"], row["rep"]))
    todo = [(case, rep) for case in cases for rep in range(args.reps) if (case.id, rep) not in done]
    print(f"flow {flow}/{args.variant}: {len(todo)} to run, {len(done)} done before; agent {args.agent}"
          + (f", model {args.model}, effort {args.effort}" if args.agent == "claude" else "") + f"; harness {sha}")
    with ThreadPoolExecutor(max_workers=args.concurrency) as pool:
        for line in pool.map(lambda item: run_one(args, out, item[0], item[1], sha), todo):
            print(line, flush=True)


if __name__ == "__main__":
    main()
