# Master implementation roadmap and parallelization plan

31 December 2026 · **Proposed** · Coordinates all 16 plan tracks (36 plan files) in `docs/plans/todo/`

This roadmap sequences every open plan in `docs/plans/todo/` into six execution
waves (**Waves 0–5**) to eliminate rework, minimize merge conflicts, and unlock
6–8 parallel crate swimlanes. All financial methodology gates, ADR 0039 testing
rules, naming triplets, schema generation rules, and cross-language parity
requirements remain governed by each owning plan.

## Complete plan index (all 35 plan files)

| # | Initiative | Umbrella & sub-plan files | Status | Wave(s) | Primary crate(s) / paths |
| --- | --- | --- | --- | --- | --- |
| 1 | **Core crate split** | [CORE-CRATE-SPLIT-2026-12-31.md](CORE-CRATE-SPLIT-2026-12-31.md) | Proposed | Wave 0 (S1–S4), Wave 0→1 sync (S5) | `core/{base,math,market-data,schema}`, root `Cargo.toml` |
| 2 | **Econ validation & de-bloat** | [ECON-2026-12-31-VALIDATION.md](ECON-2026-12-31-VALIDATION.md) | Open (D1–D3 approved) | Wave 0 (S1–S3), Wave 2 (S4–S6), Wave 4 (S7–S8) | `econ/*`, `goldens/data/econ/`, `mise-tasks.toml`, `docs/decisions/financial/econ/` |
| 3 | **Econ crate split** | [ECON-CRATE-SPLIT-2026-12-31.md](ECON-CRATE-SPLIT-2026-12-31.md) | Proposed | Wave 1 (S1–S5) | `econ/{core,io,empirical,time-series,forecast,markets,latent,structural}`, umbrella |
| 4 | **Feature flags** | [FEATURE-FLAGS-2026-12-31.md](FEATURE-FLAGS-2026-12-31.md) | Proposed | Wave 1 (S1–S4) | `finstack-quant/`, `valuations/`, `finstack-quant-wasm/` |
| 5 | **AI controllability** | [AI-CONTROLLABILITY-2026-12-31.md](AI-CONTROLLABILITY-2026-12-31.md) | Proposed | Wave 1 (S1–S3), Wave 3 (S4–S6), Wave 5 (S7 final pass) | `core/{base,schema}`, `valuations`, `portfolio`, `scenarios`, `econ/*`, `models`, `docs-site` |
| 6 | **AI skills & evals** | [AI-SKILLS-2026-12-31.md](AI-SKILLS-2026-12-31.md) | Proposed | Wave 0 (E0–E1), Wave 2 (E2, K1, K2) | `agent-evals/`, `plugins/finstack-quant/` |
| 7 | **Statements LLM workflow & roll-forward** | [STATEMENTS-LLM-WORKFLOW-AND-ROLLFORWARD-2026-12-31.md](STATEMENTS-LLM-WORKFLOW-AND-ROLLFORWARD-2026-12-31.md) | Proposed | Wave 2 (R1–R2), Wave 3 (R3–R4), Wave 4 (R5) | `core/base`, `core/schema`, `statements`, `statements-analytics`, `finstack-quant-py`, `finstack-quant-wasm` |
| 8 | **Backtesting engine** | [BACKTESTING-ENGINE-2026-12-31.md](BACKTESTING-ENGINE-2026-12-31.md) | Proposed | Wave 2 (BT1), Wave 3 (BT2–BT3) | New `finstack-quant/backtest` |
| 9 | **Portfolio management** | [PORTFOLIO-MANAGEMENT-2026-12-31.md](PORTFOLIO-MANAGEMENT-2026-12-31.md) · [Phase 1: Convex opt](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE1-CONVEX-OPTIMIZATION.md) · [Phase 2: Factor & alpha](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE2-FACTOR-MODELS-AND-ALPHA.md) · [Phase 3: Sim & attribution](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE3-DYNAMIC-SIMULATION-AND-ATTRIBUTION.md) · [Phase 4: TPA & endowment](PORTFOLIO-MANAGEMENT-2026-12-31-PHASE4-TPA-AND-ENDOWMENT.md) | Proposed | Wave 2 (PM1, PM2.1/2.3/2.4), Wave 3 (PM2.2/2.5, PM3, PM4) | `portfolio`, `factor`, `features`, `econ/*` |
| 10 | **Structured credit desk** | [STRUCTURED-CREDIT-DESK-2026-12-30.md](STRUCTURED-CREDIT-DESK-2026-12-30.md) · [S0: Immediate fixes](STRUCTURED-CREDIT-DESK-2026-12-30-IMMEDIATE-FIXES.md) · [S1: Custom waterfalls](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY1-CUSTOM-WATERFALLS.md) · [S2: Private structures](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY2-PRIVATE-STRUCTURES.md) · [S3: Asset-class depth](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY3-ASSET-CLASS-DEPTH.md) · [S4: Desk workflows](STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY4-DESK-WORKFLOWS.md) | Proposed | Wave 1 (S2.5), Wave 2 (S0, S4.2, S1), Wave 3 (S2.1–2.4, S3, S4.1/4.3–4.5) | `valuations/structured-credit`, `valuations`, `valuations/core`, `margin`, `scenarios`, `portfolio`, `covenants`, `core` |
| 11 | **Practitioner & leveraged credit** *(unified phase)* | [PRACTITIONER-CREDIT-2026-12-30.md](PRACTITIONER-CREDIT-2026-12-30.md) · [Group 1: Valuation & forensic](PRACTITIONER-CREDIT-2026-12-30-GROUP1-VALUATION-FORENSIC.md) · [Group 2: Scorecards](PRACTITIONER-CREDIT-2026-12-30-GROUP2-SCORECARDS.md) · [Group 3: Notching & distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md) · [Group 4: Structured & CMBS](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md) · [Group 5: Portfolio, quant & tail](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md) · [Group 6: Leveraged credit & distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP6-LEVERAGED-CREDIT-DISTRESSED.md) | Proposed | **Wave 3** *(single unified phase)* | `statements`, `statements-analytics`, `models`, `valuations/{equity,structured-credit}`, `core/math`, `econ/*`, `features`, `portfolio`, `analytics` |
| 12 | **Mauboussin** | [MAUBOUSSIN-2026-12-30.md](MAUBOUSSIN-2026-12-30.md) · [Phase 1: Valuation](MAUBOUSSIN-2026-12-30-PHASE1-VALUATION.md) · [Phase 2: Accounting](MAUBOUSSIN-2026-12-30-PHASE2-ACCOUNTING.md) · [Phase 3: Econ](MAUBOUSSIN-2026-12-30-PHASE3-ECON.md) | Proposed | Wave 2 (M1, M2.1, M3.4, M3.6), Wave 3 (M2.2–2.4, M3.1–3.3, M3.5) | `valuations/equity`, `statements`, `statements-analytics`, `econ/*`, `analytics` |
| 13 | **Shapley & SHAP** | [SHAPLEY-2026-12-30.md](SHAPLEY-2026-12-30.md) · [Predictions (P1–P7)](SHAPLEY-2026-12-30-PREDICTIONS.md) · [Changes (C1–C7)](SHAPLEY-2026-12-30-CHANGES.md) | Proposed | Wave 3 (A1–A3, P1–P6), Wave 4 (C1–C7, P7) | `core/math/shapley`, `econ/*`, `curve_fit`, `models`, `factor`, `statements-analytics`, `attribution`, `portfolio`, `scenarios`, `covenants`, `valuations/structured-credit` |
| 14 | **Financial networks & early warning** | [ECON-2026-12-29-FINANCIAL-NETWORKS-AND-EARLY-WARNING.md](ECON-2026-12-29-FINANCIAL-NETWORKS-AND-EARLY-WARNING.md) | Proposed | Wave 4 (9.15 base → 9.10–9.14 → 9.15 comp) | `econ/{markets,time-series,latent}` |
| 15 | **Pairs & baskets** | [ECON-2026-12-29-PAIRS-AND-BASKETS.md](ECON-2026-12-29-PAIRS-AND-BASKETS.md) | Proposed | Wave 4 (Items 1–6) | `econ/markets` (`baskets/`), `portfolio/allocation` |
| 16 | **UI contract layer** | [UI-CONTRACT-LAYER-2026-12-31.md](UI-CONTRACT-LAYER-2026-12-31.md) | Proposed | Wave 1 (U1), Wave 4 (U2–U5), Wave 5 (U6) | `core/{base,schema,market-data}`, all domain crates, `finstack-quant-py`, `finstack-quant-wasm` |

*(Count check: 16 tracks above cover all 36 plan files in `docs/plans/todo/`, with the former Credit Investor's Handbook merged into Practitioner & Leveraged Credit as Group 6.)*

## Core ordering strategy

1. **De-bloat and split `core` first (Wave 0).** Delete Julia tooling and
   9,015 LOC of non-econometrics boilerplate in `econ` (`ECON-VALIDATION` S1–S3,
   decisions D1–D3 already approved) while splitting `core` (`CORE-CRATE-SPLIT`
   S1–S4) in parallel. Run `AI-SKILLS` E0–E1 (`agent-evals/`, zero engine
   overlap) and Wave 2 methodology ADR reviews alongside them.
2. **Wave 0→1 sync bridge: `CORE-CRATE-SPLIT` Slice 5.** Promote
   `econ/src/{optimize,scale}.rs` directly into `finstack-quant-core-math`
   *after* `ECON-VALIDATION` S2 and *before* `ECON-CRATE-SPLIT` S1 so those two
   files are moved once, not twice.
3. **Partition `econ`, add assembly-boundary features, and land AI & UI core
   (Wave 1).** Split `econ` into `econ/core` + 7 family crates
   (`ECON-CRATE-SPLIT` S1–S5), introduce Cargo profile features
   (`FEATURE-FLAGS` S1–S4), and ship `AI-CONTROLLABILITY` S1–S3 plus
   `UI-CONTRACT-LAYER` `U1` (against final `core/{base,schema,market-data}`
   paths) so Wave 2–3 domain work adopts `QuantityUnit`, typed `TableEnvelope`
   metadata, and `ChartDataset` primitives from day one and `AI-SKILLS`
   E2/K1/K2 are unblocked. Run the completely disjoint Basel RWA slice (`S2.5`
   in `margin`) in parallel.
4. **Land upstream foundations (Wave 2), then execute the unified Practitioner
   & Leveraged Credit phase alongside the main domain fan-out (Wave 3).**
   Wave 2 lands `PM1`, `BT1`, `Mauboussin` core (`M1`, `M2.1`, `M3.4`, `M3.6`),
   `Structured Credit` (`S0`, `S4.2`, `S1`), `PM2.1`/`2.3`/`2.4`,
   `ECON-VALIDATION` S4–S6, `AI-SKILLS` E2/K1/K2, and `STATEMENTS-LLM-WORKFLOW`
   `R1–R2`. Wave 3 runs **all six groups of Practitioner & Leveraged Credit
   (`G1`–`G5` + `C1`–`C5`) together as a single unified phase** alongside
   `STATEMENTS-LLM-WORKFLOW` `R3–R4`, `AI-CONTROLLABILITY` S4–S6, and the
   remaining Wave 3 lanes.
5. **Sequence late cross-crate consumers and UI adoption (Wave 4).** Execute
   `SHAPLEY` C1–C7 and P7, `FINANCIAL-NETWORKS`, `ECON-VALIDATION` S7–S8,
   `PAIRS-AND-BASKETS` (Items 1–6), `STATEMENTS-LLM-WORKFLOW` `R5`, and
   `UI-CONTRACT-LAYER` `U2–U5` (workspace-wide form metadata, typed tables, and
   `ChartViews` across valuations/markets, statements/covenants,
   portfolio/backtest/risk, and `econ/*`) once their underlying
   `statements-analytics`, `portfolio`, `valuations/structured-credit`, and
   `econ/*` targets have stabilized.
6. **Finish discovery docs and operation manifest (Wave 5).** Run a final
   `AI-CONTROLLABILITY` S7 discovery/docs (`llms.txt`) refresh paired with
   `UI-CONTRACT-LAYER` `U6` (workspace Operation Manifest, CI contract gates,
   and Python `reporting/plots/` convergence) after all Wave 2–4 domains
   (including `backtest` and the new statements roll-forward surfaces) land.

## Wave-by-wave execution and parallel swimlanes

### Wave 0 · De-bloat, `core` split, baseline evals and early ADR gates

*Nothing in Lanes 0A–0C waits on financial methodology ADRs.*

| Lane | Plan & slices | Owning crate(s) / paths | Prerequisites | Unblocks / notes |
| --- | --- | --- | --- | --- |
| **0A** | `CORE-CRATE-SPLIT` S1–S4 | `core/{base,math,market-data,schema}`, root `Cargo.toml` | — | Moves `core` modules before `AI-CONTROLLABILITY` S1–S2, `SHAPLEY` A1–A3, and `G5.1`; stops `market_data` edits from rebuilding `econ`/`analytics`/`features`. |
| **0B** | `ECON-VALIDATION` S1–S3 | `econ/`, `goldens/data/econ/`, `mise-tasks.toml` | D1–D3 already approved | Removes Julia + 9,015 LOC + 4 deps (`hdf5-pure`, `flate2`, `toml`, `tempfile`) so `ECON-CRATE-SPLIT` migrates no dead code. |
| **0C** | `AI-SKILLS` E0 → E1 (Round A) | `agent-evals/` | — | Isolated from engine crates; records 0.11.0 baseline and informs whether `S7` `capabilities()` should move earlier. |
| **0D** | Parallel ADR review gates | `docs/decisions/financial/` | — | Close Mauboussin Gate 2 (`opex`/`sga_expense`), `PM` Gates 1–3, Structured Credit Gates 1–2, Shapley 6-step review + `shap-rs` bake-off, and Backtest 5-item ADR. |

> **Wave 0→1 sync point:** Execute **`CORE-CRATE-SPLIT` Slice 5** (promotes
> `econ/src/{optimize,scale}.rs` → `finstack-quant-core-math`) after 0A + 0B
> merge and *before* `ECON-CRATE-SPLIT` Slice 1 starts.

### Wave 1 · `econ` split, feature flags, AI controllability core and early wins

| Lane | Plan & slices | Owning crate(s) / paths | Prerequisites | Unblocks / notes |
| --- | --- | --- | --- | --- |
| **1A** | `ECON-CRATE-SPLIT` S1–S5 | `econ/{core,io,empirical,time-series,forecast,markets,latent,structural}`, umbrella | 0B (S2), 0A + Core S5 | Prerequisite for all 7 plans touching `econ`; turns one 176k LOC hotspot into 7 parallel family crates. |
| **1B** | `FEATURE-FLAGS` S1–S4 | `finstack-quant/`, `valuations/`, `finstack-quant-wasm/` | 0A (S1–S2); coordinate S3–S4 with 1A S5 | Sets assembly-boundary gating rules before `backtest` and `valuations/structured-credit` → `covenants` land. |
| **1C** | `AI-CONTROLLABILITY` S1, S2 → S3; `UI-CONTRACT-LAYER` `U1` | `core/{base,schema,market-data}`, `valuations/core`, `valuations`, `portfolio`, `scenarios` | 0A; UI decisions #1–#4 | Edits `core` at final paths; lands one shared `core/schema` view/GC/Rustdoc-cleaning pipeline (`"skeleton"` + `"form"`), canonical `x-finstack-unit`/`x-finstack-ref`/`x-finstack-widget` annotations, shared `QuantityUnit`, and shared `MarketFactorCategory` powering both `DependencyAudit` (`S3`) and `MarketContext::inventory()` (`U1`); unblocks `AI-SKILLS` E2/K1/K2. Defer S4 `econ` named metrics until 1A lands. |
| **1D** | `STRUCTURED-CREDIT` `S2.5` (Basel RWA) | `margin` | SC Gate 3 (`S2.5`) | Completely disjoint from `core`, `econ`, and `valuations` splits. |

### Wave 2 · Upstream domain foundations (7 parallel swimlanes)

| Lane | Plan & slices | Owning crate(s) / paths | Prerequisites | Unblocks / notes |
| --- | --- | --- | --- | --- |
| **2A** | `PM1.1` → (`PM1.2`, `PM1.3`, `PM1.4`) | `portfolio` | PM Gate 1 | **`PM1.1` is the #1 domain unblocker** (8 downstream slices across Waves 2–3). |
| **2B** | `BACKTESTING-ENGINE` `BT1` | New `finstack-quant/backtest` | Backtest ADR; 1B | Read-only consumer of `portfolio`/`scenarios`/`valuations`; align `NavStep`/`FillRecord`/`TableEnvelope` schemas with `PM3` Gate 4. |
| **2C** | `M2.1` (first); `M1.1` → `M1.2` → (`M1.3`, `M1.4`) | `statements`, `valuations/equity`, `statements-analytics/valuation` | Mauboussin Gates 1–2 | **`M2.1`** resolves `opex`/`sga_expense` and unblocks `C1.3`, `M2.2–2.4`, `G1.3–1.5`. **`M1.1`** unblocks `G1.2`. **`M1.4`** unblocks `M2.4`. |
| **2D** | `S0.1–S0.3` → pull-forward **`S4.2`** + `S1.1` → (`S1.2`, `S1.4`), `S1.3`, `S1.5` → `S1.6` | `valuations/structured-credit`, `covenants`, `core` (`expr`) | SC Gates 1, 2, 5 (`S4.2`) | `S0` fixes base indenture bugs; **`S4.2` is pulled forward** to unblock `S3.2`, `S4.1`, and `S4.3`; `S1` unlocks `S2`/`S3`. |
| **2E** | `PM2.1`, `PM2.3`, `PM2.4`, `M3.4`, `M3.6` | `factor`, `features`, `econ/*`, `analytics` | PM Gates 2–3; Mauboussin Gate 5; 1A | **`M3.4`** unblocks `G5.5` and aligns HHI for `G4.1`/`G4.5`. **`PM2.1`** + Wave 3 `G5.1` unblocks `PM2.2`. |
| **2F** | `ECON-VALIDATION` S4 → S5–S6; `AI-SKILLS` E2 → K1 → K2 | `docs/decisions/financial/econ/`, `goldens/data/econ/`, `agent-evals/`, `plugins/finstack-quant/` | 1A (`VALIDATION`); 1C (`AI-SKILLS`) | Records final post-split crate paths once in `coverage.json`; stabilizes `exuber`, DCC, and regimes before Wave 3–4 consumers. |
| **2G** | `STATEMENTS-LLM-WORKFLOW` R1–R2 | `core/base`, `statements`, `statements-analytics/templates` | 0A (`R1`); 1C (`AI-CONTROLLABILITY` S2 for `R2`); Statements decisions #1–#2 | Disjoint from `M2.1`'s JSON taxonomy/metric edits; landing `R1` (`TemplateOverlayMode`) lets Wave 3 templates (`M2.2`, `M3.5`, `G4.4`) adopt forecast-overlay semantics from day one and unlocks `R3–R4`. |

### Wave 3 · Unified Practitioner & Leveraged Credit phase + domain fan-out (8 parallel swimlanes)

*All six groups of `PRACTITIONER-CREDIT-2026-12-30.md` (`G1`–`G5` + `C1`–`C5`) execute together as a **single unified phase** in Lanes **3C** and **3D** (split strictly by crate ownership to keep builds parallel).*

| Lane | Plan & slices | Owning crate(s) / paths | Prerequisites | Notes |
| --- | --- | --- | --- | --- |
| **3A** | `PM2.2`, `PM2.5`, `PM3.1` → `PM3.2`, `PM3.3`, `PM4.1`, `PM4.2` → `PM4.5`, `PM4.3`, `PM4.4` → `PM4.7`, `PM4.6` | `portfolio`, `factor`, `econ/markets` | `PM1.1`/`PM1.2`, `PM2.1`, `G5.1` (`PM2.2`), PM Gates 4–5 | `PM4.6` boxed mode reuses `PM1.1` QP engine. Start `PM2.2` once `G5.1` lands early in Wave 3. |
| **3B** | `BACKTESTING-ENGINE` `BT2` → `BT3` | `finstack-quant/backtest` | `BT1`, `PM1.1`/`PM1.2` | `Size::Optimize` delegates to `PM1.1`/`PM1.2`. |
| **3C** | **Practitioner & Leveraged Credit (Track 1 — Corporate, Scorecards, Notching, Distressed):** `G1.1` → `G1.2`, `G1.3–G1.5`, `G2.1` → `G2.5`, `G3.1` → `G3.2`, `G3.3`, `G3.4`, `G3.5`, `C1.1–C1.3`, `C2.1` → `C2.2`, `C3.1` → `C3.2`, `C4.1–C4.3` | `statements`, `statements-analytics`, `models/credit`, `valuations/equity` | `M1.1`, `M2.1`, `PC` Gates 1–3, 6 | Single unified phase with **3D**. Land `G2.3` before `G3.3`, `G3.4` before `C3.2`, and `C1.1` before optional `C4.3` hook; batch `corporate.json` + `fin_*.json` edits for `C1.3` and `G1.3–1.5`. |
| **3D** | **Practitioner & Leveraged Credit (Track 2 — Structured-CMBS, Quant/Tail, Credit Econ):** `G4.1` → (`G4.2`, `G4.3`), `G4.4` → `G4.5`, `G5.1`, `G5.2`, `G5.3`, `G5.4`, `G5.5`, `G5.6`, `C5.1–C5.4` | `valuations/structured-credit`, `statements-analytics/templates/real_estate`, `core/math`, `econ/{empirical,time-series,forecast,markets,latent}`, `features`, `analytics`, `portfolio`, `valuations/equity` | `M3.4` (`G5.5`), `PM1.1` (`G5.5`), 0A, 1A, `PC` Gates 4–6 | Single unified phase with **3C**. Prioritize **`G5.1`** first (unblocks `PM2.2` in **3A**) and **`G4.1` → `G4.3`** early (feeds `S3.2`/`S4.1` in **3F**); pair `G5.5` `AllocationScheme` edit cleanly with `G5.1`. |
| **3E** | `MAUBOUSSIN` completion: `M2.2–M2.4`, `M3.1`, `M3.2`, `M3.3`, `M3.5` | `statements-analytics`, `econ/*` | `M1.4`, `M2.1`, 1A, Mauboussin Gates 3–4 | Coordinate `templates/mod.rs` (`M2.2`, `M3.5`) with `G4.4` in **3C/3D**. |
| **3F** | `STRUCTURED-CREDIT` completion: `S2.1–S2.4`, `S3.1–S3.4`, `S4.1`, `S4.3–S4.5` | `valuations/structured-credit`, `valuations`, `valuations/core`, `scenarios`, `portfolio` (`S4.4`) | `S0`, `S1`, `S4.2`, SC Gates 3–5 | Pair `G4.2` with `S4.2`, `G4.3` with `S3.2`/`S4.1`, and `G4.4`–`G4.5` with `S3.3`. |
| **3G** | `SHAPLEY` `A1` → `A2` → `A3`; `P1` → (`P2`, `P3`, `P4`, `P5`, `P6`) | `core/math/shapley`, `econ/*`, `curve_fit`, `models/credit`, `factor` | 0A, 1A, Shapley review + `shap-rs` bake-off, `ECON-VALIDATION` S5–S6 (`P6`) | `A1` + `P1` ship first; `P2`/`P3`/`P5`/`P6` parallelize after. |
| **3H** | `AI-CONTROLLABILITY` S4, S5 → S6; `STATEMENTS-LLM-WORKFLOW` R3–R4 | `core`, `models`, `valuations`, `econ/*`, `calibration`, `portfolio`, `scenarios`, `statements`, `statements-analytics`, `cashflows` | 1C (`S2`), 1A (`S4` `econ`), 2G (`R1–R2`), Statements decisions #3–#5 | Land `S5`/`S6` once major Wave 2–3 result types settle; keeping `R3–R4` here with `S6` serializes `statements/src/schema.rs` edits on one lane. Coordinate `statements-analytics/src/{analysis,templates}/mod.rs` with 3C/3E. |

### Wave 4 · Cross-crate attribution, networks and validation closure

| Lane | Plan & slices | Owning crate(s) / paths | Prerequisites | Notes |
| --- | --- | --- | --- | --- |
| **4A** | `SHAPLEY` `C1` → (`C2`, `C3` → `C4`, `C5`, `C6`) → `C7`; `P7` | `core/math/shapley`, `statements-analytics`, `attribution`, `portfolio`, `scenarios`, `covenants`, `valuations/structured-credit` | `A2`/`A3`, Wave 3 stabilization of `statements-analytics`, `portfolio`, `structured-credit` | `C3` adds 5th `AttributionMethod::Shapley`; `C7` touches `pricing_methods.rs` + CRN after `S0`–`S4` settle. |
| **4B** | `FINANCIAL-NETWORKS` `9.15` Baseline → parallel (`9.10` → `9.11`, `9.13`, `9.12`, `9.14`) → `9.15` Comparison | `econ/{markets,time-series,latent}` | 1A, `ECON-VALIDATION` S5–S6, `9.15` event review | 4-way parallel after `9.15` baseline calendar is frozen. |
| **4C** | `ECON-VALIDATION` S7–S8 | Browser/release replay, `INVENTORY.md`, final report | Wave 2 `S4`–`S6` | Closes full qualification across release wheel, npm package, and all 338 inventory rows. |
| **4D** | `PAIRS-AND-BASKETS` Items 1 → 2, 3, 4–6 | `econ/markets` (`baskets/`), `portfolio/allocation` | 1A, `G5.1`/`G5.5`, Pairs & Baskets open-choice review | Independent of `backtest`; disjoint from `4A`–`4C`. |
| **4E** | `STATEMENTS-LLM-WORKFLOW` R5 | `core/schema`, `statements/src/source`, `finstack-quant-py/examples/` | 1C (`S1`), 3H (`R3–R4`) | Adds Path B `omit_fields` pruning, `SourceSection` caption/page metadata, end-to-end notebook, and `T11`–`T12` eval tasks before Wave 5 `S7`. |
| **4F** | `UI-CONTRACT-LAYER` `U2` | `core/market-data`, `valuations`, `models`, `cashflows`, `calibration`, `scenarios`, `curve_fit` | 1C (`U1`), Wave 3 stabilization | Adds `x-finstack-*` form annotations, `TableColumnRole`/presentation metadata, and `ChartViews` across pricing, curves, models, calibration, and scenarios. |
| **4G** | `UI-CONTRACT-LAYER` `U3` | `statements`, `statements-analytics`, `covenants` | 1C (`U1`), 3H (`R3–R4`, `S6`) | Adds expression/ref/subform annotations, taxonomy/template catalogs, hierarchical & status table contracts, and `ChartViews`. |
| **4H** | `UI-CONTRACT-LAYER` `U4` | `portfolio`, `backtest`, `attribution`, `margin`, `factor`, `analytics`, `features` | 1C (`U1`), Wave 3 `PM`/`BT`/`G`/`C` stabilization | Adds subform/ref/unit annotations, currency-safe non-additive table contracts, and `ChartViews` across portfolio, backtest, margin, and factor domains. |
| **4I** | `UI-CONTRACT-LAYER` `U5` | `econ/*`, `finstack-quant-py/finstack_quant/reporting/tables.py` | 1C (`U1`), 1A, `ECON-VALIDATION` S4–S6 | Adds `DataSlotSpec`, `to_table()` backfill (including Rust-owned `forecast_grid`), automated `"form"` metadata on 240 inputs, and `ChartViews`; coordinate `econ/*` edits with **4B**/**4D**. |

### Wave 5 · Final discovery docs, operation manifest, and `llms.txt` refresh

| Lane | Plan & slices | Owning crate(s) / paths | Prerequisites | Notes |
| --- | --- | --- | --- | --- |
| **5A** | `AI-CONTROLLABILITY` S7 (final refresh); `UI-CONTRACT-LAYER` `U6` | `finstack-quant/src/schema.rs`, `scripts/checks/`, `finstack-quant-py/finstack_quant/reporting/`, `docs-site/gen/build_llms.py` | S1 + S3, `U2–U5`, UI decision #5 | Emits complete `capabilities()`, `operations()`, CI contract gates, Python `reporting/plots/` convergence, and `llms.txt` (`build_llms.py` consumes `schema.operations()` and canonical `x-finstack-unit`/`x-finstack-ref` metadata directly) including `backtest` and new domains. |

## Cross-plan dependency graph and hidden unblockers

```text
CORE-SPLIT S1-S4 (0A) ──┐
ECON-VALID S1-S3 (0B) ──┴──> CORE-SPLIT S5 ──> ECON-SPLIT S1-S5 (1A) ──> all econ/* work
                                            ├──> FEATURE-FLAGS S1-S4 (1B) ──> BACKTEST BT1 (2B)
                                            └──> AI-CONTROL S1-S3 + UI-CONTRACT U1 (1C) ──┬──> AI-SKILLS E2/K1/K2 (2F)
                                                                                          ├──> STMTS-LLM R1-R2 (2G) ──> R3-R4 (3H) ──> R5 (4E) ──> AI-CONTROL S7 (5A)
                                                                                          └──> UI-CONTRACT U2-U5 (4F-4I) ──> UI-CONTRACT U6 (5A)
```

Hard cross-plan edges and hidden dependencies reconciled across individual specs:

- **`CORE-CRATE-SPLIT` S5 → `ECON-CRATE-SPLIT` S1:** moves `econ/src/{optimize,scale}.rs` once directly to `finstack-quant-core-math`.
- **`PM1.1` (`clarabel` conic kernel) → 8 downstream slices:** `PM1.2`, `PM1.3`, `PM1.4`, `PM3.1`, `PM4.4`, **`PM4.6` (boxed mode)**, `BT2` (`Size::Optimize`), and `G5.5` (`FractionalKelly`).
- **`S4.2` (pulled forward) → `S3.2`, `S4.1`, `S4.3`:** parallel yield matrix / parallel OAS / spread-to-price sits on the structured-credit critical path and shares `metrics/scenario.rs` with `G4.2`.
- **Internal structured-credit edges made explicit:** `S0.2` → `S3.2` (single-lowest carrying value model), `S1.2` → `S1.6` & `S3.4` (conditions/ladders), `S1.3` → `S2.4`, `S3.2` & `S3.4` (`TriggerThreshold`), `S4.4` also owns `valuations/core` (`MetricId::BasisDv01`), and `G4.3` feeds `S3.2`/`S4.1` (must not introduce a `valuations` → `portfolio` dependency).
- **Corporate/credit & quant edges:** `M2.1` → `C1.3`, `M2.2–2.4`, `G1.3–1.5`; `M1.1` + `G1.1` → `G1.2`; `M1.4` + `M2.1` → `M2.4`; `G2.3` → `G3.3`; `G3.4` + `C3.1` → `C3.2`; `M3.4` → `G5.5` (and aligns HHI for `G4.1`/`G4.5`); `G5.1` + `PM2.1` → `PM2.2`.
- **Downstream stability gates:** `ECON-VALIDATION` S5–S6 precede `SHAPLEY` P6 and `FINANCIAL-NETWORKS`; `STRUCTURED-CREDIT` `S0`–`S4` precede `SHAPLEY` C7.
- **Statements LLM workflow chain:** `AI-CONTROLLABILITY` S1–S2 → `STATEMENTS-LLM-WORKFLOW` R1–R2 → R3–R4 → R5 → `AI-CONTROLLABILITY` S7 (final `llms.txt` refresh). `R1` (`TemplateOverlayMode`) lands in Wave 2 ahead of Wave 3 template additions (`M2.2`, `M3.5`, `G4.4`), and `R3–R4` share Lane `3H` with `AI-CONTROLLABILITY` S6 (`StatementResult::summary()`).
- **UI contract layer chain:** `CORE-CRATE-SPLIT` 0A → `UI-CONTRACT-LAYER` `U1` (on Lane `1C` alongside `AI-CONTROLLABILITY` S1–S3) → Wave 3 domain stabilization + `ECON-VALIDATION` S5–S6 → `U2–U5` (Lanes `4F–4I`, parallel across domain crates) → `U6` (Lane `5A` alongside `AI-CONTROLLABILITY` S7).

## Merge-conflict hotspots and parallel execution protocol

1. **Global generated/parity files (every public slice):**
   `finstack-quant-py/parity_contract.toml`, `finstack-quant-wasm/index.d.ts`,
   `facade-surface.json`, `finstack-quant-wasm/types/generated/`, and
   `docs/REFERENCES.md`.
   *Protocol:* Keep parallel workers scoped to Rust crate lint/tests
   (`mise run rust-lint-crate`, `mise run rust-test-crate`). Run
   `mise run gen-write` and resolve `parity_contract.toml` as a short final
   integration commit per slice.
2. **Corporate JSON taxonomy & metric files:**
   `statements/data/taxonomy/corporate.json` (`M2.1`, `C1.3`, `G1.3`) and
   `statements/data/metrics/fin_*.json` (`M2.1`, `C1.3`, `G1.3–1.5`).
   *Protocol:* Land `M2.1` first (resolving the `opex`/`sga_expense` alias
   collision), then batch the remaining JSON additions cleanly.
3. **Structured-credit waterfall core:**
   `waterfall/{spec,execute}.rs`, `coverage/evaluator.rs`, and
   `simulation_engine/*` (`S0.1–0.2`, `S1.1–1.6`, `S2.1–2.2`, `S3.1–3.4`).
   *Protocol:* Keep the waterfall engine on one serialized lane while running
   `S2.5` (`margin`), `S4.2`→`S4.3` (metrics), `S4.4` (`portfolio`), `S4.5`
   (tape I/O), and `G4.4`–`G4.5` (CRE/CMBS) in parallel around it.
4. **`portfolio/src/lib.rs` and `allocation/engine.rs`:**
   Touched by 14 `PM` slices, `G5.1`, `G5.5`, `S4.4`, and `SHAPLEY` `C3`/`C4`.
   *Protocol:* Isolate each `PM` phase in its own submodule
   (`optimization/conic/`, `simulation/`, `institutional/`) so `lib.rs` merges
   stay 1-line `mod`/`pub use` entries, and coordinate `G5.1`/`G5.5` edits to
   `AllocationScheme`.
5. **`statements/src/schema.rs` and `statements-analytics/src/{analysis,templates}/mod.rs`:**
   Touched by `2G` (`R1–R2`), `3C` (`G1–G3`, `C1–C4`), `3E` (`M2.2–M2.4`,
   `M3.5`), and `3H` (`R3–R4`, `AI-CONTROLLABILITY` S6).
   *Protocol:* Land `R1` in Wave 2 first, keep `R3–R4` and `S6` serialized on
   Lane `3H`, and isolate new `statements-analytics` modules in dedicated files
   so `mod.rs` merges stay 1-line `mod`/`pub use` entries.
6. **`core/base/src/table.rs`, `core/schema/`, and `finstack-quant/src/schema.rs`:**
   Touched by `AI-CONTROLLABILITY` (`S1`, `S7`) and `UI-CONTRACT-LAYER` (`U1`,
   `U6`).
   *Protocol:* Keep shared core/umbrella schema edits serialized on Lane `1C`
   in Wave 1 and Lane `5A` in Wave 5, while Wave 4 `U2–U5` stay isolated to
   their owning domain crates.

## Parallel governance track (ADR review gates)

Close each methodology review gate one wave ahead of the code lane that needs it:

| Target wave to close | Review gates required | Unlocks |
| --- | --- | --- |
| **Wave 0** | Mauboussin Gates 1–2 (`opex`/`sga_expense` alias collision); PM Gates 1–3; Structured Credit Gates 1–2; Shapley 6-step review + `shap-rs` bake-off; Backtest 5-item ADR; UI Contract Layer decisions #1–#4 (`TableColumn` presentation field, `QuantityUnit` cutover, `"form"` `collapse_unions`, `ChartViews` surface) | Waves 1C (`U1`), 2A–2E, 3G |
| **Wave 1** | Structured Credit Gate 3 (`S2.5`) & Gate 5 (`S4.2`); Mauboussin Gate 5 (`M3.4`); Statements LLM Workflow decisions #1–#2 (taxonomy field placement, `is_actual()` template overlay) | Wave 1D, 2D (`S4.2`), 2E (`M3.4`), 2G |
| **Wave 2** | **Practitioner & Leveraged Credit Gates 1–6** (entire unified Groups 1–6 phase); PM Gates 4–5; Mauboussin Gates 3–4; Structured Credit Gates 3–5; Statements LLM Workflow decisions #3–#5 (additive-row epoch predicate, `CurvePct` & `Refinancing` roll policies) | Wave 3A–3F, 3H |
| **Wave 3** | `FINANCIAL-NETWORKS` `9.15` event definition; `SHAPLEY` C1–C7 dated-P&L carry/cash/FX decision; `ECON-VALIDATION` S4 decision records; `PAIRS-AND-BASKETS` open financial-choice review (sizing/risk budgets, optimal stopping, copula extensions); UI Contract Layer decision #5 (Python `reporting/plots/` migration scope) & `U2–U5` chart/table catalog review | Wave 4A–4I, 5A (`U6`) |
