# BRIEFING — 2026-12-07T00:18:00Z

## Mission
Optimize `finstack-quant-models` crate performance against benchmarks and add additional benchmarks as necessary, verified with genuine before/after Criterion evidence, full tests/lints, and independent audit.

## 🔒 My Identity
- Archetype: teamwork_preview_orchestrator
- Roles: orchestrator, user_liaison, human_reporter, successor
- Level: Project Orchestrator (top-level)
- Working directory: /home/antigravity/jeickmeier/finstack-quant
- State folder: /home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_orchestrator_r1
- Original parent: Project Sentinel
- Original parent conversation ID: 75944dfd53337aebf857fff8e5267073
- Scope: Entire request — optimize `finstack-quant/models/` (`finstack-quant-models`) performance against benchmarks and add additional benchmarks as necessary.

## 🔒 My Workflow
- **Pattern**: Project Pattern (Survey → Assess → Decompose & Delegate or Iteration Loop; Dual Track with E2E/Benchmark Verification + Final Milestone)
- **Scope document**: /home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/PROJECT.md (to be created after Survey)
- **Counts**: Survey = 3 Explorers; Iteration Loop = 3 Explorers → 1 Worker → parallel verification wave (2 Reviewers + 2 Challengers + 1 Forensic Auditor) → Gate
1. **Survey & Decompose**: Spawn 3 Explorers in parallel to map `finstack-quant/models/` modules, existing benches, hot paths, invariants, and missing benchmarks; merge into `.agents/teamwork/PROJECT.md § Feature Inventory`, decide single-cycle vs milestone decomposition.
2. **Dispatch & Execute**:
   - **Direct (iteration loop)**: Explorer(s) → Worker → parallel verification wave (2 Reviewers + 2 Challengers + 1 Forensic Auditor) → Gate (strict AND, auditor binary veto), max 32 iterations.
   - **Delegate (sub-orchestrator)**: If multi-milestone, spawn sub-orchestrators per milestone + E2E/benchmark suite track; end with Final Milestone (100% E2E/benchmark pass + Tier 5 adversarial coverage hardening).
3. **On failure** (in this order):
   - Retry: nudge stuck agent or re-send task
   - Replace: spawn fresh agent with partial progress
   - Skip: proceed without (only if non-critical; NEVER skip Forensic Auditor)
   - Redistribute: split stuck agent's remaining work
   - Redesign: re-partition decomposition (Project Orchestrator cannot escalate)
4. **Succession**: Self-succeed at 20 spawns (when non-orchestrator subagents complete); write soft `handoff.md`, cancel timers, create `_gen<N>` folder, copy living state files, spawn successor passing Sentinel ID `75944dfd53337aebf857fff8e5267073`, record successor in BRIEFING.md, notify Sentinel and running sub-orchestrators.
- **Work items**:
  1. Phase 0 Survey (3 parallel Explorers) [done]
  2. Assess & Create PROJECT.md [done]
  3. M0: E2E Benchmark Suite & Pre-Opt Baseline Freeze [done]
  4. M1: Monte Carlo & Linear Algebra Optimization [in-progress]
  5. M2: PDE & Tree Solvers Optimization [pending]
  6. M3: Volatility, Closed-Form & Fourier Optimization [pending]
  7. M4: Rates, Correlation, Credit & Liquidity Optimization [pending]
  8. M5: Final Milestone (E2E/Bench Pass, Tier-5 Hardening & Full Gate) [pending]
- **Current phase**: 2
- **Current focus**: Executing M1 (Monte Carlo & Linear Algebra Optimization)

## 🔒 Key Constraints
- Dispatch-only orchestrator: NEVER write/modify source code, NEVER run build/test/bench commands, NEVER do code-level investigation directly.
- Edit ONLY `.md` state files in state folder and shared `.agents/teamwork/PROJECT.md` / `TEST_INFRA.md` / `TEST_READY.md` (relocated under `.agents/teamwork/` so git working tree stays clean).
- Never reuse a subagent after it has delivered its handoff — always spawn fresh.
- Always include `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/ORIGINAL_REQUEST.md` verbatim path in every subagent dispatch.
- Repo rules: follow `AGENTS.md`, `.agents/rules/project-rules.md`, `.agents/rules/selective-test-running.mdc` (use `mise run rust-*` tasks, NEVER direct `cargo test`/`cargo clippy`; `-D warnings`, `#![deny(clippy::unwrap_used)]`, `#![deny(clippy::panic)]`, `-D missing_docs`, determinism/numerical invariants in `INVARIANTS.md`).
- Auditor verdict is a BINARY VETO — never skip or rationalize past INTEGRITY VIOLATION.

## Current Parent
- Conversation ID: 75944dfd53337aebf857fff8e5267073
- Updated: 2026-12-07T02:55:00Z

## Key Decisions Made
- Placed shared `PROJECT.md`, `TEST_INFRA.md`, `TEST_READY.md` under `.agents/teamwork/` per File Workspace Convention relocation to keep the git working tree clean.
- Decomposed into 6 sequential milestones (M0 → M1 → M2 → M3 → M4 → M5) because all milestones operate on the same `finstack-quant-models` crate and Criterion benchmarking requires zero concurrent CPU/compile contention and clean per-milestone diffs.
- Keep all optimizations internal to preserve 112 model JSON schemas, 15 public traits, and Python/WASM parity (`parity_contract.toml`) without binding churn.
- Combined Explorer 2 & 3 LMM overflow protections (pre-check magnitude guard `max_weight <= 1e100 && max_loading <= 1e100` + non-finite fallback to pairwise) so `lmm_extreme.rs` and `lmm.rs` both pass.
- Enforced strict preservation of all bit-pin tests (`lmm_extreme`, `heston_probabilities`, `brownian_bridge`, `stepper_bit_pin`, `binomial_tree_prices_are_bit_pinned`, `kink_smoothing`, `exact_hw1f`, `portfolio_loss`, serial ≡ parallel MC).
- Froze 172/172 `pre-opt` Criterion baseline artifacts with SHA-256 `b7ff5287e59c5d097c00c3b7e5e8a833c64fb2721fab51e2bcb1ee64aea07c00` (immutable across M1–M5).

## Team Roster
| Agent | Type | Work Item | Status | Conv ID |
|-------|------|-----------|--------|---------|
| teamwork_preview_explorer_survey_1 | teamwork_preview_explorer | Models Architecture & Bench Inventory | completed | c7e7e7fc92ab8ee0797a4957d93d88a0 |
| teamwork_preview_explorer_survey_2 | teamwork_preview_explorer | Hot-Path Numerical Perf Audit | completed | 457058c1b65c6b7b0c9e35f03170b8e2 |
| teamwork_preview_explorer_survey_3 | teamwork_preview_explorer | Benchmarks, Remaining Modules & Tests Audit | completed | f0873841e1e874ab2dd75e72a87f0970 |
| sub_orch_m0_bench | teamwork_sub_orchestrator | M0: E2E Benchmark Suite & Pre-Opt Baseline Freeze | completed | 91d35df910f5a07e3297818f8efe2705 |
| sub_orch_m1_mc | teamwork_sub_orchestrator | M1: Monte Carlo & Linear Algebra Optimization | in-progress | 5847474fd193f749e8861e9cd374c533 |

## Succession Status
- Succession required: no
- Spawn count: 5 / 20
- Pending subagents: 5847474fd193f749e8861e9cd374c533 (sub-orchestrator)
- Predecessor: none
- Successor spawned: not yet spawned
- Successor generation: none
- Successor state folder: none

## Active Timers
- Heartbeat cron: 0a1477b8c460a3daa8a6b8c66c6174b6/task-125
- Safety timer: none
- On succession: kill all timers before spawning successor
- On context truncation: handle timers as step 4 of State Recovery says

## Artifact Index
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/ORIGINAL_REQUEST.md` — immutable original user request
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/PROJECT.md` — master architecture, Feature Inventory (24 items), Milestones M0–M5, guardrails
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/TEST_INFRA.md` — E2E benchmark suite specification
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/TEST_READY.md` — frozen 172-ID `pre-opt` Criterion baseline table
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/sub_orch_m0_bench/handoff.md` — M0 completion handoff (5/5 Gate PASS)
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_explorer_survey_1/handoff.md` — Survey 1 report
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_explorer_survey_2/handoff.md` — Survey 2 report
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_explorer_survey_3/handoff.md` — Survey 3 report
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_orchestrator_r1/DISPATCH.md` — dispatch log from Sentinel
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_orchestrator_r1/BRIEFING.md` — orchestrator working memory
- `/home/antigravity/jeickmeier/finstack-quant/.agents/teamwork/teamwork_preview_orchestrator_r1/progress.md` — orchestrator heartbeat and step tracking
