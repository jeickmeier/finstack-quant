# docs

Repository documentation that is not rustdoc, not a crate README, and not a
notebook. [`index.md`](index.md) is the reader-facing map — start there if you
want to *learn* the library. This file is the directory inventory: what
physically lives here and who owns it.

## Contents

| Path | What it is |
| --- | --- |
| [`index.md`](index.md) | Public documentation map: getting started, concepts, notebooks, package surfaces. |
| [`plans/`](plans/) | Dated plans grouped by delivery status. Open Econ work includes [validation against R and Python](plans/todo/ECON-2026-12-31-VALIDATION.md); proposed Econ extensions include [financial networks, bubbles and early warning](plans/todo/ECON-2026-12-29-FINANCIAL-NETWORKS-AND-EARLY-WARNING.md). |
| [Master implementation roadmap](plans/todo/MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) | Wave-by-wave execution order, cross-plan dependencies, parallel swimlanes, and conflict protocols across all 34 open plan files. |
| [Shapley roadmap](plans/todo/SHAPLEY-2026-12-30.md) | Proposed shared mathematics and implementation plans for [SHAP predictions](plans/todo/SHAPLEY-2026-12-30-PREDICTIONS.md) and [financial change attribution](plans/todo/SHAPLEY-2026-12-30-CHANGES.md). |
| [Mauboussin roadmap](plans/todo/MAUBOUSSIN-2026-12-30.md) | Proposed specifications and implementation plans for [Phase 1 valuation](plans/todo/MAUBOUSSIN-2026-12-30-PHASE1-VALUATION.md), [Phase 2 accounting and capital allocation](plans/todo/MAUBOUSSIN-2026-12-30-PHASE2-ACCOUNTING.md), and [Phase 3 econ base rates and CBCV](plans/todo/MAUBOUSSIN-2026-12-30-PHASE3-ECON.md). |
| [Practitioner and credit roadmap](plans/todo/PRACTITIONER-CREDIT-2026-12-30.md) | Proposed grouped specifications for [Group 1 valuation and forensic](plans/todo/PRACTITIONER-CREDIT-2026-12-30-GROUP1-VALUATION-FORENSIC.md), [Group 2 credit scorecards](plans/todo/PRACTITIONER-CREDIT-2026-12-30-GROUP2-SCORECARDS.md), [Group 3 notching and distressed](plans/todo/PRACTITIONER-CREDIT-2026-12-30-GROUP3-CREDIT-NOTCHING-DISTRESSED.md), [Group 4 structured and CMBS](plans/todo/PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md), [Group 5 portfolio and tail risk](plans/todo/PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md), and [Group 6 leveraged credit and distressed](plans/todo/PRACTITIONER-CREDIT-2026-12-30-GROUP6-LEVERAGED-CREDIT-DISTRESSED.md). |
| [Structured credit desk roadmap](plans/todo/STRUCTURED-CREDIT-DESK-2026-12-30.md) | Proposed specifications for [immediate fixes](plans/todo/STRUCTURED-CREDIT-DESK-2026-12-30-IMMEDIATE-FIXES.md), [Priority 1 custom waterfalls](plans/todo/STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY1-CUSTOM-WATERFALLS.md), [Priority 2 private structures](plans/todo/STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY2-PRIVATE-STRUCTURES.md), [Priority 3 asset-class depth](plans/todo/STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY3-ASSET-CLASS-DEPTH.md), and [Priority 4 desk workflows](plans/todo/STRUCTURED-CREDIT-DESK-2026-12-30-PRIORITY4-DESK-WORKFLOWS.md). |
| [`decisions/`](decisions/README.md) | Accepted ADRs and explicitly labeled drafts grouped by subject, with enforcement requirements and separate follow-up registers for outstanding work. |
| [`decisions/financial/`](decisions/financial/README.md) | Financial conventions, algorithm catalogues and source coverage for the audited financial/numerical crates, and adoption records with separate decision, implementation, and validation statuses. |
| [`REFERENCES.md`](REFERENCES.md) | Canonical citation anchors for formulas, market conventions, and standards. Rustdoc `# References` sections link into it by anchor. |
| [`CONTRACTS.md`](CONTRACTS.md) | The persisted-contract matrix: which Rust serde types are wire contracts, their generated schemas, strict loaders, and Rust/Python/WASM API map. |
| [`INSTRUMENT_METRICS.md`](INSTRUMENT_METRICS.md) | Instrument-by-instrument metric registrations, pricing prerequisites, fixture results and portfolio risk coverage. |
| [`PRICING_CAPTURE.md`](PRICING_CAPTURE.md) | Monte Carlo paths, lattice windows, full exports and the cross-language equivalence checklist. |
| [`SERDE_STABILITY.md`](SERDE_STABILITY.md) | The serde contract policy: source-of-truth rules, v1-only scope, deterministic generation requirements. |

## Documentation that lives elsewhere

Not everything doc-shaped is under `docs/`:

- [`../INVARIANTS.md`](../INVARIANTS.md) — cross-crate numerical and API
  invariants. Normative; cite it rather than restating it.
- [`../AGENTS.md`](../AGENTS.md) — engineering rules, project structure, the
  public-API documentation contract, clippy strictness. Claude Code loads the
  same file through [`../CLAUDE.md`](../CLAUDE.md) (`@AGENTS.md`).
- [`../CONTRIBUTING.md`](../CONTRIBUTING.md) — contribution workflow and the
  binding-change checklist.
- [`../.agents/rules/`](../.agents/rules/) — per-language standards
  (`rust/`, `python/`, `wasm/`), `project-description.md`, `project-rules.md`,
  and two Cursor-format `.mdc` rules. `.claude/rules` and `.cursor/rules` are
  both symlinks to this directory.
- [`../benchmarks/`](../benchmarks/) — the materialization benchmark record and
  its checked-in baselines.
- [`../finstack-quant-py/README.md`](../finstack-quant-py/README.md) and
  [`../finstack-quant-wasm/README.md`](../finstack-quant-wasm/README.md) —
  binding packages. Per-crate READMEs live next to each crate under
  `../finstack-quant/`.
- Rustdoc is the API reference. Build it with `mise run rust-doc`; nothing in
  `docs/` duplicates it.

## Conventions

- Markdown is linted by `markdownlint-fix` under `pre-commit`; run
  `mise run pre-commit-run` before committing doc changes.
- Prose wraps at roughly 80 columns.
- No README or Markdown file in this repository is included into rustdoc via
  `#![doc = include_str!(...)]`, so Markdown code blocks are **never**
  compile-checked. Verify every symbol you write against source.
- Audit and plan documents are dated and append-only in spirit. Supersede them
  with a new dated file instead of editing history.
