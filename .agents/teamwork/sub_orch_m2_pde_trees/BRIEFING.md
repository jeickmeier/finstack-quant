# Briefing — Milestone M2 (`sub_orch_m2_pde_trees`)

- **Current Phase**: Iteration 1 — Steps c, d, e (5-Way Parallel Verification Wave Running)
- **Current Iteration**: `1`
- **Cumulative Subagent Spawns**: `9` (Succession threshold: `>= 20`)
- **Heartbeat Cron**: Not available in toolset (using reactive wakeup on subagent messages)

## Active & Retired Subagents

| Iteration | Step | Role | State Folder | Conv ID | Status |
|---|---|---|---|---|---|
| 1 | a | PDE Solvers Deep Explorer | `m2_iter1_explorer_1` | `80362979c38a727d6400f10c9bb6967e` | COMPLETED (retired) |
| 1 | a | 2F & Binomial Tree Explorer | `m2_iter1_explorer_2` | `06ec767a397c185530d7f1943fe5d762` | COMPLETED (retired) |
| 1 | a | HW1F/ShortRate & Guardrails Explorer | `m2_iter1_explorer_3` | `d0caf61115604f0326efa0eedf0e1c44` | COMPLETED (retired) |
| 1 | b | M2 PDE & Trees Worker | `m2_iter1_worker` | `effb4d61a475d3ab1bbb185e1b5c0dfd` | COMPLETED (retired) |
| 1 | c | M2 Iter1 Reviewer 1 (Primary) | `m2_iter1_reviewer_1` | `ac747596a32bd58f144254d042fde222` | RUNNING |
| 1 | c | M2 Iter1 Reviewer 2 (Code/API) | `m2_iter1_reviewer_2` | `9a49f65093cde2e54eb5740ea45d337e` | RUNNING |
| 1 | d | M2 Iter1 Challenger 1 (Numerical) | `m2_iter1_challenger_1` | `5f4167e5d1aa7b8d5625af604eec5135` | RUNNING |
| 1 | d | M2 Iter1 Challenger 2 (Perf/Bench) | `m2_iter1_challenger_2` | `91e1d1fa5c2d4020a071c0f836293aaa` | RUNNING |
| 1 | e | M2 Iter1 Forensic Auditor | `m2_iter1_auditor` | `517029fb80e55e97e45e3a387a384856` | RUNNING |

## Key Context Inherited from M0 & M1
- Frozen `pre-opt` canonical 688-file sorted `sha256sum`: `f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c`; OS kernel `st_ctime_ns == st_mtime_ns <= 2026-12-07T02:39:22.227863Z`.
- M1 lessons to enforce upfront in M2:
  1. Every cached runtime field or prepared structure MUST guard against mutation/process swap and deserialize cleanly (`#[serde(skip)]` + `#[schemars(skip)]` if `JsonSchema` is derived).
  2. Watch zero/boundary/extreme inputs (`n == 0`, degenerate grids, negative/zero rates, extreme hazard rates, NaN/Inf validation before fast paths).
  3. Watch `check_loc.py` hard cap (`<= 2,000` prod LOC, especially `trees/two_factor_rates_credit/pricing.rs`).
  4. Verify `check_public_api_input_docs.py -p finstack-quant-models` alongside `rust-lint-crate`, `check_lint_suppressions.py`, `check_loc.py`, `check_ui_boundary.py`.
  5. Maintain exact bit-pin preservation (`STEPPER_PIN`/`LINUX_STEPPER_PIN`, `binomial_tree_prices_are_bit_pinned`, `kink_smoothing`).
