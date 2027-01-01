# Master implementation roadmap and parallelization plan

**Proposed · Revised 1 January 2027.** The 17 initiatives cover 37 supporting
plans plus this roadmap. Six waves, 0 to 5, set the order of work. Only the
vendor comparisons, two possible crate splits and flags for Rust builds are
[not in a wave](#not-in-a-wave).

## How work is chosen

1. **Keep at most four slices in progress,** and three where possible. Every
   slice needs the owner to review a financial choice, a public contract or
   both, and that review is the bottleneck. Starting more work only makes a
   longer queue.
2. **Finish what is accepted before extending it.** Many accepted financial
   records are not yet reconciled with the code. Before a slice extends an
   area, close or explicitly postpone that area's open items in the
   [methodology follow-ups](../../decisions/financial/FOLLOW_UPS.md).
3. **Every plan here has a use case.** The owner confirmed this on 1 January
   2027. No slice waits for a named user or for a caller to ask. A slice waits
   only for its dependencies, an open decision, missing evidence, rule 2 or a
   free place under rule 1.
4. **Crate splits are minimal unless justified.** `core` and `econ` each stay one
   crate. Each crate plan says what would justify an extraction.

Waves give the order of starting. Within a wave, work that shares no files can
run at the same time, and a blocked slice does not hold up the others.

## Complete plan index

Use the prefix and local ID in every cross-plan reference. For example,
`SC-S1.3` is a trigger, `PC-C1.2` is refinancing and `SHAP-C1` is a statement
bridge. Keep already unique IDs such as `PM1.1`, `BT1` and `M2.1`. Each owning
plan defines its local IDs, scope and acceptance evidence.

| Prefix | Initiative | When | Plans |
| --- | --- | --- | --- |
| `SC` | **Structured credit desk** | S0 in Wave 0. S1, S2.5 and S4.2 in Wave 3. Rest in Wave 4. | [STRUCTURED-CREDIT-DESK-2026-12-30.md](STRUCTURED-CREDIT-DESK-2026-12-30.md) · [S0: Immediate fixes](STRUCTURED-CREDIT-DESK-2026-12-30-IMMEDIATE-FIXES.md) · [S1: Custom waterfalls](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY1-CUSTOM-WATERFALLS.md) · [S2: Private structures](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY2-PRIVATE-STRUCTURES.md) · [S3: Asset-class depth](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY3-ASSET-CLASS-DEPTH.md) · [S4: Desk workflows](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY4-DESK-WORKFLOWS.md) |
| `EV` | **Econ validation & de-bloat** | Waves 0–2 | [ECON-2026-12-31-VALIDATION.md](ECON-2026-12-31-VALIDATION.md) |
| `SKILL` | **AI skills & evals** | E0/E1 in Wave 0. Rest in Wave 2. | [AI-SKILLS-2026-12-31.md](AI-SKILLS-2026-12-31.md) |
| `UI` | **UI contract layer** | U1a and U1b in Wave 1, U1c in Wave 2, U2 in Wave 3, U3 in Wave 4, U4–U6 in Wave 5. | [UI-CONTRACT-LAYER-2026-12-31.md](UI-CONTRACT-LAYER-2026-12-31.md) |
| `AI` | **AI controllability** | S1–S3 and S7a in Wave 1, S5 in Wave 2, S4, S6 and S7b in Wave 3. | [AI-CONTROLLABILITY-2026-12-31.md](AI-CONTROLLABILITY-2026-12-31.md) |
| `PC` | **Practitioner & leveraged credit** | C1.2 in Wave 1, first group in Wave 2. Rest in Waves 3–4. | [PRACTITIONER-CREDIT-2026-12-30.md](PRACTITIONER-CREDIT-2026-12-30.md) · [Group 1: Valuation & forensic](PRACTITIONER-CREDIT-2026-12-30-GROUP1-VALUATION-FORENSIC.md) · [Group 2: Scorecards](PRACTITIONER-CREDIT-2026-12-30-GROUP2-SCORECARDS.md) · [Group 3: Notching & distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md) · [Group 4: Structured & CMBS](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md) · [Group 5: Portfolio, quant & tail](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md) · [Group 6: Leveraged credit & distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP6-LEVERAGED-CREDIT-DISTRESSED.md) |
| `ST` | **Statements LLM workflow & roll-forward** | Waves 1–2 | [STATEMENTS-LLM-WORKFLOW-AND-ROLLFORWARD-2026-12-31.md](STATEMENTS-LLM-WORKFLOW-AND-ROLLFORWARD-2026-12-31.md) |
| `M` | **Mauboussin** | M2.1 in Wave 1. Rest in Waves 3–4. | [MAUBOUSSIN-2026-12-30.md](MAUBOUSSIN-2026-12-30.md) · [Phase 1: Valuation](MAUBOUSSIN-2026-12-30-PHASE1-VALUATION.md) · [Phase 2: Accounting](MAUBOUSSIN-2026-12-30-PHASE2-ACCOUNTING.md) · [Phase 3: Econ](MAUBOUSSIN-2026-12-30-PHASE3-ECON.md) |
| `PM` | **Portfolio management** | Waves 2–4 | [PORTFOLIO-MANAGEMENT-2026-12-31.md](PORTFOLIO-MANAGEMENT-2026-12-31.md) · [Phase 1: Convex opt](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE1-CONVEX-OPTIMIZATION.md) · [Phase 2: Factor & alpha](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE2-FACTOR-MODELS-AND-ALPHA.md) · [Phase 3: Sim & attribution](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE3-DYNAMIC-SIMULATION-AND-ATTRIBUTION.md) · [Phase 4: TPA & endowment](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE4-TPA-AND-ENDOWMENT.md) |
| `BT` | **Backtesting engine** | Waves 2–4 | [BACKTESTING-ENGINE-2026-12-31.md](BACKTESTING-ENGINE-2026-12-31.md) |
| `SHAP` | **Shapley & SHAP** | Waves 3–5 | [SHAPLEY-2026-12-30.md](SHAPLEY-2026-12-30.md) · [Predictions (SHAP-P1–P7)](SHAPLEY-2026-12-30-PREDICTIONS.md) · [Changes (SHAP-C1–C7)](SHAPLEY-2026-12-30-CHANGES.md) |
| `NET` | **Financial networks & early warning** | 9.15 baseline in Wave 3. Rest in Wave 5. | [ECON-2026-12-29-FINANCIAL-NETWORKS-AND-EARLY-WARNING.md](ECON-2026-12-29-FINANCIAL-NETWORKS-AND-EARLY-WARNING.md) |
| `PAIR` | **Pairs & baskets** | 1 in Wave 3, 2 and 3 in Wave 4, 4–6 in Wave 5. | [ECON-2026-12-29-PAIRS-AND-BASKETS.md](ECON-2026-12-29-PAIRS-AND-BASKETS.md) |
| `VENDOR` | **Vendor reconciliation** | Evidence request in Wave 1. Rest blocked on vendor evidence. | [VENDOR-RECONCILIATION-REMAINDER.md](VENDOR-RECONCILIATION-REMAINDER.md) |
| `CORE` | **Core crate plan** | No split planned | [CORE-CRATE-SPLIT-2026-12-31.md](CORE-CRATE-SPLIT-2026-12-31.md) |
| `ECON` | **Econ crate plan** | No split planned | [ECON-CRATE-SPLIT-2026-12-31.md](ECON-CRATE-SPLIT-2026-12-31.md) |
| `FLAGS` | **Smaller WASM builds** | Slices 1 and 2 in Wave 2, Slices 3 and 4 in Wave 3. | [FEATURE-FLAGS-2026-12-31.md](FEATURE-FLAGS-2026-12-31.md) |

## Approval and evidence

Track three independent states per slice in its delivery record.

| State | Values | Evidence for closure |
| --- | --- | --- |
| Methodology | Proposed, accepted, blocked or inapplicable with reason | Link the owning decision and scope. Review each new financial choice individually before implementation. |
| Implementation | Pending, in progress, delivered or blocked | Revision, public contracts, affected hosts, checks and blockers |
| Independent qualification | Pending, partial, qualified or blocked | Dated fixed references, conventions, boundary cases, tolerances, host results and excluded cases |

Preserve Econ validation D1–D3, AI skills D1–D4 and existing financial
decisions. Scheduling confers no approval. Report qualification only for
cases supported by independent evidence. Record parity separately.

## Wave 0 · Correctness and baselines

1. **`SC-S0.0`, before anything else.** Reading the code shows that a facility
   can lend more than its borrowing base or commitment, because a scheduled draw
   and a re-advance can use the same capacity. The slice starts by reproducing
   this on the production path.
2. **`SC-S0.1–S0.3`.** Reconcile commitment fees, excess-CCC carrying values
   and obligor reporting against structured-credit records 19, 12 and 02.
   Review the Gate 1 choices individually and start with production regressions
   for the known gaps.
3. **`SKILL-E0/E1`.** Pilot isolation and cost and obtain a run budget. Build
   and store the unmodified wheel **before `EV-S2` deletes public functions**,
   then run the baseline tasks on it.
4. **`EV-S1–S3`.** Preserve independent evidence before removing Julia tooling,
   delete the approved non-estimator functions and pin both manual runners.
   Keep both stage 9 discrepancies on record.

## Wave 1 · Shared contracts

1. **`PC-C1.2` grouped refinancing,** after its Gate 6 decision. `ST-R3` needs
   it.
2. **`UI-U1a` units, references and inventory.** Then `AI-S1` with `UI-U1b`.
   `AI-S2` can start at once. `AI-S3` needs `AI-S2` and `UI-U1a`. `AI-S7a`
   follows `AI-S1` and `AI-S3`.
3. **`ST-R1` with `M2.1`,** because both edit `corporate.json`. Settle the
   aliases and accounting identities in Mauboussin Gate 2 first. `ST-R2`
   follows `AI-S2`.
4. **`EV-S4` mapping,** then start the `EV-S5/S6` comparisons. Repeat a
   comparison whenever its method changes.
5. **`VENDOR` preparation.** Record the new baselines and list the exact vendor
   evidence to request for B1, B2, C1 and S1.

## Wave 2 · First usable workflows

1. **Statements.** `ST-R3` → `ST-R4` → `ST-R5`. Test grouped refinancing across
   the cutoff and replay earlier vintages.
2. **Practitioner credit, first group.** `PC-G5.1`, then `PC-C1.3` with
   `PC-G1.5`, then `PC-G2.1` → `PC-G2.2`.
3. **Skills.** `SKILL-E2` on the same frozen tasks, then `SKILL-K1` → `SKILL-K2`
   under the keep rule.
4. **Econ.** Finish `EV-S5/S6`, then `EV-S7` host and release replays. Close
   `EV-S8` by reconciling all 338 inventory rows.
5. **Trading groundwork.** Start these early in the wave, because the trading work
   in Waves 3 and 4 depends on them.
   - `BT0`: eligible instruments and events, settlement and failure rules. All
     prices come from each day's `MarketContext`.
   - PM1.1, the constrained optimizer, after PM Gate 1. Then PM1.2. Agree on
     cost units, execution lag, financing and result columns with `BT0`.
6. **AI and UI.** `AI-S5` execution limits. `UI-U1c` forms and tables, after
   `UI-U1b` and `AI-S1`.
7. **Smaller WASM builds.** `FLAGS` Slice 1 measures the current file. Agree the
   profiles and target sizes from it, then Slice 2 for `analytics` and `econ`.

## Wave 3 · Trading, valuation and deal foundations

1. **Trading.** `BT1` on the instruments approved in `BT0`. PM1.3 and PM1.4.
   M3.6, then PM2.1–PM2.5 under PM Gates 2 and 3. PM2.2 needs `PC-G5.1` and
   PM2.1, and PM2.5 needs M3.6.
2. **Valuation and accounting.** M1.1 → M1.2 → M1.3 and M1.4. M2.2 and M2.3,
   then M2.4 after M1.4. M3.4. Mauboussin Gate 1 comes before M1.2, Gate 3
   before M2.3 and M2.4, and Gate 5 before M3.4. Practitioner credit
   `PC-G1.1–G1.4`, `PC-G2.3` and `PC-C1.1`.
3. **Structured credit.** `SC-S4.2` scenario execution after Gate 5, then
   `SC-S1.1–S1.6` after Gate 2. Serialize waterfall edits. `SC-S2.5` is
   independent and has its own regulatory review.
4. **Explanations.** `SHAP-A1` with `SHAP-P1`, after the population and
   eligibility review. Measure latency and memory before generalizing.
5. **Scorecards for banks and insurers.** `PC-G2.4` → `PC-G2.5`, after
   `PC-G2.3`.
6. **AI and UI.** `AI-S4`. `AI-S6` after `AI-S5`. `AI-S7b` after `AI-S7a` and
   `ST-R5`. `UI-U2`.
7. **Research baselines.** `NET-9.15` event labels, baseline forecasts and
   holdout, once the Econ evidence it uses has passed. `PAIR-1`.
8. **Smaller WASM builds.** `FLAGS` Slice 3, then Slice 4.

## Wave 4 · Advanced analytics

1. **Portfolio and backtesting.** PM3.1 → PM3.2 and PM3.3. PM4.1–PM4.6, with
   PM4.2 before PM4.5. PM4.7 needs PM3.1, PM4.2 and PM4.4. `BT2` → `BT3`, where
   `BT2` needs PM1.1 and PM1.2.
2. **Structured credit.** `SC-S2.1–S2.4`, `SC-S3`, `SC-S4.1` and
   `SC-S4.3–S4.5`. `SC-S2.2` needs a decision that amends record 19.
   `SC-S3.2` needs a new decision for buying after the reinvestment window.
3. **Practitioner credit.** The Wave 4 [batches](#practitioner-credit-batches).
4. **Statistics.** M3.1–M3.3 and M3.5, with M3.1 after Mauboussin Gate 4 and
   M3.3 after Gate 5. Name the R or Python reference for each new `econ` method
   first. `PAIR-2` after `PC-G5.1` and `PC-G5.5`. `PAIR-3` after its
   stopping-policy decision.
5. **Explanations.** `SHAP-P2–P6`. `SHAP-A2` with `SHAP-P4`, before `SHAP-A3`.
   `SHAP-P3` for credit probabilities. Then `SHAP-A2` → `SHAP-C1` →
   `SHAP-C2–C6`, with C3 before C4. `SHAP-C7` is last and needs A3, C3, C4 and
   the relevant structured-credit engines.
6. **UI.** `UI-U3`, after `ST-R4` and `AI-S6`.

## Wave 5 · Research and library-wide finish

1. **Networks and early warning.** `NET-9.10` → `NET-9.11`. `NET-9.12`, `NET-9.13`
   and `NET-9.14` are independent. Score each on the frozen holdout in the
   `NET-9.15` comparison, last.
2. **Copula models.** `PAIR-4`, `PAIR-5` and `PAIR-6`, in any order.
3. **Explanations.** `SHAP-P7`, one extension at a time, each with its own
   reference.
4. **UI.** `UI-U4` and `UI-U5`, then `UI-U6` once U2–U5 are complete.

## Not in a wave

Three kinds of work cannot be given a wave. None is waiting for a use case.

| Initiative | Slices | What it waits for |
| --- | --- | --- |
| `VENDOR` | B1, B2, C1, S1 | Evidence from Bloomberg. The baselines and the evidence request are in Wave 1. |
| `CORE`, `ECON` | One candidate each | A measured gain and owner approval, under rule 4. |
| `FLAGS` | Flags for Rust builds | A measured gain in build, test or CI time. `FLAGS` Slice 3 takes the timing if it adds instrument-family flags. |

## Practitioner credit batches

Apply the dependencies and individual review gates in the
[credit plan](PRACTITIONER-CREDIT-2026-12-30.md#delivery-sequence).

| Status | Batch | Order within practitioner credit |
| --- | --- | --- |
| Wave 1 | Refinancing | `PC-C1.2` before statement roll-forward |
| Wave 2 | First group | `PC-G5.1`. Then `PC-C1.3` with `PC-G1.5`, after M2.1. Then `PC-G2.1` → `PC-G2.2`. |
| Wave 3 | Valuation and accounting | `PC-G1.1` → `PC-G1.2` after M1.1. `PC-G1.3` and `PC-G1.4` after M2.1. |
| Wave 3 | Scorecards and borrowing base | `PC-G2.3` → `PC-G2.4` → `PC-G2.5`. `PC-C1.1` before the optional `PC-C4.3` hook. |
| Wave 4 | Support and notching | `PC-G3.1` → `PC-G3.2`. `PC-G3.3` after `PC-G2.3`. |
| Wave 4 | Distress | `PC-G3.4` and `PC-C3.1` → `PC-C3.2`. `PC-G3.5` is independent. |
| Wave 4 | Structured and CRE | `PC-G4.1` → `PC-G4.2` after `SC-S4.2`. `PC-G4.3` after `PC-G4.1`. `PC-G4.4` → `PC-G4.5`. |
| Wave 4 | Allocation, overfitting and tails | `PC-G5.2`, `PC-G5.3`, `PC-G5.4`, `PC-G5.6`. `PC-G5.5` after M3.4 and PM1.1. |
| Wave 4 | Leveraged credit | `PC-C2.1` → `PC-C2.2`. `PC-C4.1–C4.3` and `PC-C5.1–C5.4`. |

## Shared ownership and integration

| Owner | Boundary and required order |
| --- | --- |
| Core math | Own covariance, PCA and conditioning primitives. Keep estimation with Factor and allocation with Portfolio. Reuse solver libraries without a valuations → portfolio dependency. |
| Models liquidity | Own cost units and impact calculations for PM1.2, PM3.1 and `BT`. Keep strategy decisions and cash postings with their callers. |
| Statements | Serialize `corporate.json` and `fin_*.json` edits after M2.1. `ST-R1` precedes M2.2, M3.5 and `PC-G4.4` template work. |
| Structured credit | `SC-S4.2` supplies scenario execution to `PC-G4.2` and precedes `SC-S3.2`, `SC-S4.1` and `SC-S4.3`. `SC-S1.3` precedes `SC-S2.4`, `SC-S3.2` and `SC-S3.4`. `PC-G4.3` stress pools can feed `SC-S3.2` and `SC-S4.1`. Coordinate `PC-G4.4` and `PC-G4.5` with the property inputs in `SC-S3.3`. |
| Backtest | Its own crate, above `portfolio`. Register it with the workspace, the umbrella and the `portfolio` and `full` WASM profiles when `BT1` lands. |
| Portfolio | Own the dated NAV and fill row types that PM3.1 and `BT` share. Serialize edits to `allocation/`. `PC-G5.5` Kelly sizing is a separate entry point. Group shared-deal pricing in `SC-S4.4`. Valuations Core owns the curve-pair metric identifier. |
| Econ | Every method added after `EV-S2` names an R or Python reference before coding and ships its own comparison and decision record. |
| Schema and hosts | Keep the schema code in `core`. Serialize registry, codec and generated files. `AI-S1`, `UI-U1c` and `FLAGS` Slice 2 all edit the umbrella schema registry, so land them one at a time. Keep approved semantic annotations in canonical schemas. Authoring views never validate caller payloads. |
| Information cutoffs | Each domain records observation time, first availability, vintage and decision cutoff. Appending later data must leave archived decisions unchanged. |

## Verification per slice

- Follow [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code).
  Prepare independent targets and justified tolerances outside test execution.
  Production reports reconciliation and diagnostics. Tests check returned
  fields and errors directly.
- Run scoped `mise run rust-lint-crate` and `mise run rust-test-crate` for
  affected owners. Benchmark performance claims and report unrun checks.
- Deliver Rust, schemas, Python wrappers and stubs, WASM exports, generated
  declarations, parity ledger, examples and documentation together for each
  public change. After schema or binding edits run `mise run gen-write` and
  `mise run gen-check`. Verify affected Python and WASM behavior before merge.
- Run `mise run slice-gate` before each slice commit. For an uncommitted
  batch use scoped checks and run `mise run all` once at the end. Retain
  the owning plan's additional release and independent reference checks.
