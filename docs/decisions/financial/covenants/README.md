# Covenants methodology inventory

**Decision status:** All 13 Covenants methodology records accepted 2026-11-17.
**Implementation and closure status:** Implemented, reconciled, and closed on 2026-12-28 across Rust, Python, and WASM.
**Audit date / source revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc` (historical snapshot superseded by the 2026-12-28 reconciliation).
**Exact scope:** 21 Rust files in `finstack-quant/covenants/src`, classified as 15 algorithm files, 4 support files, and 2 dedicated test files, covered by 13 records. Dedicated integration tests and inspected dependencies are additional evidence outside this `src/` count.

The crate traces metric selection, effective schedules/windows/waivers, compliance and headroom, activation/scope, breach/cure state, consequence execution, dated observations, deterministic and stochastic forecasting, package assembly from explicit terms, and result/wire/schema contracts. The crate consumes calculation-ready borrower measures and supplies no pricing, yield solver, LTM aggregation, equity-cure cash injection, or legal-action assessment. Instrument mutation and statements/calendar adapters are explicit external boundaries.

Accepted [units and signs](../conventions/0007-units-and-sign-conventions.md), [invalid and missing distinctions](../conventions/0009-missing-and-invalid-data.md), and [monetary arithmetic boundaries](../conventions/0020-numerical-representation-and-rounding.md) apply across the catalogue. The [coverage ledger](coverage.json) records all 21 current source files with their 2026-12-28 SHA-256 fingerprints.

## Algorithm inventory

All 17 covenant backlog items previously tracked for `COVENANTS-01` through `COVENANTS-13` (and the companion statement adapter item `STATEMENTS-ANALYTICS-CREDIT-11`) were implemented, verified, and closed on 2026-12-28.

| Calculation / supported instruments | Implemented method / material variants | Actual selection / controls | Decision record | Implementation / validation |
| --- | --- | --- | --- | --- |
| Calculation-ready borrower measures | Supplied ratios/amounts; no ratio construction, FX or LTM aggregation | Exact caller metric and reporting-period convention | [COVENANTS-01](01-terms-and-metric-selection.md) | Implemented and verified |
| Metric resolution and missing inputs | Explicit numeric metric IDs only; missing inputs produce `incomplete` outcomes | Retired implicit metric fallbacks | [COVENANTS-01](01-terms-and-metric-selection.md) | Implemented and verified |
| Map ingestion and finite values | Bare metric map rejects blank IDs, duplicate keys, and nonfinite/bool inputs | Shared strict JSON admission and typed host checks | [COVENANTS-01](01-terms-and-metric-selection.md), [COVENANTS-13](13-schema-contracts.md) | Implemented and verified |
| Spec identities and explicit terms | Exact nonblank labels; explicit scope, activation, cadence, and `Option<u32>` cure period | Retired generic 30-day cure and default `ebitda` binding | [COVENANTS-01](01-terms-and-metric-selection.md), [COVENANTS-13](13-schema-contracts.md) | Implemented and verified |
| Threshold schedules | Sort unique finite date/value pairs; last date ≤ test; static fallback | Checked constructor and custom deserialization | [COVENANTS-02](02-effective-terms.md) | Implemented and verified |
| Window replacement | Inclusive nonoverlapping windows replace whole spec set; outside uses base | Nonoverlap and order-independent selection verified and documented | [COVENANTS-02](02-effective-terms.md) | Implemented and verified |
| Waiver/amendment resolution | Full waiver reports `waived`; amendment > schedule > static; nonnumeric amendments rejected | Exact label applicability across active/windowed intervals | [COVENANTS-02](02-effective-terms.md) | Implemented and verified |
| Maintenance/incurrence selection | Explicit `CovenantScope` required on multi-covenant entry points; action evidence required for incurrence tracking | Caller owns cadence and completed-action identity | [COVENANTS-04](04-activation-and-scope.md) | Implemented and verified |
| Inactive and fully waived tests | Distinct `inactive` and `waived` outcomes; required metric reads skipped | Gate ordering verified | [COVENANTS-04](04-activation-and-scope.md) | Implemented and verified |
| Springing activation | Inclusive deterministic trigger across modes; distinct `untriggered` and `incomplete` outcomes | Missing vs invalid trigger checks verified | [COVENANTS-04](04-activation-and-scope.md) | Implemented and verified |
| Negative/affirmative covenants | Applicable qualitative tests report explicit external-assessment outcome | Visible in snapshot and forecast coverage | [COVENANTS-04](04-activation-and-scope.md) | Implemented and verified |
| Numeric bounds and basket use | Inclusive maxima/minima at contractual `ComparisonRounding`; exact `CovenantValue` comparisons | Separate typed monetary/decimal precision preserved | [COVENANTS-03](03-comparison-and-headroom.md) | Implemented and verified |
| Leverage and coverage validity | Explicit denominators required on all built-in ratios; invalid domains report `indeterminate` with reasons | Contractual breach requires explicit `IndeterminatePolicy` | [COVENANTS-01](01-terms-and-metric-selection.md), [COVENANTS-03](03-comparison-and-headroom.md) | Implemented and verified |
| Absolute and relative headroom | Separate `headroom_raw` and `headroom`; undefined relative headroom at zero and explicit overflow | Comparable minima tracked separately | [COVENANTS-03](03-comparison-and-headroom.md) | Implemented and verified |
| Breach episode capture | Chronological tracking, idempotent replay, conflicting/backdated rejection, completed-action identity | Validated history before commit | [COVENANTS-05](05-breach-and-cure.md) | Implemented and verified |
| Cure deadlines and recovery | Checked calendar-day addition; `Some(0)` vs `None` cure rules; dated `CureRecord` (`numerical_recovery` / `documented_cure`) | Captured rule governs cure; later waivers leave episode open | [COVENANTS-05](05-breach-and-cure.md) | Implemented and verified |
| Consequence eligibility and progress | Stable episode IDs and ordering; explicit `ConsequenceConflictPolicy` before mutation | Eligible actions resume in captured order | [COVENANTS-06](06-consequence-execution.md) | Implemented and verified |
| Consequence conversions and actions | Fractional basis points, sweep/trap fractions, checked maturity acceleration, typed TermLoan targets | Qualified TermLoan adapter boundary | [COVENANTS-06](06-consequence-execution.md) | Implemented and verified |
| Consequence failure isolation | Per-action clone/apply/commit with dated `ConsequenceApplication` records and partial-failure results | Earlier commits survive later failures | [COVENANTS-06](06-consequence-execution.md) | Implemented and verified |
| Dated metric construction | Shared sorting, duplicate-date checks, and daily-frequency admission | Strict validation across series and DataFrame/Arrow inputs | [COVENANTS-07](07-dated-series.md) | Implemented and verified |
| Period date lookup | Exact period membership and validated chronological selections | Model fiscal boundaries respected | [COVENANTS-07](07-dated-series.md) | Implemented and verified |
| Series compliance evaluation | Read-only evaluation with empty-assessment zero coverage, `incomplete` outcomes, and `is_actual` classification | Source observation metadata preserved | [COVENANTS-07](07-dated-series.md) | Implemented and verified |
| Forecast date/config validation | Strictly increasing nonempty dates; explicit `deterministic`, `analytic`, or `monte_carlo` mode and stochastic reference date | Explicit volatility on same basis | [COVENANTS-08](08-forecast-composition.md), [COVENANTS-09](09-analytic-probability.md) | Implemented and verified |
| Deterministic forecast and summaries | Base-case first breach and separate comparable relative/absolute minimum headroom with earliest ties | Single/batch parity verified | [COVENANTS-08](08-forecast-composition.md) | Implemented and verified |
| Batch effective-term grouping | Resolve date windows then scope; report complete per-test outcome coverage | Effective terms and threshold sources exposed | [COVENANTS-08](08-forecast-composition.md), [COVENANTS-10](10-monte-carlo.md) | Implemented and verified |
| Breach-list inclusion and ordering | Distinct `base_case_breach` and `probability_alert` reasons; positive-probability cutoff filtering; sorted by date and label | Retains Monte Carlo standard error | [COVENANTS-08](08-forecast-composition.md) | Implemented and verified |
| Stochastic clock and domains | Calendar days / 365.25; explicit reference date and volatility | Positive domain enforced | [COVENANTS-09](09-analytic-probability.md) | Implemented and verified |
| Analytic lognormal risk | Mean-preserving overlay with stable log-ratio direct normal tails | Avoids upper-tail cancellation | [COVENANTS-09](09-analytic-probability.md) | Implemented and verified |
| Degenerate stochastic cases | Deterministic-only/indeterminate outcomes outside the valid positive domain | Zero sigma/time indicator handled explicitly | [COVENANTS-09](09-analytic-probability.md) | Implemented and verified |
| MC Brownian paths | Explicit seed; one shared chronological path grid per exact metric binding across windows and waivers | Checked log-space comparison | [COVENANTS-10](10-monte-carlo.md) | Implemented and verified |
| Antithetic units | Even requested path counts and at least two independent units; pair averages | Odd counts rejected | [COVENANTS-10](10-monte-carlo.md) | Implemented and verified |
| MC sampling error | Standard errors from plain indicators or pair averages plus sample counts and zero-hit/all-hit endpoint flags | Sampling uncertainty disclosed | [COVENANTS-10](10-monte-carlo.md) | Implemented and verified |
| LBO package | Four tests assembled from explicit agreement terms | Shared specification validation; no embedded defaults | [COVENANTS-11](11-package-templates.md) | Implemented and verified |
| Cov-lite package | Two leverage tests plus explicit qualitative restriction | External-assessment outcome surfaced | [COVENANTS-11](11-package-templates.md) | Implemented and verified |
| Real-estate package | DSCR, debt yield, and LTV from explicit terms and conflict policy | Competing sweeps resolved explicitly | [COVENANTS-11](11-package-templates.md) | Implemented and verified |
| Project-finance package | Shared DSCR definition with strictly higher lockup floor, liquidity, and net leverage | Equal/inverted tiers rejected | [COVENANTS-11](11-package-templates.md) | Implemented and verified |
| Reports and numeric absence | Self-describing reports carrying test date, scope, actual/projected status, effective terms, typed values, outcome, and cure state | Explicit nullable/unassessed domains | [COVENANTS-12](12-reports-and-json.md) | Implemented and verified |
| Report metadata and provenance | Factual source ID, applied policy, and resolved forecast configuration/sampling provenance | Unknown facts omitted | [COVENANTS-12](12-reports-and-json.md) | Implemented and verified |
| Canonical JSON validation | Exact `Decimal` preservation, semantic array order, duplicate-key rejection, and restoration consistency checks | Shared Rust validator across hosts | [COVENANTS-12](12-reports-and-json.md) | Implemented and verified |
| Schema contracts and generation | Ten root schemas, ISO dates, tuple schedules, bare metric map, TS `CovenantValue = Money \| DecimalWire \| number`, and Python `_wire/covenants.pyi` | Zero `any` in generated `.d.ts`; parity ledger verified | [COVENANTS-13](13-schema-contracts.md) | Implemented and verified |

## Records and evidence boundary

- [COVENANTS-01: Contract terms, identity and metric selection](01-terms-and-metric-selection.md)
- [COVENANTS-02: Threshold schedules, windows and waivers](02-effective-terms.md)
- [COVENANTS-03: Numeric compliance, denominator validity and headroom](03-comparison-and-headroom.md)
- [COVENANTS-04: Scope selection, springing activation and descriptive covenants](04-activation-and-scope.md)
- [COVENANTS-05: Breach episodes, cure deadlines and historical state](05-breach-and-cure.md)
- [COVENANTS-06: Consequence conversion, ordering and retry semantics](06-consequence-execution.md)
- [COVENANTS-07: Dated observations, period calendars and series evaluation](07-dated-series.md)
- [COVENANTS-08: Deterministic forecasts, effective-term grouping and breach selection](08-forecast-composition.md)
- [COVENANTS-09: Lognormal overlay and analytic marginal breach probability](09-analytic-probability.md)
- [COVENANTS-10: Path-consistent Monte Carlo, antithetic units and sampling error](10-monte-carlo.md)
- [COVENANTS-11: Deal-package assembly and embedded consequence assumptions](11-package-templates.md)
- [COVENANTS-12: Report semantics, metadata and canonical JSON boundaries](12-reports-and-json.md)
- [COVENANTS-13: Schema registry, strictness and validation boundaries](13-schema-contracts.md)

## Implementation evidence

Verification executed on 2026-12-28 against the reconciled working tree:

- **Rust crates:** `finstack-quant-covenants` passed lint, 90/90 unit + integration tests, and 2/2 doctests; `finstack-quant-statements` passed lint and 1,159/1,159 tests (including `term_loan_consequence_adapter_qualifies_covenants_06`); `finstack-quant-statements-analytics` passed lint and 559/559 tests (including `statement_covenants_credit_11_exact_money_fiscal_outcomes_and_readonly_history`).
- **Schemas and generated contracts:** `FQ_WASM_BINDGEN_PARALLEL=0 mise run gen-write` regenerated all 10 covenant root schemas, TypeScript contract types (`CovenantValue = Money | DecimalWire | number`, zero `any` in generated `.d.ts`), and WASM facade declarations; `generate_python_wire_types.py` emitted `finstack-quant-py/finstack_quant/_wire/covenants.pyi` (18 definitions) and `prove_python_wire_host_types.py --write` proved all public covenant wire host types (661/666 overall, including `CovenantBreach` and `CovenantSpec`).
- **WASM:** `mise run wasm-lint`, `wasm-test-built` (2,172/2,172 tests plus `index.d.ts` freshness and `test:dts`), `wasm-test --doctest` (422/422), and `covenants_parity.test.mjs` (14/14 after the final `netLeverage` denominator update) passed.
- **Python:** `mise run python-lint` passed cleanly (1,331 files formatted, Ruff clean, Python API docs clean across 417 files, PyO3 runtime docs 0 findings across 411 files, Python input forms clean across 371 stubs, 20/20 stub-builder tests). The 16 focused pytest suites (`2,121` tests including `test_covenants_bindings.py`, `test_covenants_wasm_parity.py`, `test_statements_analytics_covenants.py`, `test_credit_analytics_80_20.py`, `test_json_text_inputs.py`, `test_literal_vocabularies.py`, `test_plots_fundamentals.py`, `test_dataframe_polars_arrow_inputs.py`, `test_binding_audit_fixes.py`, `test_binding_ergonomics.py`, `test_statement_workaround_calls.py`, `test_pickle_roundtrip.py`, `test_runtime_docs.py`, `test_parity_ledger.py`, `test_wire_host_types.py`, and `test_wire_types.py`) passed.

Selected dedicated test evidence includes [audit regressions](../../../../finstack-quant/covenants/tests/covenants/audit_regressions.rs), [engine conventions](../../../../finstack-quant/covenants/tests/covenants/engine_conventions.rs), [serialization](../../../../finstack-quant/covenants/tests/covenants/serialization.rs), [schema contracts](../../../../finstack-quant/covenants/tests/covenants/schema_contract.rs), and [integration assertions](../../../../finstack-quant/covenants/tests/covenants/integration.rs). Core canonical JSON, metadata, normal CDF, RNG code, and the statements/TermLoan adapters were reconciled at their call boundaries. Repository references identify mathematical background; they do not certify an external borrower model.
