"""Proves that the checker can fail: each case is solved by its reference solution, then spoiled in small ways.

    selftest.py [--stack libresprite] [--work-root DIR]

For each case the correct result must pass. Then each of these must fail:
  - no work at all (the fixtures as they are, and the reply DONE)
  - one pixel of each expected picture changed
  - one pixel of each file that must not change changed
  - a wrong reply (the number plus one, or one wrong character of the grid)
  - a layered file with one layer renamed, and with one layer's visibility flipped
  - for a case with rules: one spoiled result for each rule, and that rule must be the one that fails
"""

from __future__ import annotations

import argparse
import asyncio
import shutil
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import stack  # noqa: E402
from png import read_png, write_png  # noqa: E402
import rule_cases  # noqa: E402
from tasks import CASES as EXACT, grade, rule_results  # noqa: E402

CASES = EXACT + rule_cases.CASES


def flip_pixel(path: Path) -> None:
    img = read_png(path)
    x, y = img.w // 2, img.h // 2
    r, g, b, a = img.px[y][x]
    img.px[y][x] = ((r + 97) % 256, g, b, 255)
    write_png(path, img)


def engine_passes(binary: str, root: Path, work: Path, entry) -> bool:
    """One rule through `pixel-engine check`. The base files are in a folder beside the work folder."""
    import json
    import subprocess

    file, rule, bases = entry
    folder = root / "engine-check"
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir()
    for name, img in bases.items():
        write_png(folder / name, img)
    (folder / "rules.json").write_text(json.dumps({"file": str(work / file), "rules": [rule]}))
    done = subprocess.run([binary, "check", str(folder / "rules.json")], capture_output=True)
    if done.returncode not in (0, 1):
        raise RuntimeError(f"pixel-engine check: {done.stderr.decode()}")
    return done.returncode == 0


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--stack", default="libresprite")
    parser.add_argument("--work-root", default=None)
    parser.add_argument("--cases", default="all", help="all, exact or rules")
    args = parser.parse_args()
    root = Path(args.work_root or tempfile.gettempdir()) / "art-bench-selftest"
    shutil.rmtree(root, ignore_errors=True)
    root.mkdir(parents=True)

    bad = 0
    engine_total = [0]
    spoiled_total = 0
    oracle = stack.STACKS[args.stack].get("oracle", args.stack)
    chosen = {"all": CASES, "exact": EXACT, "rules": rule_cases.CASES}[args.cases]
    for case in chosen:
        # The fixtures as they are: an agent that does nothing.
        idle = root / f"{case.id}-idle"
        idle.mkdir()
        built_idle = case.build(idle)
        idle_pass, _ = grade(built_idle, idle, "DONE")

        solved = root / f"{case.id}-solved"
        solved.mkdir()
        built = case.build(solved)
        texts = asyncio.run(stack.run_scripts(args.stack, built.oracle[oracle]))
        reply = built.oracle_reply(texts).strip() if built.oracle_reply else "DONE"
        ok, why = grade(built, solved, reply)

        spoiled = []  # (what was spoiled, did the checker still pass?)
        # The engine's own check must agree with this checker: the solved result passes each rule that both
        # have, and the spoiled result of such a rule fails it.
        binary = stack.server_entry("pixel-engine")["command"]
        for name, entry in built.engine.items():
            engine_total[0] += 1
            if not engine_passes(binary, root, solved, entry):
                ok, why = False, f"pixel-engine check fails the rule \"{name}\" on the correct result"

        def attempt(label: str, change, new_reply: str | None = None, rule: str | None = None) -> None:
            # A copy of the solved folder under the same name, so that the paths in the checker still fit.
            keep = root / f"{case.id}-keep"
            shutil.copytree(solved, keep)
            try:
                change(solved)
                passed, _ = grade(built, solved, reply if new_reply is None else new_reply)
                # A spoiled result of a case with rules must break the rule that it aims at.
                missed = rule is not None and not rule_results(built)[rule]
                if rule in built.engine and engine_passes(binary, root, solved, built.engine[rule]):
                    missed = True  # The engine's check did not catch what this checker caught.
                spoiled.append((label, passed or missed))
            finally:
                shutil.rmtree(solved)
                keep.rename(solved)

        for name in built.files:
            attempt(f"one pixel of {name}", lambda w, n=name: flip_pixel(w / n))
        for name in built.unchanged:
            attempt(f"one pixel of {name} (must not change)", lambda w, n=name: flip_pixel(w / n))
        named = [name for name, _ in built.rules]
        assert sorted(named) == sorted(name for name, _ in built.spoilers), f"{case.id}: each rule needs one spoiled result"
        for name, change in built.spoilers:
            attempt(f"rule \"{name}\"", change, rule=name)
        if built.answer is not None:
            if reply.strip().isdigit():
                attempt("the number plus one", lambda w: None, str(int(reply) + 1))
                attempt("no number", lambda w: None, "DONE")
            else:
                lines = reply.splitlines()
                wrong = lines[:]
                wrong[5] = ("k" if wrong[5][3] != "k" else "r").join([wrong[5][:3], wrong[5][4:]])
                attempt("one wrong character", lambda w: None, "\n".join(wrong))
                attempt("15 lines", lambda w: None, "\n".join(lines[:15]))
        if built.layered is not None:
            ase = next(p for p in solved.iterdir() if p.suffix == ".ase")

            def rename(w: Path, name=ase.name) -> None:
                got = stack.read_layers(w / name)
                layers = [(layer["name"], layer["img"], layer["visible"]) for layer in got["layers"]]
                layers[-1] = (layers[-1][0] + "2", layers[-1][1], layers[-1][2])
                (w / name).unlink()
                stack.write_layers(w / name, got["size"][0], got["size"][1], layers)

            def flip_visible(w: Path, name=ase.name) -> None:
                got = stack.read_layers(w / name)
                layers = [(layer["name"], layer["img"], layer["visible"]) for layer in got["layers"]]
                layers[-1] = (layers[-1][0], layers[-1][1], not layers[-1][2])
                (w / name).unlink()
                stack.write_layers(w / name, got["size"][0], got["size"][1], layers)

            def layer_pixel(w: Path, name=ase.name) -> None:
                got = stack.read_layers(w / name)
                layers = [(layer["name"], layer["img"], layer["visible"]) for layer in got["layers"]]
                layers[0][1].px[8][8] = (1, 2, 3, 255)
                (w / name).unlink()
                stack.write_layers(w / name, got["size"][0], got["size"][1], layers)

            attempt("a layer renamed", rename)
            attempt("a layer's visibility flipped", flip_visible)
            attempt("one pixel of the bottom layer", layer_pixel)

        slipped = [label for label, passed in spoiled if passed]
        spoiled_total += len(spoiled)
        fine = ok and not idle_pass and not slipped
        bad += 0 if fine else 1
        print(f"{'ok  ' if fine else 'BAD '} {case.id}: correct result {'passes' if ok else 'FAILS: ' + why[:120]}; "
              f"no work {'PASSES' if idle_pass else 'fails'}; {len(spoiled) - len(slipped)} of {len(spoiled)} spoiled results fail"
              + (f"; NOT CAUGHT: {slipped}" if slipped else ""))
    print(f"{len(chosen) - bad} of {len(chosen)} cases are sound; {spoiled_total} spoiled results tried; "
          f"{engine_total[0]} rules compared with pixel-engine check")
    shutil.rmtree(root, ignore_errors=True)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
