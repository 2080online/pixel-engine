# Benchmark

`bench/` measures how an agent does art tasks with a stack of art tools. Each run is a fresh Claude Code agent that has the stack's MCP tools only. The check is exact: every pixel of each result, files that must not change, and the exact reply.

- `bench/cases.md`: the 25 cases, with each prompt. 18 cases give each pixel (`--cases exact`). 7 cases give rules and the agent chooses the pixels (`--cases rules`, added 2026-12-08; base line: Haiku 20 of 21, Fable 21 of 21): the checker gives pass or fail for each rule.
- `bench/rule_cases.py`: the 7 cases with rules, each with a reference solution and one spoiled result for each rule.
- `bench/tasks.py`: the cases and the checker.
- `bench/run.py`: the runner.
- `bench/selftest.py`: the proof that the checker can fail.
- `bench/tools/report.py`: tables from the result rows.

```bash
# The reference solutions: all must pass.
uv run --no-project --with 'mcp<2' python bench/run.py --agent oracle
# An agent that does nothing: all must fail.
uv run --no-project --with 'mcp<2' python bench/run.py --agent null
# The same two proofs for the engine. `--stack pixel-engine` runs the reference scripts of the LibreSprite stack with no change.
cargo build --release
uv run --no-project --with 'mcp<2' python bench/run.py --agent oracle --stack pixel-engine --flow art-tool-selftest-oracle-pixel-engine
uv run --no-project --with 'mcp<2' python bench/run.py --agent null --stack pixel-engine --flow art-tool-selftest-null-pixel-engine
# Each result spoiled in a small way: all must fail.
uv run --no-project --with 'mcp<2' python bench/selftest.py
# Real agents. They use the plan of the signed-in Claude Code account.
uv run --no-project --with 'mcp<2' python bench/run.py --agent claude --model claude-haiku-5-5 --reps 3 --concurrency 3
# Tables.
uv run --no-project python bench/tools/report.py .claude/hillclimb/art-tool-haiku-5-5 --cases
```

The paths of the programs come from variables. `BENCH_PIXEL_ENGINE_BIN` is the engine binary (default: `target/release/pixel-engine` of this repository). `BENCH_LIBRESPRITE_BIN` is the LibreSprite binary (default: `libresprite` on the `PATH`); the layered-file cases need it as the reference reader. `BENCH_LIBRESPRITE_MCP` is the folder of the LibreSprite MCP server, for the `libresprite` stack only; it has no default. `bench/stacks/*.json` name these variables as `${NAME}`.

## Baseline, 2026-12-07

The LibreSprite stack is the LibreSprite fork `86d1cfe9e` and MCP server `9b67d5b`. Medium effort, 18 cases, 3 repeats.

| Model | Pass | Runs with a tool error | Tool calls | Output tokens | Time |
| --- | --- | --- | --- | --- | --- |
| Claude Haiku 5.5 | 54 of 54 | 14 | 3 | 1,378 | 16 s |
| Claude Fable 5.2 | 54 of 54 | 1 | 4 | 868 | 11 s |

Tool calls, output tokens and time are medians for one run. The result rows are in `.claude/hillclimb/art-tool-*/baseline/results.jsonl`.

## The engine on the reference scripts, 2026-12-08

No agent ran. The 18 reference scripts of the LibreSprite stack ran through each MCP server with no change.

| Stack | Pass | Tool errors | Time for the 18 scripts |
| --- | --- | --- | --- |
| The LibreSprite stack | 18 of 18 | 0 | 20.4 s |
| The engine | 18 of 18 | 0 | 1.2 s |

The empty agent fails 18 of 18 on the engine. The stack entry changed `bench/stack.py` and `bench/run.py`, so the harness hash is new (`8345577d911c`). The cases and the checker (`bench/tasks.py`, `bench/png.py`) did not change.


## The engine with agents, 2026-12-08

Engine commit `3bbee54`. The design of the baseline: medium effort, 18 cases, 3 repeats, Claude Code 2.1.331. The cases and the checker are those of the baseline. The harness hash is `8345577d911c` (the baseline: `414c5a5436dc`), because the stack entry was added.

| Model | Stack | Pass | Runs with a tool error | Turns | Tool calls | Total tokens (mean) | Output tokens | Runs with `get_docs` | Cost at list price |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Claude Haiku 5.5 | The LibreSprite stack | 54 of 54 | 14 | 4 | 3 | 46,688 | 1,378 | 54 | 0.15 USD |
| Claude Haiku 5.5 | The engine | 54 of 54 | 11 | 3 | 2 | 24,723 | 1,177 | 16 | 0.09 USD |
| Claude Fable 5.2 | The LibreSprite stack | 54 of 54 | 1 | 5 | 4 | 33,618 | 868 | 54 | 8.67 USD |
| Claude Fable 5.2 | The engine | 54 of 54 | 0 | 2 | 1 | 15,964 | 518 | 0 | 3.86 USD |

Turns, tool calls and output tokens are medians for one run. Total tokens are input, cached input and output of one run.

- For both models the pass rate is not lower, and turns and tokens are not higher.
- Fable 5.2 on the engine: 56 tool calls in 54 runs, all `run_script`. It made no `get_docs` call and no `view_sprite` call.
- Haiku 5.5 on the engine: 10 of its 12 tool errors have one cause. The script has `const sprite = command.NewFile(...)` and then calls a method of `sprite`. `command.NewFile` returns nothing, as in LibreSprite. The description showed the correct form. After this batch, `command.NewFile` was changed to return the sprite: see the next table.
- Time is not compared. The time for one output token changed between the two days (Haiku 5.5: 10 ms, then 23 ms), so the service speed changed.
- The batch does not separate the effect of the engine from the effect of the description.
- The pass rate was at its maximum in the baseline. The benchmark cannot show a higher pass rate. No case needs a drawing tool or a selection tool.

Haiku 5.5 again on engine commit `6b11da8`, where `command.NewFile` returns the sprite. The same design, 54 runs, the same day.

| Engine | Pass | Runs with a tool error | Tool errors | Turns | Tool calls | Total tokens (mean) | Output tokens | Runs with `get_docs` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `3bbee54` | 54 of 54 | 11 | 12 | 3 | 2 | 24,723 | 1,177 | 16 |
| `6b11da8` | 54 of 54 | 1 | 1 | 3 | 2 | 22,333 | 1,223 | 11 |

- No run has the error from `command.NewFile`. The one tool error is `sprite.activeImage`, a name that the engine does not have.
- The difference in tokens (10%) is smaller than the spread of the runs (standard deviation: about 9,000). It is not evidence.
- Fable 5.2 did not run again: it had no tool error.

The result rows are in `.claude/hillclimb/art-tool-*-pixel-engine*/baseline/results.jsonl`.

## The engine's own MCP server with agents, 2026-12-09

One Haiku 5.5 batch on engine commit `814925f` (the MCP server without `rmcp`), against the batch of `d703cbf` (the change report and the shorter route to the first script). Medium effort, 25 cases, 3 repeats, 75 runs, Claude Code 2.1.331 in both. Harness `49da4dff4e32`: the stack passes `--allow-all`, so the agents see the same server. The selftest gave 25 of 25 cases sound, and the reference solutions passed 25 of 25 through the new server.

| Measure | 18 cases before | 18 cases now | 7 rule cases before | 7 rule cases now | All 25 before | All 25 now |
| --- | --- | --- | --- | --- | --- | --- |
| Runs that pass | 54 of 54 | 54 of 54 | 21 of 21 | 21 of 21 | 75 of 75 | 75 of 75 |
| Tokens for each run, mean | 21,273 | 20,486 | 27,361 | 28,145 | 22,978 | 22,630 |
| Cache writes for each run, mean | 3,942 | 3,940 | 6,317 | 6,454 | 4,607 | 4,644 |
| Tool calls for each run, mean | 1.81 | 1.76 | 1.95 | 2.05 | 1.85 | 1.84 |
| Tool errors | 2 | 1 | 0 | 2 | 2 | 3 |
| Cost at list price | 0.085 USD | 0.082 USD | 0.065 USD | 0.067 USD | 0.150 USD | 0.149 USD |

- No measurable change in tokens: -1.5 % on all 25 cases. One case moves by up to 38 % between the two batches, in both directions, so a change of a few per cent is noise.
- The tool definitions are the same bytes as before (the tool list is 5,002 bytes from both servers). The cache writes, where the tool definitions go, differ by under 1 %.
- The 3 tool errors are script errors that the engine reported, not errors of the server: twice `image.grid()` (the engine has `sprite.grid()`), once a script's own `throw`.
- With the new server, Claude Code connects with the revision 2025-11-25 (`protocolEra: legacy`). Before, it connected with 2026-07-28. The batch shows no effect of this on the agents.

The result rows are in `.claude/hillclimb/art-tool-haiku-5-5-gpl/baseline/results.jsonl`. The run of the reference solutions is a trial run: `.gitignore` keeps it out.

## The change report, 2026-12-08

Cost, estimated on the reference solutions of the 25 benchmark cases at 750 picture pixels for each token: the change pictures add about 1,300 tokens in all, to about 5,400 tokens of pictures before. 11 of 25 cases get one. A Haiku 5.5 batch with this change and a shorter route to the first script (2026-12-08): 54 of 54 on the 18 older cases, 21,273 tokens for each run (22,333 before), 2 runs with `get_docs` (11 before).
