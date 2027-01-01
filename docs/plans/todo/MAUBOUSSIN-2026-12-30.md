# Mauboussin corporate value, accounting reality and base-rate analytics

30 December 2026 · **Proposed** · Implementation and qualification open ·
[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md)

| Phase | Specification and implementation plan | Owning crates | First deliverable |
| --- | --- | --- | --- |
| Phase 1 | [Expectations investing, value-driver DCF and warranted multiples](MAUBOUSSIN-2026-12-30-PHASE1-VALUATION.md) | `valuations/equity`, `statements-analytics` | Treasury-stock dilution on `DcfOptions` and `ValueDriver` terminal value |
| Phase 2 | [Accounting reality, intangible capitalization and capital allocation](MAUBOUSSIN-2026-12-30-PHASE2-ACCOUNTING.md) | `statements`, `statements-analytics` | Extended `corporate` taxonomy, ROIC DuPont / ROIIC / SBC metrics and intangible capitalization template |
| Phase 3 | [Base rates, Bayesian updating, calibration, heavy tails and CBCV](MAUBOUSSIN-2026-12-30-PHASE3-ECON.md) | `econ`, `statements-analytics`, `analytics` | Cross-sectional `base_rates` and `quantile_transitions` with survival-aware distributions |

All new names, defaults, tolerances and policies below are proposals. Existing
[financial decisions](../../decisions/financial/README.md) retain their
status until updated through review. Approval, implementation and independent
qualification are separate milestones; track delivery outside these dated
plans.

## Architectural boundaries and existing launchpads

Follow the [crate map](../../../ARCHITECTURE.md) and its dependency direction.
Each addition extends an existing crate rather than introducing parallel
calculators or cross-layer shortcuts.

- `valuations/equity` owns standalone DCF pricing in
  [`dcf_equity/types.rs`](../../../finstack-quant/valuations/equity/src/dcf_equity/types.rs)
  and [`dcf_equity/pricer.rs`](../../../finstack-quant/valuations/equity/src/dcf_equity/pricer.rs),
  including `DiscountedCashFlow`, `TerminalValueSpec`, `EquityBridge` and
  `DilutionSecurity`.
- `statements` owns the standard
  [`corporate.json`](../../../finstack-quant/statements/data/taxonomy/corporate.json)
  taxonomy, bundled `fin.*` metrics
  ([`fin_returns.json`](../../../finstack-quant/statements/data/metrics/fin_returns.json),
  [`fin_margins.json`](../../../finstack-quant/statements/data/metrics/fin_margins.json),
  [`fin_credit.json`](../../../finstack-quant/statements/data/metrics/fin_credit.json)),
  [`FadeToTarget`](../../../finstack-quant/statements/src/forecast/fade.rs) and
  [`adjustments::normalize`](../../../finstack-quant/statements/src/adjustments/mod.rs).
  Taxonomy derivations stay identity-only; heuristic adjustments belong in
  templates or normalization bridges.
- `statements-analytics` owns statement-backed DCF valuation and goal seek
  ([`valuation/corporate/`](../../../finstack-quant/statements-analytics/src/analysis/valuation/corporate/)),
  operating goal seek
  ([`goal_seek.rs`](../../../finstack-quant/statements-analytics/src/analysis/goal_seek.rs)),
  scenario shocks and variance bridges
  ([`scenarios/`](../../../finstack-quant/statements-analytics/src/analysis/scenarios/)),
  comparable-company multiples and reports
  ([`comps/`](../../../finstack-quant/statements-analytics/src/analysis/comps/))
  and build-time templates
  ([`templates/`](../../../finstack-quant/statements-analytics/src/templates/)).
- `econ` owns hierarchical partial pooling
  ([`hierarchical.rs`](../../../finstack-quant/econ/src/hierarchical.rs)),
  binary event calibration
  ([`evaluation/events.rs`](../../../finstack-quant/econ/src/evaluation/events.rs)),
  marginal tail fits
  ([`fit/distribution.rs`](../../../finstack-quant/econ/src/fit/distribution.rs)),
  forecast combination
  ([`forecast/combination.rs`](../../../finstack-quant/econ/src/forecast/combination.rs)),
  discrete survival
  ([`survival/mod.rs`](../../../finstack-quant/econ/src/survival/mod.rs)) and
  ordered credit migration
  ([`migration/mod.rs`](../../../finstack-quant/econ/src/migration/mod.rs)).
- `analytics` owns single-series `DrawdownEpisode` extraction in
  [`drawdown.rs`](../../../finstack-quant/analytics/src/drawdown.rs). Panel
  drawdown and recovery base rates belong alongside it so `econ` does not
  duplicate drawdown logic.

Out of scope for these three phases: discrete-scenario expected value,
slugging ratios and fractional Kelly position sizing belong in `portfolio` or
`analytics`, not in `statements` or `econ`.

## Review order

Review one financial methodology choice at a time and record the decision,
alternatives, evidence and scope in the owning financial record before
implementing each affected slice.

1. **Terminal economics and RONIC/WACC discipline.** Confirm `ValueDriver`
   domain bounds (specifically rejecting `g >= RONIC` when `g > 0`), mutual
   exclusivity between `normalized_annual_fcff` and `normalized_annual_nopat`,
   and the steady-state PVGO convention.
2. **Intangible capitalization tax and amortization conventions.** Confirm
   `CashTaxUnchanged` versus marginal-tax DTA treatment, useful-life schedules
   and opening-cohort seeding for R&D and SG&A capitalization. Also resolve
   the `opex` vs. `sga_expense` alias ownership in `corporate.json`.
3. **Capital-allocation and TSR identity conventions.** Confirm net vs. gross
   buyback definitions, buyback wealth-transfer signs, M&A SVAR payment
   structures and Carino-linked TSR attribution under zero or negative
   profit bases.
4. **Cross-sectional reference-class survivorship policy.** Approve how
   exited and delisted entities enter survivor-only vs. survival-adjusted
   `base_rates` and `quantile_transitions` (including absorbing exit states).
5. **Calibration and tail-fit diagnostics.** Confirm raw Brier scoring, within-bin corrections, Satopää et al. BIN model assumptions, continuous Pareto `x_min`
   selection floors and Vuong alternative tests.
6. **Cross-language wire contracts and parity.** Approve exact Rust / Python /
   WASM triplets, single-struct parameter shapes, schema names, table columns
   and `parity_contract.toml` entries before freezing public exports.

## Shared cross-cutting contracts

- **Units and signs.** Rates, growth, WACC, ROIC, RONIC and margins are
  decimals (`0.10` means 10%). Multiples, turns and counts are unitless
  scalars (`10.0` means 10x). Monetary outputs use exact `Money` under the
  [money policy](../../decisions/financial/core-conventions/012-money-decimal-precision.md).
  Currencies are always explicit; never silently default to USD.
- **Missing data.** Absent or undefined observations stay unavailable with an
  explicit status and reason. Never substitute zero or `NaN` for missing
  cells, undefined ratios or incomplete trailing windows.
- **Point-in-time provenance.** Statement valuations require a dated
  `StatementValuationCut` (`as_of`, `observed_through`, `currency`). Panel
  base-rate and calibration calls enforce frozen vintage and membership
  cutoffs following the
  [dated replay convention](../../decisions/financial/econ/23-forecast-replay.md).
- **Naming and parameter shape.** Rust `snake_case`, identical Python
  `snake_case` and WASM `camelCase` triplets. Entry points with more than six
  inputs take one params struct (respecting the `too_many_arguments` limit of
  7). All inbound wire structs carry `#[serde(deny_unknown_fields)]` and
  `schemars::JsonSchema`.
- **Typed results and tabular exits.** Computation entry points return typed
  structs or handles, never raw JSON strings. Tabular outputs expose
  `to_table()` returning `TableEnvelope` in Rust and `to_arrow()`,
  `to_pandas()`, `to_polars()` and `to_pyarrow()` in Python. WASM uses
  `crate::utils::to_js_value`, never raw `serde_wasm_bindgen::to_value`.

## Delivery sequence

> **Cross-roadmap sequencing** ([master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md)):
> Wave 1 delivers M2.1 with ST-R1, because both edit `corporate.json` and
> PC-C1.3 and PC-G1.5 need its accounts. Wave 3 delivers M1.1 → M1.2 → M1.3 and
> M1.4, M2.2–M2.4 (M1.4 before M2.4), M3.4 before PC-G5.5, and M3.6 before
> PM2.5. Wave 4 delivers M3.1–M3.3 and M3.5. ST-R1 precedes new templates. Align
> HHI with PC-G4.1 and PC-G4.5. All of Phase 3 that belongs in `econ` goes into the existing
> [`econ` crate](ECON-CRATE-SPLIT-2026-12-31.md).

| Slice | Scope | Depends on | Owning crate(s) | Release evidence |
| --- | --- | --- | --- | --- |
| M1.1 | Plumb `dilution_securities` through `DcfOptions` | — | `statements-analytics` | Option-overhang per-share dilution matches exact piecewise linear pin |
| M1.2 | `TerminalValueSpec::ValueDriver` and `expectations_decomposition` | M1.1, Review gate 1 | `valuations/equity`, `statements-analytics` | Value-neutral `RONIC = WACC` check and PVGO% reconciliation |
| M1.3 | `reverse_dcf`, `market_implied_cap` and `meroi` | M1.2 | `statements-analytics` | Fresh-run residual within tolerance; MICAP recovers exact horizon |
| M1.4 | `EvNopat`, `EvInvestedCapital` and `warranted_multiples` | M1.2 | `statements-analytics` | Infinite-horizon and finite-CAP multiples match explicit DCF pins |
| M2.1 | `corporate.json` equity items and `fin.*` value-creation metrics | Review gate 2 | `statements` | Unique aliases and fixed production ROIC reconciliation |
| M2.2 | `templates::intangibles`, FCF invariance check and `templates::red_queen` | M2.1, ST-R1 | `statements-analytics` | Cohort stock roll-forward and zero FCF delta under `CashTaxUnchanged` |
| M2.3 | `capital_allocation_report`, `buyback_wealth_transfer` and `ma_svar` | M2.1, Review gate 3 | `statements-analytics` | Sources-uses reconciliation, exact EVA, buyback and SVAR pins |
| M2.4 | `tsr_attribution` multiplicative and Carino-linked bridge | M1.4, M2.1, Review gate 3 | `statements-analytics` | Factor product equals `1 + TSR` with zero residual |
| M3.1 | `base_rates` and `quantile_transitions` (with Galton fade) | Review gate 4 | `econ` | Survivor vs. adjusted tables, row sums = 1, two-way clustered fade |
| M3.2 | `bayesian_update`, `james_stein` and `skill_luck` | `mixed_effects` | `econ` | Conjugate posteriors, ICC and Spearman–Brown `n*` pins |
| M3.3 | `brier_decomposition`, `bin_decomposition` and `diversity_prediction` | `evaluate_events`, Review gate 5 | `econ` | Raw and grouped Brier reconciliation and weighted diversity controls |
| M3.4 | `power_law` tail fitting and `market_concentration` | Review gate 5 | `econ` | CSN MLE pin, seeded KS bootstrap, Vuong LR and HHI/instability pins |
| M3.5 | `sbg_retention`, optional `bg_nbd` and `templates::cbcv` | `add_vintage_buildup`, ST-R1 | `econ`, `statements-analytics` | Exact sBG curve fed directly into CBCV cohort revenue and CLV |
| M3.6 | Panel `drawdown_base_rates` over `DrawdownEpisode` | `drawdown.rs` | `analytics` | Bucketed recovery probabilities, time-to-par and impairment rates |

## Common acceptance criteria for every public slice

1. Follow
   [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md),
   [ADR 0014](../../decisions/project/0014-financial-reference-evidence.md),
   [ADR 0048](../../decisions/project/0048-reference-provenance-and-version-pinning.md)
   and
   [ADR 0021](../../decisions/standards/0021-reproducibility-guarantees.md).
   Prepare fixed reference values independently outside test execution. Call
   real production code and assert unmodified outputs and errors against
   declared tolerances. Keep stochastic seeds reproducible across native and
   WASM targets.
2. Register every new wire type in the owning crate's schema registry, enforce
   strict JSON deserialization and replay checks, add Rustdoc `# Arguments`
   and [`REFERENCES.md`](../../REFERENCES.md) citations, and update PyO3
   wrappers, `.pyi` stub fragments, WASM exports, JS facades and
   [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml)
   in the same slice.
3. Run scoped checks during implementation:
   - `mise run rust-lint-crate -- <package>`
   - `mise run rust-test-crate -- <package>`
   - `mise run gen-write && mise run gen-check` after schema or binding edits
   - `mise run python-build`, focused `mise run python-test-file -- <target>`
     and `mise run python-lint`
   - `mise run wasm-test` and `mise run wasm-lint`
4. Run `mise run slice-gate` before committing each slice, and `mise run all`
   once at the end of an uncommitted batch. Record skipped checks and
   blockers separately from passed gates.

## Method references

- Mauboussin, M. J., and Callahan, D. (2026). *Opportunities and Expectations:
  The Present Value of Growth Opportunities in Valuation*. Counterpoint
  Global, Morgan Stanley.
- Mauboussin, M. J., and Callahan, D. (2026). *Competitive Advantage Period:
  The Neglected Value Driver*. Counterpoint Global, Morgan Stanley.
- Mauboussin, M. J., and Callahan, D. (2026). *Bayes and Base Rates 2.0: How
  History Can Guide Our Assessment of the Future*. Counterpoint Global,
  Morgan Stanley.
- Mauboussin, M. J., and Callahan, D. (2026). *The Wisdom of Crowds in
  Markets*. Counterpoint Global, Morgan Stanley.
- Mauboussin, M. J., and Callahan, D. (2025). *Capital Allocation: Results,
  Analysis, and Assessment (Updated)*; *Drawdowns and Recoveries*.
  Counterpoint Global, Morgan Stanley.
- Mauboussin, M. J., and Callahan, D. (2024). *Valuation Multiples: What They
  Miss, Why They Differ, and the Link to Fundamentals*; *Measuring the Moat*;
  *Stock Market Concentration*. Counterpoint Global, Morgan Stanley.
- Mauboussin, M. J., and Callahan, D. (2023). *ROIC and the Investment
  Process*; *Total Shareholder Return*; *Stock-Based Compensation*.
  Counterpoint Global, Morgan Stanley.
- Mauboussin, M. J., and Callahan, D. (2022). *ROIC and Intangible Assets*;
  *Underestimating the Red Queen*; *Return on Invested Capital*; *Wealth
  Transfers*. Counterpoint Global, Morgan Stanley.
- Mauboussin, M. J., and Callahan, D. (2021). *Market-Expected Return on
  Investment*; *The Economics of Customer Businesses*. Counterpoint Global,
  Morgan Stanley.
- Mauboussin, M. J., and Rappaport, A. (2021). *Expectations Investing*
  (rev. ed.). Columbia Business School Publishing.
- Modigliani, F., and Miller, M. H. (1961). "Dividend Policy, Growth, and the
  Valuation of Shares." *Journal of Business*, 34(4), 411–433.
- Peters, R. H., and Taylor, L. A. (2017). "Intangible Capital and the
  Investment-q Relation." *Journal of Financial Economics*, 123(2), 251–272.
- Fader, P. S., and Hardie, B. G. S. (2007). "How to Project Customer
  Retention." *Journal of Interactive Marketing*, 21(1), 76–90.
- Murphy, A. H. (1973). "A New Vector Partition of the Probability Score."
  *Journal of Applied Meteorology*, 12(4), 595–600.
- Satopää, V. A., Salikhov, M., Tetlock, P. C., and Mellers, B. (2021).
  "Bias, Information, Noise: The BIN Model of Forecasting." *Management
  Science*, 67(12), 7599–7618.
- Clauset, A., Shalizi, C. R., and Newman, M. E. J. (2009). "Power-Law
  Distributions in Empirical Data." *SIAM Review*, 51(4), 661–703.
- Page, S. E. (2007). *The Difference*. Princeton University Press.
