# Master implementation roadmap and parallelization plan

**Proposed · Revised 1 January 2027.** The 16 initiatives cover 36 supporting
plans plus this roadmap. Waves give the earliest delivery window. Start each
slice when its own prerequisites and decisions are ready. Independent work
can proceed when a slice is blocked.

## Complete plan index

Use the prefix and local ID in cross-plan references. For example, `SC-S1.3`
is a trigger, `PC-C1.2` is refinancing and `SHAP-C1` is a statement bridge.
Keep already unique IDs such as `PM1.1`, `BT1` and `M2.1`. Each owning
plan defines its local IDs, scope and acceptance evidence.

| Prefix | Initiative | Waves | Plans |
| --- | --- | --- | --- |
| `CORE` | **Core crate split** | 0–2 | [CORE-CRATE-SPLIT-2026-12-31.md](CORE-CRATE-SPLIT-2026-12-31.md) |
| `EV` | **Econ validation & de-bloat** | 0–5 | [ECON-2026-12-31-VALIDATION.md](ECON-2026-12-31-VALIDATION.md) |
| `ECON` | **Econ crate split** | 1–2 | [ECON-CRATE-SPLIT-2026-12-31.md](ECON-CRATE-SPLIT-2026-12-31.md) |
| `FLAGS` | **Feature flags** | 2 | [FEATURE-FLAGS-2026-12-31.md](FEATURE-FLAGS-2026-12-31.md) |
| `AI` | **AI controllability** | 1–5 | [AI-CONTROLLABILITY-2026-12-31.md](AI-CONTROLLABILITY-2026-12-31.md) |
| `SKILL` | **AI skills & evals** | 0, 2 | [AI-SKILLS-2026-12-31.md](AI-SKILLS-2026-12-31.md) |
| `ST` | **Statements LLM workflow & roll-forward** | 2–4 | [STATEMENTS-LLM-WORKFLOW-AND-ROLLFORWARD-2026-12-31.md](STATEMENTS-LLM-WORKFLOW-AND-ROLLFORWARD-2026-12-31.md) |
| `BT` | **Backtesting engine** | 2–4 | [BACKTESTING-ENGINE-2026-12-31.md](BACKTESTING-ENGINE-2026-12-31.md) |
| `PM` | **Portfolio management** | 2–4 | [PORTFOLIO-MANAGEMENT-2026-12-31.md](PORTFOLIO-MANAGEMENT-2026-12-31.md) · [Phase 1: Convex opt](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE1-CONVEX-OPTIMIZATION.md) · [Phase 2: Factor & alpha](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE2-FACTOR-MODELS-AND-ALPHA.md) · [Phase 3: Sim & attribution](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE3-DYNAMIC-SIMULATION-AND-ATTRIBUTION.md) · [Phase 4: TPA & endowment](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE4-TPA-AND-ENDOWMENT.md) |
| `SC` | **Structured credit desk** | 0, 2–4 | [STRUCTURED-CREDIT-DESK-2026-12-30.md](STRUCTURED-CREDIT-DESK-2026-12-30.md) · [S0: Immediate fixes](STRUCTURED-CREDIT-DESK-2026-12-30-IMMEDIATE-FIXES.md) · [S1: Custom waterfalls](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY1-CUSTOM-WATERFALLS.md) · [S2: Private structures](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY2-PRIVATE-STRUCTURES.md) · [S3: Asset-class depth](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY3-ASSET-CLASS-DEPTH.md) · [S4: Desk workflows](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY4-DESK-WORKFLOWS.md) |
| `PC` | **Practitioner & leveraged credit** | 2–4 | [PRACTITIONER-CREDIT-2026-12-30.md](PRACTITIONER-CREDIT-2026-12-30.md) · [Group 1: Valuation & forensic](PRACTITIONER-CREDIT-2026-12-30-GROUP1-VALUATION-FORENSIC.md) · [Group 2: Scorecards](PRACTITIONER-CREDIT-2026-12-30-GROUP2-SCORECARDS.md) · [Group 3: Notching & distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md) · [Group 4: Structured & CMBS](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md) · [Group 5: Portfolio, quant & tail](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md) · [Group 6: Leveraged credit & distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP6-LEVERAGED-CREDIT-DISTRESSED.md) |
| `M` | **Mauboussin** | 2–4 | [MAUBOUSSIN-2026-12-30.md](MAUBOUSSIN-2026-12-30.md) · [Phase 1: Valuation](MAUBOUSSIN-2026-12-30-PHASE1-VALUATION.md) · [Phase 2: Accounting](MAUBOUSSIN-2026-12-30-PHASE2-ACCOUNTING.md) · [Phase 3: Econ](MAUBOUSSIN-2026-12-30-PHASE3-ECON.md) |
| `SHAP` | **Shapley & SHAP** | 3–5 | [SHAPLEY-2026-12-30.md](SHAPLEY-2026-12-30.md) · [Predictions (P1–P7)](SHAPLEY-2026-12-30-PREDICTIONS.md) · [Changes (C1–C7)](SHAPLEY-2026-12-30-CHANGES.md) |
| `NET` | **Financial networks & early warning** | 5 | [ECON-2026-12-29-FINANCIAL-NETWORKS-AND-EARLY-WARNING.md](ECON-2026-12-29-FINANCIAL-NETWORKS-AND-EARLY-WARNING.md) |
| `PAIR` | **Pairs & baskets** | 4–5 | [ECON-2026-12-29-PAIRS-AND-BASKETS.md](ECON-2026-12-29-PAIRS-AND-BASKETS.md) |
| `UI` | **UI contract layer** | 1–5 | [UI-CONTRACT-LAYER-2026-12-31.md](UI-CONTRACT-LAYER-2026-12-31.md) |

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

- **`SC-S0.1–S0.3`.** Reconcile commitment fees, excess-CCC carrying values
  and obligor reporting against records 19, 12 and 02. Review Gate 1 choices
  individually and start with production regressions for the known gaps.
- **`EV-S1–S3`.** Preserve independent evidence before removing Julia tooling,
  retire the approved non-estimator surface and pin both manual runners.
  Inventory surviving methods and retain both Stage 9 discrepancies.
- **Core and Econ.** Collect [build baselines](CORE-CRATE-SPLIT-2026-12-31.md#measurement-and-stop-rule)
  before each pilot. Rebaseline after deletions to isolate extraction savings.
- **`SKILL-E0/E1`.** Pilot isolation and cost, obtain a run budget and freeze
  the unmodified wheel and tasks before AI changes.

## Wave 1 · Foundations

1. Pilot `CORE-S1` (base and math) and `ECON-S1` (IO after `EV-S2`).
   Measure them separately. Further splits depend on measured results.
2. Settle schema ownership first. Deliver `UI-U1a` units, table metadata
   and inventory. Then deliver `UI-U1b` codec and views with `AI-S1`.
   `AI-S2` diagnostics and U1a precede `AI-S3` preflight.
3. Ship `AI-S7a` discovery against the live registry and prove `UI-U1c`
   with one complete chart workflow.
4. Run `EV-S4` mapping and begin `EV-S5/S6` comparisons. Keep method IDs
   stable through source moves. Repeat affected comparisons in every wave.

## Wave 2 · Shared contracts

| Work | Order and release conditions |
| --- | --- |
| Builds and packaging | Apply justified `CORE-S2–S5` and `ECON-S2–S5` moves in dependency order. Complete `FLAGS-S1–S4` against the chosen layout. Prove reduced packages through the public facade. |
| Optimization | Review PM Gate 1. Deliver `PM1.1` constrained optimization, then `PM1.2` cost and horizon conventions. Agree on execution lag, financing and result columns with the backtest owner. |
| Statements and credit | Resolve `M2.1` aliases and accounting identities before corporate metrics. Coordinate `ST-R1` with `M2.1` and deliver `ST-R2` after `AI-S2`. Deliver `PC-C1.2` after its Gate 6 decision, before `ST-R3`. |
| Equity and statistics | Review Mauboussin Gates 1, 2 and 5. Deliver `M1.1` → `M1.2`, plus `M3.4` and `M3.6`. |
| Structured credit | After `SC-S0` and Gate 5 review, deliver `SC-S4.2` scenario execution. Qualify `SC-S2.5` separately in margin after Gate 3 regulatory review. |
| Backtest | Close `BT0` instrument eligibility, timing and settlement decisions before the ledger API. |
| AI | Run `SKILL-E2` against the frozen tasks, then `SKILL-K1/K2` under the keep rule. Deliver `AI-S4` at the selected Econ owner and `AI-S5` work limits for simulations. |

## Wave 3 · First usable workflows

- **Trading.** Deliver `BT1` on eligible instruments. Run `PM1.3` and `PM1.4`
  after the optimizer, then `PM2.1–PM2.5` under Gates 2–3. `PC-G5.1` and
  `PM2.1` precede `PM2.2`.
- **Statements.** Deliver `ST-R3` → `ST-R4` after `ST-R1/R2` and `PC-C1.2`.
  Test grouped refinancing across the cutoff and replay prior vintages.
  Coordinate `AI-S6` receipts with the settled results.
- **Corporate analysis.** Finish `M1.3/M1.4` and `M2.2–M2.4` after the
  relevant decisions. Land `M1.4` before `M2.4`. Deliver the credit
  foundations and scorecard batches below.
- **Structured credit.** Deliver `SC-S1.1–S1.6` after Gate 2, serializing
  waterfall edits. Complete conditions, schedules, accounts and split
  interest before dependent deals.
- **Explanations.** Release `SHAP-A1` with `SHAP-P1` after population and
  eligibility review. Measure latency, memory and prediction overhead
  on the borrower workflow before generalizing.

## Wave 4 · Advanced analytics

- **Portfolio.** After Gates 4–5 and qualified optimization, deliver
  `PM3.1` → `PM3.2`, `PM3.3` and Phase 4. Pacing precedes liquidity
  stress. Pacing and surplus optimization precede rebalancing. Deliver
  `BT2` → `BT3` with explicit cost and timing reconciliation.
- **Credit.** Complete the remaining credit batches, `SC-S2.1–S2.4`,
  `SC-S3` and `SC-S4.1/S4.3–S4.5` under Gates 3–5.
- **Econometrics.** Deliver `M3.1–M3.3` and `M3.5`. `PAIR-1` precedes
  `PAIR-2` after `PC-G5.1/G5.5`. `PAIR-3` has its own stopping-policy
  decision. All three end at targets and diagnostics.
- **Explanations.** Extend qualified adapters to `SHAP-P2–P6`. Deliver
  `SHAP-A2` with `SHAP-P4` before A3 sampling. Require P3 for credit
  probabilities and applicable Econ evidence for P6. For changes, A2 → C1
  → C2–C6, with C3 before C4. Resolve dated cash, carry and FX first.
- **Reporting.** Deliver `ST-R5` and start `UI-U2–U5` for stabilized
  domains after the chart pilot. Run `EV-S7` browser and release replays
  against a named revision and repeat after material changes.

## Wave 5 · Research and convergence

1. Freeze `NET-9.15` events and baseline forecasts after the relevant Econ
   evidence passes. Run 9.10 → 9.11, 9.12, 9.13 and 9.14 independently,
   then evaluate incremental value on the frozen holdout. Keep new research
   outside the 338-row inventory. Review optional `PAIR-4–6` separately.
2. Admit `SHAP-C7` only after C3, C4, A3 and the relevant structured-credit
   engines qualify. Require demonstrated demand and independent evidence
   before `SHAP-P7` research extensions.
3. Finish `UI-U2–U5` on the live domain set. Build `UI-U6` from the registry
   after `AI-S7a`, then generate `AI-S7b` documentation from the manifest.
4. Close `EV-S8` by reconciling all 338 inventory rows. Publish comparison,
   exception, removal and outstanding qualification counts separately.

## Practitioner credit batches

Keep one initiative and all 40 slices. Apply the dependencies and individual
review gates in the [credit plan](PRACTITIONER-CREDIT-2026-12-30.md#delivery-sequence).

| Wave | Batch | Order within practitioner credit |
| --- | --- | --- |
| 2 | Refinancing | C1.2 before statement roll-forward |
| 3 | Foundations | G5.1 first for Factor. G1.1 → G1.2 after M1.1. G1.3–G1.5 and C1.3 after M2.1. C1.1 before the optional C4.3 hook. |
| 3 | Scorecards | G2.1 → G2.2 → G2.3 → G2.4 → G2.5 |
| 4 | Support and distress | G3.1 → G3.2, G2.3 → G3.3, G3.4 and C3.1 → C3.2, plus G3.5 |
| 4 | Structured and CRE | G4.1 → G4.2 and G4.3, G4.4 → G4.5 |
| 4 | Allocation and tails | G5.2–G5.6, with M3.4 and PM1.1 before G5.5 |
| 4 | Leveraged credit | C2.1 → C2.2, C4.1–C4.3 and C5.1–C5.4 |

## Shared ownership and integration

| Owner | Boundary and required order |
| --- | --- |
| Core math | Own covariance, PCA and conditioning primitives. Keep estimation with Factor and allocation with Portfolio. Reuse solver libraries without a valuations → portfolio dependency. |
| Models liquidity | Own cost units and impact calculations for PM1.2, PM3 and BT. Keep strategy decisions and cash postings with their callers. |
| Statements | Serialize `corporate.json` and `fin_*.json` edits after M2.1. `ST-R1` precedes M2.2, M3.5 and `PC-G4.4` template work. |
| Structured credit | `SC-S4.2` supplies scenario execution to `PC-G4.2` and precedes S3.2, S4.1 and S4.3. S1.3 precedes S2.4, S3.2 and S3.4. Coordinate optional `PC-G4.3` stress pools with S3.2/S4.1 and `PC-G4.4/G4.5` with S3.3 property inputs. |
| Portfolio | Serialize `PC-G5.1/G5.5` allocation edits. Group shared-deal pricing in `SC-S4.4`. Valuations Core owns the curve-pair metric identifier. |
| Schema and hosts | Serialize registry, codec and generated files. Keep approved semantic annotations in canonical schemas. Authoring views never validate caller payloads. |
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
