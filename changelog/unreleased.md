# Unreleased

## Itemized changes

### Scenario instructions and results across Rust, Python and WASM (breaking)

- Pass a result ID to `compose_scenarios` or `composeScenarios`. Python's
  `+` operator has been removed. Select an explicit node matching mode.
  Exact instructions use the source clock. Use `time:0.25` for a native
  quarter-year coordinate when that is the intended pillar.
- All selected targets must resolve, including retargeted stress templates.
  A failed required action leaves the opening state intact. Select the
  intended components explicitly when applying only part of a stress.
- A roll requires explicit fixing, volatility aging, carry and hazard
  elections. The volatility clock used for carry also applies to later
  pricing. FX forwards and swaps retain separate settlement currencies.
  Other products use their existing cash conversion and payment cutoffs.
  Check coverage before using the totals.
- Rate assignments require dated periods and explicit accumulation
  conventions. Forecast edits apply to eligible stored inputs. A generated
  forecast alone cannot be edited as a stored value.
- Scenario reports distinguish ordered deliveries from net changes.
  A saved application supports replay only when it includes the required
  opening inputs and the matching build is available.

### Core contracts across Rust, Python and WASM (breaking)

- Canonical identity uses `c2`. Integer and floating-point tokens have
  distinct identities. JSON loaders reject duplicate keys. Recompute
  fingerprints from the original inputs when moving to this version.
- `RoundingContext` requires version 2 and records separate input and output
  scales. Output precision no longer determines whether an amount is zero.
- OHLC variance requires an estimator and an annualization factor. Supply the
  preceding close for close-to-close and Yang–Zhang estimates only.
- CPI sources carry series identity and observation history. Credit pools
  specify either a homogeneous population or a roster with issuer weights,
  recovery rates and credit curves. Rate and hazard replay require evidence
  of the original calibration.
- The [core decision inventory](../docs/decisions/financial/README.md#methodology-records)
  links the supported inputs, error behavior and verification limits.

### Credit: loss of a finite pool without a tranche

- **New:** `expected_pool_loss(params, cap)` and `pool_loss_distribution(params)`
  (WASM `expectedPoolLoss` and `poolLossDistribution`) give the expected capped
  loss of a homogeneous credit pool, and the probability of every loss level.
  `PoolLossParams` takes the number of names, default probability, recovery,
  correlation and copula. All are required.
- **Differs from a tranche price:** the correlation is used as given. Tranche
  pricing smooths a correlation near 1% and 99%.
- **Limits:** a Student-t copula with few degrees of freedom often fails to
  converge. The distribution of an index-sized pool takes tens of seconds with a
  random factor loading or two-factor copula.

### CDS tranches with random factor loadings price again

- **Fixed:** a CDS tranche with a `random_factor_loading` copula failed with a
  solver convergence error unless its loading volatility was very small. The
  integrator now splits at the default threshold when a loading is clipped at
  one. Other copulas, and loadings that never reach one, give the same results
  as before.
- **New (Rust):** `ConditionalDefault::needs_residual` is public.

### Credit: scorecards with judgement and a matrix

- **Changed:** `CreditScorecardExtension(config)` runs a versioned
  `ScorecardTemplate`: factor groups, analyst grades with a rationale, weights or
  a two-way matrix, and dated, capped notches. `internal_scorecard_template` is
  an example of our own. No agency grid is included.
- **Stricter:** a scorecard needs an explicit `period` and results that came from
  the model, which must name a `source_snapshot`. Formula units are declared and
  checked. Bands may not leave gaps or overlap.
- **Missing evidence** withholds the grade. `min_evidence` allows an advisory
  grade, which never meets `min_rating`.
- **Removed:** `ScorecardMetric`, the registry argument, and
  `ScorecardReport.data`, `warnings`, `errors` and `to_metric_scores_table`. The
  report has named fields, `to_groups_table` and `to_factors_table`. The status
  is `complete`, `partial` or `incomplete`; `minimum_check` holds the
  minimum-grade result.

### Credit: recoveries after a liability management exercise

- **New:** `models.credit.lme_recovery` (WASM
  `models.credit.lmeRecovery.lmeRecovery`) applies drop-downs, uptiers, new debt
  and double dips to a group of entities, and compares each claim's recovery
  with and without them.
- **Recovery waterfall by entity:** `RecoveryWaterfallSpec.group` states which
  legal entities owe and own what. Each case then values every entity and pool
  with `group_values`. `RecoveryCaseResult` gains `structure`, which
  `lme_recovery` accepts, and `entity_recovery`.
- **Changed:** `recovery_waterfall` rounds claims, values and cash to the minor
  unit, and pays through `entity_recovery`. Rust struct literals need `group`.

### Models credit: recoveries by legal entity

- **New:** `models.credit.entity_recovery` (WASM
  `models.credit.entityRecovery.entityRecovery`) distributes a group's value
  across its creditors. Collateral, guarantees with caps, holding companies,
  deficiency claims and intercompany loans, circular ones included, are all
  inputs. Results show what each pool and entity paid on each claim, and add
  up to the value distributed to the cent.
- **Removed:** `credit.recovery_waterfall` with `RecoveryClaim`,
  `RecoveryAllocation`, `RecoveryWaterfallResult` and `allocate_recovery`
  (WASM `recoveryWaterfall`). Pass one entity instead. Its assets no longer
  include the collateral, which goes in `pools`. A secured claim's deficiency
  ranks where its obligor entry puts it.
- **Downside paths:** `DownsidePath.recovery` is an `EntityRecovery`, with one
  row per facility in input order and amounts as money.
- **Core:** `Money::round_parts` rounds amounts to the minor unit so that they
  add up to a total.
- **Rounding:** entity recoveries are rounded together, so each entity pays out
  exactly what it has and receives, and each claim's sources add up to it.

### Term loans: an early end keeps the repayments before it

- **Fixed:** a term loan whose maturity is brought forward, by a covenant or a
  refinancing, keeps the instalments due before that date. Linear, level-payment
  and weighted plans were spread again over the shorter life, and plans with
  dates after the new maturity failed. Coupon, fee and rate-reset dates before
  the early end also stay where they were, for term loans and revolvers.
- **New:** `CashFlowBuilder::early_end` ends a schedule before its maturity, and
  `build_periods_until` does the same for a list of periods.
- **Make-whole:** `TermLoan::prepayment_price` never returns a price below the
  stated call price.

### Statements capital: a bond can be issued on the first day of a period

- **Fixed:** a bond issued on the first day of any period after the first failed
  with a balance error.

### Statements capital: refinancing with new debt

- **Refinancing:** `ModelBuilder.refinancing` retires a loan, bond or revolver
  with a new loan or bond, at maturity or earlier at its call price. The new
  debt's issue date is the refinancing date and its principal is a maximum; the
  engine issues only what is needed.
- **Gate:** an optional metric, such as leverage, read at the close of the
  period before. If it fails, nothing is issued and the unpaid maturity shows
  as arrears. Simulated paths each decide for themselves.
- **Reporting:** `CapitalStructureCashflows.refinancings` gives the status, the
  gate value and the use of the proceeds.
- **Rust:** `CapitalStructureSpec` literals need `refinancings`.
  `TermLoan::prepayment_price` takes a `PrepaymentPurpose`, because a soft call
  premium is owed only on a refinancing. `Bond::redeem` is new.

### Statements capital: pricing grids and default interest

- **Pricing grids:** `ModelBuilder.pricing_grid` (WASM `pricingGrid`) moves a
  loan's margin and a revolver's commitment fee with a metric such as leverage.
  The metric is read at each period close, and the new tier starts with the
  next interest period after the compliance certificate is due.
- **Default interest:** `ModelBuilder.default_rate` (WASM `defaultRate`) adds a
  margin while a facility has unpaid amounts due or, if elected, while a
  covenant default is uncured. It adds to grids and covenant rate increases.
- **Reporting:** `CapitalStructureCashflows.pricing_changes` lists every change
  with its source and effective date, covenant rate increases included.
- **Rust:** `CapitalStructureSpec` literals need `pricing_grids` and
  `default_rate`. `LoanScheduleAdjustments` gains `fee_steps`, and
  `RevolvingCredit::coupon_period_starts` is new.

### Statements capital: issue discount and upfront fees are amortized

- **Three new components:** `cs.oid_amortization`, `cs.oid_write_off` and
  `cs.unamortized_oid` report the discount and upfront fees of term loans and
  revolvers in Rust, Python and WASM. They are non-cash and stay outside
  `cs.interest_expense` and the cash check. Rust struct literals of
  `CashflowBreakdown` need the three fields.
- **Method:** a term loan amortizes at its effective rate, and a prepayment
  writes off its share of what is left. A revolver's fee is spread evenly to
  maturity.
- **`TermLoan::oid_schedule` and `RevolvingCredit::oid_schedule` (Rust):** the
  contractual unamortized balance by date.
- **Fix: effective rate of a loan with cash sweeps.** `oid_eir_rate` and the
  carrying values that go with it left cash sweeps and other prepayments out of
  the lender's receipts. They now count them, so these metrics change for loans
  with `cash_sweeps` or proceeds sweeps.

### Statements capital: prepayments can pay a loan's call price (breaking)

- **Price election:** every waterfall prepayment takes a price, `at_par` or
  `call_schedule`, in Rust, Python, WASM and the schema: `price` on
  `mandatory_prepayment`, `voluntary_prepayment`, `ecf_sweep` and
  `proceeds_sweeps`, `trap_sweep_price` on `distribution_gate` and
  `sweep_trapped_price` on a reserve. It is required when an elected term loan
  has a call schedule, and has no default. Such a loan could not be prepaid
  before. Rust struct literals need the new field.
- **Call price:** `call_schedule` pays the loan's hard call price or make-whole
  on the last day of the period. It pays par under a soft call, and skips a loan
  that has no call provision in force yet.
- **Premium reported:** `cs.prepayment_premium` is the premium paid in cash. It
  is not principal or interest expense, and it joins the exact cash check. Each
  prepayment outcome gains `premium` and `not_callable`. A requested amount is
  principal, and cash that cannot also cover the premium repays less.
- **`TermLoan::prepayment_price` (Rust):** the clean price per unit of principal
  a borrower pays to prepay on a date.
- Prepayments of loans without a call schedule, and of revolvers, are unchanged.

### Valuation results and historical risk

- **Breaking change.** Construct `MarketHistory(base_date, scenarios)` with
  the exact sample to replay. Rust, Python and WASM no longer accept
  `window_days`. Each supplied scenario has equal weight.
- **Breaking change.** Rust callers read `ValuationResult` measures and
  conventions through `get_measures()` and `get_metric_conventions()`.
  Both `set_measure` and `with_measures` reject non-finite values.
  Portfolio reports retain failed risk batches in `degraded_positions`.
  The obsolete `skipped_metrics` field and `values_skipped` column are gone.
- Optional cashflow explanations report `total_entries` before truncation.
  If decomposition fails, the trace contains `unavailable_reason` and no
  rows, even with a zero entry limit. The price remains available.
  Standalone cashflow export still returns the error.

### Statements: hedge settlements, distress totals and typed analytics cells

- **Hedge settlements:** a hedge's `DerivativeSettlement` row is netted into
  its signed coupon cash, so a receipt is interest income and a payment is
  interest expense. The same row on a borrowing is rejected; before, every
  such row failed as an unknown kind.
- **Distress cash in totals:** `CashflowBreakdown.distress_cash` (Rust,
  Python, WASM and the schema) is the signed company cash of recoveries,
  accrual paid on default and protection payments. The native-currency and
  reporting-currency totals carry it, and `cs.distress_cash.<scope>` reads it.
  It stays outside interest, principal, fees and waterfall claims. The dated
  `distress_cash` rows are unchanged.
- **PIK payoff:** a full prepayment with earned, uncapitalized PIK is
  rejected when contractual payoff terms are unavailable.
- **Typed analytics cells:** statements analytics no longer reads a masked or
  unavailable cell as `NaN`. Capital-structure summaries, sensitivity paths,
  introspection and the DCF equity bridge fail with the cell's status and
  reason (for example `is unavailable (missing_input)`); an absent cell is
  still skipped or reported as having no cell. `SensitivityResult.get_value`
  (WASM `sensitivityResultGetValue`) raises `KeyError` (`not_found`) for a
  case cell without a value and returns `None` only when the cell is absent.

### Statements analytics: incomplete evidence and exposure coverage

- Cash dividends no longer stand in for declared dividends in the retained
  earnings check. Working-capital comparisons with a missing balance are
  incomplete; out-of-tolerance comparisons fail.
- A non-passing required statement check suite blocks corporate valuation
  and credit outputs. Credit scorecards with incomplete positive-weight
  evidence or metric errors withhold the grade.
- Relative-value composites require every positive-weight dimension.
  Roll-forwards check opening-to-prior-close continuity, and lenient mode
  no longer reports success for a broken identity.
- A child scenario's model-wide override replaces inherited per-period
  overrides for that node. The child's own per-period entries still win.
- Lifetime IFRS 9 ECL rejects a cumulative PD curve ending before the
  measurement horizon. CECL WARM integrates exposure across its dated
  knots rather than depending on the loss bucket width.
- A positive undrawn commitment requires an explicit credit-conversion
  factor. Linear CECL reversion requires `lookback_years` and splits
  measurement at curve knots and regime boundaries.
- A supplied CECL policy must specify all required settings. Omitting the
  entire policy still selects the embedded policy. At zero origination PD,
  IFRS 9 staging applies the absolute increase without taking a PD ratio.
- Bundled interest coverage aligns trailing-year EBITDA and interest expense.
  Negative cash fails the runway check even if cash burn is nonpositive.
- Comparable-company runs reject repeated peer IDs. An explicit minimum
  rating now fails the scorecard when a complete grade falls below it.

### Statements analytics: impairment policies, dividends and interest checks (breaking)

- **IFRS 9 staging policy:** a supplied `StagingConfig` must state every
  field; an explicit `null` still disables the relative PD trigger or selects
  the core rating scale. Omitting the whole policy selects the embedded one.
  With the notch trigger enabled, a rating missing from the staging scale, or
  only one of the two ratings, is an error rather than no deterioration.
- **Dividends payable:** `DividendReconciliation` takes an optional
  `dividends_payable` node with a dated first-period opening. Cash paid is
  compared with opening payable plus declared dividends less closing payable.
  A difference beyond tolerance is now an `Error`, not a `Warning`. The
  corporate taxonomy adds `dividends_payable` (48 items), and
  `ThreeStatementPolicy.opening_dividends_payable` (Rust, Python, WASM) carries
  the opening for the bundled three-statement suite.
- **Capital-structure interest:** the automatic comparison against
  capital-structure interest is an identity. It uses the check configuration
  tolerance (exact by default), checks units, and reports a difference as an
  `Error`. The balance-times-rate estimate remains an advisory `Warning`.

### Statements: interest accrued at a period close includes the last day

- Accrued interest at a capital-structure period close now runs through the
  end of the period's last day, and a coupon settling on the exclusive end
  date counts as unpaid accrual. Before, each close omitted one day of
  interest: a 1,000,000 loan at 5% 30/360 accrued 12,361.11 instead of
  12,500 at a 90-day quarter close. A coupon whose accrual runs past the
  period end on its payment date is an error. Balances, covenants and FX still
  use the `end − 1 day` snapshot.

### Core conventions: calendar metadata, private periods and CDS dates (breaking)

- **Calendar metadata:** `CalendarMetadata` carries a `purpose`
  (`CalendarPurpose`), and every supported period a `CoverageBasis`
  (`published`, `recurring_rule`, `secondary` or `projected`) and its pinned
  sources, in Rust, Python, WASM and the schema. Calendar JSON must declare
  both, and published periods must cite a source pinned by edition, retrieval
  date and SHA-256. Japanese equinox years from 2028 and Hong Kong years from
  2101 are `projected`.
- **NERC calendar:** rolls, business-day addition and joint calendars reject
  a calendar whose purpose is `holiday_labels` (`nerc`). This replaces the
  commodity forward's string comparison.
- **Pinned sources:** every dated calendar row from 2015 cites a primary
  source. SIFMA settlement dates gain
  `core/data/sifma_settlements.provenance.json`.
- **Astronomical tables:** each lunar and equinox table declares its own year
  range in `core/data/lunar_tables.provenance.json`, which also pins
  `lunar_python`, the generator revision, the civil-time assumption and each
  output hash. `chinese_new_year.csv` now comes from the same generator. The
  shared `BASE_YEAR`/`END_YEAR` constants are gone.
- **Periods (Rust, Python, WASM):** `Period` fields are private.
  `Period::new(id, calendar, is_actual)` derives the start and end from the
  id and calendar, so callers can no longer supply their own bounds; read them
  with `get_id`, `get_start` and `get_end`. A valuation stub comes from the
  valuation date and fails when the date falls outside the period.
- **Fiscal periods:** days and weeks of the last representable fiscal year no
  longer fail. Only fiscal day 366 and week 53 look up the next fiscal
  year's opening.
- **CDS dates (Rust):** `CdsDateRegime::resolve` returns `CdsContractDates`
  (accrual start, protection start, upfront settlement, maturity and the
  default-payment lag). Calibration builds its CDS quotes through it.
  CDS and CDS index `validate` no longer reject an upfront that settles
  after maturity, which a short-dated resolved trade produces.
- **CDS options:** without an `underlying_start_date`, the spot underlying
  accrues from the standard accrual start (the business-day-adjusted
  quarterly roll on or before step-in) instead of the day after the
  unadjusted roll. A 2025-01-01 valuation now accrues from 2024-12-20, not
  2024-12-21, which moves option values by one day of premium accrual.
- **Structured credit:** every month count uses the record 007 completed-month
  count. Pool seasoning returns an error for a reversed or invalid date range
  instead of reporting 0 months.
- **Qualification:** day counts, calendars, rolls, schedules, SIFMA dates, FX,
  money, periods, cashflows, NPV, IRR, ratings and barrier consumers gained
  independent reference fixtures from QuantLib, ISDA, the Japanese Cabinet
  Office, the Hong Kong Government Gazette, SIFMA and other cited sources.
  They are registered in `goldens/fixtures.toml`.

### One harness for comparisons with external values

- **New home:** every test that compares public results with values from outside
  this repository (QuantLib, Bloomberg, R, SciPy or a cited formula) is in
  [`goldens/`](../goldens/README.md), with its data, generator and Rust, Python
  and WASM tests. `mise run goldens` runs them alone.
- **Same checks:** the moved tests keep their tolerances. Expected values differ
  only in the last digits, where a new generator reproduced them.
- **Not goldens:** tests that record engine output, or only borrow a market or an
  instrument, stay with their crate and are no longer called golden.
- **Removed (Rust, test support):** `finstack_quant_test_utils::golden` and
  `finstack_quant_test_utils::Error`. The fixture loader is now in the unpublished
  `finstack-quant-goldens` crate. The `assert` helpers are unchanged.

### Toolchain and dependency upgrades

- **Rust 1.100.1** is the pinned toolchain and the workspace `rust-version`
  (was 1.97.1).
- **Bindings:** PyO3 0.30 and rust-numpy 0.30 (was 0.29); maturin 1.16,
  wasm-pack 0.15.2, binaryen 134.
- **Rust crates:** arrow 60 (was 57) and jsonschema 0.66 (was 0.28).
  `getrandom` 0.4 selects Web Crypto on `wasm32` through its `wasm_js`
  feature alone, so the `getrandom_backend` cfg flag is gone from the WASM
  build flags.
- **Development tools:** Python 3.14.9, uv 0.14, ruff 0.17, Node 26,
  cargo-deny 0.22, cargo-semver-checks 0.52, cargo-nextest 0.9.154 and
  osv-scanner 2.8. Ruff's newly stable `PLR0917` is ignored alongside
  `PLR0913`.

### Convertible bonds: coupons, exercise dates and settlement

These change prices, risk and reported cashflows.

- **Earned coupons survive conversion.** Converting keeps every cash coupon
  whose contractual period ended on or before exercise, at its payment-date
  value, on both lattices. A coupon split by amortization or a rate reset is
  earned only when the whole period ends.
- **Exercise and payment order.** A right that expires before a coupon,
  repayment or PIK capitalization no longer collects it when both round to one
  tree step, and a put there is paid on the principal still outstanding. A call
  window that opens before a coupon can be used without paying the coupon in
  full. Rights ending just before maturity price on the default grid. A grid too coarse to keep the
  order fails with a message to increase `tree_steps`.
- **Call and put risk.** A binding cash exit is applied before the conversion
  boundary is smoothed, which removes spurious DV01 from debt already
  extinguished. 11 regression values were repriced.
- **Soft calls with a put** resolve the put before weighting by the trigger
  probability, so debt the put replaces no longer affects value.
- **Repayments and conversion.** Principal due on or before a mandatory
  conversion stays payable, and is reported, even if it is paid that day or
  later.
- **Make-whole calls** count principal due while an earlier coupon is still in
  its payment lag.
- **Settlement.** Clean price and accrued exclude claims already delivered to
  the seller. A buyer settling on or after maturity or mandatory conversion
  receives only cash still unpaid.
- **`jump_to_default`** recovers no principal on the mandatory conversion date.
- **Negative share prices** are a validation error.
- **Extreme volatility.** The tree no longer returns NaN when a node's share
  price move exceeds the floating-point range but its share price does not.

### Factor schemas belong to the factor crate (breaking)

- **Location:** the 14 factor-model and risk JSON schemas live in
  `finstack-quant/factor/schemas/factor_model/1/`, written by the crate's own
  `gen_factor_schemas` binary. The models crate publishes only its own schemas.
- **Nine URIs change** from `https://finstack_quant.dev/schemas/models/1/` to
  `https://finstack_quant.dev/schemas/factor_model/1/`, and their index domain
  from `models` to `factor_model`: `levels_at_date`, `market_dependency`,
  `period_decomposition`, `position_risk_decomposition`, `position_risk_report`,
  `position_risk_request`, `risk_budget_result`, `risk_decomposition` and
  `stress_attribution`. The five URIs already under `factor_model/1`, including
  the credit factor model's, do not change.
- **`models.factor.schema`** (Python and JavaScript) now serves all 14 schemas;
  it served five.
- **TypeScript:** `finstack-quant-wasm/types` exports the factor types under
  `factor` instead of `models`, for example `factor.CreditFactorModel`.
- **Rust:** `finstack_quant_factor::schema::MODELS_ARTIFACTS` is removed;
  `schema::ARTIFACTS` lists every factor schema.

### Wrong factor and position labels are errors (breaking)

- **Unknown factor ids:** `FactorCovarianceMatrix.variance`, `covariance` and
  `correlation` report an error for a factor the matrix does not hold. They
  returned `0.0`, so a mistyped id read as zero risk. Rust returns
  `InputError::NotFound`, Python raises `KeyError`, and `factorVariance`,
  `factorCovariance` and `factorCorrelation` throw with kind `not_found`. A
  factor in the matrix with zero variance still returns `0.0`.
- **Stress attribution tables (Python):** `build_stress_attribution` raises
  `ValueError` when `position_ids` and the table's column labels differ or stand
  in another order. It ignored the labels before, so losses could be reported
  under the wrong position. Pass `None` to take the ids from the table, or
  reorder it with `frame[position_ids]`. The text labels `"0"`, `"1"` or
  `"column_0"`, `"column_1"` are still read by position.

### Scenario helpers that other crates share (Rust, breaking)

- **`instrument_envelopes` moved** from `finstack_quant_scenarios` to
  `finstack_quant_valuations::instruments::json_loader`, beside the loader that
  reads the same envelopes.
- **`MarketContext::roll_volatility_clocks`** (new) moves every volatility clock
  dated on the opening date to a new date. The scenario time roll calls it.
- **`math::units::checked_scale_pct`** (new) is the one percentage change with an
  overflow and underflow check for plain numbers. Commodity price and statement
  shocks share it.
- **Statement rate bindings** convert the curve rate with core's
  `Compounding::convert_rate` instead of a second copy of the formula. Across
  171,678 rate, tenor and compounding combinations the converted rate moved by at
  most 1.2e-13. A discount factor below about 5.6e-309 now binds to a continuous
  or periodic rate when that rate is finite; it was refused because its
  reciprocal overflows. A simple rate is still refused there.

### Attach tags to an existing market from Python and JavaScript

- **`MarketContext.set_hierarchy` (Python) and `setHierarchy` (WASM)** attach a
  tagged market-data hierarchy to a market you already have, so a scenario can
  shock every curve that carries a tag. Before, a host could attach one only
  through the calibration settings or by loading market JSON.
- **`MarketContext.hierarchy`** reads the attached tags back.

### Example notebook: shock every curve that carries a tag

- **New notebook `06_scenarios/tagged_curve_scenarios`.** It tags curves in the
  market-data hierarchy, then widens all credit tagged `IG_HY = "IG"` and moves
  the USD OIS, SOFR and basis curves together with one `currency = "USD"`
  filter. It also shows how overlapping tag shocks combine.

### Feature transforms: more ways to build a signal

- **`combine_columns` averages several columns into one signal**, such as a
  value score, a momentum score and a reversal score. Each row is
  `sum(w * x) / sum(|w|)` over the columns present on it. A negative weight
  flips a column's sign. A row needs every column with a nonzero weight, or
  `min_count` of them.
- **`neutralize` takes `groups` and `weights`.** With sectors as groups it
  removes sector and duration together, and copes with a date that lacks a
  sector, which hand-made 0/1 columns did not. Weights set how much each row
  counts in the fit. They cannot be combined with `"output": "zscore"`. In Rust
  the function has two more arguments (breaking).
- **`rolling_robust_zscore`** scores a value against the median of its window, so
  one bad print stands out. `rolling_zscore` counts the print in its own
  standard deviation and cannot pass 2.04 with six values. The documentation now
  states that ceiling, and the one of `ewma_zscore`.
- **`rolling_regression` replaces `rolling_regression_residual` (breaking).** It
  returns the rolling intercept, one beta per factor and R² beside the residual,
  as named columns. Factors are named: a table or a `dict` in Python,
  `PanelTransformColumn[]` in WASM. Take the `residual` column for the old
  result.
- **`ewma_corr`** is a new operation of `transform_timeseries_pairwise`: an
  exponentially weighted correlation that lets old days fade instead of dropping
  them at the edge of a window. It gives its first result after `span` pairs
  unless `min_periods` says otherwise.
- **core (Rust):** `math::stats::EwmaCorrelation` is the running state behind it.

### Feature transforms: exact caps, checked requests and one error kind

Successful results are unchanged to the last bit, checked on 11,799 calls.

- **`neutralize` leaves a date with no complete rows missing.** It used to fail
  the whole call, so an exposure from a rolling feature always failed on its
  first dates. A date with some complete rows, but too few to fit, still fails.
- **`cap_weights` accepts a cap that a side can just fill.** With 49 equal
  longs and shorts and `max_abs = 0.5 / 49`, rounding made the capacity look
  short and the call failed. A cap below capacity still fails.
- **A pipeline is checked in full before any operation runs.** `transform_panel`
  used to report an unknown `input` or a bad parameter only when it reached that
  operation, after computing the earlier ones. An error of an earlier operation
  could hide it.
- **A result outside the finite range is a validation error** that names a row.
  `demean`, `rolling_cov`, `rolling_beta`, `neutralize` and the rolling
  regression residual reported it as an internal error, which Python
  raised as `RuntimeError`. It is now `ValueError`, as for the other operations.
  A solver that does not converge is still a `RuntimeError`.
- **Timestamp keys (breaking, Rust):** `datetime_order_key` and
  `naive_datetime_order_key` return a `Result`. They reject years outside 0001
  through 9999 after conversion to UTC. `9999-12-31T23:30-01:00` used to panic,
  and years before 0001 gave keys that do not sort in time order.
- **Timestamp keys (Python):** those timestamps raise `ValueError`. So does a UTC
  offset with a fraction of a second. The fraction was dropped, so two different
  instants could share a key.
- **core (Rust):** `math::stats::NORMAL_MAD` is the median absolute deviation of
  a standard normal variable.

### P&L attribution counts every payment inside the window

- **Option and cap settlements** were missing from total P&L in all four
  methods. A USD 10m 3% cap that receives 25,000 on a caplet fixed at 4%
  reported a total of -25,027.63 with markets unchanged. It is -27.63. A
  thousand calls struck at 100 that expire at 115 and pay two days later
  reported -10,010.96 over that window. They earn 4,989.04.
- **Payments fixed by a price observed inside the window** were booked at the
  opening projection. A commodity forward delivered at 80 against a contract
  price of 65 reported 0.55 instead of 9,992.88. A USD 5m bond index total
  return swap reported 47,505 instead of 144,411. The difference from the
  projected amount is now booked to the factor that was observed, and a note
  states both amounts.
- **Missing records are errors.** An NDF past its fixing date without a
  recorded fixing, or an option without its settlement record, no longer
  returns a total without the payment.
- **Products that fix on the closing date** no longer count the move twice. A
  commodity forward maturing that day put 9,988 of spot P&L into rates as well,
  offset in the residual.
- **Fixings observed inside the window** are spot P&L, not carry. For an Asian
  option whose spot moves from 100 to 110, carry was +717 and is -58.
- **Pull to par** discounts the bond's flows at its own opening yield. A par
  bond with a 200 bp credit spread reported +2,899 per USD 1m over 90 days. It
  is -115. The rest moves to roll-down, and total carry does not change.
- **FX touch, barrier and digital options, and variance swaps** can be
  attributed. They failed when the surface carried an expiry clock, or when the
  window contained an observation. A variance swap paid inside the window needs
  its payment state recorded as `Discharged`.
- **Metrics-based attribution (breaking)** flags a result invalid when a
  declared market source moved and no metric measures it, for example a SABR
  cube, an FX delta surface or a total return swap's index. With strict
  validation, the default, that is an error. The move used to sit in the
  residual of a valid result.
- **Taylor attribution (breaking, Rust):** `TaylorAttributionConfig::vol_bump`
  is an `Option` in the surface's own quote unit. By default it is 0.01 for
  Black quotes and 0.0001 for normal quotes. The old default of 0.01 failed for
  normal volatilities below 100 bp and left about a fifth of the volatility P&L
  unexplained just above it.
- **Autocallable theta** counts a redemption paid on the roll date. In the test
  case with a 100,000 redemption and a 2,000 coupon, theta was -103,140 and is
  -1,140.
- **A scenario time roll** that includes a cap or floor records the fixings it
  crosses at their opening projections, as it does for swaps. The rolled market
  used to fail for a missing fixing.
- **NDFs, commodity forwards and total return swaps** use a recorded fixing or
  level only from its own date. An NDF with a later fixing recorded used to
  show no FX risk before it.
- **New in Rust:** `AttributionRequest` gains `simulated_closing`, for a
  scenario horizon without recorded closes, and `prepared_measures`.
  `Instrument::horizon_observed_state` takes a `HorizonHold`, and
  `Instrument::with_bumped_fx_quote` takes the valuation date.

### American and Bermudan option theta and gamma with dated events

- **Equity and commodity options on the tree model** no longer change tree
  method from one valuation date to the next when a cash dividend or an
  exercise date must fall on a tree node.
  The pricer used a Leisen-Reimer tree when the days to expiry (reduced by the
  event dates) needed an odd step count and a Cox-Ross-Rubinstein tree when
  they needed an even one, so one-day theta compared two methods. Against
  QuantLib finite differences, for American options with four quarterly
  dividends (120 cases), the worst theta error falls from 90% to 2%. With one
  dividend halfway to expiry (36 cases), the worst gamma error falls from 29%
  to 0.3%.
- **What remains is grid error** at the default 201 steps. It shows where
  theta is small: up to 25% (0.001 a share) with a dividend halfway to expiry,
  and more in relative terms at 8% to 12% volatility, where this change has no
  effect. `tree_steps=1001` cuts the halfway case to 2%.
- **Prices move** on the dates that used Cox-Ross-Rubinstein, by up to about
  0.02 on a 100 stock. Other dates, and American options without cash
  dividends, do not change.
- **`BinomialTree::new`** (Rust) takes even step counts and no longer rejects
  them. Even counts invert the binomial distribution exactly, so a European
  price equals Black-Scholes. `AlignedLattice` loses its `method` field.
- **New in Rust:** `core::math::special_functions::log_beta_quantile` returns
  the log of a Beta quantile for a log probability, including tails too small
  for `beta_quantile`.

### Performance analytics: drawdowns, period statistics and regressions

- **Drawdowns of a price panel now end when the price is back at its peak.**
  `Performance` compounded rounded returns, so a full recovery could stop about
  1e-17 short and the drawdown stayed open. Prices of 100, 96, 100, 90, 100, 86,
  100 and 105 were one seven-day drawdown; they are now three two-day ones.
  Episode lists, longest duration, and the Burke and Sterling ratios change where
  this happened. Drawdown depths move only by rounding.
- **A return panel cannot see prices,** so it still compounds. Build the panel
  from prices when you have them.
- **`Performance` JSON** of a price panel has a new `prices` field, which must
  reproduce `returns` exactly. JSON saved by an earlier version restores as a
  return panel.
- **`period_stats` no longer fails on equal returns.** Three or more periods
  of, for example, 0.6% gave "extrema, mean or win rate are inconsistent",
  because the rounded mean fell just outside the range of the returns. Such a
  mean is now the nearest return it averages, so `avg_win`, `avg_loss` and the
  payoff ratio can also move in the last digit.
- **Regressions on nearly collinear factors return a result.**
  `multi_factor_greeks` and `constrained_least_squares` rejected valid fits of
  factors that differ by about one part in 100,000 or less. Those fits are now
  refined in higher precision. Against exact solutions the loadings are right to
  at least nine digits down to one part in ten billion, and to seven at one part
  in a trillion. An error that remains gives the condition number of the factors.
  Other regressions move only by rounding: at most 3e-16 in absolute terms in
  2,460 values checked.
- **Faster:** `skewness`, `kurtosis`, `parametric_var`, `cornish_fisher_var`,
  `treynor` and `summary` run at least 100 times faster, and `beta` and `greeks`
  at least 50 times. They do the same exact arithmetic on integers, so results
  are unchanged to the last bit. A summary of four series with 2,500 returns
  takes 4 ms instead of 450 ms.
- **Restored results are checked.** `BetaResult`, `GreeksResult` and rolling
  `DatedSeries` JSON with impossible values, such as a negative standard error,
  an R-squared of 3 or a negative volatility, is rejected.
- **Python:** `ticker_idx` accepts NumPy integers.
- **WASM:** `analytics.validateSummary` throws a `TypeError` for an argument
  that is neither a table object nor its JSON text. The message for a malformed
  table object now starts with the argument's name, as it did for JSON text.

### Performance analytics: one implementation per calculation

- **A return panel's drawdowns compound returns in log wealth throughout.**
  Before, most histories used a shorter product. In 6,000 generated
  loss-then-recovery pairs, 10 episodes that used to close now stay open: exact
  wealth is still a hair below its peak, and the more accurate path sees it.
  Price panels are unaffected, because they compare observed levels.
- **Last digits move** in `volatility`, `sharpe`, `period_stats` and
  return-panel drawdowns, and in `summary` and the ratios built on them.
  `volatility` now uses the moments, error check and exact fallback of a
  `rolling_volatility` window. Against 70-digit references for 240 histories,
  the worst drawdown error falls from 4e-15 to 2e-16 and the worst `volatility`
  error from 3.3e-16 to 2.5e-16. The worst Sharpe error rises from 8e-15 to
  1.2e-14, and its average falls by half.
- **Factor regressions on extremely small returns** (below about 1e-292) no
  longer reject a perfect fit. Of 600 generated perfect fits in units of about
  1e-320, `multi_factor_greeks` used to reject 56. Ordinary returns give the same
  results in the same time.
- **Speed:** `excess_returns` converts each date's cash once instead of once per
  ticker, so four tickers take about a quarter of the time. Some fast paths are
  gone. For 2,520 returns `volatility` takes 20 µs (was 2), a Sharpe ratio with
  cash 90 µs (was 71), `max_drawdown` 34 µs (was 10), monthly `period_stats`
  45 µs (was 7), and building a four-ticker return panel 140 µs (was 25).
  `reset_date_range` on that panel takes 91 µs (was 5). `summary` is unchanged.
- **Restoring a `Performance`** reports a return below -1, or a total loss before
  the last observation, in the same words as building one.
- **Rust only:** the `analytics_extended` benchmark target is gone. Its checks
  against fixed values now run in `analytics_coverage`.

### Pricing models: one implementation per calculation

- **Prices do not change.** Copulas, recovery, closed forms, SABR, the PDE
  solver, the lattices and Monte Carlo each lose their duplicate versions of a
  calculation, and every probed result matches the old one bit for bit. The one
  exception needs direct Rust use: `simulate_fractional_batch_philox` with an odd
  number of steps can differ in the last digit, on about one path in 10,000. The
  rough-volatility option models always use 100 steps.
- **`hw_bond_vol` is removed (breaking)** from Rust and Python, and `hwBondVol`
  from WASM. Use `HullWhiteParams(kappa, sigma).bond_vol(t, expiry, maturity)`.
- **Lattices are faster.** Pricing on a short-rate tree takes 0.6 to 0.8 of the
  time it did, calibrating a Black-Derman-Toy tree about 0.65, and pricing a bond
  on the rates-credit lattice 0.5 to 0.7.
- **Some building blocks are slower:** a batch of rough-volatility paths by 6% to
  11%, a single rough Bergomi, Cheyette or QE Heston step by about 5%, and a
  single implicit time step of the PDE solver by about 16%. Whole PDE solves take
  1.00 to 1.06 of the time they did.
- **Trees (Rust, breaking):** `TreeValuator` has two required methods,
  `claim_at_maturity` and `claim_at_node`. `ShortRateTree::price` takes a
  `LatticeSpread` and a valuator.
- **Monte Carlo (Rust, breaking):** `PathState` reads and writes by `StateKey`
  through `get` and `set`; the text keys in `state_keys` are gone.
  `finite_diff_from_inputs` with a `FiniteDiffUnit` replaces the separate delta
  and gamma functions. `LmmParams::bond_ratio` is the one product of forward
  factors between two tenors.
- **Correlation (Rust, breaking):** `Copula` is one type built from a
  `CopulaSpec`. The trait and its four implementations are gone.
  `RecoveryModel::Constant` holds its rate directly, without
  `ConstantRecovery`.
- **Also removed (Rust),** with no production caller:
  - Monte Carlo: `PhiloxRng::{first_std_normal, at_normal_offset}`,
    `IndependentEstimatorAccumulator::{get_count, get_simulated_paths,
    observe_group}`, `GOBET_MIRI_BETA`,
    `HullWhite1FParams::{theta_times, theta_values}`,
    `GbmWithDividends::dividends_in_interval` and
    `CirPlusPlusProcess::with_constant_shift`.
  - Lattices: `ShortRateTreeConfig::with_curve_fit_tolerance_bp`, and
    `clamped_share`, `has_clamped_nodes` and `is_saturated` on the rates-credit
    tree.
  - Credit and rates: `StochasticPrepaySpec::regime_switching`,
    `StochasticDefaultSpec::student_t_copula`, the prepayment models'
    `factor_loading` and `YieldPanel::from_labeled_rows`.
    `StudentTCopula::mixing_quadrature` is now the function
    `student_t_mixing_quadrature`, and `DistributionSummary::from_values` is
    private to the crate.
- JSON shapes and the other Python and WASM names do not change.

### Cashflows: one path for building, reading and rolling a schedule

- **`build` takes the market and the valuation date (breaking).**
  `CashFlowBuilder::build(market, as_of)` replaces `build`, `build_as_of` and
  `build_with_cutoff` in Rust, Python and WASM. A floating coupon needs both. A
  missing one is a validation error that names the index. The builder used to
  take the forward curve's base date when no date was given, so a convertible's
  floating coupons now read their fixings at the valuation date.
- **Presets removed (breaking).** `ScheduleParams`, `FloatingRateSpec` and the
  observation-shift presets are gone. State the fields.
- **Schedules are immutable (breaking, Rust).** `update_flows`, `retain_flows`,
  `push_flow`, `with_notional` and `with_representation` are removed. Take a
  schedule apart with `into_parts` and rebuild it with `from_flows`. Python and
  WASM lose `with_notional` and `with_representation`.
- **`outstanding_on` is removed (breaking, Rust).** Read balances with
  `CashFlowSchedule::outstanding_at_dates`.
- **Credit model constructors validate (breaking, Rust).** Every constructor of
  `PrepaymentModelSpec`, `DefaultModelSpec` and `RecoveryModelSpec` returns a
  `Result`. Python and WASM already rejected the same inputs.
- **Floating replay takes its daily bounds once (breaking, Rust).** They come
  from `FloatingCouponEconomics::rate_params`.
- **Period totals (breaking).** `cash_total` (WASM `cashTotal`) replaces
  `aggregate_cashflows_checked`, and its Python argument is `currency`.
  `PeriodAggregation::get_period` and `get_amount` take a `PeriodId` in Rust. In
  Python and WASM a malformed label is a validation error instead of a miss.
- **The calendar-year ladder counts cash (breaking).** It takes cash rows, not
  parallel arrays with present values, and returns `principal_cash` and
  `other_cash` for each payment year and currency. A schedule in several
  currencies gives one row for each instead of an error. The ladder with present
  values in the instrument cashflow export has not changed.
- **Delayed-draw term loans on compounded overnight rates count earned interest
  once.** A commitment fee made the schedule list each overnight coupon twice, so
  the call price and accrued interest inside a coupon period were too high. USD
  100m drawn at 2% SOFR earned 155,608.03 after 14 days. It earns 77,804.02.
- **Term resets more frequent than payments** need no setup. The builder works
  out the reset grid itself, so Python and WASM can build these coupons. They
  failed before. `term_reset_starts` is no longer public.
- **Two fixing functions instead of four (breaking, Rust).**
  `materialize_fixings` and `project_fixings` take the projected fixings. A
  schedule holds its own in `get_meta().projected_fixings`. Python and WASM have
  not changed.
- **`project_floating_rate` is removed (breaking, Rust).** Call
  `project_index_rate`, then `calculate_floating_rate`.
- **`CashFlowSchedule.from_flows` (Python)** takes `CashFlow` lists, data frames
  and Arrow tables. Other objects with a `columns` attribute are a `TypeError`.
- **`CompiledFloatingCoupon::compile`** is the new name of
  `compile_with_nominal_dates` (breaking, Rust).
- **`calendar_ids` is optional** in a stored schedule's metadata. Rust and WASM
  used to reject a schedule without it, and Python filled it in.
- **Error messages.** A negative PIK coupon has one message for fixed and
  floating coupons and shows the whole coupon's amount. A Bus/252 coupon outside
  its calendar shows the whole range asked for. When a schedule has two errors,
  a missing fixing is now reported before a negative PIK coupon.

### Unused core functions removed (Rust)

- **Removed from `finstack_quant_core::math::stats`,** with no production
  caller: `scaled_std_dev`, `empirical_tail_mean`, `scaled_median_mad`,
  `ScaledMedianMad::standardized_deviation`, `CenterScale::inverse_sample`,
  `EwmaMoments::is_mature` and `WeightedTotals::is_fitted`.
- **Use instead:** `quantile_and_tail_mean_sorted` for a lower-tail mean, and
  `scaled_median_mad_in_place` with `ScaledMedianMad::scorer` for a robust
  score. `EwmaMoments::vol` is `None` until the state is mature.
- **Removed from the rest of core,** also with no production caller:
  - `math::special_functions`: `log_logistic`, `logistic_derivative` and
    `student_t_unit_variance_log_pdf`.
  - `math::linalg`: `combine_scaled_variances` and
    `SymmetricQuadraticForm::{variance_scaled, volatility_f64, q_f64}`.
    `scaled_total(1.0)` gives the volatility. `implied_scaled_variance` is now
    private.
  - `wire`: `serialize_open_unit_interval_f64` and
    `deserialize_open_unit_interval_f64`. The type `OpenUnitIntervalF64Wire`
    stays.
  - `validation::validate_source_metadata`, `BrentSolver::get_tolerance` and
    `MarketContext::iter_discount_curves`.
  - `math::stats::PreparedDesign`: `n_obs`, `n_features`, `cutoff`,
    `singular_values`, `leverage` and `coefficient_weight_column`; `n_terms` is
    now private. `LeastSquares` keeps its own versions. `ProjectedResiduals`
    loses `scaled_residuals` and `response_exponent`.
  - `math::linalg::sample_covariance_matrix`. For the population covariance use
    `sample_and_ledoit_wolf_covariance`.
- Python and WASM never exposed these functions. No result or JSON shape
  changes.

### Enum labels follow format options; percent and basis-point rates parse more slowly

- **Rust:** `Display` on 14 core enums, including `DayCount`,
  `BusinessDayConvention`, `CFKind` and `StubKind`, now follows a format width,
  alignment and precision. `format!("{:>6}", stub)` pads the label. These
  options used to be ignored. The labels themselves do not change.
- **Rust, Python and WASM:** creating a `Rate` from percent or basis-point text
  gives the same value and takes about 44 ns in Rust, up from 20 ns.
- Content hashes and volatility surface bumps give the same results. Their
  separate fast paths are gone.

### `WEEKDAY-ME` calendar

- **Rust, Python and WASM:** the new built-in calendar `weekday-me` is open on
  every weekday except December 25 and January 1, and on the last calendar day
  of every month even when that is a Saturday or Sunday. A holiday that falls on
  a weekend has no substitute day. Ids ignore case, so `WEEKDAY-ME` also works.

### Joint calendar ids resolve more slowly

- Resolving a joined calendar id such as `nyse+gblo` returns the same calendar
  and takes about 90 to 125 ns, up from 30 to 40 ns. A second copy of the id
  rules, kept only for speed, is gone.

### One calendar year cache for every supported year

- Holiday lookups and business-day counts give the same results. Dates before
  1970 or after 2150 now use the same year cache as other dates: a year of
  lookups in 2151 takes about 3 µs, down from 11 to 23 µs.
- A single-calendar Bus/252 count takes about 16 ns for one year, up from 13,
  and 109 ns for ten years, up from 78. A ten-year joint count takes about
  170 ns, up from 140.
- Counting an empty range on a joint calendar now checks only that each member
  covers the date, as it already did for a single calendar.

### One evaluation loop for scalar expressions (Rust)

- `CompiledExpr` gives the same values and errors. It now computes one value
  at a time instead of using separate column, literal and reused-buffer paths.
- Compiling and evaluating one row, which is how a composite instrument sizes
  each leg, takes about 475 ns, down from 573. Evaluating many rows is slower:
  a 256-row arithmetic chain over 16 columns takes about 12 µs, up from 1.2.

### Bumped curves keep their id (Rust)

- `Bumpable::apply_bump` on a discount, forward, hazard or parametric curve now
  returns a curve with the original id. It used to add a suffix such as
  `USD-OIS_bump_10bp` or `CDX_spread_50bp`. The other curve types and volatility
  surfaces already kept theirs.
- Bumped values do not change. Bumps made through `MarketContext` always kept
  the id, so Python and WASM results are the same.

### One path for bumping and restoring a curve

- `MarketContext::bump`, `apply_curve_bump_in_place` and `revert_scratch_bump`
  give the same results through one shared bump and one shared restore. A curve
  bump takes up to 17 ns longer, and a repeated bump to the same curve about
  75 ns longer, because the curve is always copied before it is changed.
- A bump aimed at the wrong kind of curve now names both kinds the same way:
  "expected HazardCurve, found DiscountCurve", where it said "found Discount".
- A volatility bucket bump with both an invalid percentage and an unsupported
  surface now reports the percentage first.

### `MarketBump` holds a target (Rust)

- The twelve `MarketBump` variants that paired an id with a `BumpSpec` are now
  one, `MarketBump::Target { target, spec }`. Write
  `MarketDataTarget::DiscountCurve(id).into_bump(spec)` instead of
  `MarketBump::DiscountCurve { id, spec }`. `FxPct`, `VolBucketPct` and
  `BaseCorrBucketPts` do not change.
- `target_and_spec` returns a borrowed target.
- `MarketBump` no longer reads or writes JSON; only a test did. Scenario files
  use `OperationSpec` and are the same.

### Least-squares fits lost about half their digits on ordinary data

- **Slopes, residuals and standard errors** from core's least-squares solver
  could be wrong from the seventh digit on, without an error, when the
  predictors were well conditioned. In 6,400 random fits with 2 to 8
  predictors, 434 slope vectors missed the exact answer by more than 1e-13,
  the worst by 2.1e-6. Now none does, and the worst is 4e-15. Standard errors
  were off by up to 1.2e-5 of their value and now agree to 6e-15. Fits take the
  same time.
- **Cause:** nalgebra 0.35 rotates the last 2×2 block of its singular value
  decomposition inaccurately. `BoundedSvd` now finishes the decomposition with
  its own rotations. For rank-deficient matrices the old factors and singular
  values were wrong by the size of the matrix.
- **Who is affected:** the econ regressions, tests and forecasts that use this
  solver, and the GMM, dynamic-panel, principal-component and yield-curve
  models that use `BoundedSvd`. Leverage, projected residuals and the features
  crate were already right. The econ reference tests hold unchanged. In the
  schema examples, one event-study intercept is now exactly 0 instead of 4e-19,
  and one error-correction residual differs in its twelfth digit.

### Monte Carlo exercise regressions with dependent state variables

- **Wrong continuation values:** the regression behind Bermudan swaptions and
  bonds with stochastic rates and credit could return a wrong fit, with no
  error, when some state variables were proportional or took only two values.
  In 4,800 random designs of that kind, 32 fits were wrong, by up to 0.8% of
  the response. A nine-row example missed its fitted values by 0.25 and is now
  exact. No stored reference price changed.
- **One solver:** these regressions, the standalone early-exercise and issuer
  call regressions, `johansen`, the IVX test in `predictive` and the large
  margin step in `logit` now use core's `BoundedSvd` instead of calling
  nalgebra directly. For the last five the change is at rounding level.
- **Iteration limit:** the shared regression stops with an error after 1,000
  iterations. It had no limit before.

### Coefficient weights with an explicit intercept column (Rust)

- `coefficient_weights` on `PreparedDesign` and `LeastSquares` counted each
  observation's share twice in the intercept weights under
  `DesignRankPolicy::ExplicitInterceptMaxDim`. For x = (0, 1, 2) the first
  weight was 7/6 and is now 5/6. Slope weights, fits, residuals and the default
  `CoreOls` policy were correct, and no other crate asked for these weights.

### Range accruals with bounds relative to the initial spot

- **Breaking.** `bounds_type: "relative_to_initial_spot"` requires the new
  `initial_level` field on `RangeAccrual` and on
  `CallableRangeAccrual.range_accrual`: the underlying level fixed at inception.
  Absolute bounds reject it. The band used to be rescaled to today's spot or
  fixing on every valuation, so a note whose underlying had moved was priced on
  the wrong band. With an inception level of 100, a 90% to 110% band, spot at 85
  and one of two past fixings in range, USD 1m of an 8% note is worth 42,470. It
  was valued at 55,249.
- **Theta** tests a crossed observation against the booked band. It used to
  test the held spot against a band scaled to that same spot, so a band around
  100% counted every crossed observation as in range.
- **Volatility dependencies** report the band in underlying levels, for example
  95 and 105. They used to report the multiples 0.95 and 1.05, and metrics-based
  attribution read the volatility move at those strikes.
- **In Rust,** `RangeAccrualTerms::effective_bounds()` returns the resolved band
  and replaces `effective_lower_bound(spot)` and `effective_upper_bound(spot)`.

### Sampling error of Merton Monte Carlo bonds

- **Prices change:** seeded Merton Monte Carlo bond prices and the measures
  taken from them. Paths took neighbouring random streams, whose first draws
  are correlated, so the reported standard error was too small for bonds close
  to maturity. For a one-month bond near its barrier with 100,000 paths, 57 of
  100 nominal 95% intervals missed the exact price; now 3 do. The one-year
  bond measured was close to correct before.

### Constrained curve fits: weight scale, response unit and levels not held

- **`curve_fit.fit` under constraints** no longer depends on the scale of the
  weights or the unit of the response. With `raw` weights near `1e8`, such as
  amounts outstanding in USD, constraints a curve can meet were often refused
  as constraints that "cannot all hold". Weights near `1e-6` lost the binding
  flags and multipliers, and spreads stated as decimals often ended as
  `solve_failed`. The rare `solve_failed` outcomes at ordinary weights are gone
  from the samples tested as well, except for some fits with two pins very close
  together.
- **Changed rule:** a constraint or ladder step that names a level its cohort
  holds no rows of is skipped with the reason `unseen_level` under
  `unseen: "zero"` too. The level was compared at an effect of zero, so a
  ladder over notches set every notch effect of a rating to zero when the
  rating held no bond in the first or last notch, an error of 5 to 20 bp in the
  cases measured. `unseen` still governs prediction and serving. A rating that
  lacks an end notch is not ordered against its neighbor on that side; the
  diagnostics list the skipped step.
- **Two sides that are the same observation**, such as a cohort's average and
  the mix of its own level shares, ask nothing at a gap of zero and are refused
  by name at a positive gap.
- **An answer the solver could not improve**, just short of its own target, is
  accepted when every row holds within `feasibility_tolerance`. It was reported
  as `solve_failed`.
- When constraints cannot all hold, the error may name another of the rows that
  conflict than before. Where rows depend on one another, as on a grid with more
  points than the curve has coefficients, the multipliers may be another valid
  set.
- Constrained fits otherwise move in their last digits. Fits without
  constraints, and fits whose constraints do not bind, are unchanged.

### Exact node shocks apply a repeated pillar once

- **Curve, commodity and volatility-index node shocks in `exact` mode** now
  treat two tenors on one pillar, such as `12M` and `1Y`, the way
  `interpolate` mode does and the field's documentation states. Equal sizes
  are one shock. Before, they added up: +10 bp named twice moved the pillar
  20 bp, and a commodity +10% named twice moved it 21%.
- **Different sizes on one pillar are an error** (`ValueError` in Python) that
  names both tenors. Before, they added up without a warning.
- **Par-CDS shocks** accept a repeated tenor of equal size. Before, the
  recalibration rejected it as a duplicate target.

### Prepay-default correlation removed

- **Breaking:** a structured-credit correlation structure holds asset
  correlations only. `prepay_default_correlation` (flat) and `prepay_default`
  (sectored) are gone, and a deal or note that still has either field is
  rejected on load: delete the field. **No price changes**, because no pricer
  read it. Prepayments and defaults move with one shared factor.
- **Breaking:** the `prepay_default_correlation_pts` scenario operation is gone
  from Rust, Python and WASM. It reported a shock as applied while every value
  stayed the same.
- **In Rust,** `CorrelationStructure::flat(asset_correlation)` and
  `CorrelationStructure::sectored(intra_sector, inter_sector)` lose their last
  argument, and `prepay_default_correlation()` and `bump_prepay_default()` are
  removed.

### Gamma and higher Greeks from the PDE option models

- **Equity options priced with `pde_crank_nicolson_1d` or `pde_adi_2d`** now
  read delta and gamma from the solved grid. They were differences of
  reprices, and every reprice built a different grid. For a call struck at 100
  with 20% volatility, the worst gamma error over spots from 90 to 110 falls
  from 10% to 0.02% at one year and from 65% to 0.04% at five years. The Heston
  model was up to 23% wrong for ten-year options with the spot at the strike;
  it is now within 0.2% in the four cases measured.
- **Speed, charm and color** use those deltas and gammas. On the
  one-dimensional model, vanna, volga and the spot-volatility cross gamma keep
  one grid for all three volatilities. At 20% and 40% volatility, volga was
  off by 7% to 99% of its largest value and is now within 0.4%.
- **Prices, vega, theta and rho do not change**, and no default model is
  affected. The spot bump setting no longer changes delta or gamma of these two
  models.
- **`Grid1D::derivatives` and `PdeSolution::derivatives`** (Rust) return the
  first two derivatives of a solution at any point of its domain.

### Scenario checks and failures from the December 22 review

- **An FX shock warns about every cross it leaves out of line with its pivot
  legs.** Before, the check read only quotes set on the matrix. It missed
  crosses quoted by the provider and pairs with no quote of their own, which a
  shock fixes at the shocked level. It also no longer reports a cross the shock
  cannot affect. An exposure simulation stops on any scenario warning. With a
  pivot currency set, one that simulates an unquoted cross, or a leg of a cross
  only the provider quotes, therefore now stops, as it already did when the
  matrix quotes the cross.
- **`horizon_breakeven` refuses two scenarios it cannot solve**: one that
  already moves the same curve in parallel, directly or through the hierarchy
  (it returned only the extra move), and
  one whose roll has `apply_shocks=False` (it failed with a solver error).
- **Validation rejects** node and volatility-bucket tenors that do not parse, an
  empty `instrument_types` list, and an equity id listed twice. A repeated id
  used to compound: -20% named twice gave -36%.
- **An equity shock of exactly -100% can no longer overwrite a historical
  fixing.** Smaller shocks were already refused.
- **A composite leg that cannot be rebuilt fails the instrument shock** and is
  named in the error. Before, it was skipped and the other legs were shocked.
- **A failed scenario leaves the caller's instruments unchanged** (Rust; Python
  and WASM work on copies). A forecast shock that fails in one period leaves the
  whole node unchanged; before, the earlier periods kept their shocked values.

### Labelled tables for transition, generator and covariance matrices

- **New error:** `TransitionMatrix(...)`, `TransitionMatrix.from_labeled`,
  `GeneratorMatrix(...)` and `FactorCovarianceMatrix(...)` in Python refuse a
  DataFrame or Arrow table whose rows or columns are labelled in another order
  than the rating scale or the factor identifiers. They used to read it by
  position and ignore the labels. A pivoted table is alphabetical, so a B
  rating could take the default probability of BBB (0.18% instead of 4%).
  Reorder the table first, for example `frame.loc[labels, labels]`.
- A table without labels, such as `pd.DataFrame(array)`, is still read by
  position.

### Variance swaps on a narrow range of strikes

- **Equity and FX variance swaps no longer miss the options beyond three times
  the outer quoted strikes.** The replication stopped at a third of the lowest
  strike and three times the highest, so long-dated or high-volatility swaps
  on a narrow grid were valued too low, with no error. For a flat 50%
  volatility, five years and strikes from 80% to 120% of the spot, the fair
  volatility was 47.2%. It is now 50.1%.
- **The two wings are now complete.** Volatility is held flat at each outer
  strike, as before, but down to a strike of zero and up to infinity. Values
  also move slightly on coarse grids, because the old wing sum was itself
  approximate: a one-year swap on five SPX strikes moves by about 0.00001 to
  0.00004 in variance.
- **In Rust,** `carr_madan_option_evaluations` returns `strike_count + 130`:
  the wings price no options, so they no longer count towards the work limit.
  The narrow-grid warning is gone.

### Rough Heston Monte Carlo

- **Prices were too high.** The simulation floored a Gaussian variance at zero,
  which raises the average variance: 0.0453 after one year instead of 0.04 in
  one test. The step now draws a non-negative variance with the right mean and
  spread, after Gatheral's HQE scheme. For one-year at-the-money calls at the
  default 100 steps, against prices from the characteristic function:

  | Hurst | Vol of vol | Error before | Error now |
  | --- | --- | --- | --- |
  | 0.05 | 0.40 | +43% | -0.9% |
  | 0.10 | 0.30 | +8.2% | -0.3% |
  | 0.12 | 0.33 | +8.3% | -0.3% |
  | 0.20 | 0.30 | +1.1% | -0.2% |

- **Every rough Heston Monte Carlo price, Greek and simulated path changes**,
  for the equity option model `monte_carlo_rough_heston` and for simulations
  of the `rough_heston` process. The Fourier model does not change.
- **The simulated forward is exact on every grid**, apart from sampling error.
- **What remains is time-step error.** It is largest at small Hurst exponents
  and for out-of-the-money calls. With a Hurst exponent of 0.05 and 100 steps,
  a 110 call on a 100 stock is 1.9% too high (0.016) and a 120 call 8.6% too
  high (0.019). Doubling the steps only cuts the 120 call to 5.5%. With a Hurst
  exponent of 0.1 or 0.2, strikes from 80 to 120 are within 0.6%.
- **New error:** with positive correlation, a grid too coarse for the spot to
  have a finite mean is rejected and the message asks for more time steps.

### Cashflow corrections from the December 21 quant review

Values below are the pinned test values that moved, old to new. Each new value
was derived outside the engine, unless it is marked as measured.

**Overnight coupons**

- **Breaking.** A registered overnight index (SOFR, €STR, SONIA and the rest)
  with no compounding method is an error in the builder, `RateSpec` and term
  loans. It used to pay the whole period on one fixing. `Bond.floating` takes
  the method, day count and fixing calendar from the index registry.
- **An index rate is quoted on the index's own day count.** A SOFR coupon on
  ACT/365F used the coupon's day count for the fixings. An unregistered index
  needs `overnight_basis`. A 1m quarter moves 10,807.99 to 10,658.65; two
  revolver index rates move 0.0504542 to 0.0496271 and 0.0610898 to 0.0602523.
- **A mid-period paydown keeps every day's interest.** On a 30/360 coupon, a $1
  paydown on the 31st dropped a day on the full balance: 10,687.24 is now
  10,806.68. A segment of zero day-count length keeps its index growth
  (0 to 208.33 in one test).
- **Observation shift follows the ISDA rules in every engine.** The window runs
  from the shift before the start to the shift before the end, whole calendar
  days weight it and its days annualize the rate. Swap, basis, cross-currency,
  total return swap and cap coupons then pay that rate on their own period; they
  used to pay the window's growth. On USD 10m, April 14 to 21, 2025 with a
  two-day SOFR shift pays 7,584.99, was 6,501.42. On USD 100m, July 2 to 5, 2019
  with a five-day shift pays 20,167.34, was 13,444.90. No registered index uses a
  shift, so calibrated curves and convention-built swaps do not move.
- A valuation or paydown before a shifted coupon's first observation counts
  earns no index interest. It used to be an error. A complete coupon with no
  observation window, such as Saturday to Monday, is still an error.
- **Both legs of a swap accrue over the same days.** Overnight legs rolled their
  accrual dates on the index's fixing calendar, so a SOFR leg ran up to three days
  past the fixed leg whenever SOFR was closed and New York was open: every Good
  Friday, and Fridays such as June 18, 2027. Swap, basis, cross-currency and cap
  coupons now accrue between the leg's own coupon dates. A fixing that runs past a
  coupon end counts only for the coupon's days. A USD 100m one-year SOFR swap
  ending on Good Friday 2027, on a flat 4% curve, pays floating interest of
  4,081,079.29 (was 4,115,301.48) and has a par rate of 4.0252% (was 4.0589%).
  The curve bootstrapped from one such 4% quote moves its payment-date discount
  factor 0.959771 to 0.959447. Only curves with a quoted swap that has a coupon
  date on such a day move. The December 16, 2026 vendor curve is one: its 1Y into
  5Y forward moves 4.4101234761% to 4.4101233959%.
  A swap built with `adjust_fixed_accrual_dates` off still accrues its fixed leg
  between unadjusted dates.
- **An overnight swap leg that names no calendar rolls on weekends only**, as its
  payments and the fixed leg already did. Its accrual used the fixing calendar, or
  the currency's default. A leg that starts on New Year's Day now accrues from that
  day, and needs the fixing before it if that fixing is already published. Name the
  payment calendar (`usny` for USD) to roll to the next business day. The example
  European swaption, which names none, moves 153,514.61 to 153,569.82 at 20%
  volatility on a flat 3% curve.
- **Revolvers earn the overnight index on every day of a balance.** A draw,
  repayment or margin change on a day the index does not fix moved the averaging
  window to the next fixing day. A balance held only over the closure earned the
  margin and a zero index rate. USD 20m drawn on Good Friday 2027 and repaid on
  Monday, on top of USD 10m at a flat 4%, moves the first-quarter coupon 95,754.82
  to 105,605.25. The same draw over an ordinary weekend moves 96,680.46 to
  103,248.99. A period boundary on such a day splits the fixing the same way, so
  a coupon with no such draw can move a little: 107,788.10 to 107,787.86 when the
  draw is on the Thursday and the period ends on a Sunday. A period or balance that
  starts on such a day needs the fixing before it if that fixing is already
  published. With an observation shift, a balance held only over the closure has no
  fixing of its own and is now an error.
- **A rate that names no fixing calendar uses its index's own**, in the schedule
  builder and in `RateSpec`; an unregistered index uses weekdays. The builder
  used the coupon's calendar and `RateSpec` used weekdays, so one rate could fix
  on two days. A SOFR loan's first coupon on 10m moves 163,135.192236 to
  163,135.271245, its discount margin at 98 0.032575551930 to 0.032575580100 and
  a callable loan's 0.022891654149 to 0.022891681427. Swap legs still use their
  coupon calendar.
- **€STR swaps pay one business day after the period**, was two, in the index
  registry and `ScheduleParams.eur_estr_swap`. The fixed leg of a five-year 5%
  payer on 100m at a flat 3% is worth -23,192,306.89, was -23,189,592.38.
  Measured on an example, a EUR curve from €STR swaps moves by less than 0.01bp.
- **Breaking.** EUR/USD cross-currency swaps built from quotes pay interest on
  both legs on one date, two business days after each period, counted on the joint TARGET
  and New York calendar. Each leg used its own calendar, so a holiday in one
  market split the dates. `XccyConventions` has a new required field,
  `payment_lag_days` (Rust, Python, WASM), which replaces each index's lag. The
  interim USD notional exchanges also move to joint business days. Measured on
  an example, a EUR curve from basis quotes moves by 0.001 to 0.0025bp. Swaps
  with hand-written legs keep the lag and calendar they state.
- **Cross-currency swaps built from quotes keep regular coupons when the maturity
  is a weekend or holiday.** The maturity was rolled to a business day before
  the coupon periods were counted back from it, which added a first coupon of a
  few days. Periods now count back from the nominal maturity; payments, the
  final exchange and the calibration pillar date do not move. An explicit
  `far_pillar` date is the nominal maturity. Measured on an example with
  one-year and two-year maturities on a weekend, the EUR zero rates move by
  0.063bp and 0.031bp. Maturities on business days do not move.
- `OvernightObservationSlice` carries `accrual_start` and `accrual_end`;
  `through(date)` gives the part earned by a date.
- **SOFR swaps from `InterestRateSwap.from_conventions`** read fixings on the
  index's fixing calendar, so a seasoned swap prices across April 3, 2026.
- **Removed:** `ScheduleParams.usd_sofr_swap` (WASM
  `scheduleParamsUsdSofrSwap`). It paid quarterly; SOFR swaps pay annually.
- `USD-LIBOR-3M` fixes on the London calendar.

**Amortization, draws and prepayments**

- **Generated principal is rounded once to 12 decimal places**, half to even,
  and the last payment absorbs the remainder. Totals are summed exactly and
  rounded once. Ordinary loans no longer stop on exact-decimal overflow. The
  same applies to PIK interest; a split coupon pays the exact remainder in
  cash. A sculpted loan that defers its last coupons in full can miss its
  balloon by about 3 parts in 10^13.
- **A level payment does not depend on the last period's length.** The annuity
  uses each period's own accrual fraction, and `amortization_periods` counts
  real periods past maturity. 56,954.76 is now 56,914.72; a 20-quarter
  annuity on 1m at 5% ACT/360 pays 44,414.72 of principal instead of 44,320.39.
- **Prepayments and later draws.** A pro-rata prepayment scales only the
  balance it repaid. `LinearBetween` no longer charges a used-up prepayment to
  a later draw. Level payments re-solve from the live balance after a
  prepayment or mid-period draw. One July principal moves 9,947.55 to 9,929.52
  and 165 values move in 20 ledgers of the draw and prepayment stress test.
- **`StepRemaining`** fixes balances, so no prepayment order changes it. A
  target may now exceed the live balance by the principal already prepaid.
- **`cap_to_outstanding`** keeps the cash of a repayment within the balance,
  including a premium (20 to 30 in one test).
- **Month-end loans.** Monthly resets under quarterly pay fall on month-end
  dates, and a margin step or PIK switch no longer moves other coupons. Rust
  adds `floating_step_cf` and `coupon_type_steps`.

**Debt sculpting**

- Balloon loans size when `max_debt` or `min_llcr` binds, and
  `non_negative_principal = false` sizes every loan the stricter mode sizes.
  Zero-rate loans size too: two cases that were errors give 153.846 and
  219.780.
- A loan that pays a fee and defers its last coupons in full is no longer
  refused for missing its balloon by a rounding amount.
- `dscr_uplift_factor` is the largest uplift every period can meet.
  `min_dscr` is no longer 0 on a loan with no debt service.

**Accrued interest and ICMA**

- An ex-date on or before the coupon start detaches the whole coupon instead
  of failing. The holder's accrued interest is then negative.
- ICMA ACT/ACT accrual between coupons keeps the contract's roll day. A June
  30 / December 30 bond no longer accrues as month-end (0.55% in that case).
  Rust: `icma_grid_from_dates` returns an `IcmaGrid` and replaces
  `icma_reference_period`. `CARRY` on a custom-cashflow ICMA bond is an error,
  as its quoted yield already was.

**Bonds, revolvers and agency MBS**

- **Breaking. A price per 100 is per 100 of the principal owed on the quote
  date**, not of original face. A bond with 760,000 outstanding quoted at 100
  is worth 760,000 at a 3.998% yield (was 1,000,000 at -7.54%). At 98.25 in
  mid-period its dirty value moves 988,006.67 to 830,806.67. An 8% PIK bond
  at 100 is worth 1,124,864 (was 1,000,000). A custom schedule that tracks no
  principal rejects a price per 100. Rust: `PricePctCalculator` is removed.
  The example amortizing bond quoted at 97 moves its z-spread -603.03 to 126.77
  bp, i-spread -607.45 to 123.77 bp, spread duration 2.4739 to 2.2741 and
  modified duration 2.4697 to 2.2699.
- **Revolvers project a term index over the index's own tenor.** With monthly
  pay and quarterly reset all three coupons use one fixing. Moves are 0.0001%
  to 0.002% on the shipped cases: 5,180,094.53 to 5,180,100.36; capped
  Monte Carlo 5,300,943.78 to 5,300,954.95; utilization cases 3,196,302.03 to
  3,196,309.46 and 3,141,392.12 to 3,141,399.54; loan facility 1,691,949.40 to
  1,691,981.72, 1,605,032.07 to 1,605,064.39 and 1,787,465.09 to 1,787,499.97;
  ACT/360 clock 1,712,958.39 to 1,712,991.61 and 1,626,041.06 to 1,626,074.29.
  DV01 -154.121 to -154.068; z-spread CS01 -316.63099 to -316.63133; Hazard01
  -186.71264 to -186.71297 and -872.16498 to -872.16531; central and forward
  -888.98706 to -888.98739 and -915.75318 to -915.75352.
- **Breaking. `AgencyMbsPassthrough.issue_loan_age_months` is required.** It
  places a pool on the prepayment ramp by whole months; use 0 for loans that are
  new at issue. SIFMA's GNMA example is month 17 and prepays 370,427. The Fannie
  Mae and Freddie Mac same-month exception is not modelled.
- **Breaking. `AgencyCmo.collateral_issue_loan_age_months`** is a new input,
  required when the deal supplies no `collateral` pool. An example deal's front
  tranche receives 316,649.77 of principal in its first month with loans 10
  months old, and 148,345.31 with new loans.
- **Breaking. Asset swap spreads are refused on amortizing and PIK bonds.**
  `asw_par` and `asw_market` are an error, and empty in a full quote set. They
  were computed against a bullet of the original face. A step-up bond's
  `asw_market` to an early exit is also an error; it used a coupon of zero.
- **`RateSpec` reads known fixings**, so P&L attribution sees a realized coupon.
- A hazard-rate bond priced by LSMC under observation shift keeps enough
  simulated rate history when training is split into blocks.

**Structured credit**

- **A loss-severity vector applies to instrument pools.** Recovery01 in one
  test is 92,409.18, was 184,818.36.
- **Lifetime default targets hold** for instrument pools that prepay and for
  quarterly pools. A 100m pool defaults 10,000,000 of its 10% target, was
  6,195,539.
- **Floating collateral** uses the index's dates and day count: 0.0256374 to
  0.0250792 and 0.0258459 to 0.0262835. Fifteen cash-sweep values move about
  0.003% (345,706,189.02 to 345,716,424.72); an index-floor case moves
  1,776,396.81 to 1,776,413.79; a term rate 0.0512356 to 0.0528556, its 3M and
  6M rates 0.0328020 to 0.0331854 and 0.0743066 to 0.0751765, and a WAC
  0.0535543 to 0.0541809. With no reset lag a term SOFR rate moves 0.0331854 to
  0.0339552, and its WAC with a five-day lag 0.0329937 to 0.0333786.
- The two pool regression goldens move with the loan's index dates: NPV
  13,606,281.82 to 13,606,714.02, DV01 -257.197 to -257.150, CS01 -2,361.345 to
  -2,361.288 (CLO) and -2,286.105 to -2,286.049 (ABS), and the CLO's expected
  loss 37,115,333.83 to 37,114,835.63. Z-spreads move 0.0871237 to 0.0871397
  (CLO) and 0.0978817 to 0.0978980 (ABS). Those spreads are continuous. With the
  deal's `quote_compounding`, also new in this release, the pins are 0.0890187
  quarterly and CS01 -2,286.470 (CLO), and 0.1024465 semiannual and CS01
  -2,131.999 (ABS). The two halves of the DV01 bump move
  -3,082.5409 to -3,082.6076 (discount) and 2,825.3443 to 2,825.4572 (forward).
- **A level-pay pool makes every payment to maturity.** An auto pool with 48
  months left ran off in 47, so its last month of losses was missed: class B
  now absorbs 4,800,000, was 4,700,000.
- **Curve months count from month-end closings**, including the shifting-interest
  schedule. A level payment with a rolled first payment date pays 8,069,341.28
  of first principal, was 8,828,841.81.

**Example notebooks**

- `revolvers`, `credit_extension`, `abs_and_rmbs` and
  `clo_fees_and_reinvestment` quote the new values. The revolver is worth
  4,484,921, was 4,484,987: its index period now ends on the business day after
  a holiday weekend. CLO equity is worth 8,324,316, was 8,328,918: the loans'
  index periods start with the coupon, not on the reset date.

**Python and WASM**

- **Breaking.** `Bps` inside a dict or JSON request raises `TypeError`. It was
  read as a decimal rate, so `Bps(600)` meant 60,000%. Pass the decimal
  rate: `Decimal("0.06")` or `"0.06"` in a schedule request, `0.06` or
  `Rate(0.06)` in a sculpting request. Typed constructors still take `Bps`.
- **Breaking.** Numeric arguments of the cashflow types reject `Money` and
  booleans.
- **Breaking.** `CouponType.split` rejects shares outside `[0, 1]` or that do
  not sum to one. WASM adds `couponTypeSplit`.
- Schedule tables carry a `settlement_source` column, and `from_flows` reads
  it.
- `accrual_notional` in a cashflow export is documented as the balance at the
  start of the period, before any draw or repayment inside it. Values do not
  move.
- A schedule build rejects a negative undrawn-fee commitment. It used to give
  zero fees, and the most negative value panicked.

### Independent Monte Carlo streams and strict dates

- **Covenant Monte Carlo** (`num_paths > 0`) now gives paths independent
  random streams. Streams were numbered by path, which correlated neighbouring
  paths, so results scattered more than `breach_probability_stderr` reported:
  at 100,000 paths up to 26% of 95% intervals missed the analytic probability
  on a four-quarter fixture, and half of them at the money. Seeded Monte Carlo
  results change. The analytic mode (`num_paths = 0`) does not.
- **`econ.bvar` and `econ.dcc`** had the same defect in their simulated
  forecasts. At 100,000 to 200,000 paths, averages scattered 1.6 to 3.0 times
  as much as independent paths would in the cases measured. Seeded `bvar` forecasts, quantiles, draws
  and coverage change, as do `dcc` forecasts after the first period.
  Coefficients, posterior covariances, evidence, log scores and holdout scores
  do not.
- **New in Rust:** `core::math::random::path_stream(path)` selects the stream
  for one short path. `Pcg64Rng::new` is unchanged.
- **Breaking.** `parse_iso_date` accepts `YYYY-MM-DD` only. WASM date
  arguments therefore reject timestamps, which used to lose their time and
  offset: `toISOString()` of local midnight in Tokyo was read as the day
  before. Pass the calendar date itself. Python still takes datetime strings
  and uses their wall-clock date, but no longer the basic (`20250331`), week
  (`2025-W14-1`) or ordinal (`2025-090`) date forms.

### Owner decisions after the notebook review

- **Total return swap resets** on a weekend or holiday move to the next
  trading day of the schedule's calendar, also when `adjust_accrual_dates` is
  false. Price return, carry, dividends, delta, SIMM, theta, expiry and
  simulated exposure read the moved date, and `past_fixings` must carry it.
  Both legs pay the payment lag after the moved closing reset, so an
  unadjusted month-end period under Modified Following now pays after its
  reset instead of before it. The fixed-income index TRS follows the same
  rule. Rust: `TrsScheduleSpec::reset_dates` and `reset_date_for`. Values move
  for schedules with a boundary on a non-business day.
- **`delta_hedge(market, quantity, as_of, closes)`** (WASM `deltaHedge`, with
  `deltaHedgeTable`) returns the dated ledger of a financed delta hedge of a
  long or short option: spot, option value, delta, shares, cash, interest,
  dividends, P&L, gamma-theta estimate and cumulative P&L.
  `ledger.plot()` draws the daily P&L.
- **`LsmcSettings`** requires only `time_grid`, `exercise_at_start` and
  `currency`. Path counts (20,000 each), seed (42), antithetic pairing (on),
  parallel execution (on, off on WASM), polynomial degree (3), rank tolerance
  (1e-10) and iteration budget (100) are defaults defined in Rust. Rust adds
  `LsmcSettings::new`.
- **Jump to default** has one definition for every instrument: value right after an immediate
  default less current value. `jump_to_default` moves on three families.
  A CDS now also gives up the dirty PV of the rights the default ends (IBM 10 million golden:
  5,988,055.56 to 6,181,913.70, now next to Bloomberg's default exposure). A CDS index is the same
  for one name's slice, instead of a gross payment, and reports `jump_to_default::<reference
  entity>` when priced on constituents. A CDS tranche is signed for the holder and includes the
  change in value of what remains, so a tranche whose subordination absorbs the loss no longer
  reports zero; a pool with issuer curves reports `jump_to_default::<issuer>`.
- **`default_payout`** is the gross protection payment on one default, signed, for a CDS, CDS index
  and CDS tranche, with the same per-name keys. It replaces the CDS id
  `jump_to_default_lgd_only`. `default_exposure` is unchanged. Rust adds
  `CdsTranchePricer::calculate_default_payout`.
- **CDS index names:** single-curve default metrics require `num_constituents` and no longer
  guess it from the index name. On constituents they require a distinct `reference_entity` for
  each surviving name.
- **Portfolio sizing:** `jump_to_default`, `default_payout` and `default_exposure` now scale with a
  position's quantity and sign on every instrument. They had been treated as size-independent. They
  have no portfolio total, because averages over different names do not add.
- **DCF goal seek:** `dcf_goal_seek(model, request, spec, market)` (WASM `dcfGoalSeek`) solves
  the terminal growth rate, WACC or exit multiple at which a corporate DCF gives a target
  enterprise value, equity value or equity value per share, for example the growth an equity
  price implies. `DcfGoalSeekSpec` names the input, target, tolerances and optional search range;
  `DcfGoalSeekResult` carries the solved input, achieved value, residual and the full valuation.
  An unreachable target fails with the value at both ends of the range.
- **Bond futures find their cheapest-to-deliver bond.** A deliverable is now a bond with its
  conversion factor (`{"bond": bond, "conversion_factor": 0.8698}`). Every valuation selects the
  bond with the lowest forward clean price over factor, so price, DV01 and the other metrics follow a
  switch. The builder's `ctd_bond_id`, `ctd_bond` and `contract_specs` are removed, with
  `BondFutureSpecs`. `repo_day_count` (`act_360` or `act_365f`) is a required field. For "as if this
  bond were delivered", use a one-bond basket. Results of one-bond baskets do not move.
- **`bond_future_basis(future, market, as_of)`** (WASM `bondFutureBasis`, `bondFutureBasisTable`)
  reports each deliverable's clean and dirty price, factor, invoice price, gross basis, carry, net
  basis and implied repo rate, with the cheapest marked. New bond-future metrics: `gross_basis`,
  `net_basis` and `implied_repo`.
- **`ust_conversion_factor(contract, bond, delivery_month)`** (WASM `ustConversionFactor`) gives the
  CME conversion factor by product code (`"ZN"`, `"TN"`, ...). It replaces the Rust-only
  `BondFuturePricer::calculate_conversion_factor`, rounds the coupon to an eighth and rejects
  callable bonds.
- **Bond `xirr` and `xirr_to_worst`** measure buying the bond now (Bloomberg convention): the invoice
  price on the settlement date, or the model price without a quote, against the cash the buyer then
  receives. They previously ran from the issue date at the issue price. `xirr_to_worst` walks the
  exits of `ytw` and fails when an exit has no rate instead of skipping it. `moic`, `moic_to_worst`
  and return floors stay on the issue basis.
- **Carry and breakeven of a quoted bond or term loan** hold the spread the quote implies, as DV01
  and CS01 do. `carry_total` and its components previously held the quoted price, and an iterative
  breakeven returned a meaningless shift (5,232 bp instead of 5.69 bp for a 5% 2035 bond at 98.1
  over one month). An iterative breakeven now fails when the shift cannot move the price, such as a
  quoted futures price or an authored volatility.

### Selectable call rule for term loans

- **`model_config.call_rate`** prices a callable term loan with a yearly call rate instead of a
  cutoff. The rate halves as the loan falls below its call price, rises with the square of the
  premium above it and rises again in the last two years, so price moves smoothly and OAS has one
  answer for each quote. It takes `base_rate`, `premium_scale_points`, `discount_halving_points`
  and `maturity_refinanced_share`, all required, with no library default. `call_friction_cents`
  still selects the price-friction rule and neither input still means an optimal call; those
  prices do not move. Setting both is an error, and bonds reject `call_rate`.
- **Pricing captures** gain `call_probability`, the chance of a call at each node under a call rate.
- **Term loans check their model inputs earlier.** `TermLoan::validate` and direct
  `TermLoanTreePricer` calls now reject out-of-range pricing overrides, as standard pricing calls
  already did.
- **Rust:** `CallCap::friction` is replaced by `CallCap::exercise`, a `CallExercise::Threshold` or
  `CallExercise::Rate(CallRate)`.

### Call metrics for term loans, and OAS when an option is live today

- **OAS of a loan, bond or convertible with an option exercisable today was wrong when quoted at
  the strike.** The price is flat there, so the solver could stop anywhere: a sample loan quoted at
  100.00 returned -1000 bp, with an option value of -70.6 points and a DV01 of zero. The solve now
  leaves out that day's right, and fails when the right would be exercised at once. `dv01`, `cs01`,
  `embedded_option_value` and other metrics that hold the OAS change with it.
- **OAS with `call_friction_cents`** is the largest one that reproduces the quote to 5 cents per
  100. The price jumps where the borrower starts to call, and the previous search could return
  different answers for neighbouring quotes or fail.
- **New term-loan metrics:** `dm3y` and `dm4y`, the discount margin to a par repayment three or four
  years after settlement; `call_probability`, `default_probability` and `maturity_probability`;
  `expected_call_time` and `expected_life`. On a callable loan the last five fail unless
  `hazard_sigma` or `hw1f_sigma` is set.
- **Behaviour change:** `oas` and `quoted_oas` of a loan with a `credit_curve_id`, and of a bond on
  `hazard_rate` or `rates_credit`, are now the whole spread over the risk-free curve after the
  options, as the market quotes it. They were only the part of it that the hazard curve did not
  explain, so a security in line with its curve showed an OAS near zero. On `rates_credit` the
  spread moves with volatility `(1 - recovery) * hazard_sigma`. A `quoted_oas` saved under the old
  meaning now gives a higher price. `embedded_option_value` holds the new OAS. `dv01`, `cs01`,
  `recovery01`, carry and the probabilities still use the default model at the quoted price.
  Securities priced without a credit curve do not change.
- **Bonds quoted by OAS on a credit model** export their promised cashflows, without survival
  probabilities or recovery amounts.
- **Behaviour change:** an OAS now has the security's own `quote_compounding`, as its Z-spread does,
  so it is semiannual on US bonds, annual on most European ones and usually quarterly on loans. It
  was continuous unless `model_config.oas_quote_compounding` was set, and always continuous on
  loans, convertibles and the `rates_credit` simulation. At a 4% rate a 200 bp continuous OAS now
  reads 205 bp semiannual. A `quoted_oas` saved without a compounding setting gives a slightly
  higher price. Set `oas_quote_compounding` to `"continuous"` for the old numbers; it is now
  optional, and every model takes any periodic value. Bloomberg's OAS screen shows a semiannual
  curve for a euro bond too, so set `{"periodic": 2}` to compare one with it.
- **Behaviour change:** no quoted spread is continuous by default any more. The OAS of an agency MBS
  and the Z-spread of an agency CMO are semiannual. A structured-credit note's `z_spread`, discount
  margin, OAS, `cs01`, spread duration and spread convexity use the deal's `quote_compounding`. On a
  flat 3% curve a 200 bp continuous note spread reads 204 bp semiannual and 202 bp quarterly. A
  Merton simulation's `effective_spread_bp` uses the bond's `quote_compounding`.
  `model_config.oas_quote_compounding`, which the MBS and the notes ignored, now changes their OAS
  alone.
- **`StructuredCredit` requires `quote_compounding`** (Rust, Python, WASM and JSON). `new_standard`
  sets quarterly on a CLO and semiannual on the other types, for US securities. Set
  `{"periodic": 1}` on a European deal, or `"continuous"` for the old numbers. Add the field to
  stored deals.
- **`ConvertibleBond` requires `quote_compounding`** (Rust, Python, WASM and JSON), which its `oas`
  uses.
- **Rust:** `RatesCreditTree::price_with_node_coupons` and `price_with_outcomes` take a
  `LatticeSpread`, a spread with its compounding, instead of basis points.
- **Behaviour change:** a convertible's `oas` is now one constant spread on its cash claims, with the
  shares at the risk-free rate. It was a shift of the hazard curve with a `credit_curve_id` and of
  the whole discount curve, shares included, without one. A quote now has the same OAS with or
  without a credit curve and under `tree` and `tsiveriotis_fernandes`. A quote below the value of
  the shares has none and is an error.
- **Behaviour change:** `yt2y`, `yt3y` and `yt4y` count from settlement, not the valuation date, and
  are unavailable when the repayment falls after maturity. They were capped at maturity before.
  A repayment on a weekend now includes principal due but not yet paid.
- **A call on a weekend let the borrower skip an instalment due that weekend.** When principal fell
  due on a non-business day and was paid on the next one, a call in between paid neither the
  instalment nor its par value. A callable amortizing loan was priced too low on the tree, by 0.2
  points for one repaying 0.25% a quarter, and `ytc` and `ytw` could turn negative. The call now
  pays the instalment at par.
- **Rust:** `RatesCreditTree::price_with_outcomes` returns the price with `ClaimOutcomes`, how and
  when the claim ends.

### Library fixes found by the notebook review

- **Variance-swap replication** (equity and FX) splits the option strip at
  the exact forward and integrates over a forward-centred refinement of the
  quoted strikes (an eighth of an ATM standard deviation over ±8 standard
  deviations) instead of the quoted strikes alone with a `K₀` anchor. A
  coarse surface now prices every expiry whose forward lies inside its
  strikes, and fair variance is continuous in spot and expiry. Before, a
  five-strike SPX grid rejected spots such as 4700, 5100 and 5500 (negative
  or decreasing replicated variance at daily expiries) and overstated
  short-expiry variance by multiples (a one-day 20% strip on seven strikes
  annualized to 0.088 instead of 0.028). Values on coarse grids move; on a
  0.25-spaced grid they moved by about 1e-7 in variance.
  `carr_madan_option_evaluations` bounds the larger strip.
- **`Money.round(mode)`** rounds to the currency's minor units (two decimals
  for USD, none for JPY). Rounding to another scale is
  `round_to_scale(scale, mode)` (WASM `roundToScale`). Rust callers of
  `Money::round(scale, mode)` move to `Money::round_to_scale`.
- **`HazardCurve.default_prob` and `conditional_default_prob`** both take
  years or dates in Python and WASM. Rust adds
  `conditional_default_prob(t1, t2)` in years and renames the date form to
  `conditional_default_prob_on_dates`, beside the new
  `default_prob_on_dates`.
- **Volatility surface checks** list, on each coverage row, the points that
  could not be evaluated and why (`gaps`). `ArbitrageReport` no longer has
  `calendar_coverage_gaps`; calendar gaps sit on the `calendar_spread` row.
- **SABR calibration errors** state the relative tolerance, the closest fit
  and that the calibrator's tolerance can be raised.
- **`InflationIndex`** is accepted directly in a Python `CalibrationEnvelope`'s
  market data, in place of a dictionary tagged `inflation_fixings`.
- **`ForwardCurve.plot(until=...)`** draws a projection curve past its
  last knot to show its extrapolation.
- **Bootstrap failures** name the quote that could not be fitted by its ID
  (`quote ACME-CDS-5Y`) instead of printing its internal structure.
- **Metric documentation:** `asw_par` is the asset-swap spread at a price of
  par and does not read the quote (`asw_market` is the spread at the market
  price). `dv01` bumps every quote and refits fitted curves, while `pv01`
  shifts their zero rates, so the two differ. The Schwartz-Smith Monte Carlo
  commodity option takes its volatility from the model parameters and its
  forward from the price curve, so the volatility surface and spot do not move
  its price.
- **Structured credit.** A note valued on its payment date is quoted on its
  post-payment face (price, factor and equity invested). Collateral left at
  the legal final is realized like a call (`liquidation_price_pct`, par when
  unset; source `legal_final_liquidation`) instead of written off. Derived
  note ids are `DEAL-TRANCHE`, so CS01 keys read `cs01::DEAL-TRANCHE`.
  Delinquency grosses charge-offs up by the true charge-off probability, so a
  cumulative-loss curve fixes lifetime losses. Auto ABS risk metrics no longer
  overflow. A facility's borrowing base counts instrument collateral, and
  draws or re-advance on instrument collateral are rejected.
- **Agency MBS seasoning** counts calendar months from the issue month, so
  the PSA ramp reads one month per accrual month (it skipped and repeated
  months before). MBS, TBA, dollar-roll and CMO values move accordingly.
- **Interpolated scenario node shocks** (`curve_node_bp` and the commodity
  and volatility-index node shocks with `match_mode: interpolate`) are a
  shock curve: linear in time between the requested tenors, flat beyond the
  first and last, and every pillar of the curve moves by its value at the
  pillar's time. Steepeners, flatteners, twists and the historical templates
  apply as written on calibrated and hand-built curves alike, instead of
  being split by an inverse solve that could move a pillar by thousands of
  basis points or reject the request. A single node is a parallel shift.
  Two tenors that resolve to the same time with different sizes are an
  error. The `interpolated_node_bump_first_order` warning is removed.
- **Equity TRS delta** on the start date without an initial level reprices
  the unstruck contract (zero), matching its PV. Private fund `dpi_lp` and
  `gp_carry_total` return 0.0, not -0.0, before any distribution.
- **IRR and XIRR accept cash flows that change sign several times**, as in
  private securities with calls and distributions on different days. With
  one solution the rate is returned as before; with several, the one closest
  to zero; only a stream no rate can price errors ("no root"). Real-estate,
  facility, fund, loan-yield and `mwr_xirr` returns follow.
- **Cornish-Fisher VaR and modified Sharpe on a panel** return NaN for a
  series whose Cornish-Fisher curve is invalid, instead of failing every
  series.
- **Statements.** `explain_formula` lists a `lag(x, n)` input at the lagged
  period's value. A corkscrew given a beginning-balance node checks the first
  period too, and a one-sided set of accounts no longer warns that the balance
  sheet does not articulate.
- **Risk keys.** Fitted-curve `bucketed_dv01` keys read as tenors (`5y`) rather
  than year fractions, and bucket labels round to whole months first, so
  `36m` reads `3y`. A CDS-calibrated hazard curve's `bucketed_cs01` keys
  name the quoted tenor (`bucketed_cs01::ACME-HZD::1y`, `::10y`) instead of
  the roll-date pillar's month count (`::11m`, `::121m`); a quote on an
  explicit maturity date keeps its whole-month label.
- **Optimizer binding limits.** `binding_constraints` (Python
  `PortfolioOptimizationResult.binding_constraints()`, WASM
  `portfolioOptimizationResultBindingConstraints`) lists a position held at a
  declared weight bound, as `<label>[<position_id>].min` or `.max`
  (`position_limits[BBB].max`; `weight_bounds` when the bound is unlabeled,
  `candidate_bounds` for a candidate's own bounds). `constraint_slacks`
  reports every declared bound of a traded position under the same names, and
  a binding bound is classified by the same slack tolerance as every other
  limit. Default long-only boxes and held positions report none.
- **Scenario templates** carry their discount curve on credit shocks, and
  `ScenarioSpec.retarget` (WASM `scenarioSpecRetarget`) maps a template's
  placeholder identifiers to a market's. `HorizonResult.explain()` and
  `HorizonResult.plot()` show every bucket, cross-factor included, and add up
  to the total.
- **Plots.** `ScenarioTable.plot()` and `SensitivityMatrix.plot()` label
  cells in plain numbers; the sensitivity heatmap is titled per factor unit.
- **Bond trees settle a call or put that falls on a holiday on the next
  business day**, on the bond's calendar. Accrued interest runs to the
  contractual date and leaves out the coupon paid that day, which the tree pays
  beside the exercise. Uniform-grid trees (Ho-Lee, BDT, Black-Karasinski) no
  longer pay that coupon twice, which had put their callable prices above the
  holder's maximum; their step search aligns to the settlement dates.
- **Convertible soft calls** are weighted at each tree node by the probability
  that the share price closed at or above the trigger on the required number
  of days in the observation window ending there. The number of required days
  now moves the price; the previous trigger uplift was smaller than a tree
  step, so 10, 20 or 30 days of 30 priced the same.
- **Discrete barrier PDE** puts the barrier on a grid node and gives every
  observation interval enough time steps, so frequently monitored barriers
  agree with quadrature (daily was about 4% high). GBM Monte Carlo prices of
  Asian, barrier and lookback options report `mc_stderr` and the other Monte
  Carlo diagnostics.
- **Exposure profiles** fix floating-rate resets crossed on a simulated path
  from that path's forward curve, so floating swaps simulate.
  `CsaSpecBuilder.vm_rounding` sets VM rounding.
- **Explanation traces** record their fixed entry budget and truncation status.
  Calibration plan settings supply both `enabled` and `max_entries` when tracing
  is configured. Empty budgets preserve omission and unavailable-pricing status.
- **`nearest_correlation`** projects onto the PSD cone at zero and requires
  explicit iteration controls, PSD tolerance and a full Frobenius distance cap.
  Correlation validation requires a pivot tolerance. Symmetric eigendecomposition
  takes QR controls and returns ascending signed eigenvalues.
- SA-CCR's FX asset class is `"fx"`, as in
  SIMM and schedule IM. An empty FRTB default-risk charge is +0.0.
- **Comps scoring metrics are explicit.** A `ScoringDimension` metric is a
  `CompanyMetrics` field, `multiple:<name>` for a computed multiple or
  `custom:<key>` for a custom metric; a bare name such as `pe` is rejected.
- **Corkscrew articulation is a choice:** `articulation` is `auto` (check a
  two-sided account set), `skip` (a partial set such as cash and debt) or
  `required` (always check; a one-sided set fails).
- **Cashflow collapse takes explicit discount curves.**
  `PortfolioCashflows.collapse_to_base_by_date_kind` (WASM
  `collapseToBaseByDateKind`, Rust `convert_to_base_forward` and
  `collapse_to_base_by_date_kind_table`) requires the currency-to-curve map.
  A currency code is no longer taken as a curve id: a currency that needs a
  discount factor and has no entry is an error naming it.
- **Every discount and collateral curve is explicit (breaking).** No engine
  path derives a curve id from a currency code or a naming pattern:
  - Rust `Equity::new(id, ticker, currency, discount_curve_id)` takes the
    discount curve; the currency code was the curve id before.
  - `EquityOption::european` takes one `EquityOptionParams` (new wire type
    `common/equity_option_params`) with a required `discount_curve_id`
    instead of seven positional inputs and `{currency}-OIS`; Python
    `EquityOption.european(params)` and WASM `EquityOption.european(params)`
    take the same dict/object.
  - `FxOptionParams` (`FxOption.european`) requires
    `domestic_discount_curve_id` and `foreign_discount_curve_id`; the
    `<QUOTE>-OIS` / `<BASE>-OIS` defaults are removed.
  - `OtcMarginSpec::cleared(ccp, currency, collateral_curve_id)` (Python
    `OtcMarginSpec.cleared`, WASM `otcMarginSpecCleared(ccp, currency,
    collateralCurveId)`) takes the collateral curve; `<CCY>-OIS` is no longer
    derived.
  - A ParCDS scenario bump (`curve_parallel_bp`, `curve_node_bp`,
    `hierarchy_curve_parallel_bp` with `curve_kind: par_cds`) requires
    `discount_curve_id`; validation rejects it otherwise. The currency-prefix
    and sole-discount-curve fallbacks and the `discount_curve_heuristic`
    warning are removed.
- **`ReconciliationReport.total_residual` is renamed `closure_error`**, in
  Rust, Python, WASM, the wire format and the `to_arrow` column. It is the
  total minus the sum of every bucket, not the attribution's residual bucket.

### Notebooks replace the documentation site's lessons

- **Every example notebook is a page** on the documentation site, with its
  results, under `/notebooks/`. Search covers their text. The reading order is
  `finstack-quant-py/examples/notebooks/index.toml`.
- **The Analyst Program lessons and companion labs are removed**, with their
  curriculum manifest, contracts, coverage files and generators. `/learn` and
  `/labs` addresses no longer exist.
- **The notebooks show results and check nothing.** Assertions, parity cells
  and acceptance gates are gone, and a style rule keeps them out. Checks on the
  library belong to the test suites.
- **Corrected examples.** The rate twists in `rate_scenarios` move every knot
  of the curve, `covenant_monitoring` tests leverage on four quarters of EBITDA,
  `pm_decisions` and `liquidity_risk` size risk on the positions' own amounts,
  and explanations that contradicted the printed results are rewritten.
- **Plot labels** write amounts of 1,000 and more in full (`-107,071`), not in
  scientific notation.
- **Foundations notebooks rewritten.** Each of the 18 opens with a desk
  question, teaches in short sections with a chart or table and a reading
  sentence, and runs from the installed package alone. Market inputs a page
  does not teach sit in a collapsed `setup` cell that shows its quotes; a style
  rule keeps every copy of a setup cell identical. `price_curves` and
  `volatility_index_curves` are merged into `market_data/price_and_vix_curves`.
- **New Foundations notebook `calibration_plans`:** save and reload an
  envelope, check it with `dry_run`, read the step dependency graph, and read
  load and fit errors. The FX, schedule, SABR and maths notebooks gain forward
  points and pips, calendar reporting periods, an SVI fit, and a hedge solved
  with `cholesky_solve`.
- **Pricing level, first pass.** The seven overview notebooks follow the
  Foundations shape; `breakeven_targets` and `03_analytics/breakeven_analysis`
  merge into `02_pricing/breakeven`. Fixed income, rates, and FX and
  commodities move into `02_pricing/fixed_income/` (7 notebooks),
  `02_pricing/rates/` (4) and `02_pricing/fx_commodity/` (3), replacing nine
  `instruments/` notebooks, `bond_oas_tree` and `rates_diagnostics`. Four
  more setup cells (`setup-acme-credit`, `setup-usd-sofr`, `setup-eur-fx`,
  `setup-spx-options`) and `setup-commodity-curves` supply market inputs the
  pages do not teach.
- **Pricing level, second pass.** Credit, structured credit, equity and private
  markets move into `02_pricing/credit/` (5 notebooks), `02_pricing/structured/`
  (6), `02_pricing/equity/` (7) and `02_pricing/private/` (1), replacing the
  thirteen remaining `instruments/` notebooks and eight diagnostics notebooks,
  whose charts now sit beside the instruments they describe.

### Rate conversions, curve tables and overnight fixing detail

- **Analytics and scenarios.** The `03_analytics` and `06_scenarios`
  notebooks follow the template, with a new `holdings_to_returns`;
  `diagnostic_plots` and `curves_and_features` dissolve into the notebooks
  their charts explain.
- **Statement modeling and portfolio.** The `04_statement_modeling` and
  `05_portfolio` notebooks follow the template. New: `borrower_model`,
  `migration_lgd_and_merton`, `portfolio_risk_and_cashflows`,
  `portfolio_liquidity`, `portfolio_at_scale`, and in `06_scenarios`
  `historical_stress` and `horizon_total_return`. `capital_diagnostics` and
  `multi_asset_portfolio_at_scale` dissolve into them.
- **Advanced methods and econometrics.** `07_advanced_quant` follows the
  template, with new `option_greeks_by_method`, `path_dependent_options`,
  `american_options`, `quanto_options`, `collateral_and_initial_margin`, `xva`,
  `frtb_from_quotes` and `02_pricing/credit/index_tranches_and_base_correlation`.
  The econometrics notebooks move to `08_econometrics/` with their guide;
  `policy_studies` becomes `instrumental_variables` and `policy_effects`. The last
  diagnostics notebooks and the shared-data samplers dissolve into them.
- **The notebooks' `_shared` helper package is gone.** Each notebook builds its
  inputs from the library. `scripts/ci/install_notebook_path.py` and its
  `finstack_notebooks.pth` are removed, the notebook runner no longer edits
  `PYTHONPATH`, and the style rule `shared-import` fails a cell that imports
  `_shared` or changes `sys.path`.
- **`Compounding`** converts rates in Python and WASM: `df_from_rate`,
  `rate_from_df` and `convert_rate` (WASM `core.compoundingDfFromRate`,
  `compoundingRateFromDf`, `compoundingConvertRate`).
- **`DiscountCurve.rate_table(times, compounding)`** (WASM `rateTable`)
  tabulates discount factors, zero rates and the forwards between maturities.
- **`FloatingRateSpec.overnight_fixings(accrual_start, accrual_end, market,
  as_of)`** (WASM `cashflows.floatingRateSpecOvernightFixings`) lists each
  overnight fixing of an accrual period with its day weight, growth factor and
  accrued return, using the cashflow builder's own arithmetic.

### Pricing and analytics corrections from the December 2026 test review

These production changes came in with the test rewrite and were accepted on
2026-12-17. Results change only in the cases named.

- **Interest rate swaps.** A compounded overnight leg whose projection curve
  is a discount curve registered as its own overnight projection now prices
  when the swap discounts on a different curve. It returned a curve-type
  error before.
- **Structured credit tranches.** Stochastic pricing validates attachment
  bands in attachment order with the construction validator, so a deal
  listed senior-first, or with several notes of one seniority, now prices.
  Construction rejects a gap or overlap above 1e-9 percentage points (was
  1e-6).
- **Structured credit revolvers.** A draw repaid within the same period is
  collected in that period. Before, the repayment was capped at the opening
  balance and the drawn amount stayed outstanding. The funding precheck now
  rejects a draw that only its own later repayment could fund.
- **CDS tranches.** A pool of 18 or more names whose exposures fall into a
  few distinct sizes is priced from the exact joint default-count law
  instead of the 0.001 loss grid. On a concentrated 50-name pool this moves
  PV by about USD 16 per USD 10m notional, onto the independent reference.
  The Gaussian factor integral now runs at a quarter of the integration
  tolerance (was a half). Gaussian tranche values move within the old
  integration tolerance, and a price takes about 19% more integrand
  evaluations.
- **Single-factor callable bond and term-loan trees.** `TreePricer`
  (`HullWhite`, `BlackDermanToy`, `BlackKarasinski`, `HoLee`) and
  `TermLoanTreeEngine` condition the discount curve to the valuation/settlement
  origin date before calibrating the lattice when the curve base date differs
  from that origin date. Previously they calibrated against the raw base-date
  discount factors while stepping forward from the valuation/settlement date.
- **Convertible bonds.** A coupon paid at a call or put step is no longer
  also counted as accrued in the exercise amount when the lattice date falls
  before its payment date. `AccrualIndex::accrued_after_payments` is the new
  accrual query this uses.
- **Agency MBS.** Scheduled principal is evaluated without cancellation
  error; values move below 1e-6 per USD 100m except for rates under 1e-12
  per month, which no longer fall back to straight-line amortization.
- **Inflation-linked bonds.** Real yield and real duration on the final
  payment date return an input error instead of a solver failure.
- **Carry decomposition.** `CarryDecompositionCalculator` conditions the
  fixing-held horizon market onto the horizon date before repricing, matching
  `Theta` so `CarryTotal` and `Breakeven` evaluate cleanly on instruments whose
  pricers require `curve.base_date() == as_of` (such as `CdsTranche`).
- **SABR.** The volatility expansion stays accurate for deep in-the-wing
  strikes (`z < -1`), where it could return an error or a wrong value.
- **Implied volatility.** A premium just below the premium at the maximum
  volatility now inverts instead of reporting no bracket.
- **Rough volatility paths.** At `H = 0.5` the Volterra driver is exact
  Brownian motion; a residual of about 1e-9 per step is gone.
- **Yield-curve PCA.** The decomposition converges to machine precision, so
  low-rank yield panels no longer fail the reconstruction check.
- **Quanto options.** Theta holds both opening volatilities and rolls only
  time and rates, and works on surfaces with an expiry clock.
- **Time-weighted returns.** `twrr_linked` accumulates log growth with a
  compensated sum. Results move in the last digits, and by up to 2e-11 for
  very many small periods.
- **Attribution.** A price curve declared in an instrument's forward-curve
  slot (commodity forwards) is attributed to market scalars, not rates.
- **Portfolio optimization.** A custom metric key such as `ytm` or
  `bucketed_dv01::USD-OIS::10y` is now computed for the positions. Before,
  every position was treated as missing that metric.
- **Private-markets funds.** A fund with a discount curve and no remaining
  LP cashflows values at its NAV instead of returning an error.

### Direct instrument metrics

Request time decay and its components independently for caps, floors,
CDS options, TBAs and composites. Use `result.plot.theta_bridge()` to reconcile
the split over its actual horizon. Bond futures and TBAs report their
pre-delivery mark roll. Composites reprice the combined holdings for
historical VaR and expected shortfall. Range accruals use the last
observation for vanna and volga. Taylor attribution reprices surfaces
with multiple reference strikes once to preserve skew effects.
Facilities with credit-sensitive collateral expose parallel and bucketed
hazard risk. Financed property carry and theta follow the asset and
debt settlement dates and exclude the hypothetical acquisition outlay.

[Linear breakevens](../finstack-quant-py/examples/notebooks/02_pricing/breakeven.ipynb)
also accept price, FX, volatility index, WACC, property discount rate,
fund NAV and basket mark targets. Priced results retain the target unit.
See the [instrument coverage table](../finstack-quant-py/finstack_quant/reporting/INSTRUMENTS.md)
for the required inputs and example contracts.

### Composable Python charts

Use [`finstack_quant.reporting.plots`](../finstack-quant-py/finstack_quant/reporting/README.md)
for individual Matplotlib panels. Pass `ax=` to reuse a subplot. Install the
`plots` extra in an existing notebook environment or the `notebooks` extra
to include Jupyter.

This removes the ten Python HTML tear-sheet builders, their templates,
themes, SVG helpers and document classes. The
[composition examples](../finstack-quant-py/examples/notebooks/README.md#reporting)
combine individual charts with result tables for each workflow.
The HTML statement-check renderer was removed from Rust, Python and WASM.
Use the native check results and findings, the plain-text renderer, or
`CheckReport.plot()` in Python.

### Charts on the objects they draw (breaking)

Market data, cashflows, pricing and risk results, `Performance`, portfolio, margin
and XVA results, financial statements, covenants and company valuations draw
themselves in Python.
`curve.plot()` draws the main chart and `curve.plot.discount_factors()` another
one, so tab completion lists the charts an object has. Reading `plot` does not
import Matplotlib.

The 56 functions left in `reporting.plots` draw several objects, a plain dictionary
or a table. The [chart index](../finstack-quant-py/finstack_quant/reporting/README.md#chart-index)
lists every chart by object and links an example notebook.

These 137 functions left `reporting.plots`:

| Before | Now |
| --- | --- |
| `yield_curve(curve)` | `curve.plot()` |
| `discount_factors(curve)` | `curve.plot.discount_factors()` |
| `forward_curve(curve)`, `hazard_rates(curve)`, `inflation_curve(curve)`, `price_curve(curve)`, `base_correlation(curve)` | `curve.plot()` |
| `survival_curve(curve)` | `curve.plot.survival()` |
| `volatility_surface(surface)`, `fx_delta_smile(surface)` | `surface.plot()` |
| `volatility_smile(surface)` | `surface.plot.smile()` |
| `sabr_grid(cube, field)` | `cube.plot(field)` |
| `swaption_smile(grid)` | `grid.plot()` |
| `calibration_residuals(report)` | `report.plot()` |
| `calibration_jacobian(report)` | `report.plot.jacobian()` |
| `fitted_curves(curve, xlabel=..., ylabel=...)` | `curve.plot(xlabel=..., ylabel=...)` |
| `cohort_support(diagnostics)` | `diagnostics.plot()` |
| `cumulative_returns(perf)` | `perf.plot()` |
| `drawdown`, `monthly_returns`, `period_returns`, `return_distribution`, `risk_return`, `relative_performance`, `capture_ratios` | `perf.plot.<same name>()` |
| `key_rate_dv01`, `bucketed_cs01`, `vega_heatmap`, `metric_buckets`, `theta_bridge`, `carry_bridge` | `result.plot.<same name>()` |
| `cashflow_profile(flows)` | `flows.plot()` |
| `cashflow_buckets(flows, periods)` | `flows.plot.buckets(periods)` |
| `outstanding_balance`, `coupon_rates`, `leg_pv`, `inflation_index_ratio`, `prepayment_speed` | `flows.plot.<same name>()` |
| `cashflow_ladder(flows)`, `cashflow_pv_bridge(flows)` | `flows.plot.ladder()`, `flows.plot.pv_bridge()` |
| `accrued_interest(index, dates)` | `index.plot(dates)` |
| `debt_service(debt)`, `facility_cashflows(projection)` | `debt.plot()`, `projection.plot()` |
| `default_curve(model, months)` | `model.plot(months)` |
| `pnl_distribution(risk, currency=...)` | `risk.plot(currency=...)` |
| `workout_ladder(ladder)`, `breakeven_ladder(ladder)`, `convertible_ladder(ladder)` | `ladder.plot()` |
| `expiry_payoff(option)` | `option.plot.expiry_payoff()` |
| `fund_cashflows(fund)`, `property_cashflows(asset)` | `fund.plot.cashflows()`, `asset.plot.cashflows()` |
| `basket_weights(basket)` | `basket.plot.weights()` |
| `pool_balances`, `pool_factor`, `pool_credit_flows`, `excess_spread`, `coverage_cushion`, `credit_enhancement`, `payment_waterfall` | `diagnostics.plot.<same name>()` |
| `pool_concentration(report)` | `report.plot()` |
| `tranche_cashflows(flows)`, `tranche_scenarios(table)` | `flows.plot()`, `table.plot()` |
| `simulated_paths(paths)` | `paths.plot()` |
| `terminal_distribution`, `state_distribution`, `state_phase`, `payoff_distribution`, `revolver_utilization` | `paths.plot.<same name>()` |
| `path_payoffs(paths)`, `path_events(paths)` | `paths.plot.payoffs()`, `paths.plot.events()` |
| `pricing_tree(tree)`, `exercise_values(tree, step=...)` | `tree.plot()`, `tree.plot.exercise_values(step=...)` |
| `exercise_boundary(result)` | `result.plot()` |
| `option_profile(option, spots)` | `option.plot.profile(spots)` |
| `hedge_pnl(ledger)` | `ledger.plot()` |
| `sabr_smile(smile, strikes)` | `smile.plot(strikes)` |
| `yield_forecast(forecast)`, `yield_components(pca)` | `forecast.plot()`, `pca.plot()` |
| `portfolio_loss(result)` | `result.plot()` |
| `risk_budget(budget)`, `risk_contributions(decomposition)`, `stress_heatmap(stress)` | `budget.plot()`, `decomposition.plot()`, `stress.plot()` |
| `factor_contributions(risk)`, `factor_sensitivities(matrix)` | `risk.plot()`, `matrix.plot()` |
| `lookback_returns(result)`, `rolling_metric(series)`, `rolling_greeks(greeks)`, `factor_betas(fit)`, `correlation_heatmap(correlation)` | `<result>.plot()` |
| `signal_history(panel, column)`, `signal_heatmap(panel, column)` | `panel.plot(column)`, `panel.plot.heatmap(column)` |
| `pnl_waterfall(attribution)`, `pnl_detail(attribution)` | `attribution.plot()`, `attribution.plot.detail()` |
| `return_contributions(result)`, `brinson_attribution(result)`, `campisi_attribution(report)` | `<result>.plot()` |
| `holdings(valuation)` | `valuation.plot()` |
| `portfolio_sensitivity(metrics, metric)` | `metrics.plot(metric)` |
| `portfolio_cashflows(flows, currency)` | `flows.plot(currency)` |
| `portfolio_replay(replay)`, `portfolio_weights(result)`, `factor_pnl(profile)` | `<result>.plot()` |
| `scenario_comparison(pnl)` for one `ScenarioPnl` | `pnl.plot()` |
| `horizon_returns(result)` | `result.plot()` |
| `exposure_profile(profile)`, `im_profile(profile)` | `profile.plot()` |
| `xva_breakdown(result, unit=...)`, `xva_buckets(result, unit=...)` | `result.plot(unit=...)`, `result.plot.buckets(unit=...)` |
| `effective_exposure(result, unit=...)` | `result.plot.effective_exposure(unit=...)` |
| `im_breakdown(result)`, `margin_by_netting_set(result)` | `result.plot()` |
| `frtb_charges(result, unit=...)`, `frtb_scenarios(result, unit=...)` | `result.plot(unit=...)`, `result.plot.scenarios(unit=...)` |
| `frtb_sensitivities(sensitivities, risk_class)` | `sensitivities.plot(risk_class)` |
| `saccr_addons(result, unit=...)` | `result.plot(unit=...)` |
| `statement_trend(result, nodes)`, `forecast_fan(result, metric)`, `statement_variance(report, metric)` | `result.plot(nodes)`, `result.plot(metric)`, `report.plot(metric)` |
| `check_summary(report)`, `normalization_walk(result)`, `capital_structure_cashflows(flows)`, `variance_bridge(bridge)` | `<result>.plot()` |
| `credit_ratios(assessment)`, `maturity_wall(summary)`, `lbo_exit_bridge(result)` | `<result>.plot()` |
| `borrowing_coverage(report, measure)` | `report.plot(measure)` |
| `covenant_test(forecast)`, `covenant_headroom(forecast)` | `forecast.plot()`, `forecast.plot.headroom()` |
| `covenant_headroom(assessment, covenant_id=...)` | `assessment.plot(covenant_id=...)` |
| `breach_probability(forecast)` | `forecast.plot.breach_probability()` |
| `breach_probability(breach)` for a `MonteCarloBreachResult` | `breach.plot()` |
| `ecl_scenarios(result)`, `ecl_profile(result)` | `result.plot()`, `result.plot.profile()` |
| `recovery_waterfall(report, case)`, `recovery_waterfall(result, currency=...)` | `report.plot(case)`, `result.plot(currency=...)` |
| `equity_bridge(valuation)`, `dcf_cashflows(valuation)` | `valuation.plot()`, `valuation.plot.cashflows()` |
| `dcf_grid(grid, terminal=...)`, `dcf_distribution(result)` | `grid.plot(terminal=...)`, `result.plot()` |
| `tornado(report)` for one `DcfShockReport` | `report.plot()` |
| `relative_value(dimension)`, `peer_multiples(report, multiple)` | `dimension.plot()`, `report.plot(multiple)` |

`plots.cs01` takes a list of valuations only. Use `result.plot.cs01()` for one.
`plots.scenario_comparison` takes a mapping or a `scenario_pnl` batch only, and its
`ylabel` is a string, "Scenario" by default. `ScenarioPnl.plot()` has no `currency`
option, because the result carries its own.

`CovenantForecast.plot.headroom()` has no `covenant_id` option, because a
forecast covers one covenant. `RecoveryWaterfallReport.plot(case)` requires the case
and has no `currency` option, and `RecoveryWaterfallResult.plot()` has no `case`.

`CashFlowSchedule.plot.buckets` has no `pv` option, because a contractual schedule
has no present values. Use it on the result of `instrument_cashflows`.

`option_profile` also took a plain mapping. Build an `OptionMarketParams` from it
first. `grid` is an option of `PathDataset.plot()` only, because only a pricing
capture has a second time grid. The `SimulatedPaths` of a `MertonModel` hold one
state, so their `plot()` has no `factor`.

### ARDL simulation forecasts

Python's `econ.simulate_ardl` returns an `ArdlSimulation`. Read
`sim.steps[0].distribution.draws`, export the forecast using `sim.to_arrow()`
and draw its P10 to P90 fan with `sim.plot()`. This replaces dictionary
lookups, `econ.ardl_simulation_table` and `plots.quantile_fan`. Pass a label
per step to display calendar quarters in place of fiscal ordinals.

### Credit scores by fiscal period

`score_statement_series` now returns a `ScoreSeries` with `periods` and
`scores`. In Python, use `series.to_arrow()` in place of `score_series_table`
and `series.plot()` in place of `plots.credit_scores`. Pair individual results
with `ScoreSeries(periods, scores)`. WASM exposes `scoreStatementSeries`,
`scoreSeries(periods, scores)` and `scoreSeriesTable(series)`.

### Variation margin call schedules

Python's `VmCalculator.generate_margin_calls` returns a `MarginCallSchedule`.
Inspect individual transfers through `schedule.calls`, draw settlement bars
with `schedule.plot()` in place of `plots.vm_calls`, and use
`schedule.to_arrow()` for the flat table. WASM still returns `MarginCall[]`.

### Tornado charts on sensitivity results

Use `result.plot.tornado(metric_node, period)` in place of
`plots.tornado(entries)`. The chart takes the same metric and period as
`generate_tornado_entries`, which remains available for reading the ranked
rows. Full-grid runs have no one-at-a-time ranking.

### Python econometric results and reporting sweeps

- **Breaking change.** Chartable econometric estimates now have typed fields,
  table exports and bound charts. Use `fit.coefficients`, `fit.plot()` and
  `fit.plot.residuals()`. Save with `fit.to_json()` and restore with
  `econ.LinearFit.from_json(payload)` before prediction. IV and fixed effects
  results expose `.fit`. Signal evaluations expose `.horizons[i].study`.
- The former Python coefficient, PCA, VAR variance decomposition, forecast
  score, forecast explanation and signal tables are available through
  `result.to_arrow()`. Use `evaluation.to_errors_table()` for forecast attempts.
  WASM retains plain records and adds matching table functions for the new
  native projections.
- Use `reporting.PriceProfile.sweep(levels, reprice)` or pass precomputed
  marks to `reporting.PriceProfile(marks)`. Draw `profile.plot(xlabel="Spot")`.
  Contract curves keep the relevant terms with the observations.
  The [chart guide](../finstack-quant-py/finstack_quant/reporting/README.md#chart-index)
  lists every replacement. The remaining free charts compare independent results,
  including date histories and labelled coefficients.

### Projected fixings on cashflow schedules

Replace `plots.projected_fixings(schedule.get_meta().projected_fixings, ...)`
with `schedule.plot.projected_fixings(...)`. The chart keeps the same
`series_id`, `rate` and `ax` options.

### Instrument risk diagnostics

Use `risk_ladder` in Rust and Python or `riskLadder` in WASM to reprice
one position across percentage or basis-point shocks. The result is now a
`RiskLadder` with ordered series such as `ladder.pnl` and `ladder.delta`.
Use `ladder.to_table()` in Rust, `ladder.to_arrow()` or `ladder.to_pandas()`
in Python, and `valuations.instruments.riskLadderTable(ladder)` in WASM for
one row per shock. In Python, replace `plots.pnl_ladder(ladder)` with
`ladder.plot()`, `plots.delta_ladder(ladder)` with `ladder.plot.delta()`
and `plots.gamma_ladder(ladder)` with `ladder.plot.gamma()`. The
[callable bond example](../finstack-quant-py/examples/notebooks/02_pricing/fixed_income/callable_bonds_and_oas.ipynb)
shows the pricing tree at the solved OAS.

The new `plots.cs01` panel shows signed parallel credit risk. Credit-index
total return swaps use an explicit index spread duration. Structured deals
and standalone notes measure CS01 on their projected cashflows at the
quoted Z-spread or at zero incremental spread for an unquoted model mark.
Standalone notes now calculate pool WARF and WAS, Macaulay and modified
duration, and convexity using the underlying pool or the selected note.

### Monte Carlo paths and pricing trees

Pricing accepts an optional `capture` request in Rust, Python and WASM.
Select an exact seeded sample of physical paths, export every path in
bounded chunks, or inspect consecutive levels of the actual pricing tree.
The result separates diagnostic failures from the price. A sample leaves
antithetic pairing, control variates and full-run uncertainty unchanged.

Breaking changes for consumers of pricing diagnostics include the following.

- Read the European GBM, Asian and Heston Monte Carlo price from
  `result.estimate` and its optional observations from `result.capture`.
  Standalone process simulation remains available.
- Read retained PV quantiles from the path dataset's `distribution`.
  Likelihood-ratio pricing reports `price_distribution` for its full set
  of independent estimator groups.
- Replace the revolver-specific `price_with_paths` result with standard
  valuation details and shared capture. Complete path schedules, bank
  discounts where applicable, PV and draw cost remain available. Read
  structured-credit path draw costs from the same outcomes view.

The [pricing capture guide](../docs/PRICING_CAPTURE.md) includes request
examples, stream completion checks and the functional equivalence checklist.

### TARN maturity redemption

A single-period target redemption note with its only fixing known at
valuation now pays discounted principal at maturity even when its coupon
falls short of the target. Previously that case returned only the coupon.
Reaching the target on the final coupon still pays principal exactly once.
The correction applies with and without pricing capture.

### Source import and check suites: review corrections

Corrections to the source mapping, the tie-outs and the pre-built check
suites. Several change a verdict or refuse input that was accepted.

**A missing core check makes a suite incomplete.** The balance sheet
identity, the retained-earnings and cash roll-forwards (three-statement
suite) and the leverage and coverage checks (credit suite) are core. When the
model lacks an item of one, or the policy does not state its opening, that
check reports `incomplete` with a warning finding, and so does the suite.
Before, it reported `unevaluated` and a suite with one passing check passed,
so a required LBO check gate could pass with no balance sheet. Every other
check that cannot run is still `unevaluated` and does not change the verdict.

- To migrate: give `ThreeStatementPolicy` both openings, and the model
  `interest_expense`, `total_debt` and `ebitda`, or read `incomplete` as the
  answer. An LBO request with `checks.required` on such a model is now
  refused.

**A derivation difference is a warning.** `tie_out.derived.<item>` lists a
reported subtotal that differs from its derivation as a warning finding and
no longer fails the suite. A derivation is the standard definition, not an
identity every filer's subtotal meets. A total against its rows, a cumulative
column against the discrete series, the balance sheet identity and the cash
roll-forward are still errors.

**Import.**

- A total row and a row it lists in `total_of` can no longer map to the same
  item. The item summed both and counted the child twice. The import refuses
  and names both rows; map the total or its children.
- A column entry named by `section` and `column` may also state `header`. It
  then matches only a column with that header, so a later document with
  another column at that position is refused and listed by
  `SourceMapping::diff`. Before, `header` beside `column` was rejected, and a
  bare position read whatever column was there. A bare position still does.
- `SourceMapping::diff` lists a second column matched by a header entry that
  dates one column as a new column, as the import refuses it. Several ignored
  columns may share a header (`"% change"` twice in one table); before, the
  import refused them.
- A `total_of` child written as an object rejects an unknown field. Before,
  `{"source": "Other", "occurence": 2}` was read as the first occurrence.
- A mapped item the model already defines as an empty placeholder node is a
  conflict. Only a node holding a forecast alone combines with a mapping.
- New coverage finding `double_counted`: two rows mapped to one item hold the
  same figures in every period, such as net income mapped from the income
  statement and again from the cash flow statement, or one of three or more
  rows of an item equals the sum of the others in every period (a total
  mapped beside its lines). `FindingCode` gains the variant; schema
  `mapping_report` follows.
- The import also refuses a total row mapped to the item of a row beneath
  one of its `total_of` children (a total over a subtotal over the lines).
- Suggestions keep `to` and `from` as words, so "Due to affiliates" and "Due
  from affiliates" no longer score as one label.

**Checks and reports.**

- The retained-earnings roll-forward subtracts `dividends_declared` when the
  model has it and the cash `dividends` otherwise. The PP&E roll-forward adds
  `ppe_additions` when the model has it and `capex` otherwise.
- `ebitda_less_capex_coverage` divides by `cash_interest` when the model has
  that item and by `interest_expense` otherwise, as it did before the
  taxonomy migration.
- `evaluate_lbo` refuses `include_waterfall_equity_distributions` unless the
  entry date is a period's last day. A waterfall distribution is a whole
  period's cash, and an entry inside the period would count cash paid before
  the deal closed.
- Removed the unused `MappingReport::missing`.

**Documentation.** A scalar row is multiplied by the mapping's `scale` unless
it states its own. Punctuation in a label or header is read as a space, not
dropped. The import records `total_of` and compares nothing; the tie-outs do.
Cumulative total checks are `tie_out.total.<row node>.ytd` and `.ltm`.

### An LBO may close after the accounts it is priced on

`evaluate_lbo` no longer requires the entry date to be the last day of the
entry earnings period. Accounts are published after their period closes, so a
deal priced on them closes later still; the old rule could not be met by a
model whose figures carry their real publication date.

- **Entry.** `entry.period` is an actual period whose last day is on or before
  the entry date (`cut.as_of`), with its figures published by
  `cut.observed_through`. No limit is set on the gap between the period close
  and the entry date. `trailing_additive` trails to the period close, not to
  the entry date.
- **Exit.** Unchanged: the projected period whose last day is the exit date.
- **Messages.** The single refusal "LBO earnings period must close on the
  matching actual entry or projected exit date" is now two: "LBO entry
  earnings period must be an actual period that closed on or before the entry
  date" and "LBO exit earnings period must be a projected period that closes
  on the exit date".
- **Interim distributions.** A period that contains the entry date counts in
  full, as one flow at the period's last day, so `interim_distributions_node`
  must hold only what the sponsor receives after entry.
- A request that entered on the period close gives the same result as before.
  Rust, Python and WASM; the `lbo_request` and `lbo_earnings` schema
  descriptions follow.
- The notebook `04_statement_modeling/source_to_standard.ipynb` ends with a
  buyout on the mapped model, closing two weeks after the accounts were
  published.

### Checks, credit assessment, scoring and the LBO exit read standard line items

The per-analysis node maps are removed. The pre-built check suites, the credit
assessment, the statistical credit scores and the LBO exit bridge read standard
taxonomy items from the model by id, so a borrower's statements imported
through a source mapping run with no node argument.

Breaking changes (Rust, Python and WASM):

- `ThreeStatementMapping` → `ThreeStatementPolicy` and `CreditMapping` →
  `CreditPolicy`. Every `*_node` and `*_nodes` field is gone; what remains is
  `opening_cash`, `opening_retained_earnings`, `leverage_warn`,
  `coverage_min_warn` and `config`. A document that still carries a node key is
  rejected as an unknown field. `ThreeStatementMapping::all_nodes` (Python
  `all_nodes`, WASM `threeStatementMappingAllNodes`) is removed.
- `three_statement_checks(&model, policy)`, `credit_underwriting_checks(&model,
  policy)` and `lbo_model_checks(&model, policy, credit)` take the model.
  Python `run_three_statement_checks(model, observation_cutoff, policy=None, results=None)` and
  `run_credit_underwriting_checks(model, observation_cutoff, policy=None, results=None)`; WASM
  `runThreeStatementChecks(modelJson, observationCutoff, policyJson?, resultsJson?)` and
  `runCreditUnderwritingChecks(modelJson, observationCutoff, policyJson?, resultsJson?)`.
  `run_checks` / `runChecks` likewise take an explicit observation cutoff after the model.
- Every check of a suite is always listed in the report. One whose items the
  model lacks, or whose dated opening the policy does not state, reports
  `unevaluated` with one informational finding whose `nodes` are the missing
  ids. It does not change the report's outcome, unless it is a core check
  (see "Source import and check suites: review corrections"). Before, such a
  check was left out of the report.
- The three-statement suite reads `total_assets`, `total_liabilities`,
  `total_equity`, `retained_earnings`, `net_income`, `dividends`, `cash`,
  `net_change_in_cash`, `cfo`, `cfi`, `cff`, `ppe`, `depreciation`, `capex`,
  `ppe_additions`, `intangible_additions`, `dividends_declared`,
  `interest_expense`, `tax_expense`, `ebt`, `change_in_working_capital`,
  `accounts_receivable`, `inventory` and `accounts_payable`. The balance sheet
  identity compares the three totals; a model that summed component nodes
  needs total nodes. The credit suite reads `total_debt`, `ebitda`,
  `interest_expense`, `free_cash_flow`, `cash` and `cash_burn`.
- The growth and non-finite checks cover every id in `STANDARD_ITEMS` that
  the model defines, so a jump in `total_debt` or `ebitda` now draws the growth warning.
- The interest reconciliation compares `interest_expense` with the interest
  the model's capital structure earned in the period: interest paid in cash or
  in kind (`cs.interest_expense.total`) plus the change in interest earned
  and unpaid (`cs.accrued_interest.total` and `cs.interest_arrears.total`).
  The first period is not compared when debt was outstanding before it. A
  model with no capital structure skips the check. A custom
  `InterestExpenseReconciliation` that names neither `cs_interest_node` nor
  `debt_balance_nodes` did nothing before; it now makes this comparison, and
  reports a coverage finding for a period with no capital-structure total. `debt_balance_nodes`
  and `cs_interest_node` are removed from the suite; the
  `InterestExpenseReconciliation` check keeps them for custom suites.
- The working-capital check compares `change_in_working_capital` with the
  movement in `accounts_receivable` plus `inventory` less `accounts_payable`.
- `CreditAssessmentConfig` is removed: `credit_assessment(results, period)`
  reads `total_debt`, `ebitda`, `interest_expense`, `cash`, `cash_interest`,
  `capex`, `free_cash_flow` and `total_liquidity`. Schema
  `statements_analytics/1/credit_assessment_config.schema.json` is deleted.
- `StatementScoringMapping` is removed: `score_statement(results, period,
  model)` and `score_statement_series(results, rows)` read `total_assets`,
  `total_liabilities`, `working_capital`, `retained_earnings`, `ebit`,
  `revenue`, `total_equity`, `net_income`, `current_assets` and
  `current_liabilities`. Schema
  `statements_analytics/1/statement_scoring_mapping.schema.json` is deleted.
- `LboRequest.exit_debt_node` and `exit_cash_node` are removed: the exit bridge
  reads `total_debt` and `cash` at the exit period. `exit_claims_node` and
  `interim_distributions_node` stay, as deal terms with no standard item.
- `LboCheckMappings` → `LboCheckPolicies`, and the LBO suite arm is
  `{"kind": "lbo", "policies": {...}}`; `policies` may be omitted.
- `STANDARD_ITEMS` lists every taxonomy id these consumers read; a test holds
  it to the bundled `corporate` taxonomy.

### Import a borrower's statements through a source mapping

- `SourceMapping.available_on` is the date the document was published, and
  `MappedColumn.available_on` replaces it for one period column.
  `import_mapped` gives every figure it reads that availability date, on the
  `.ytd` and `.ltm` sibling nodes too, so a mapped model runs an evaluation
  with an observation cutoff without dating each node by hand. With neither date a figure is
  not dated, as before. Python `SourceMapping.available_on`.
- `import_mapped` sets the model's currency from `SourceMapping.currency`. A
  model already in another currency rejects the import.
- New notebook `04_statement_modeling/source_to_standard.ipynb`: a parsed
  annual report through `Taxonomy.suggest`, a `SourceMapping`, the import and
  its coverage report, the credit analysis with no node map, and
  `SourceMapping.diff` on the next year's report.
- New `statements::source`. `SourceTable` holds a borrower's statements as
  reported: sections of column headers and labelled rows of cells.
  `SourceTable::from_markdown` reads the pipe tables a document parser emits
  and keeps every cell as text; `from_rows` takes a numeric table; `append`
  combines sections. `SourceMapping` is the saved record of how that layout
  maps onto a taxonomy: a short name for each section, the period of each
  column or a reason to ignore it, and for each row a standard item, a kind
  for a row kept unmapped, or a reason to ignore it, with an explicit scale
  and sign, and a `scalar` unit for a row that is not money. Schemas
  `statements/1/source_table.schema.json` and `source_mapping.schema.json`.
- Text cells are read strictly when a mapping is applied, in the mapping's
  `number_format`: parentheses and minus signs, currency marks, `n/a`, and a
  lone dash that is `zero` or `missing` as the mapping's `dash` states (no
  default). `12.3%` is `0.123`, unscaled, on a `scalar` row only. Any other
  text rejects the import and names the cell.
- A column is named by its header, or by position for a header that is blank
  or repeats. Its `basis` is `period`, `ytd` or `ltm`: a cumulative column is
  imported on the sibling node `src.<section>.<label>.ytd` or `.ltm` at the
  period it ends on, beside the discrete series.
- Row labels and column headers compare ignoring case, punctuation, spacing
  and footnote marks (`taxonomy::fold_label` now drops `(1)`, `[a]`, `¹` and
  `<sup>` marks).
- `ModelBuilder::import_mapped(&source, &mapping)` applies one to the other.
  Each imported row becomes a value node `src.<section>.<label>` with the borrower's
  label and position; each mapped item becomes a formula over its rows, and
  `coalesce(<rows>, <derivation>)` when the item is also derivable, so a
  reported subtotal is used where it exists and the derivation fills the
  other periods. Every column and row that holds a cell must be covered, and
  one error lists every problem.
- Python `statements.SourceTable` (`from_markdown`, `from_rows`,
  `from_dataframe`, `append`), `statements.SourceMapping` and
  `ModelBuilder.import_mapped`; WASM `statements.sourceTableFromMarkdown`,
  `sourceTableFromRows`, `sourceTableAppend` and `ModelBuilder.importMapped`.
- `ModelBuilder::coverage(&registry)` returns a `MappingReport` (new module
  `statements::coverage`, schema `statements/mapping_report`): every taxonomy
  item as `reported`, `derived`, `defined`, `no_data` or `missing`, with its
  source rows, the periods reported and the periods its derivation fills;
  every registry metric as `available`, `blocked` with all of its undefined
  inputs and what each would resolve from, or `no_data` when an input holds
  no figure in any period; the source rows kept with no standard item; and
  the findings `negative_item` and `repeated_row`. It resolves a copy as
  `build` does, answers where `build` fails on a metric added by name, and
  gives a table per list. Python `ModelBuilder.coverage` returns
  `statements.MappingReport`; WASM `ModelBuilder.coverage` returns the
  report as a plain object of the schema-generated type.
- `checks::taxonomy_checks(&model)` returns the tie-outs of a model imported
  through a mapping as a `CheckSuiteSpec` of residual formula checks: a
  reported item against its derivation (`tie_out.derived.<item>`), a total
  row against its children (`tie_out.total.<row node>`), a year-to-date or
  twelve-month column against the discrete series (`tie_out.ytd.<row node>`,
  `tie_out.ltm.<row node>`), and the balance-sheet identity and cash
  roll-forward when the model has their items. A period whose other side has
  no value is incomplete, never a pass. Python `statements.taxonomy_checks`;
  WASM `statements.taxonomyChecks`.
- `SourceMapping` gains `tie_out_tolerance` (units of the document as
  reported; one unit when absent) and, on a row, `total_of` (the rows of its
  section it is the total of, by label or `{source, occurrence, sign}`) and
  `no_tie_out` (the reason a mapped row's item is not compared with its
  derivation). A `total_of` child must be an imported row of the total's
  unit and kind. `meta["source"]` of an imported row also records its
  tolerance in units, its `total_of` children and its `no_tie_out` reason.
- A node the taxonomy stages at `build` records its source rows and its
  derivation in `meta["taxonomy"]`.
- A taxonomy derivation is no longer attached where it would read its own
  item through the model's formulas (a model that defines `ebit` from
  `ebitda` no longer gets `ebitda` derived from `ebit`).
- `Taxonomy::suggest(&source)` proposes a standard item for each row of a
  reported table: `exact` when the label names one item, `repeated` when an
  earlier row already names it, `ranked` with up to three scored candidates
  when it only shares words, `none` otherwise. Labels are compared as sets
  of words after folding, abbreviation expansion and singularising. Nothing
  is applied and no sign, scale, period or total is proposed. Python
  `Taxonomy.suggest`; WASM `statements.taxonomySuggest`. Schema
  `statements/1/row_suggestion.schema.json`.
- `Taxonomy::with_aliases(&aliases)` returns the taxonomy with a firm's extra
  labels (item id to labels) added, validated like bundled aliases. Python
  `Taxonomy.with_aliases`; WASM `statements.taxonomyWithAliases`.
- `SourceMapping::diff(&source)` compares a saved mapping with a table
  without importing it and returns a `MappingDiff`: `new_rows`, `gone_rows`,
  `new_columns`, `gone_columns`, `gone_sections`. It matches rows and columns
  exactly as `import_mapped` does. Python `SourceMapping.diff`; WASM
  `statements.sourceMappingDiff`. Schema
  `statements/1/mapping_diff.schema.json`.
- The `corporate` taxonomy gains 17 aliases for labels filings commonly use,
  such as `net cash provided by (used in) operating activities`, `income tax
  expense (benefit)` and `property and equipment, net`.

### Standard line-item taxonomy; earnings subtotals leave `fin.*`

- New `statements::taxonomy`: `Taxonomy::load("corporate")` lists 47 standard
  line items, each with its statement, whether it is a flow or a balance, the
  labels borrowers report it under and, where it is an accounting identity,
  its derivation. Python `statements.Taxonomy`; WASM
  `statements.taxonomyLoad` / `taxonomyBuiltinIds` and the `Taxonomy` type.
  Schema `statements/1/taxonomy.schema.json`.
- `ModelBuilder::taxonomy` sets it. `build` then adds every item the model
  does not define whose derivation inputs exist, gives a forecast-only node
  of an item's id the derivation as its formula, and gives an item's node
  the rollup method of its kind. A node the model defined is never replaced.
- **Breaking.** `gross_profit`, `operating_income`, `ebit`, `ebitda`, `ebt`
  and `net_income` are taxonomy items, not metrics: `fin.gross_profit`,
  `fin.operating_income`, `fin.ebit`, `fin.ebitda`, `fin.ebt` and
  `fin.net_income` are removed with `fin_basic.json`. The formulas are
  unchanged, except that EBITDA adds back the new combined item
  `depreciation_amortization` (`depreciation + amortization`), so a borrower
  that reports one D&A line can supply it directly. Read the subtotals under
  their unqualified ids. The catalog is 28 ratios and multiples; a test
  asserts every node they read is a `corporate` item.
- **Breaking.** `ModelBuilder::with_builtin_metrics` is replaced by
  `add_available_metrics(&registry)` (Python `add_available_metrics`, WASM
  `addAvailableMetrics`). It offers a registry's metrics; `build` adds the
  ones whose inputs the finished model has and leaves the rest out, where
  the old method staged all of them and failed on the first missing input.
- **Breaking.** A metric added with `add_metric_from_registry` makes its
  inputs mandatory: `build` fails with one error naming every missing input
  of every such metric, and, for an input the taxonomy can derive, the items
  the model would have to define. It no longer brings an earnings subtotal
  with it; set a taxonomy or define the subtotal.

### Financial units (breaking)

- Tranche strikes and base-correlation knots use percentage points. Calibration
  quotes use decimal fractions and scenario selectors use basis points.
  Loss statistics compare amounts before converting them to reported fractions.
- Fractional shares, thresholds and proceeds use `fraction` or `share` names in
  Rust, Python, WASM, tables and serialized values. Amortization fractions use
  exact decimal strings on the wire. Liability terms depend on the transaction.
- `clean_price` and `dirty_price` measure settlement cash. The corresponding
  `_pct` keys quote per 100 of qualified face. Bonds expose
  `embedded_option_vega` for a +0.01 model sigma move. Futures quote units
  depend on the contract. See the [metric reference](../docs/INSTRUMENT_METRICS.md).
- Statement percentage ranges require a matching, nonzero single-cell base.
  Commodity factor shocks apply relative percentages.

### Models and bindings (breaking)

WASM functions use camelCase. Structured inputs keep the schema field names.

#### Option pricing and volatility

- Pass one `OptionMarketParams` or Python dict to `bs_price`, `bs_greeks` and
  the barrier, lookback and quanto spot pricers. Supply `spot`,
  `strike`, `rate`, `dividend_yield`, `volatility`, `time_to_expiry` and
  `option_type` (`"call"` or `"put"`). Product arguments follow the market.
  For quantos, use the domestic rate and asset volatility. Rust callers
  use the checked `quanto_option_price` in place of `quanto_price`.
- Rust callers use `bs_price(&market)?` for validated spot prices. The
  spot `d1_d2` helper now requires positive volatility and time. The
  Carr–Madan option pricing callback returns `Result<f64>`.
- Replace the Asian spot inputs and fixing count with one `AsianPriceParams`
  request. Use `asian_option_price(&params)?` in Rust, `asian_option_price(params)`
  in Python and `models.asianOptionPrice(params)` in WASM. All fields are
  required. Set `strike`, `option_type`, `averaging` (`"arithmetic"` or
  `"geometric"`), annual decimal `volatility`, `payment_time` in years and
  the payment discount factor `payment_df`. Supply `observed_fixings`
  (realized levels) and `projected_fixings` (ordered `{time, forward}` rows).
  Include at least one fixing across the two lists. Tied times count
  separately. The per-unit price includes the payment discount. The
  zero-count continuous geometric formula has been removed.
- `black76_price(forward, strike, vol, expiry, is_call)` returns an
  undiscounted premium. Apply discounting once outside the function.
  Replace `black_shifted_vega` with `black_shifted_greeks(...).vega` per unit
  volatility. Check for an absent Greek bundle at zero volatility or expiry.
- Replace `bs_implied_vol`, `implied_vol_black` and `implied_vol_bachelier`
  with `models.implied_vol(model, price, controls)`. The model's `kind` selects
  a discounted `black_scholes` premium or an undiscounted `black76`,
  `shifted_black` or `bachelier` premium. Supply `max_vol`, `vol_tol`,
  `max_iterations`, `price_abs_tol` and `price_rel_tol`. For
  `option_calculation`, pass these controls in `solve` and read `result.vol`.
- `heston_price(contract, heston)` takes `OptionContractParams` and
  `HestonParams`. Heston sets its integration controls and reports convergence
  failures. Set `price_abs_tol` and `price_rel_tol` in
  `model_config.rough_heston_fourier` for rough Heston. COS pricers require
  `config` with `initial_terms`, `initial_l` and `price_abs_tol`.
- Specify the SABR quote convention and the displacement for shifted Black.
  Replace `strike_from_delta` with
  `strike_from_atm_delta(delta, is_call, delta_rel_tol)` at ATM volatility.
  `convert_atm_volatility` requires both premium tolerances.
- `check_surface(surface, config)` requires one positive forward per expiry
  for forward-dependent checks. A volatility cap alone needs no forwards.
  Inspect `report.status` for `incomplete` when adjacent expiries lack a
  common forward-moneyness interval. Local-volatility diagnostics require
  `wing_policy` of `"strict"` or `"flat"`. Use `LocalVolSurface.calibrate`
  for simulation.

#### Monte Carlo and early exercise

- Pass a grid from zero to expiry in model years to
  `EuropeanPricer.price_gbm(market, time_grid)` and in the required settings
  for `price_heston(contract, heston, settings)`. Heston and rough Heston
  paths take only spot in `initial_state` and derive variance from `v0`.
- `PathDependentPricer.price_asian` and `price_with_lrm_greeks` take
  `(market, settings)` plus optional currency. Set `time_grid`, `averaging`,
  `fixings` (grid `step` and `multiplier`) and `history` (use `[]` if empty).
  The `sobol` profile replaces the sampling switches. Specify the seed,
  construction, 2–16 replicates and a power of two points per replicate.
- `MoneyEstimate.num_paths` counts observations, including each antithetic
  pair or Sobol replicate once. Read `num_simulated_paths` for actual work.
  Deterministic and Sobol prices have no standard error or confidence
  interval. Relative standard error is unavailable at a zero mean.
- `finite_diff_delta` and `finite_diff_gamma` take `GbmEuropeanFdSpec` with
  market fields, `currency`, `num_paths`, `seed`, `antithetic`, `use_parallel`
  and `bump_fraction` in (0, 1). Drop `num_steps` and `bump_size`.
  `FiniteDiffEstimate` reports the actual bump nodes and widths.
- Replace Rust `LsmcEngine` with `LsmcPricer::new(settings)`. In Python use
  `LsmcPricer(settings)`. All `LsmcSettings` fields are required, including
  `time_grid`, `exercise_at_start`, `training_paths`, `num_paths` and the
  polynomial fit controls. `price_american(market)` values the fitted policy
  on separate streams. In `price_american_unbiased(market, pricing_start)`,
  a disjoint starting stream index replaces `pricing_seed`. Rust can reuse
  a policy via `fit_exercise_policy` and `ExercisePolicy::price`.
- If present, `MonteCarloResult.run` requires `use_parallel`, `antithetic`,
  `chunk_size` and `num_steps`. Sobol replay also requires the profile seed.
  Restored paths must preserve the observed grid, any early termination
  and the sampling design. Sample deviations and standard errors must agree on the
  number of independent groups.
  Rust `apply_control_variate` returns a `Result` and rejects inconsistent
  moments or fewer than two observations.
- Rust `McEngine::price` takes `McPricingInputs`. Set
  `McEngineConfig::capture` to retain observations.
  `simulate_path_fractional` takes `FractionalPath`. Pass a `TimeGrid`
  to `PathDependentPricer::price` in place of `price_with_grid`. Use
  `AutocallableParams`, `BarrierOptionParams` and `CliquetCallParams` for the
  corresponding payoff constructors. Pass realized levels as a slice to
  `Asian::with_history` and future fixing steps in nondecreasing order.
  Set the Asian payoff direction, finite strike, signed quantity and
  averaging method at construction. These terms are now immutable.

#### Credit and factor risk

- Invalid stochastic credit inputs and correlation failures propagate as
  errors. Replace `CopulaSpec.multi_factor` with
  `CopulaSpec.two_factor_gaussian(sector_share)` and supply both shocks.
  Merton losses relative to a benchmark are unavailable without that benchmark.
- Choose `StructuredCredit.enable_stochastic("per_name")` to simulate individual
  defaults or `enable_stochastic("conditional_fraction")` to apply conditional
  default probabilities as fractions. WASM uses `enableStochastic`.
- For portfolio loss simulations with systematic stochastic recovery, set
  `PortfolioLossConfig.recovery_factor_index` to the zero-based index of the
  unscaled common Gaussian factor, including for Student-t. Omit the index
  for fixed or independent recovery.
- Replace `ToggleExerciseModel.optimal` with `equity_comparison(params)`.
  Use `compare_equity(state)` to inspect both amounts. Ties pay cash.
  `ExchangeOffer` compares `holdout_pv` with `replacement_claims_pv`,
  `tender_cash_pv` and `equity_pv` for one position, date and currency.
  Specify `minimum_gain` and read `pv_gain` and `clears_hurdle`.
- Use `PikMode::split`, `PikMode::toggle` and `PikSchedule::stepped` to
  validate coupon terms and step order. Rust `PikSchedule::mode_at` returns
  a `Result`. The WASM factories are `pikModeSplit`, `pikModeToggle` and
  `pikScheduleStepped`. Dated Merton bond simulations and discounting now
  share an ACT/365F grid with exact coupon events. Coupon accrual retains
  its contractual day count. This can change seeded path results.
- Python `CreditCalibrator.from_dataframe` aligns dated generic spreads to
  the exact panel dates and rejects missing, extra or duplicate dates.
  Undated vectors follow panel order.
- For position risk and stress attribution, provide unique nonblank IDs and
  `confidence` in (0.5, 1). Budgets require `utilization_threshold`. Use
  `tail_mass` and each scenario's `weight` for stress averages. Scenarios
  tied at the boundary share the remaining mass equally.
- `FactorCovarianceForecast.covariance_at`, `idiosyncratic_vol` and
  `factor_model_at` require a finite nonnegative year fraction across Rust,
  Python and WASM. Pass `1.0` for one year or `10.0 / 252.0` for ten trading
  days on a 252-day basis. The credit hierarchy now requires `horizon_years`.
  Its covariance covers that horizon, and portfolio risk scales annual
  issuer variance by the same fraction.
- Use the WASM factories `creditState`, `collateralPiece`,
  `factorCovarianceMatrix`, `sviParamsNew` and `localVolSurfaceNew` to run
  Rust validation when constructing those values.

#### Liquidity and rates

- Supply `TradeParams(quantity, horizon_days, daily_volatility, reference_price)`
  with signed units and an arrival price per unit. Execution requires
  explicit impact coefficients. Zero-VaR liquidity ratios are unavailable.
- Spread stress takes `lvar_bangia(var, position_value, stressed_spread)`.
  The last argument is a full relative spread. Execution and VaR results are
  read-only. Zero trades have no basis-point cost. Liquidation returns a tagged
  horizon, and tiers require four explicit cutoffs.
- Diebold–Li fitting requires six observations and full rank. Handle missing
  values in `r_squared` and `r_squared_avg` for undefined fits. Rust
  `hw1f_term_caplet_price_from_dfs_with_model` takes `TermCapletPeriod`.
- Rust `HullWhiteTree::bond_price` and rollback callbacks propagate invalid
  nodes, curve failures and unresolved discount factors as errors.
- Rust `hw1f_caplet_forward_rate_normal_vol`, `ThetaStepper::time_levels` and
  `McsStepper::time_levels` return `Result`. PDE time grids reject repeated
  knots and storage requests above 512,000,000 bytes.
- Yield PCA requires the complete ordered spectrum on restoration. A truncated
  view reports shares of full variance. `components_for_threshold` requires a
  finite fraction in [0, 1]. The largest absolute loading is positive, with
  ties resolved by tenor order. Scenario generation rejects shocks on
  unresolved axes and nonfinite results.

### One declaration per metric key for position sizing

- Rust `MetricId::basis` declares how a standard metric scales with a holding.
  Spot equity `delta` is a factor quantity and CDS option `theta` is
  position-only. The five cash producers of `expected_loss` scale with
  holdings and stay separate because their loss horizons and bases differ.
  The Merton bond's `expected_loss` remains a fraction of benchmark PV.
- Rust `MetricRegistry::register_aggregate_metric` is replaced by
  `register_metric_as`, which takes the overriding aggregation as an option;
  `register_metric` now applies the key's declaration.
- Registrations that had declared nothing now follow their key. Futures
  options (commodity, equity, FX, volatility index) report `theta` as period
  money, so portfolios total it, and `delta`, `gamma` and `vega` as
  position-only. Levered real estate equity `dv01` and `bucketed_dv01`
  aggregate as native money.
- `ir_convexity` and `inflation_convexity` report unit `currency` (was
  `unknown`), matching their native-money aggregation.
- `recovery01` aggregates as native money on every instrument that reports
  it, so portfolios and composites scale it by holding size and total it.

### Credit risk holds or moves quotes and recalibrates

- **Breaking.** `recovery01` has one definition on every hazard-priced
  instrument (CDS, CDS index, CDS option, CDS tranche, bond, term loan,
  revolver): hold the credit spread quotes constant, shock the recovery rate
  by 0.01 and recalibrate the hazard rates used for pricing. A hazard curve
  built directly from hazard rates has no quotes to hold, so `recovery01` on
  it is now an error ("requires a lossless calibration recipe"), as `cs01`
  already is. It used to bump recovery on frozen hazard rates, which could
  differ from the recalibrated figure by 2-5x or more. Structured credit has
  no hazard curve and still bumps the pool recovery assumption.
- The only market credit spread sensitivity on a hazard curve is `cs01` and
  `bucketed_cs01`: bump the par CDS quotes and recalibrate. A CS01 never comes
  from a direct bump of hazard intensities. `hazard01` and `bucketed_hazard01`
  are documented as diagnostics for testing a pricer and a curve, not market
  risk measures; their values did not move.
- The shared test market (`pricing-market.json`) now holds hazard curves
  calibrated from flat 120 bp par CDS quotes instead of hand-built 2% hazard
  rates, so `cs01`, `bucketed_cs01` and `recovery01` compute on the CDS, CDS
  index and CDS option reference cases and on the bond, loan and convertible
  UI cards. Present values on those curves moved by the difference between
  the two curves (the reference CDS from 82,666 to 88,013); nothing else
  moved.
- The tranche audit fixture (`production_credit_tranche.json`) holds an index
  hazard curve bootstrapped from one 1Y par CDS quote, the spread that keeps
  its 1% one-year default probability, so the tranche reference case computes
  `cs01`, `bucketed_cs01` and `recovery01` and its expected-loss pin holds.
- **Breaking.** CDS tranche `recovery01` on constituent curves now shocks
  every live issuer's recovery by 0.01, including issuers with their own
  recovery rate, and recalibrates each distinct issuer curve to its unchanged
  quotes. It publishes `recovery01::<curve>` for each issuer curve beside the
  total. Before, it moved only the index recovery and recalibrated only the
  index curve, which constituent pricing does not read, so issuer hazard
  rates stayed frozen. Every issuer curve needs a calibration recipe; the
  index curve no longer does. A homogeneous pool is unchanged.
- **Breaking.** `hazard01` and `bucketed_hazard01` no longer reach portfolio
  totals or attribution. A portfolio position reports them scaled by its
  holding and the book publishes no total. A composite leaves them off its
  metric menu, and a composite or primitive-exposure request that names one
  is an error ("non-additive"), as for `delta`. Metrics-based attribution drops
  `hazard01` from its default metric menu and no longer pairs either key with
  hazard-intensity moves: credit is attributed in quote space only, and a
  hazard curve with no quotes leaves its credit P&L in residual with a
  "Credit attribution skipped" note. A supplied `hazard01` value is ignored.
- The replay discounts on the curve the quotes were bootstrapped on, so a bond
  or loan must name that discount curve for `recovery01`, as for `cs01`.
- Rust module `finstack_quant_valuations_fixed_income::cs01_direct_hazard` is
  renamed `hazard01`.

### Metric keys are consolidated onto canonical identifiers

- One key now names each shared measure, and the retired spelling is not
  accepted: `deposit_par_rate` is `par_rate`, revolver `accrued_interest` is
  `accrued`, inflation swap `fixed_leg_pv` and `inflation_leg_pv` are
  `pv_fixed` and `pv_inflation`, `cs_gamma` is `spread_gamma`, FX swap
  `carry_pv` is `base_leg_pv`, equity TRS `index_delta` is `delta`, inflation
  cap/floor `gamma` is `inflation_convexity`, and CMS option `delta` is
  `forward_pv01`. In Rust the matching `MetricId` constants are renamed or
  removed (`CsGamma` is `SpreadGamma`; `DepositParRate`, `IndexDelta` and
  `SpreadDv01` are gone; `PvInflation` is new).
- `spread_dv01` is removed. A CDS tranche reports `risky_pv01` instead, as the
  nonnegative premium annuity coefficient: a protection buyer's value changes
  sign from the old key. A CDS option no longer publishes its underlying's
  spread DV01.
- Asian and barrier options no longer register `rho`; it repeated `dv01`.
- Inflation swap leg PVs, `base_leg_pv` and inflation cap/floor
  `inflation_convexity` aggregate as native money. `pv_fixed` and
  `pv_inflation` report unit `currency` (was `unknown`), and equity TRS
  `delta` reports `currency` (was `dimensionless` as `index_delta`).

### Random seeds are decimal strings on the wire; no `bigint` is returned

- **Breaking, every host.** A Monte Carlo or forecast seed in JSON is a
  canonical decimal string (`"seed": "42"`, ASCII digits, no leading zero,
  at most `18446744073709551615`), as Statements seeds already were. A seed
  written as a JSON number is rejected. A seed spans the full 64-bit range,
  and a JSON number above 2^53 is rounded by JavaScript's `JSON.parse`, so a
  rounded seed replayed a different simulation. Affected fields include
  `MonteCarloValuationDetails.seed`, `RunMetadata.seed`,
  `PathSimulationSpec.seed`, `PathRequest.seed`, `GbmEuropeanFdSpec`,
  `HestonMcSettings`, `LsmcSettings`, `SobolProfile`, `Hw1fMcConfig`,
  `PortfolioLossConfig`, `CommodityMcParams`, `MertonMcCalibrationSpec`,
  `OasConfig` and `CovenantForecastConfig.random_seed`. The schema type is
  `SeedWire`. Rust fields stay `u64` behind
  `finstack_quant_core::wire::{seed, optional_seed}`.
- Python typed arguments and getters keep `int` seeds. Dictionaries and JSON
  text for wire types use a string such as `"seed": "7"`.
- WASM returns no `bigint`. Every result is plain JSON data that
  `JSON.stringify` and `JSON.parse` carry exactly; the seed getters of
  `EuropeanPricer`, `PathDependentPricer` and `LsmcPricer` return the decimal
  string. A typed seed argument takes a safe-integer `number` or the decimal
  string. A `bigint` is no longer accepted anywhere: as a typed argument or
  inside a JSON input object it throws `invalid_type`.
- The separate host `ValuationResult` contract is removed:
  `types/valuation-result.d.ts`, `schemas/host/**`, the package export
  `./contracts/valuation-result.schema.json` and the `generate_contracts`
  binary. The facade's `ValuationResult` and `ValuationDetails` are the
  generated `valuations` types.
- `createWireCodec` no longer maps `int64`/`uint64` to `bigint` and has no
  `fromHost`; `lossless-json` is no longer a dependency. It validates against
  the schema over `JSON.parse` and rejects an integer outside the safe range.

### Component registry removed; the WASM package carries the contract layer

- `finstack-quant-ui`, its site and its GitHub Pages preview are removed. The
  repository ships no UI components; the entries below headed "UI" or
  "Component registry" describe work that this change deletes. An application
  that presents engine results uses its own components over the three parts
  that remain.
- `schema.get(selector, "bundled")`, in Rust, Python and the WASM facade,
  returns the canonical contract with every referenced document inlined under
  `$defs`: one self-contained JSON Schema that validates what the canonical
  one validates. The other profiles are unchanged.
- `finstack-quant-wasm/codec` exports `createWireCodec(schema)`: it parses and
  writes JSON against a bundled schema without loading WebAssembly, and
  rejects an integer outside the safe range. The package now depends on `zod`.
- `finstack-quant-wasm/types` already held a type for every schema the
  registry generated types from; nothing was moved.
- `mise run ui-*` tasks, the `ui-check` stage of `mise run all` and
  `mise run slice-gate`, the `Test UI` job and the nightly preview deploy are
  gone. `mise run wasm-consumer-check -- <tarball>` installs the packed npm
  tarball into a fresh project and imports the facade and the codec; the
  artifact build runs it before a release publishes.
- `scripts/check_ui_boundary.py` is now `scripts/check_docs_boundary.py`
  (pre-commit hook `docs-boundary`) and guards the docs site only.

### Variation margin preserves exact CSA rounding boundaries

- VM netting, the minimum-transfer test, and transfer rounding use decimal
  amounts. With USD 17,382.21 held against USD 67,382.21 of exposure, a
  USD 10,000 increment leaves the USD 50,000 delivery unchanged instead of
  collecting USD 60,000.

### Rust calibration uses the core overnight projection type

- In Rust, import `OvernightProjection` from
  `finstack_quant_core::market_data::term_structures`, not the calibration
  schema. The serialized calibration input is unchanged.

### TRS financing fixes a registered term index with its reset lag

- A `simple` TRS financing leg on a registered term benchmark (for example
  `USD-SOFR-3M`) now fixes the benchmark's registered reset lag before each
  period, as a cap or floor on the same index does, so the spot-starting
  deposit begins on the period start. It previously fixed on the period
  start, and since #200 projected a deposit starting two business days later.
  An unregistered series still fixes on the period start.
- A TRS valued on or after its start now needs the published fixing for its
  first period. Rust `ConventionRegistry::term_reset_lag_days` resolves the
  lag.
- The QuantLib equity TRS golden prices its financing leg with a QuantLib
  `IborLeg` on term SOFR 3M and carries the 2026-04-28 fixing.

### QuantLib goldens follow the contractual term coupon and exact-date trees

- The QuantLib golden generator now uses QuantLib indexed coupons: a term
  coupon projects its index over the index tenor from the fixing's spot value
  date, as CASHFLOWS-006 requires and Finstack does since #200. QuantLib's
  default par coupons project over the accrual period. The term SOFR IRS, both
  floating-rate bonds and the attribution IRS fixture are regenerated (the IRS
  moves 1e-3 relative and now matches Finstack to 4e-9). CMS swap-rate
  fixings keep par coupons, since a swap-rate fixing is the forward par swap
  rate.
- The Bermudan equity put golden runs QuantLib's Leisen-Reimer tree on the
  step count Finstack uses since #202 (365 steps, every exercise date on a
  node) instead of 201.
- The Black cap golden fixes on business days and rolls on weekdays only.

### CDS `quant_lib_isda_parity`: a forward-starting CDS is covered from the day before its protection start

- The QuantLib parity convention now bounds the protection-leg integral the
  way QuantLib's `IsdaCdsEngine` does: from
  `max(protection_start, valuation_date + 1) - 1`. Spot CDS values do not
  move. A forward-starting CDS (`protection_effective_date` after the
  valuation date) gains one day of protection, which on a 5Y 10mm 100bp
  name is about USD 240, and now matches QuantLib to 3e-8 on the protection
  leg.
- Rust `CdsValuationConvention::protection_step_in_days` is replaced by
  `protection_leg_start(as_of, protection_start)`, which returns the bound
  date for every convention. The ISDA dirty and Bloomberg conventions are
  unchanged.
- New QuantLib golden
  `pricing/quantlib/cds/cds_quantlib_flat_hazard_forward_start.json`.
- New QuantLib golden
  `pricing/quantlib/cds_option/cds_option_quantlib_single_name_front_end_protection.json`
  pins the front-end protection of a single-name no-knockout CDS option (NPV
  and DV01). The option value away from that limit keeps the Bloomberg CDSO
  forward, which QuantLib's frozen-annuity Black engine does not reproduce.

### `VolSurface.flat`: a flat volatility surface is one marked level

- New in all three hosts: Rust
  `VolSurface::flat(id, vol, secondary_axis, quote_type)`, Python
  `VolSurface.flat(id, vol, *, secondary_axis, quote_type)` and WASM
  `VolSurface.flat(id, vol, secondaryAxis, quoteType)`, with the accessor
  `is_flat` (WASM `isFlat`). The surface stores one node and a mark. Every
  checked and clamped lookup returns the level at any finite coordinate with
  a positive expiry. A one-node grid without the mark is still refused away
  from its node.
- The mark is the wire field `flat`, written only when true. A marked
  document must be exactly the form `flat` writes: one node at expiry 1 and
  secondary coordinate 1, volatility interpolation and no displacement. A
  flat surface therefore has one stored form. Shifted Black quotes are
  refused.
- A parallel shock moves the level and keeps the mark. A shock with an
  expiry or secondary filter is refused, and so is a historical volatility
  point, because both name coordinates a flat surface does not have.
- Bucketed vega reports the whole vega in one bucket, keyed by the stored
  node (`1y`, `1`). The key says nothing about where the option's vega sits.
- A reader that needs a grid refuses a flat surface as it refuses any
  one-node grid: variance-swap replication and local volatility.
- Python and WASM `flat` take no expiry clock, so a pricer that requires the
  surface's clock (an equity option) refuses a surface built this way. Build
  a grid with `expiry_clock` for it. In Rust, `with_expiry_clock` on the flat
  surface keeps the mark. A flat document that carries `expiry_clock` reads
  back flat, with its clock, through Python `VolSurface.from_json`.

### `Position.instrument`: the held instrument, read back

- A position now exposes the instrument it holds. A book's instruments can be
  read from the book (`[p.instrument for p in portfolio.positions]`), so a
  caller no longer has to keep them beside it.
- Python `Position.instrument` returns the typed class (`Bond`,
  `CreditDefaultSwap`, ...) whether the position was built from the typed
  instrument, from an envelope dict or from JSON. Each read is an independent
  copy. The one instrument type with no typed class, `discounted_cash_flow`,
  comes back as its envelope dict, the form it is passed in everywhere else.
- In both hosts the result is what `Position(...)` takes, so
  `Position(p.position_id, p.instrument, p.quantity)` rebuilds the holding.
- WASM `Position.instrument` returns the `finstack_quant.instrument/1`
  envelope as a plain object, the form its constructor takes; pass it to a
  typed class's `fromJson` for the typed instrument. The hosts differ here
  because a WASM position is built from the envelope, not from a class
  handle, and a handle returned from a getter would need `free()` on every
  read.

### A published schema for the portfolio spec

- `portfolio_spec.schema.json` is published in the portfolio family, with an
  example. It describes the bare document `Portfolio::from_spec` reads and
  `Portfolio::to_spec` writes (Python `Portfolio.from_json` / `to_json`, WASM
  `Portfolio.fromSpec` / `toSpec`). The type was published before only as a
  definition inside `portfolio_optimization_spec.schema.json`, so a portfolio
  document could be checked only by loading it. `schema.validate(
  "portfolio_spec.schema.json", text)` now lists every failure with a pointer,
  as it does for instruments, scenarios and envelopes.

### `ListedFutureTerms`: a property for every term (Python)

- `ListedFutureTerms` gains read-only properties for its ten wire fields:
  `contracts`, `multiplier`, `currency`, `entry_price`, `quoted_price`,
  `settlement_price`, `last_trading_date`, `settlement_date`, `position`
  and `settlement`. The class had none, so a term could only be read from
  `to_json()`. In WASM the terms are a plain object and the fields are read
  directly, so nothing changes there.

### A single-name CDS from its convention

- New in all three hosts: Rust
  `CreditDefaultSwap::from_convention(convention, coupon_bp, params)`, Python
  `CreditDefaultSwap.from_convention(convention, coupon_bp, params)` and WASM
  `CreditDefaultSwap.fromConvention(convention, couponBp, params)`. The
  convention's registry record supplies the premium day count, frequency,
  stub rule, business-day rule and calendar and the protection settlement
  lag; `params` is the `CdsTradeParams` that `CdsIndex.from_preset` takes.
- The record is the convention's own, whatever the notional's currency:
  Following on `usny` for `isda_na`, Modified Following on `target2` for
  `isda_eu`, on the Tokyo calendar `jpto` for `isda_as` and on `nyse` for
  `custom`. The registry's AUD, NZD, HKD and SGD records are not selected.
  The builder remains the route to any other terms.
- Rust: this is the crate-private `CreditDefaultSwap::new_isda` made public
  under a new name. `CreditDefaultSwap::example` is built with it and is
  unchanged.

### CDS conventions: North American terms are Following on `usny`

- **Breaking.** The North American CDS convention (`isda_na`: `ANY`, `USD`,
  `CAD` and `MXN`, and the fallback for an unlisted currency under a 2014
  clause) adjusts by the Following rule on the `usny` calendar. It was
  Modified Following on `nyse`. The convention data version is 4.
- The record is read by hazard calibration from CDS quotes, base-correlation
  calibration from tranche quotes, `CdsIndex.from_preset`, the synthetic
  underlying of a CDS option, and the example CDS and CDS index. A leg that
  states its own rule and calendar keeps them.
- CDS values move by one to three parts in 100,000. The rule moves no
  quarterly coupon date from 2020 to 2035; the calendar changes the
  settlement lag on the days the two calendars differ.
- A hazard curve stored with its calibration record and solved from North
  American quotes before this change no longer equals a replay of that
  record. Quote-space CS01, and every other replay of the record, refuses it
  with "zero-shock hazard replay ... does not reproduce the stored curve".
  Calibrate the curve again from its quotes.

### Core calculations and persisted results

- **Breaking.** ICMA accruals that cross a nominal coupon boundary require
  the contractual nominal dates. Rebuild affected saved records from the
  original schedule using `CashFlowAccrual::from_nominal_dates`, then save
  them again. The core day-count calculation accepts regular IMM reference periods.
- **Breaking.** Scalar Hazard01 attribution requires a common parallel
  intensity move. Supply complete bucket sensitivities for a twist. Conditioned
  curves use their original ending parameters, and Bus/252 comparisons require
  matching calendars.
- Canonical JSON hashes are stable when a downstream crate enables
  `serde_json/preserve_order`. Recompute any hashes produced from unsorted
  object keys with that feature enabled, using the original artifacts.
- Nullable floating-point table columns preserve present nonfinite values in
  JSON with the same sentinel strings as nonnullable columns. Previously
  stored nulls continue to represent missing values.
- Volatility clocks validate their reference date at construction and on
  restore. Bus/252 checks calendar coverage even for a zero-length interval.
  Converting a borrowed day-count context to its stored form now applies the
  same validation as constructing it directly.
- Restoring a term-structure diff rejects an empty measurement vector.
- Ordinary least squares preserves small differences between observations at
  large absolute levels. Poisson quantiles use the survival probability to
  distinguish adjacent counts in the upper tail.
- Money addition and subtraction accept exact decimal results whose
  coefficients fit after removing trailing zeros.
- CMS options, CMS swaps and CMS spread options read their reference swap
  rate from a swap that accrues on business-day-adjusted schedule dates, as
  a standard ISDA swap and QuantLib's `SwapIndex` do. Forward CMS rates move
  by up to about 0.01bp; reprice affected positions.
- American exercise in the 1D PDE solver is second order in time: each
  implicit step enforces the exercise constraint with a penalty and steps by
  BDF2 on time levels concentrated near expiry. A one-year ATM equity put on
  the default grid moves from 4.7e-3 to 2.8e-4 per unit of the converged
  value; reprice American equity options priced with `pde_crank_nicolson_1d`.

### Component registry: its own site and a pre-beta preview

- The registry's guide pages and gallery are their own application in
  `finstack-quant-ui/site`. `docs-site` is the analyst reader only: it installs
  no registry component, and `mise run docs-site-install` no longer builds
  WASM or installs the registry.
- The nightly build deploys the registry as a pre-beta preview at
  <https://jeickmeier.github.io/finstack-quant/>. With the `@finstack`
  namespace set to `https://jeickmeier.github.io/finstack-quant/r/{name}.json`,
  `npx shadcn@4.23.0 add @finstack/<item>` installs any item.
  `finstack-quant-wasm` is not on npm yet: a native-backed item depends on a
  tarball of that night's build, served by the same site. Each deploy replaces
  the tarball, so an application that installed earlier adds its items again
  to move to the current build.
- `mise run ui-release-check -- <tarball>` builds the registry site as it
  deploys and installs the pricing workbench from it into a fresh application,
  with the packed npm tarball as its only source of the WASM package.
- Rust, Python and WASM tests no longer read files under `finstack-quant-ui/`,
  and `scripts/check_ui_boundary.py` keeps it so. The shared pricing inputs
  are `finstack-quant/valuations/tests/instruments/pricing-cases.json` and
  `pricing-market.json`.

### Structured credit and CDS tranche validation

- Structured-credit tranche builders, JSON loading, and structure assembly
  require a positive original balance and either both attachment bounds or
  neither. CDS tranche parameter constructors and presets now return
  `Result` in Rust and reject invalid inputs in both hosts.
- **Breaking.** Set fixed and floating tranche rates through
  `TrancheBuilder.coupon` with a tagged `RateSpec`. Read tranche cashflows
  from `run_simulation().tranches` in Python or `runSimulation().tranches`
  in WASM. Request CDS and CDS index metrics through `price_instrument`
  or `priceInstrument`.
- **Breaking.** Set the original tranche balance with `TrancheBuilder.balance`
  in Python and WASM. Read revolving-credit schedules through
  `raw_cashflow_schedule` in Python or `rawCashflowSchedule` in WASM. In Rust,
  request all physical paths with `PricingOptions::with_capture` and
  `PathRequest::all()`. Read equity-tranche returns from
  `StructuredCredit::equity_metrics`.

### Scenarios: one template discovery API

- **Breaking.** Discover templates and their ordered components through
  `list_builtin_template_metadata()` in Python and
  `listBuiltinTemplateMetadata()` in WASM. Each entry exposes `id` and
  `components` directly. This replaces the standalone template-ID and
  component-ID lists.
- **Breaking.** Python scenario construction checks structural rules and
  `ScenarioSpec.validate()` has been removed. Use `validate_scenario_spec_json`
  for a diagnostic report with errors, instrument requirements, and
  operation count. The empty `warnings` field has been removed from the
  report. Read a Python compounding label through `Compounding.value`.

### Python: dict parameters are typed from the Rust schemas

The Python package now ships generated wire types (`finstack_quant/_wire/`,
stubs only), one module per crate, built from the same JSON schemas as the
TypeScript types. A parameter that takes the serde form of a Rust type is
annotated with the type of the same name, so an editor completes its keys and
a type checker reports a misspelt key, a missing required key or a label
outside the vocabulary. Nothing changes at runtime, with one exception: the
same dicts are accepted and the same errors are raised everywhere but in the
two `credit_model` setters, which now refuse an unknown key (see the schemas
entry below).

Typed: the shortcut constructors (`InterestRateSwap.from_conventions`,
`FxForward.from_trade_date`, `FxOption.european`, `CdsIndex.from_preset`,
`Bond.floating`, `Bond.floating_with_convention`),
`instrument_pricing_overrides` and `scenario_pricing_overrides` on every
instrument builder, 97 builder setters that take a nested spec
(`BondBuilder.cashflow_spec`, `BondBuilder.settlement_convention`,
`FxOptionBuilder.delivery`, `XccySwapBuilder.leg1`, `CsaSpecBuilder.vm_params`,
the `underlying` of the five commodity builders, `credit_model` of the
structured-credit and facility builders and so on), and 63
parameters of module functions and constructors (`calculate_var(config=)`,
`simulate_paths(spec)`, `option_calculation(request)`, `tranche_oas(config=)`,
`attribute_portfolio_pnl(config=)`, `CoverageRules(ccc_bucket=)`,
`GoalSeekSpec(driver=, target=, search=)` and so on). Twelve parameters keep
an unnamed dict; each is listed with its reason in
`scripts/check_python_input_forms.py`, which now fails
`mise run python-lint` on a new one.

Twelve parameters of module functions that were `Any` now name what they
take: the three `as_of` dates of `evaluate_dcf`,
`evaluate_scenario_set` and `calibrate_bermudan_lmm_base_vol`
(`datetime.date | str`), and the typed object or its dict for `run_checks`,
`run_three_statement_checks`, `run_credit_underwriting_checks`,
`render_check_report_text`, `compute_multiple`,
`score_relative_value` and `dcf_sensitivity(terminal_value=)`.

Four annotations were wrong and are corrected: `accrual_fractions` on
`CmsSwapBuilder` and `CmsOptionBuilder` is a list of numbers,
`LookbackOptionBuilder.strike` is a number or `None`, and
`QuantoOptionBuilder.correlation` is a number. `evaluate_dcf` and
`dcf_sensitivity` now also show the `DcfInputs` and `DcfOptions` objects they
have always taken beside the dict.

A key may hold its wire value or the host object the bindings accept for it
(a `Money`, a `Tenor`, a `DayCount`, a `datetime.date`, a `Decimal`), and the
types say so. A pair such as a dated amount may be a tuple or a list, so the
output of `to_dict()` passes as it is. `Bond.floating` and
`Bond.floating_with_convention` take `FloatingBondParams`, whose `spread_bp`
is expressed in basis points as a decimal string or Python `Decimal`.

Label parameters show their labels. Sixty-three parameters that were plain
`str` and take a closed vocabulary are now `Literal[...]`: curve `interp` and
`extrapolation`, volatility `quote_type`, `frequency` of `Performance`,
`RollupSpec` and the Hull-White calibration, `business_day_convention` of the
leg specs, `option_type`, check `severity`, and others. The lists are the ones
the runtime accepts, and a test (`tests/test_literal_vocabularies.py`) feeds
every listed label of all 141 `Literal` parameters to the runtime and compares
the list with what the runtime's own refusal offers. One spelling per label:
`"ACT/365F"`-style market spellings stay refused. Two parsers also take the
upper-cased label (`RebalanceRule.calendar(business_day_convention=)` and
`CdsTrancheBuilder.date_regime`); the annotation lists the lower-case spelling
only. Left as `str`: compounding (it has the open form `periodic(n)`), pricing
`model` keys, credit ratings and instrument type names.

**What a type checker now reports that it did not before.** These parameters
were `dict[str, Any]`, which accepts any dict. A `TypedDict` parameter accepts
a dict literal written at the call, or a variable annotated with the type; a
dict built in an un-annotated variable is inferred as `dict[str, ...]` and is
flagged at the call, although it runs. The same holds for a dict read from a
getter: getters return `dict[str, Any]` or `dict[str, object]`, so
`builder.credit_model(deal.credit_model)` is flagged, although it runs.
Parameters annotated `Mapping[str, Any]`
now say `dict`, which is what the bindings take. The wire modules are private
and have no runtime module: to annotate a variable with one of their types,
import it under `typing.TYPE_CHECKING`.

### Schemas: `FinstackConfig`, `BondSettlementConvention`, `CommodityUnderlyingParams`, `CreditModelConfig`

Four types that had no schema definition of their own now have one, so both
hosts can name them. `FinstackConfig` is new in core
(`schemas/config/1/finstack_config.schema.json`, with `RoundingPolicy` and
`ConfigExtensions`, whose keys carry the `{crate}.{domain}.v{N}` pattern). The
other three are flattened into their instrument, which is why the instrument
schema never named them; they are now published beside the `*Params` types
(`schemas/common/1/bond_settlement_convention.schema.json`,
`schemas/common/1/commodity_underlying_params.schema.json`,
`schemas/common/1/credit_model_config.schema.json`). No wire form changes: the
same keys are read and written.

In Python, `attribute_portfolio_pnl(config=)` is annotated
`FinstackConfig | None`, where the wire type covers both forms the binding has
always taken, the `FinstackConfig` object and its dict;
`BondBuilder.settlement_convention` and the five commodity `underlying`
setters take the generated types. In TypeScript,
`attributePortfolioPnl(config)` is `generated.core.FinstackConfig | JsonInput`.

**Behavior change: `credit_model` refuses an unknown key.** `CreditModelConfig`
now denies unknown fields. Nothing changes where it is read as part of a
`StructuredCredit` or `AssetBackedFacility` document: both instruments already
refused an unknown key. Read on its own, which is what the `credit_model`
setter of `StructuredCreditBuilder` and `AssetBackedFacilityBuilder` does
(`creditModel` in WASM), a misspelt key such as `prepayment_spce` was dropped
without notice and the default took its place; it now raises `ValueError` in
Python and an error of kind `validation` in WASM. Every key stays optional and
`{}` is still the default model. In Python both setters take the generated
`CreditModelConfig`; in TypeScript the `CreditModelConfig` alias is the
generated type, where it was a hand-written `Pick` of `StructuredCredit`.

### Python and WASM: six convention constructors

Six Rust constructors that build an instrument from market conventions are now
bound in both hosts, so these trades no longer need the full builder:

- `FxSwap.from_trade_date(params)` (`FxSwap.fromTradeDate`): near date from the
  trade date and the spot lag on the joint calendar, far date from the tenor.
- `Ndf.from_trade_date(params)` (`Ndf.fromTradeDate`): spot, maturity and the
  fixing date from the trade date, the tenor and the fixing offset.
- `CmsSwap.from_schedule(params)` (`CmsSwap.fromSchedule`): fixing and payment
  dates of both legs from start, maturity and CMS frequency.
- `Repo.overnight(...)`, `Repo.term(...)`, `Repo.open(...)`: the cash
  currency's market defaults for haircut, tri-party flag, day count,
  business-day convention and calendar.

The three `params` objects are typed (`FxSwapTradeDateParams`,
`NdfTradeDateParams`, `CmsSwapScheduleParams`), in Python from the generated
wire types and in TypeScript from the generated contract types.

### Python: every class prints as itself

164 public classes printed as `<finstack_quant... object at 0x...>`: most
typed instruments (`FxSwap`, `Repo`, `Deposit`, ...), the calibration step
parameters, and many spec, config and result classes. They now print
`Name(id=..., field=value, ...)` from their serde form: the `id` first when
there is one, then the first few fields, with lists and nested objects
summarised (`[<3 items>]`, `{<4 fields>}`). Classes that already had a repr are
unchanged. Four classes keep the default repr and are listed with the reason in
`tests/test_repr.py`, which fails when a new public class has none.

### Statements: one LBO evaluator, `evaluate_lbo`, on the dated contract

`evaluate_lbo` (WASM `evaluateLbo`) now takes an `LboRequest` and returns an
`LboResult` that follow the accepted contract
STATEMENTS-ANALYTICS-VALUATION-03: explicit entry and exit dates, a funding
reconciliation with the required sponsor cash and any funding gap, an exit
bridge with a signed residual and sponsor proceeds floored at zero, and a
sized and a funded MOIC. The 0.11 evaluator of the same name is removed from
Rust, Python and WASM, with `LboConfig`, `LboTranche`, the old `LboResult`
and the `lbo_config` schema. `LboCheckMappings` is now `LboCheckPolicies`.

`evaluate_lbo`, `LboResult` and the schema id `lbo_result` keep their 0.11
names with a different shape. An old call fails; it is never valued. Python
raises `TypeError` for a config dict and `ValueError` for an old document
given to `LboRequest` or `LboResult.from_json`, WASM throws a validation
error, and Rust does not compile. There is no conversion from an `LboConfig`:
the request needs dates and funding terms the old config never carried.

Request fields, 0.11 `LboConfig` → `LboRequest`:

- `entry_multiple`, `entry_metric_node`, `entry_period` → `entry: {multiple, node, period, basis}`
- `exit_multiple`, `exit_metric_node`, `exit_period` → `exit: {multiple, node, period, basis}`
- `transaction_fees` (number) → `funding.transaction_fees` (money)
- `sources: [{name, amount}]` → `funding.debt: [{name, cash_proceeds, opening_face}]`
- `exit_net_debt_node` is removed: the exit reads the standard items `total_debt` and `cash`, and net debt is debt less cash. `exit_claims_node` is optional
- `check_mappings` → `checks: {suite: {kind: "lbo", policies}, required}`

Inputs the old config did not have, which a caller must now supply:

- `cut: {as_of, observed_through, currency}` and `exit_valuation_date`
- `funding.date` (equal to `cut.as_of`), `funding.acquisition` and `funding.closing_credits`. `{"kind": "cash_free_debt_free"}` with zero credits gives the old uses, enterprise value plus fees
- `basis` on each earnings read. `as_observed` reads the one period, as the old evaluator did
- optionally `funding.sponsor_commitment`. Without it the result sizes the deal and reports no funded return
- a model with a source snapshot, an actual entry period that closed on or before the entry date, a projected exit period that ends on the exit date, and an availability date on or before the entry date for every observed value

Result fields, 0.11 `LboResult` → `LboResult`:

- `entry_enterprise_value` → `entry_enterprise_value`
- `entry_metric`, `exit_metric` (numbers) → `entry_earnings`, `exit_earnings` (money)
- `uses_total` → `funding.cash_uses`
- `debt_total` → `funding.debt_cash_proceeds`; the face is `funding.opening_debt_face`
- `equity_check` → `funding.required_sponsor_cash`
- `sources_total`, `sources_uses_balanced` → `funding.committed_cash_sources` and `funding.funding_gap`, present when a sponsor commitment is given
- `exit_enterprise_value` → `exit.enterprise_value`
- `exit_net_debt` → `exit.net_debt`; other claims are `exit.other_claims`
- `exit_equity_proceeds` → `exit.common_equity_residual` (signed) and `exit.sponsor_proceeds` (floored at zero)
- `moic` → `exit.sized_moic` (proceeds over required sponsor cash) and `exit.funded_moic` (proceeds over the sponsor commitment, only when the funding gap is exactly zero)
- `checks` → `checks`
- new: `run`, `entry_date`, `exit_valuation_date`

The request can run the LBO model check suite. `checks.suite` is a tagged
choice: `{"kind": "spec", "spec": {<CheckSuiteSpec>}}` for an explicit suite,
or `{"kind": "lbo", "policies": {"three_statement": .., "credit": ..}}` for
the three-statement and credit checks that the 0.11 `check_mappings` ran.
`required` gates either: a required suite that does not pass is an error. On
a model that holds every standard item the checks read, the check report is
the one the 0.11 evaluator gave; a model that lacks one lists that check as
unevaluated or incomplete, where 0.11 named the node through
`check_mappings`. `LboCheckSuite` is the new Rust type.

Python `LboRequest` and `LboResult` have `to_json()`, `from_json(text)` and
pickle support, and `to_json()` writes the object WASM `evaluateLbo` returns.
The evaluator has Python and WASM tests and a shared cross-host golden built
on the record's worked example.

For code written against `master` after 2026-11-19, where this evaluator had
longer names:

- `evaluate_dated_lbo` → `evaluate_lbo`; WASM `evaluateDatedLbo` → `evaluateLbo`
- `DatedLboRequest` → `LboRequest`; `DatedLboResult` → `LboResult`
- schemas `dated_lbo_request` / `dated_lbo_result` → `lbo_request` / `lbo_result`
- `"checks": {"suite": {<CheckSuiteSpec>}, "required": ..}` → `"checks": {"suite": {"kind": "spec", "spec": {<CheckSuiteSpec>}}, "required": ..}`
- Python `DatedLboResult` had no `to_json()` or `from_json`; `LboResult` has both
- Rust: the file `valuation/lbo_funding.rs` is now `valuation/lbo.rs`. The `analysis::*` paths change only by the three renames above

### UI: the LBO report runs the new `evaluateLbo`

`LboReport`, `useEvaluateLbo` and the statements workbench's LBO panel now
edit an `LboRequest` and show the new `LboResult`: the funding
reconciliation, the exit bridge with its signed residual and floored sponsor
proceeds, the sized and funded MOIC, and the statement run. The hook, the
component and their registry ids keep their names. Changed for a host:

- `EvaluateLboRequest.configJson` → `requestJson` (an `LboRequest`)
- `LboReport` prop `defaultConfig` → `defaultRequest`
- the contract `lbo_config` → `lbo_request`; `lbo_result` keeps its id with the new shape
- the panel needs a model with a source snapshot and an actual entry period whose observations are available by the entry date; Rust's refusal is shown otherwise

The analyst fixture's deal now enters at 2025Q1 and nets exit debt against
cash: a 1.131x funded MOIC, where the old fixture showed 1.080x for a
2024Q1 entry with gross debt.

### Portfolio: one `scenario_pnl`, taking a list of scenarios

`scenario_pnl` now takes a list of one or more scenarios and returns one
`ScenarioPnlBatchItem` per scenario, in order, valuing the unstressed
portfolio once. The single-scenario function is removed and the name
`scenario_pnl_batch` (WASM `scenarioPnlBatch`) is gone, in Rust, Python and
WASM. The item type and its schema are unchanged, and so are the numbers. An
empty list still returns an empty list. Old → new:

- Rust `scenario_pnl(&portfolio, &scenario, &market, &config)?` → `scenario_pnl(&portfolio, std::slice::from_ref(&scenario), &market, &config)?.remove(0)`
- Rust `scenario_pnl_batch(&portfolio, &scenarios, &market, &config)` → `scenario_pnl(&portfolio, &scenarios, &market, &config)`
- Python `scenario_pnl(portfolio, scenario, market)` → `scenario_pnl(portfolio, [scenario], market)[0]`; a bare `ScenarioSpec` raises `TypeError`
- Python `scenario_pnl_batch(portfolio, scenarios, market)` → `scenario_pnl(portfolio, scenarios, market)`
- WASM `portfolio.scenarioPnl(portfolio, scenario, market)` → `portfolio.scenarioPnl(portfolio, [scenario], market)[0]`; a bare scenario throws a validation error
- WASM `portfolio.scenarioPnlBatch(portfolio, scenarios, market)` → `portfolio.scenarioPnl(portfolio, scenarios, market)`
- UI: the hook `useScenarioPnlBatch` is `useScenarioPnl`, and its registry id is `use-scenario-pnl`

### Margin: the SA-CCR and FRTB free functions are removed

`saccr_ead` and `frtb_sba_charge` (WASM `saccrEad`, `frtbSbaCharge`) are
removed in Rust, Python and WASM. Each only built an engine and called it.
The engines are unchanged and give the same numbers. Old → new:

- Rust `saccr_ead(&trades, &config, None)` → `SaCcrEngine::default().calculate_ead(&trades, &config)`; with an alpha, `SaCcrEngine::with_alpha(alpha)?.calculate_ead(..)`
- Rust `frtb_sba_charge(&sens, None)` → `FrtbSbaEngine::default().calculate(&sens)`; one scenario, `FrtbSbaEngine::with_selection(Some(vec![scenario]), None)?.calculate(&sens)`
- Python `saccr_ead(trades, config, alpha)` → `SaCcrEngine(alpha).calculate_ead(trades, config)`
- Python `frtb_sba_charge(sens, "high")` → `FrtbSbaEngine(scenarios=["high"]).calculate(sens)`
- WASM `margin.saccrEad(trades, config, alpha)` → `new margin.SaCcrEngine(alpha).calculateEad(trades, config)`
- WASM `margin.frtbSbaCharge(sens, "high")` → `new margin.FrtbSbaEngine(["high"]).calculate(sens)`

### Python: `Portfolio.from_json(text)` and `Portfolio.from_spec(dict)`

`Portfolio` now has the same two loader pairs as the rest of the package:
`to_json()` / `from_json(text)` and `to_spec()` / `from_spec(dict)`.
`from_spec` used to take JSON text; it now takes the spec dict, as Rust
`Portfolio::from_spec` takes the spec object, and a `str` there raises
`TypeError` naming `from_json`. A bad spec raises the same exception type on
both routes. Pickling rebuilds through `from_json`. Old → new:

- `Portfolio.from_spec(json.dumps(spec))` → `Portfolio.from_spec(spec)`
- `Portfolio.from_spec(text)` → `Portfolio.from_json(text)`
- `Portfolio.from_spec(portfolio.to_json())` → `Portfolio.from_json(portfolio.to_json())`, or `Portfolio.from_spec(portfolio.to_spec())`

### Python: a scenario result's instruments are envelope dicts

`ApplicationResult.instruments` returns a list of instrument-envelope dicts
instead of JSON strings. `apply_scenario(instruments=)` and `price_instrument`
take them directly, so one scenario's output feeds the next call. Old → new:
`[json.loads(text) for text in result.instruments]` → `result.instruments`.
`to_json()`, `from_json()` and pickling are unchanged.

### Python: a typed form replaces its JSON-text twin

Where a Python function or member returned JSON text beside a typed form of
the same computation, the text form is removed. A holder of JSON text loads
it first; text of a result comes from `to_json()`. WASM and Rust keep their
JSON entry points. Results are unchanged. Old → new:

- `cashflows.build_cashflow_schedule_json(spec_json, market_json, as_of)` → `build_cashflow_schedule(json.loads(spec_json), MarketContext.from_json(market_json), as_of).to_json()`
- `cashflows.dated_flows_json(schedule_json)` → `dated_flows(CashFlowSchedule.from_json(schedule_json))`, a list of `(date, Money)`
- `features.transform_panel_json(spec_json)` → `transform_panel(PanelTransformSpec.from_json(spec_json)).to_json()`
- `covenants.evaluate_engine(engine_json, metrics, as_of)` → `CovenantEngine.from_json(engine_json).evaluate(metrics, as_of)`
- `core.dates.create_date(year, month, day)` → `datetime.date(year, month, day)`
- `CalibrationResultEnvelope.market_json` → `result.market.to_json()`
- `PortfolioCashflows.events_json()` / `by_date_json()` / `issues_json()` → the `events`, `by_date` and `issues` properties, which hold what `to_json()` writes under those keys
- `CorkscrewReport.data_json()` and `ScorecardReport.data_json()` → the `data` property
- `ScorecardMetric.thresholds_json()` → the `thresholds` property (each band is a `(lower, upper)` tuple)
- `CompositeHistoryResult.row_json(index)` → `row(index)`
- `PortfolioAttribution.by_position_json()` → the `by_position` property, a `dict` of `PnlAttribution`; `json.loads(result.to_json())["by_position"]` gives the same nested JSON

### Python: a string argument is a value, not a JSON document

In Python a `str` argument is a value (a label, a code, a date, an id). It is
no longer read as a JSON document. A parameter that took a typed object or the
same object as JSON text takes the typed object, and a `str` there raises
`TypeError: 'str' object is not an instance of '<Class>'`. An instrument
argument takes the typed instrument or its envelope dict. A parameter with no
typed class takes its dict. JSON text enters through a named loader:
`T.from_json(text)` or `json.loads(text)`.
`scripts/check_python_input_forms.py` (in `mise run python-lint`) and
`tests/test_json_text_inputs.py` enforce it. WASM is unchanged. Results are
unchanged. Old → new:

- Scenarios: `apply_scenario(scenario_json, ...)`, `compute_horizon_return(..., scenario_json)` and the portfolio functions `apply_scenario_and_revalue` and `attribute_scenario_pnl` → pass `ScenarioSpec.from_json(scenario_json)`
- `scenario_pnl(portfolio, "[...]", market)` or a list holding JSON strings → a list of `ScenarioSpec` objects
- `config=config_json` on `apply_scenario` and `compute_horizon_return` → `config=FinstackConfig.from_json(config_json)`; a wrong type there is now `TypeError`, not `ValueError`
- `OperationSpec.hierarchy_*(target_json, ...)` → `HierarchyTarget.from_json(target_json)`
- Markets: every `market` argument (pricing, cashflows, attribution, portfolio valuation, risk, margin, scenarios, calibration, statement analytics; 68 parameters) → pass a `MarketContext`; for JSON text, `MarketContext.from_json(market_json)`. Passing `market.to_json()` back in no longer works: pass `market`
- `replay_portfolio` snapshots given as `(date, market)` pairs take a `MarketContext` in each pair
- Statements: every `model` argument → a `FinancialModelSpec` (`FinancialModelSpec.from_json(text)`); every statement `results`, `base` and `comparison` argument → a `StatementResult` (`StatementResult.from_json(text)`)
- `Evaluator.evaluate_monte_carlo(config=)`, `StatementResult.rollup(spec=)`, `run_sensitivity(config=)`, `generate_tornado_entries(result=)`, `run_variance(config=)` and the `scenario_set` argument of the scenario-set functions → the typed `MonteCarloConfig`, `RollupSpec`, `SensitivityConfig`, `SensitivityResult`, `VarianceConfig` and `ScenarioSet`, each with its own `from_json`
- Portfolios: every `portfolio` argument (`value_portfolio`, `aggregate_full_cashflows`, `attribute_portfolio_pnl`, the scenario P&L functions, `portfolio_margin`, `primitive_exposures`, the sensitivity functions, `replay_portfolio`, the `FactorModel` methods, `PortfolioOptimizationSpec`) → a `Portfolio`; for JSON text, `Portfolio.from_json(spec_json)`. `aggregate_metrics(valuation)` → a `PortfolioValuation` (`PortfolioValuation.from_json(text)`)
- Instruments: every instrument argument (`price_instrument`, `instrument_cashflows`, `compute_horizon_return`, `apply_scenario(instruments=)`, the attribution functions, `Position`, composite legs, `calculate_var`, `calculate_simm`, `ModelBuilder.add_debt`, the tranche analytics) → a typed instrument or an envelope `dict`. Envelope text is refused with `TypeError: expected a typed instrument instance or a canonical instrument envelope dict`: drop the `json.dumps(...)` around an envelope, pass `inst` in place of `inst.to_json()`, or `json.loads(text)` for stored text
- Portfolio records: the Brinson, grid-attribution, excess-return, factor-Brinson, performance (`twrr_modified_dietz`, `twrr_linked`, `mwr_xirr`), `allocate_weights`, sensitivity (`factors`, `bump_config`) and `replay_portfolio` (`snapshots`, `config`) inputs take lists, dicts, DataFrames or their typed classes. JSON text is refused with `TypeError: <name> must be a list, a dict or a DataFrame, not a string`: drop the `json.dumps(...)`, or `json.loads(text)` for stored text
- A `dict` passed where a list is expected is refused instead of being read as an empty list: `twrr_linked({})` and every other float-vector input raise `TypeError`, as does a dict passed as `replay_portfolio` snapshots
- Parameters with no typed class (336 instrument-builder setters, the pricing-override setters, `ForecastSpec(params=)`, `ScorecardMetric(thresholds=)`, `metric_pricing_overrides`, `transform_panel(spec=)`, `attribute_return_contribution(spec=)`, the comps `subject`, `peer_set` and `dimensions` arguments, the check-suite mappings and specs, and 115 other parameters) → pass the dict; for JSON text, `json.loads(text)`. A string there is a value: where the target is an enum it is still the label (`amortization("bullet")`), and where the target is a structure it raises `ValueError: invalid <name>: invalid type: string ...`
- `calibrate(envelope_json)`, `dry_run` and `validate_calibration` → `CalibrationEnvelope.from_json(envelope_json)` or the envelope dict; a string raises `TypeError`
- `FactorModel.from_config(config_json)` → `FactorModel.from_config(FactorModelConfig.from_json(config_json))`
- A JSON array string or a dict where a list of rows is expected (`with_assets`, `hedge_swaps`, CDS index `constituents`, `relative_value_report(universe=)`) is refused: pass the list
- Covenant `metrics` take a `dict[str, float]` or a pandas Series (`CovenantEngine.evaluate`, `evaluate_and_track`); JSON text raises `TypeError`

`validate_scenario_spec_json` still takes JSON text, because it reports on a spec
that `ScenarioSpec.from_json` would reject. To net a stored portfolio cashflow
ladder, load the complete report with `PortfolioCashflows.from_json`, then call
its `net_in_currency_by_date` method.
The instrument validators (`validate_instrument_json` and its siblings)
still take the envelope as a dict or as text; the envelope document is their
subject.

### Valuations: a builder names every missing required field

`build()` on an instrument builder reports all unset required fields in one
validation error, in Rust, Python and WASM. The first in declaration order
keeps the existing text and the others are appended:
`BondBuilder: missing required field 'notional' (also missing: 'issue_date', 'maturity')`.
One missing field gives the same message as before.

### Valuations: `price_instrument` is the one pricing verb

A typed instrument is priced by `price_instrument`, which already took a typed
object, an envelope dict or JSON text. Its per-instrument duplicates are
removed. Results are unchanged. Old → new:

- Python `inst.price(market, as_of, model, metrics, extras)` on the 77 typed instrument classes → `price_instrument(inst, market, as_of, model, metrics, extras)`
- Python `inst.metric(market, as_of, metric_id, model, extras)` → `price_instrument(inst, market, as_of, model, metrics=[metric_id], extras=extras)[metric_id]`
- Python `delta`, `gamma`, `vega`, `theta`, `rho` and `foreign_rho` on `FxBarrierOption`, `FxDigitalOption`, `FxTouchOption` and `QuantoOption`, and `vanna` and `volga` on `FxBarrierOption` and `QuantoOption` → the same metric id through `price_instrument`, or the `standard_option_greeks(instrument, market, as_of, ...)` bundle. In WASM the bundle is `standardOptionGreeks(instrumentJson, marketJson, asOf, ...)`.
- WASM `inst.metric(marketJson, asOf, metricId, model?, extras?)` and the camelCase Greek methods on the same four classes → `inst.price(marketJson, asOf, model, [metricId], extras).measures[metricId]`
- Rust `pricer::metric_value(...)` → `pricer::price_instrument(...)` and `ValuationResult::get_metric`

WASM keeps the typed `price`: `priceInstrument` takes JSON only, so `price` is
the handle form of that call and avoids serializing and re-parsing the
instrument. The removed methods also carried the error
`metric ... was not returned`. Pricing already rejects a requested metric the
instrument cannot produce, so no request on these classes reached it.

### DCF: dated receipts and terminal horizon

DCF instruments carry signed cash flows in their own currency, an authored
receipt-date or midpoint timing election, a separately discounted terminal
date, and a normalized annual cash-flow amount for growth terminals.
Statement reports distinguish net debt, other claims, and valuation discounts.

### Statements: covenant templates and metric-unit headroom

Build a covenant engine directly from a standard package. Evaluate and
forecast statement covenants using explicit metric-to-node aliases. Reports
and forecasts carry the signed distance to the threshold in metric units
alongside normalized headroom.

### Margin: dated posted-IM funding

Initial-margin projections include the opening date and amount, reporting
currency, and netting evidence. MVA merges the IM and funding spread dates,
samples each curve on its own clock, and reports the contribution of each
interval. Bilateral DVA uses the supplied collateral-aware ENE.

### Portfolio: dated Monte Carlo exposure

The portfolio and standalone instrument exposure APIs reprice admitted
positions in their contractual direction on each dated Philox path.
The result records the reporting currency and hashes the netting scope into its source
identity. An elected cash variation-margin agreement reduces exposure
as calls settle and collateral interest accrues.

### Margin: dated exposure grids for CVA, DVA and FVA

Exposure profiles carry an opening date, calendar observation dates, the
reporting currency, and completeness provenance. Credit and funding legs
sample each curve on its own date axis and normalize factors at the
valuation cut. Effective EPE uses the right-endpoint running maximum.

### Portfolio: ordinary FRTB delta grids

`portfolio_frtb_sensitivities` / `portfolioFrtbSensitivities` combine the
qualified GIRR and single-name CDS CSR quote grids. Each result preserves
its exact repricing evidence and identifies positions outside those grids.

### Portfolio: exact ordinary CDS spread delta

`csr_quote_delta` / `csrQuoteDelta` rebuild the original single-name CDS
calibration for each ordinary non-securitisation CSR vertex. The source
carries dated issuer, seniority, currency and bucket evidence with exact
executed quote bindings. The signed reprices report native P&L per basis
point and reporting-currency P&L per percentage point.

### Python: data-class constructors are keyword-only and read by Rust

A data-class constructor that builds one Rust serde struct now takes its
fields as keyword-only arguments, and the Rust binding reads them as one
mapping into the struct: the Rust struct supplies every default and its
`deny_unknown_fields` rejects an unknown keyword. A missing or unknown field
raises `ValueError` naming the missing or unknown field, a
positional argument `TypeError`. Each field takes its serde wire form or a
typed object the params hook writes as exactly that form; host conveniences
are gone: an exact-decimal field (`spread_bp`, `rate`, `coupon_bp`, `bp`,
`gearing`, the bp floors and caps) takes a `decimal.Decimal` or its string
(`"0.045"`), not a `float`, `Rate` or `Bps`; a tenor field takes a `Tenor`,
not `"3M"`; a date a `datetime.date` or an ISO string, not a
`datetime.datetime` or `pd.Timestamp`; a `PoolAsset` sub-spec its typed class
or dict, not JSON text. The params hook now also encodes `decimal.Decimal`
and the schedule enums (`BusinessDayConvention`, `StubKind`, `RollRule`,
`FloatingLegCompounding`, `OvernightIndexConstraintApplication`,
`FeeAccrualBasis`) as their wire forms. Rust supplies 0.0 for an omitted
`CdsTrancheParams.realized_loss`. `RecoveryClaim` gains
`deny_unknown_fields`; new `CdsTrancheParams::validate`. The statements
classes follow the same rule: Rust `StagingConfig` and `QualitativeFlags`
default every omitted field (`StagingConfig::default()`, all flags off) and
`Exposure` defaults `segments` and `qualitative_flags`; `QualitativeFlags`
gains `deny_unknown_fields`. The params hook also encodes `NodeType`, `Stage`
and `LeaseGrowthConvention` as their wire labels, and a non-finite float in any
params mapping raises `ValueError` "non-finite float" (JSON carries only finite
floats) instead of a serde parse error.

### Cashflows: `FloatingRateSpec`, `ScheduleParams` and `FeeSpec.periodic_bp` are keyword-only

- Python `FloatingRateSpec("USD-SOFR-3M", Decimal("200"), "3M", ...)` → `FloatingRateSpec(forward_curve_id="USD-SOFR-3M", spread_bp=Decimal("200"), reset_frequency=Tenor.parse("3M"), ...)`
- Python `ScheduleParams("3M", DayCount.ACT_360, "weekends_only", ...)` → `ScheduleParams(frequency=Tenor.parse("3M"), day_count=DayCount.ACT_360, calendar_id="weekends_only", ...)`
- Python `FeeSpec.periodic_bp(FeeBase.DRAWN, 25, "3M", DayCount.ACT_360, "weekends_only", ...)` → `FeeSpec.periodic_bp(base=FeeBase.DRAWN, bp="25", frequency=Tenor.parse("3M"), day_count=DayCount.ACT_360, calendar_id="weekends_only", ...)` (the fields of the `periodic_bp` variant of the `FeeSpec` wire form)

### Margin: `SaCcrTrade` is keyword-only

- Python `SaCcrTrade("t1", "interest_rate", 1e6, "2025-01-01", "2030-01-01", "USD-SOFR", "rates", 1.0, 1.0, 0.0, False)` → `SaCcrTrade(trade_id="t1", asset_class="interest_rate", notional=1e6, start_date="2025-01-01", end_date="2030-01-01", underlier="USD-SOFR", hedging_set="rates", direction=1.0, supervisory_delta=1.0, mtm=0.0, is_option=False)`

### Models: `LiquidityProfile`, `RecoveryClaim` and the scoring inputs read their Rust struct

- Python `LiquidityProfile(instrument_id="ACME", bid=99.95, ask=100.05, avg_daily_volume=1e6, observation_days=20, spread_volatility=None)` derives the midpoint and distinguishes unavailable spread data from measured zero.
- Python `RecoveryClaim("SEN", "secured", 1, 100.0, 0.0, 0.0, 0.0)` → `RecoveryClaim(id="SEN", seniority="secured", priority=1, principal=100.0, accrued=0.0, penalties=0.0, collateral_haircut=0.0)`
- Python `AltmanZScoreInput`, `AltmanZPrimeInput`, `AltmanZDoublePrimeInput`, `OhlsonOScoreInput`, `ZmijewskiInput`: calls unchanged (already keyword-only); a missing ratio now raises `ValueError` instead of `TypeError`
- Python `MertonModel` accepts the chosen `AssetDynamics` through the optional `dynamics` argument.

### Statements: `NodeSpec` is keyword-only

- Python `NodeSpec("revenue", NodeType.value(), values=[("2025Q1", 1.0)], rollup="sum")` → `NodeSpec(node_id="revenue", node_type=NodeType.value(), values={"2025Q1": 1.0}, rollup="sum")`: `values` is the wire mapping (period id → float or `Money`), not a list of pairs or a `pd.Series`; the Rust fields `availability_dates`, `value_type` and `meta` are keywords too

### Statements analytics: the check policy, filter, ECL and real-estate data classes are keyword-only

- Python `ThreeStatementMapping` and `CreditMapping` are replaced by `ThreeStatementPolicy` and `CreditPolicy`, which are keyword-only and name no node: `ThreeStatementPolicy(opening_cash=..., opening_retained_earnings=..., config=...)`, `CreditPolicy(leverage_warn=..., coverage_min_warn=..., config=...)`
- Python `PeerFilter(...)`, `QualitativeFlags(...)`, `PropertyTemplateNodes(...)`: keyword calls unchanged; positional calls and unknown keywords are rejected; `PropertyTemplateNodes(rent_roll=None)` is rejected (omit it for the default)
- Python `StagingConfig(...)`: keyword calls unchanged, except `None` for a field other than `pd_delta_relative` (`StagingConfig(pd_delta_absolute=None)`) is rejected: omit the keyword for the Rust default
- `StagingConfig` JSON (Rust `from_json`, Python `from_json`, WASM `classifyStage`): an omitted field now takes `StagingConfig::default()`. For `pd_delta_relative` that changes the meaning of an omitted key from "relative SICR trigger disabled" to the documented default `2.0`; pass `"pd_delta_relative": null` to disable it
- Python `Exposure("loan", 1e6, 0.45, 0.06, 3.0, 0.02, 0.015, dpd=35)` → `Exposure(id="loan", ead=1e6, lgd=0.45, eir=0.06, remaining_maturity_years=3.0, current_pd=0.02, origination_pd=0.015, days_past_due=35)`: the maturity and days-past-due keywords are the Rust field names (`remaining_maturity` → `remaining_maturity_years`, `dpd` → `days_past_due`); the `remaining_maturity` / `dpd` properties and `to_dataframe` columns are renamed the same way, so every Python name is the Rust field name; `None` for `days_past_due`, `consecutive_performing_periods`, `qualitative_flags` or `segments` is rejected (omit it for the default)
- Python `LeaseSpec("lease_a", "2025Q1", 100.0, end="2025Q4")` → `LeaseSpec(node_id="lease_a", start="2025Q1", base_rent=100.0, end="2025Q4")`; `growth_convention` also takes its serde name (`"per_period"`)

### Valuations: leg specs, `CdsTrancheParams` and the structured-credit inputs are keyword-only

- Python `FixedLegSpec("USD-OIS", 0.04, Tenor.semi_annual(), DayCount.THIRTY_360, start, end)` → `FixedLegSpec(discount_curve_id="USD-OIS", rate="0.04", frequency=Tenor.semi_annual(), day_count=DayCount.THIRTY_360, start=start, end=end)`
- Python `FloatLegSpec("USD-OIS", "USD-SOFR-3M", 0.0, Tenor.quarterly(), DayCount.ACT_360, start, end)` → `FloatLegSpec(discount_curve_id="USD-OIS", forward_curve_id="USD-SOFR-3M", spread_bp="0", frequency=Tenor.quarterly(), day_count=DayCount.ACT_360, start=start, end=end)`
- Python `PremiumLegSpec(start, end, Tenor.quarterly(), DayCount.ACT_360, 100.0, "USD-OIS", roll_rule=RollRule.CDS_IMM)` → `PremiumLegSpec(start=start, end=end, frequency=Tenor.quarterly(), day_count=DayCount.ACT_360, coupon_bp="100", discount_curve_id="USD-OIS", roll_rule=RollRule.CDS_IMM)`
- Python `CdsTrancheParams("CDX.NA.IG", 42, 3.0, 7.0, notional, "2029-12-20", 100.0)` → `CdsTrancheParams(index_name="CDX.NA.IG", series=42, attach_pct=3.0, detach_pct=7.0, notional=notional, maturity="2029-12-20", coupon_bp=100.0)`
- Python `PoolAsset("L1", {"type": "first_lien_loan"}, balance, 0.08, maturity, day_count=...)` → `PoolAsset(id="L1", asset_type={"type": "first_lien_loan"}, balance=balance, rate=0.08, maturity=maturity, day_count=...)`
- Python `RepLine("LINE-1", balance, 0.07, maturity, 12, DayCount.ACT_360, asset_type=...)` → `RepLine(id="LINE-1", balance=balance, rate=0.07, maturity=maturity, seasoning_months=12, day_count=DayCount.ACT_360, asset_type=...)`
- Python `StandardDealParams("ABS-1", pool, tranches, closing, maturity, "USD-OIS")` → `StandardDealParams(id="ABS-1", pool=pool, tranches=tranches, closing_date=closing, maturity=maturity, discount_curve_id="USD-OIS")`
- Python `AssetPool.with_accounts(...)`: keyword calls unchanged; the keywords are now the new Rust `PoolAccounts` struct (`valuations` schema `pool_accounts`), applied by the new `AssetPool::with_accounts(PoolAccounts)`

### Valuations: every Money input takes a `Money`; `FxOptionBuilder.delta_convention` takes the convention

One route per value. In Python a money input is a `finstack_quant.core.money.Money`
and nothing else: the bare-float-plus-`currency=` route is removed, and a float
raises `TypeError` naming the expected type. `FxOptionBuilder.delta_convention`
takes the Rust `FxDeltaConvention` in its serde form (the shape the
`FxOption.delta_convention` getter returns and `FxOption.european` takes) in
both hosts, and runs the new Rust `FxDeltaConvention::validate` (non-blank
venue), which `FxDeltaConvention::new` and `FxOption::validate` now share.
WASM money setters already took `Money` handles. Old → new:

- Python `Bond.zero_coupon(id, 1e6, issue_date, maturity, discount_curve_id, currency="USD")` → `Bond.zero_coupon(id, Money(1e6, "USD"), issue_date, maturity, discount_curve_id)`
- Python `BondBuilder.notional(1e6, currency="USD")`, `TermLoanBuilder.notional_limit(..)`, `InterestRateSwapBuilder.notional(..)`, `SwaptionBuilder.notional(..)`, `CapFloorBuilder.notional(..)`, `RevolvingCreditBuilder.commitment(..)` / `.drawn(..)`, `AssetBackedFacilityBuilder.commitment(..)` / `.drawn(..)` → `.notional(Money(1e6, "USD"))` (and likewise for each)
- Python `CapFloorBuilder.premium(date, 10_000.0, currency="USD")` → `CapFloorBuilder.premium(date, Money(10_000.0, "USD"))`
- Python `AssetPool.with_reserve(5e6, reserve_target=6e6, currency="USD")` → `AssetPool.with_reserve(Money(5e6, "USD"), reserve_target=Money(6e6, "USD"))`
- Python `TermLoanBuilder.upfront_fee(Money(..))` / `.upfront_fee(20_000.0, currency="USD")` → `TermLoanBuilder.upfront_fee({"amount": Money(20_000.0, "USD")})` (the `UpfrontFee` serde form only, as in WASM `upfrontFee`)
- Python `FxOptionBuilder.delta_convention("forward", Currency("USD"), "generic_interbank")` → `FxOptionBuilder.delta_convention({"kind": "forward", "premium_currency": "USD", "venue": "generic_interbank"})`; WASM `FxOptionBuilder.deltaConvention(kind, premiumCurrency, venue)` → `FxOptionBuilder.deltaConvention({ kind, premium_currency, venue })`
- Rust: new `FxDeltaConvention::validate(&self)`

### Valuations: instrument convenience constructors take one params object

Every instrument convenience constructor with more than seven inputs takes one
serde params struct (`deny_unknown_fields`, each a new `valuations` input
schema), and the hosts take the same object: a dict or JSON text in Python
(typed `Money`, `Currency`, `Tenor`, `DayCount`, `Bps` and `datetime.date`
values may sit inside it), a plain object or JSON text in WASM, typed
`generated.valuations.<Type> | JsonInput`. Inside a params object `notional` is
the `Money` wire form `{"amount": "1000000", "currency": "USD"}`, a tenor
`{"count": 3, "unit": "months"}`, a day count its label (`"act_360"`) and a
`spread_bp` an integer. One route per input: `Bond.fixed` and
`Bond.with_convention` lose the `currency=` keyword (the notional is a `Money`);
`FxForward.from_trade_date` and `FxOption.european` no longer take a bare float
notional; `FxForward.from_trade_date` reads `business_day_convention` by its
serde name only (no case or whitespace folding);
`EquityOption.european` drops its market-data id keywords (it binds the Rust
`european` default ids; use `EquityOption.builder()` for others). Instrument
wire forms and results are unchanged. Old → new:

- Rust `CdsIndex::from_preset(&preset, id, notional, side, start, end, recovery_rate, discount_curve_id, credit_curve_id)` → `CdsIndex::from_preset(&preset, CdsTradeParams { .. })` (new `cds::CdsTradeParams`, shared with `CreditDefaultSwap::from_convention(convention, coupon_bp, params)`)
- Rust `Bond::floating(id, notional, forward_curve_id, spread_bp, issue_date, maturity, frequency, day_count, discount_curve_id)` → `Bond::floating(FloatingBondParams { .. })`; `Bond::floating_with_convention(.., convention, discount_curve_id)` → `Bond::floating_with_convention(FloatingBondParams { .. }, convention)`
- Rust `FxForward::from_trade_date(13 args)` → `FxForward::from_trade_date(FxForwardTradeDateParams { .. })`; `FxSwap::from_trade_date(13 args)` → `FxSwap::from_trade_date(FxSwapTradeDateParams { .. })`; `Ndf::from_trade_date(14 args)` → `Ndf::from_trade_date(NdfTradeDateParams { .. })`; `FxOption::european(9 args)` → `FxOption::european(FxOptionParams { .. })`. The three trade-date structs are separate because their spot conventions differ: `FxForward` defaults `settlement_days` and `business_day_convention` (`Option`), `FxSwap` and `Ndf` require them, and `Ndf` names a `settlement_calendar_id` and adds `fixing_offset_days`.
- Rust `CapFloor::new(11 args)` → `CapFloor::new(CapFloorParams { .. })` (`frequency` may be omitted on the wire); `CmsSwap::from_schedule(14 args)` → `CmsSwap::from_schedule(CmsSwapScheduleParams { .. })` (`FundingLegSpec` is now serde, tagged by `type`); `BermudanSwaption::new(10 args)` → `BermudanSwaption::new(BermudanSwaptionParams { .. })` (the swap dates are `underlying_start_date` / `underlying_maturity`, as on `BermudanSwaption`; `swap_start` / `swap_end` are retired wire keys)
- Rust `ConventionSwapParams<'a>` loses its lifetime: `index_id` is an `IndexId` and the curve ids are `CurveId`s; it is now serde
- Python `Bond.fixed(id, notional, coupon_rate, issue_date, maturity, stub, discount_curve_id, *, currency=None)` → `Bond.fixed(id, notional: Money, coupon_rate, issue_date, maturity, stub, discount_curve_id)`; the same for `Bond.with_convention(.., convention, discount_curve_id)`
- Python `Bond.floating(id, notional, forward_curve_id, spread_bp, issue_date, maturity, frequency, day_count, discount_curve_id, *, currency=None)` → `Bond.floating(params)`; `Bond.floating_with_convention(.., convention, discount_curve_id, *, currency=None)` → `Bond.floating_with_convention(params, convention)`; WASM `Bond.floating(id, notional, forwardCurveId, spreadBp, issueDate, maturity, frequency, dayCount, discountCurveId)` → `Bond.floating(params)`, `Bond.floatingWithConvention(.., convention, discountCurveId)` → `Bond.floatingWithConvention(params, convention)`
- Python `CdsIndex.from_preset(preset, id, notional, side, start, end, recovery_rate, discount_curve_id, credit_curve_id)` → `CdsIndex.from_preset(preset, params)`; WASM `CdsIndex.fromPreset(preset, id, notional, side, start, end, recoveryRate, discountCurveId, creditCurveId)` → `CdsIndex.fromPreset(preset, params)`
- Python `FxForward.from_trade_date(id, base_currency, quote_currency, trade_date, tenor, notional, domestic_discount_curve_id, foreign_discount_curve_id, *, base_calendar_id=None, quote_calendar_id=None, settlement_days=None, business_day_convention=None, end_of_month=False)` → `FxForward.from_trade_date(params)`; WASM `FxForward.fromTradeDate(id, baseCurrency, quoteCurrency, tradeDate, tenor, notional, domesticDiscountCurveId, foreignDiscountCurveId, options?)` → `FxForward.fromTradeDate(params)` (the private `FromTradeDateOptions` is removed)
- Python `FxOption.european(id, base_currency, quote_currency, strike, expiry, notional, vol_surface_id, option_type, delta_convention_kind, premium_currency, venue)` → `FxOption.european(params)` with `delta_convention` as the `FxDeltaConvention` serde object `{"kind", "premium_currency", "venue"}`; WASM `FxOption.european(id, …, deltaConventionKind, premiumCurrency, venue)` → `FxOption.european(params)`
- Python `InterestRateSwap.from_conventions(id, notional, side, fixed_rate, start_date, maturity, index_id, discount_curve_id, forward_curve_id, *, currency=None)` → `InterestRateSwap.from_conventions(params)`; WASM `InterestRateSwap.fromConventions(id, notional, side, fixedRate, startDate, maturity, indexId, discountCurveId, forwardCurveId)` → `InterestRateSwap.fromConventions(params)`
- Python `EquityOption.european(id, ticker, strike, expiry, quantity, currency, option_type, *, discount_curve_id="USD-OIS", spot_id="EQUITY-SPOT", vol_surface_id="EQUITY-VOL", div_yield_id="EQUITY-DIVYIELD")` → `EquityOption.european(id, ticker, strike, expiry, quantity, currency, option_type)` (the WASM twin already had this shape)

### Python: params dicts accept `Tenor` and `DayCount` objects

Every Python params object (dict passed to a binding that reads a Rust serde
struct) now encodes a `Tenor` as its wire form `{"count": 6, "unit": "months"}`
and a `DayCount` as its label (`"act_360"`), as it already encoded `Money`,
`Currency` and `datetime.date`. `Tenor.semi_annual()` and `DayCount.ACT_360`
can stand where the wire values go; the wire values still work.

### Valuations: pricing calls take `model`, `metrics` and one `extras` object

`price_instrument` and the typed WASM `price` keep `model` and
`metrics` and take the three rarer inputs as one optional `extras` object, the
serde form of the new Rust `pricer::PriceExtras` (a new `valuations` schema):
`metric_pricing_overrides` (the same JSON patch as before: present keys
replace, `bump_config` keys merge, an explicit `null` clears), `market_history`
(a `MarketHistory`) and `explain` (default `false`). Python reads a dict or JSON
text (typed `MetricPricingOverrides` / `MarketHistory` objects may sit inside
the dict); WASM a plain object or JSON text. An unknown key is rejected, and a
non-boolean `explain` is now a `validation` error rather than a `TypeError`.
Inside `extras`, the overrides and history are objects, not JSON strings.
Rust `pricer::price_instrument` takes `market_history: Option<&MarketHistory>`
instead of `Option<&str>` JSON. Results are unchanged. Old → new:

- `price_instrument(instrument, market, as_of, model, metrics, metric_pricing_overrides=None, market_history=None, explain=False)` → `price_instrument(instrument, market, as_of, model="default", metrics=None, extras=None)`
- `Instrument.price(market, as_of, model, metrics, metric_pricing_overrides=None, market_history=None, explain=False)` → removed in Python; use `price_instrument(instrument, market, as_of, model="default", metrics=None, extras=None)` (see "`price_instrument` is the one pricing verb")
- WASM `priceInstrument(instrumentJson, marketJson, asOf, model?, metrics?, metricPricingOverrides?, marketHistory?, explain?)` → `priceInstrument(instrumentJson, marketJson, asOf, model?, metrics?, extras?)`. Typed `price` methods also take the one `extras` argument.
- For a cached market, prepare an instrument with `new valuations.instruments.ParsedInstrument(instrumentJson, metricPricingOverrides?, instrumentPricingOverrides?)`. Its `price(market, asOf, model?, metrics?, extras?)` and `cashflows(market, asOf, model)` replace `priceInstrumentWithMarket` and `instrumentCashflowsWithMarket`.

### Statements: capital-structure swap and convention-bond setters take the Rust params objects

`ModelBuilder.add_swap`, `add_bond_with_convention` and
`add_swap_with_conventions` take the serde forms of the Rust
`SwapParams`, `BondConventionParams` and `SwapConventions` the Rust
`ModelBuilder` already took (Python dict or JSON text, with `Money` and
`datetime.date` values allowed inside; WASM object or JSON text). The three
types are new `statements` schemas. Unknown keys are rejected; in
`conventions` the tenors use their wire form `{"count": 1, "unit": "years"}`
(not `"1Y"`), day counts their labels (`"act_360"`, a Python `DayCount` object
is no longer accepted), and an omitted `business_day_convention` is Modified
Following. The instruments added are unchanged. Old → new:

- `add_swap(id, notional, fixed_rate, start_date, maturity_date, discount_curve_id, forward_curve_id)` → `add_swap(params)`; WASM `addSwap(...7 args)` → `addSwap(params)`
- `add_bond_with_convention(id, notional, coupon_rate, issue_date, maturity_date, convention, discount_curve_id)` → `add_bond_with_convention(params)`; WASM `addBondWithConvention(...7 args)` → `addBondWithConvention(params)`
- `add_swap_with_conventions(id, ..., forward_curve_id, fixed_frequency, fixed_day_count, float_frequency, float_day_count, business_day_convention=None)` → `add_swap_with_conventions(params, conventions)`; WASM `addSwapWithConventions(...12 args)` → `addSwapWithConventions(params, conventions)`

### Statements analytics: DCF, goal seek and corporate analysis take one inputs object

Rust `evaluate_dcf` takes `(model, &DcfInputs, &DcfOptions, market, as_of)`,
where the new `DcfInputs { wacc, terminal_value, ufcf_node, net_debt_override }`
holds the headline assumptions (`ufcf_node` defaults to `"ufcf"`,
`net_debt_override` to `None`). Rust `goal_seek` takes `(model, &GoalSeekSpec)`
with the new `GoalSeekSpec { target_node, target_period, target_value,
driver_node, driver_period, update_model, bounds }` (`bounds` optional, every
other field required). Both are new `statements_analytics` schemas. Python
`run_corporate_analysis` takes the `CorporateAnalysisOptions` object WASM
`runCorporateAnalysis` already took. Inside these objects a terminal value or
check suite is a typed object or its dict, not JSON text. A NaN `wacc` or
`target_value` in WASM is now a `TypeError` (`kind: "invalid_type"`) at the
JSON boundary instead of a Rust `validation` error. Results are unchanged.
Old → new:

- Rust `evaluate_dcf(model, wacc, terminal_value, ufcf_node, net_debt_override, options, market, as_of)` → `evaluate_dcf(model, &DcfInputs { .. }, options, market, as_of)`; Python `evaluate_dcf(model, wacc, terminal_value, ufcf_node="ufcf", net_debt_override=None, options=None, market=None, as_of=None)` → `evaluate_dcf(model, inputs, options=None, market=None, as_of=None)`; WASM `evaluateDcf(model, wacc, terminalValue, ufcfNode?, netDebtOverride?, options?, market?, asOf?)` → `evaluateDcf(model, inputs, options?, market?, asOf?)`
- Goal seek now takes a dated `GoalSeekSpec` naming the target and tolerances, an editable forecast cell, and the search policy. Rust takes the held market explicitly. Python `goal_seek` and WASM `goalSeek` accept an optional market and return the verified achieved value, signed residual and explicitly elected solved model.
- Python `run_corporate_analysis(model, wacc=None, terminal_value=None, net_debt_override=None, cfads_node=None, interest_coverage_node=None, check_suite=None, market=None, as_of=None, ltv_value_node=None)` → `run_corporate_analysis(model, options=None, market=None)`

### Attribution: Python P&L attribution takes the `AttributionInputs` object

Python `attribute_pnl` and `attribute_pnl_many` take the Rust
`AttributionInputs` serde form (dict or JSON text) that WASM `attributePnlMany`
takes, with the instrument (typed wrapper or envelope JSON) beside it. Inside
the dict the markets are `MarketContext` objects or their serde dicts (not JSON
text) and the dates `datetime.date` or ISO strings (a `datetime.datetime` or
`pandas.Timestamp` is rejected); the opening model parameters and credit factor
model are objects under `model_params_t0` and `credit_factor_model`, no longer
JSON strings under `*_json`. Results are unchanged. Old → new:

- `attribute_pnl(instrument, market_t0, market_t1, as_of_t0, as_of_t1, method, config=None, full_cross_attribution=False, model_params_t0_json=None, credit_factor_model_json=None, credit_factor_detail_options=None)` → `attribute_pnl(instrument, inputs)`
- `attribute_pnl_many(instruments, market_t0, ..., credit_factor_detail_options=None)` → `attribute_pnl_many(inputs, instruments)` (the Rust and WASM argument order)

### Calibration authoring uses typed steps and a flat market data list

Construct a Python step with `CalibrationStep(id, DiscountCurveParams(...), quote_set=None)`
or the parameter class for the relevant curve, surface or model. WASM uses
`calibrationStep(id, params, quoteSet?)` with the kind-tagged parameter object.
The step ID supplies the default quote-set name and output curve or surface ID.
Hazard steps default to senior unsecured debt, and parametric steps default to
Nelson–Siegel. Load stored parameters through the parameter class's `from_json()`.

Build a `CalibrationPlan` from the ordered steps and a map from each quote-set
name to its quote IDs. Pass the plan and flat market inputs to
`CalibrationEnvelope(plan, market_data, prior_market=None)`.

`CdsQuote.upfront(params)` and WASM `cdsQuoteUpfront(params)` use the published
`CdsUpfrontParams` shape with a convention, pillar, coupon, signed
`upfront_fraction`, upfront basis and recovery rate. `CdsTrancheQuote(params)` also
uses its published wire shape, including `convention: {currency, doc_clause}`.
`CalibrationEnvelopeError` inherits from `FinstackError` and carries structured
calibration diagnostics.

### Valuations: field-unit tables move to `results`; the registry catalog to its own file

`valuations/src/pricer/json.rs` (2,800 lines) is split by concern. The result
field-unit tables (`MetricFieldUnit`, `tranche_metric_field_units`,
`tranche_solve_field_units`, `scenario_table_field_units`,
`pool_report_field_units`, `bond_quote_set_field_units`,
`simulation_field_units`, `equity_metrics_field_units` and their structs) move
to valuations-core `results` and are reached as
`finstack_quant_valuations::results::*` instead of `pricer::*`. The catalog
(`list_models*`, `list_standard_metrics*`, `metrics_for_instrument`,
`metric_metadata`, `MetricMetadata`, `MetricCoordinate`) moves to
`pricer/catalog.rs` with its `pricer::` paths unchanged. Python and WASM
names do not change.

### WASM: TypeScript declarations come from the Rust bindings

The hand-written `index.d.ts` is gone. Every `#[wasm_bindgen]` export now types
its `JsValue` parameters and returns (`unchecked_param_type`,
`unchecked_optional_param_type`, `unchecked_return_type`), so wasm-bindgen's
`pkg/finstack_quant_wasm.d.ts` publishes no `any`, and the Rustdoc above each
export is its JSDoc. `index.d.ts` is generated over it by
`scripts/gen-facade-dts.mjs`. TypeScript-visible changes:

- Namespace interfaces are named by their facade path
  (`ValuationsInstrumentsNamespace`, `ModelsVolatilityNamespace`, ...); the
  `*Constructor` interfaces are gone (use `typeof valuations.instruments.Bond`).
- Parameters are declared under the camelCase names the runtime errors use
  (`instrumentJson`, `marketJson`, `envelopeJson`, `varValue`, ...).
- Classes declare `[Symbol.dispose]()`; the package declares `Symbol.dispose`
  itself, so ES2020 consumers still compile without `esnext.disposable`.
- Members the facade adds (`MarketContext.insert`, `CashFlowBuilder.build(market?)`,
  `Performance.lookbackReturns`/`periodStats` with a `FiscalConfig`, the chained
  builder methods) are declared by augmenting the package's classes.

### Statements: forecasts run on typed parameters; covenant bridge reads the result calendar

`ForecastSpec::parameters` reads a forecast's parameter map once into `ForecastParameters`, and every method runs on that typed form; `ForecastSpec::validate` is that read. A missing required parameter (`rate`, `season_length`, `mode`, ...) now fails when the model is built rather than when it is evaluated, and errors name the offending key (`Invalid GrowthPct forecast parameter 'rate': ...`, or the unknown key with the accepted ones); `null` is rejected rather than read as absent. Values do not move.

Renamed or reshaped public APIs:

- `RollupSpec::default_for` is `RollupSpec::declared_methods` (Python `RollupSpec.declared_methods`, WASM `statements.rollupSpecDeclaredMethods`).
- `EvaluationContext::new` and `PeriodHistory::from_named_maps` take the model's periods explicitly; `ttm()` no longer derives Gregorian periods from history keys.
- Statement covenant assessment and forecasting require an identified statement run, explicit observation cutoff, and exact metric bindings.
- `finstack_quant_covenants::evaluate_series_generic` is `evaluate_series_from_model`.
- `PeerSet::from_universe` returns `(PeerSet, excluded_count)`; the Python and WASM constructors still return the peer set.
- `PnlBucketShare::field` is the `PnlBucket` enum and `MertonReport::errors` is keyed by `MertonReportMeasure`; both serialize to the same snake-case strings as before.

### Python: relative value report keeps typed extractors and takes universe JSON

`RelativeValueDimension.y` and `.x` return the `MetricExtractor` document (`{"named": "oas_bp"}`, `{"custom": ...}`, `{"multiple": "ev_ebitda"}`) instead of a flattened `"name"` / `"multiple:<name>"` label that could not tell a custom key from a canonical metric of the same name; they now equal the WASM report's `y` and `x`. `relative_value_report` also takes the whole `universe` as one JSON array text, as WASM does. No value moves.

### Core and FX: explicit quote metadata and value dates

`FxPairConvention::new(base, quote, pip_size)` (Python `FxPairConvention(base, quote, pip_size)`, WASM `new core.FxPairConvention(...)`) keeps the stated pair order and an explicit pip size, with `rate_points(pips)`. `FxQuoteConvention`, `fx_pair_convention` (market ranking, USD direct/indirect, inferred pips and lag), `fx_spot_date`, `fx_standard_settlement_days` and `add_fx_standard_tenor` are removed in every host. `fx_forward_date(spot, tenor, business_day_convention, preserve_business_eom, calendar)` adds a tenor to an open spot on one explicit calendar, with business month-end preservation for month/year tenors and errors for closed or non-advancing results. FX spot, forward, swap, NDF and XCCY calibration count their stated spot lag in joint business days on their two stated calendars; the CLS-style USD-intermediate exception is gone, so a US holiday at T+1 now delays spot. Forward/swap/NDF trade-date params require both calendars, the lag, the business-day convention and `preserve_business_eom` (was `end_of_month`). `FxSpot` uses an explicit `settlement_date` as given and drops `business_day_convention`; without one it needs `settlement_days` and both calendars. `FxForward.with_forward_pips(spot, pips, convention)` takes the matching convention (record CORE-CONVENTIONS-011).

### Core: statistical annualization separate from calendar counts

`PeriodKind::periods_per_year` is renamed `annualization_factor` (`annualizationFactor` in WASM) and keeps 252/52/12/4/2/1 for return statistics only. The new `slots_per_year` (12/4/2/1, `None` for daily and weekly) is the calendar partition count used by period bounds, LTM, rollup, `growth_rate` year conversion, the rent-roll annual escalator and the liquidity runway check; the escalator and runway check now reject daily and weekly models instead of using 252 trading days. `PeriodKind::prior_observation_date` is removed in every host. Statements `annualize(value, annualization_factor)` and `growth_rate(series, periods)` require their second argument; the frequency-derived defaults are gone (record CORE-CONVENTIONS-014 #9).

### Statements: LTM windows step through the period plan

`ttm()`, `capital_structure_summary` and the credit assessment's trailing sums (leverage, interest coverage and the leverage check) share one window, `finstack_quant_core::dates::ltm_window(target, plan)`: the twelve calendar months ending at the reporting period's end, stepped through the model's `PeriodPlan` in its own calendar (record CORE-CONVENTIONS-014 #11, #12). The target must be a period of the plan, and slots the plan does not hold count as missing. Monthly, quarterly, semi-annual and annual plans read 12, 4, 2 and 1 periods, Gregorian or fiscal. A daily window needs every calendar day of the trailing year, 365 or 366: a business-day grid's absent weekends and holidays are not proven zero, so its LTM is incomplete (NaN in `ttm()`, `None` in the credit metrics). Daily models used to read a fixed 252 periods, about 8.3 months of a calendar-day grid, so LTM EBITDA read low and leverage about 1.45x high. A weekly plan has no twelve-month window (52 weeks is 364 days and a fiscal week 53 may be short), so weekly `ttm()` and weekly credit windows are errors. `StatementResult.periods` is now the evaluated `PeriodPlan` (`{calendar, periods}`, omitted for hand-built results), and `CreditAssessmentReport::new` is fallible so its text rendering cannot fail. `PeriodId::shift(periods, calendar)` takes the calendar context in Rust, Python and WASM and replaces `next_fiscal`/`prev_fiscal`.

### UI: facade-coverage ledger counts three more computations

`core.SifmaSettlementClass` (`fromAgencyTerm` classifies a term), `models.credit.lgd.WorkoutCosts` (`totalRate` computes and `standard` is a preset) and `margin.excessCollateral` (computes collateral less required) are no longer excluded as data constructors. The `data-constructor` definition now also covers a handle class whose other members only read back what it was built from, which is what `DayCountContext`, `VolCubeExpirySlice` and `LatentSingleFactor` are. Coverage reads 176 of 639 units.

### UI: attribution fixture with a book Rust does not reconcile

The portfolio attribution fixture adds a native `metrics_based` attribution at a host tolerance of zero, where `portfolioAttributionReconciliationCheck` reports the book not reconciled (the bucket sum leaves about 5e-13 USD). Tests now render the "Not reconciled" badge and a position whose residual is outside Rust's tolerance. At the host's one-cent tolerance the book always reconciles, because Rust's buckets include the residual.

### UI: portfolio returns keep NaN and Infinity apart

`@finstack/use-portfolio-returns` keys its three queries with `requestSnapshot`, as `use-correlation-matrix` does, instead of putting the cloned request in the TanStack key, whose JSON hashing turns NaN and Infinity both into `null`. A blank horizon followed by an overflowing one now makes two native `twrrLinked` calls and shows each native error.

### UI: correlation heatmap always draws Rust's matrix

`@finstack/correlation-heatmap` no longer checks coefficients against [-1, 1] and drops its chart for one outside; Rust now returns every coefficient inside the bound, so the heatmap and the table always show. The Repaired-stamp test says plainly that no native panel reaches Rust's repair today.

### Portfolio: attribution explain text and bucket shares agree on a zero total

`PortfolioAttribution::explain` treated `total_pnl` as zero only below `1e-10`, while `pct_of_total_by_bucket` uses the default `RoundingContext` (half a unit of the base currency's output scale). A total of 0.003 USD printed percentage shares in the text while the table had none. Both now use one rule, so the text prints `0.0%` exactly where the shares are `None`. Python and WASM explain text follow. No UI fixture moves.

### Analytics: correlation matrices stay inside [-1, 1]

`Performance::correlation_matrix` now returns a diagonal of exactly 1 and clamps every off-diagonal to `[-1, 1]`, on the clean path and after Higham repair. The validator it applies first tolerates `1e-10` on the diagonal and `1e-12` past each bound, so rounding in the Pearson estimate or the repair could return a coefficient such as `1.0000000000000002`, which a correlation cannot take. Python `Performance.correlation_matrix` and WASM `correlationMatrix` document the bound. No UI fixture moves.

### Portfolio: a linked return rejects a non-finite horizon

`twrr_linked` now returns a validation error when `horizon_years` is NaN or infinite. A blank horizon field (NaN) used to come back as an unannualised cumulative return and an overflowing one (`1e999`, infinity) as an annualised return of zero. Zero and negative horizons still skip annualisation. Python `twrr_linked` raises `ValueError`; WASM `portfolio.twrrLinked` throws a `validation` `FinstackError`. The returns UI fixture records both native errors. No existing value moves.

### UI: facade-coverage ledger lists what a screen never wires

`finstack-quant-ui/facade-coverage.json` now excludes 108 more facade units, each with a reason from a closed set in `scripts/coverage.mjs` that `coverage --check` enforces: constructors and label parsers (`data-constructor`), enum-variant constructors (`schema-form`), copy-with-field setters (`setter`), stored-field lookups (`getter`), shape validators (`validator`) and the four `analytics` series functions that repeat a `Performance` method (`performance-duplicate`). The six covenant `with_*` setters move from `schema-form` to `setter`. Coverage reads 176 of 636 units instead of 176 of 744; computations, numeric checks, presets and later-phase targets stay counted.

### UI: correlation heatmap on the workbench Risk tab

`@finstack/correlation-heatmap` draws the Pearson correlation matrix of a host return panel, one native `analytics.Performance` `correlationMatrix` chain through `@finstack/use-correlation-matrix`, as a heatmap and a table in Rust's ticker order, stamped Repaired only when Rust's `repaired` flag says it projected the estimate to the nearest valid correlation matrix. `portfolio-workbench` shows it on the Risk tab when the host supplies a `correlation` panel.

### UI: exposure report on the workbench Risk tab

`@finstack/exposure-report` presents a book's primitive exposures, one native `portfolio.primitiveExposures` call through `@finstack/use-exposure-report`: each primitive's net and gross quantity and value in the base currency with a chart of the two values, each requested additive metric's net and gross amount, and the position-aware paths, all as returned; and, when the host supplies factor definitions, the book's `portfolio.computeFactorSensitivities` matrix. Rust returns both net and gross; nothing is summed or netted in JavaScript. `portfolio-workbench` shows it on the Risk tab over its book and market, with the host's `exposures` metric ids and factors.

### UI: Brinson report and the workbench Brinson tab

`@finstack/brinson-report` presents multi-period Brinson-Fachler attribution of the host's sector weights and returns, one native `portfolio.brinsonLinked` call through `@finstack/use-brinson-linked`: the compounded portfolio and benchmark returns, each sector's Carino-linked allocation, selection, interaction and total with Rust's linked total of each effect, a chart of the sectors' linked totals, and every period's returns, sector effects and totals, all as returned. Nothing is summed, differenced or linked in JavaScript. `portfolio-workbench` adds a Brinson tab when the host supplies `brinson` periods.

### UI: portfolio returns and the workbench Returns tab

`@finstack/portfolio-returns` answers how the book has performed from the host's performance data in three forms, each one native call through `@finstack/use-portfolio-returns`: `twrrLinked` of sub-period decimal returns over a horizon in 365-day years (cumulative, annualised, `is_annualised` and the period count as returned, saying when Rust did not annualise), `twrrModifiedDietz` of one period's values and flows (a decimal for the period; contributions positive) and `mwrXirr` of dated investor flows (an annualised decimal on Act/365F; contributions negative). Nothing is defaulted, derived from dates or sign-flipped, and each form shows its native error. `portfolio-workbench` adds a Returns tab when the host supplies `returns`.

### Portfolio: linked returns say whether they were annualised

`LinkedReturn` gains `is_annualised`: true when `twrr_linked`'s `horizon_years` is at least one year, false for shorter or non-positive horizons, where `annualised` mirrors `cumulative` (GIPS 2020 reports them cumulatively). A report can now say which figure it shows without restating that rule. Python `LinkedReturn.is_annualised` (and a `to_dataframe` column); WASM `portfolio.twrrLinked` returns the field. The host parity fixture pins a two-year and a half-year link for both hosts. No existing value moves.

### UI: portfolio attribution report and the workbench Attribution tab

`@finstack/portfolio-attribution-report` shows why the book moved between two snapshots as Rust returns it: the book total, the reconciliation verdict, gap and tolerance from `portfolioAttributionReconciliationCheck`, the base-currency buckets with their shares from `portfolioAttributionPctOfTotalByBucket` as a table and a signed chart, a row per position with one column per bucket from that position's own Rust buckets, the selected position through `pnl-attribution-report` (which now exports its factor table and chart as `PnlFactorBuckets`), and `portfolioAttributionExplainText`. `@finstack/use-attribute-portfolio-pnl` makes the one `attributePortfolioPnl` call. `portfolio-workbench` adds an Attribution tab when the host supplies `attribution` (closing market, closing date and reconciliation tolerance, none defaulted); every Rust method is offered with none preselected, and a failing method shows the native error.

### Portfolio: attribution buckets and their shares from Rust

`PortfolioAttribution::pct_of_total_by_bucket()` lists the book's eleven base-currency factor buckets (`fx_translation_pnl` included) and `residual`, the amounts `reconciliation_check` adds up, as `PnlBucketShare` records with each share of `total_pnl` (`None` when the total is effectively zero), so a report reads the buckets from Rust instead of naming them. Bound as Python `PortfolioAttribution.pct_of_total_by_bucket` and WASM `portfolio.portfolioAttributionPctOfTotalByBucket`; the host parity fixture pins both. No existing value moves.

### UI: portfolio workbench

`@finstack/portfolio-workbench` puts the portfolio components under tabs over a host-supplied book, market and margin date: Positions (summary and positions), Risk (aggregated metrics and a bucketed series), Scenarios (scenario P&L, shown when the host supplies scenarios), Margin and Book (a `PortfolioSpec` validated natively before it is valued). It adds no native call; the Scenarios and Margin runs start when their tab opens. No value moves.

### Portfolio: multi-period Brinson in one call

`brinson_linked(periods)` attributes each period with Brinson-Fachler and Carino-links the results, returning the existing `CarinoLinkedAttribution`: every period's sector allocation, selection and interaction, the linked effects by sector and by effect, and the compounded portfolio and benchmark returns, whose difference the linked effects sum to. It is identical to `carino_link` over each period's `brinson_fachler` result, so a host no longer loops over periods; a period that fails Brinson-Fachler is named by its zero-based index. Bound in Python (`brinson_linked`) and WASM (`portfolio.brinsonLinked`). No value moves.

### UI: recovery-waterfall fields from the contracts; DCF WACC default

`recovery-waterfall` labels its claim, collateral and workout fields through `labelFor` and takes their help from the generated contracts (the new `recovery_claim` contract root, and `workout_lgd`), so "Direct costs" reads "Direct cost rate", "Time to resolution" reads "Workout years" and "Exposure at default" reads "EAD" (`labelFor` upper-cases `ead`). "Add claim" starts the accrued, penalties and haircut fields empty instead of at 0, so an untyped amount is rejected by Rust rather than sent as zero. The statements workbench's valuation panel leaves the DCF form's WACC unset until the calculator or an edit sets it, so a form given `defaultAssumptions` shows its WACC instead of an empty field.

### Comps: each scatter point says whether it is the subject

`RelativeValuePoint` carries `is_subject`, true on the subject's point (the first point of a dimension whose subject has both metrics) and false on every peer's, as `RelativeValueCompany` already does for the comps table. Python `RelativeValuePoint.is_subject`, the WASM `relativeValueReport` result and the generated schema and TypeScript types include it; `RelativeValuePoint.from_json` now requires it. `relative-value-table` marks the subject on its scatter from it instead of comparing `company_id` with `subject_id`. No value moves.

### Comps and capital structure: only the conditions they name

`capital_structure_summary` lists the hedges it leaves out (interest rate swaps, cap/floors and swaptions) instead of skipping every instrument that is not one of the four debt kinds; an instrument that is neither is an error naming its type, as the statements crate's capital structure already does. Every instrument a model can hold today is one or the other, so no value moves. `relative_value_report` reports `non_finite_score` only when the composite or confidence is non-finite; any other scoring error is returned instead of being relabelled. No value moves.

### UI: capital structure and recovery tables fit the gallery width

`capital-structure-report` and `recovery-waterfall` now show returned numbers as `relative-value-table` does: ratios and rates to four decimals (never "-0") and the share of debt as a percent to two decimals, each cell keeping every returned digit in its title. The debt stack names its currency once in the caption ("Debt stack at 2025Q4 (USD)") instead of in three column headers. Both tables now show every column at gallery width, the debt stack's maturity and the recovery table's deficiency included. `formatRatio`, `formatShare` and `formatValue` still override the display.

### UI: id-combobox keeps typed free text

The `id-combobox` registry primitive no longer empties its value when the suggestions close. Typing an id that is not among the suggestions and then pressing Tab, Escape or clicking elsewhere left the field (and every SchemaForm node, metric or curve id built on it) as `''`, so Rust reported for example "Target node '' not found". Typed text is now the value until the user types again or picks a suggestion.

### Comps: relative value table in the UI

The `relative-value-table` registry component, with the `use-relative-value-report` hook, takes a host-supplied subject and universe of `CompanyMetrics`, edits a `RelativeValueReportConfig` (peer filter, period basis, scoring dimensions, multiples) with a schema form over the generated contract, and draws `statements_analytics.relativeValueReport` as returned: the comps table with the subject marked, each multiple's subject value, percentile bar, z-score and peer statistics, each dimension's regression scatter through Rust's fitted values with its signal, z-score and exclusion reason, and the composite score or Rust's reason for none. `labelFor` upper-cases `ev`, `fcf`, `ntm`, `pb`, `pe` and `ptbv`, so a multiple reads "EV EBITDA" or "PE".

### Comps: partial and strict peer filters

Every `PeerFilter` field may now be omitted from its serde document, an omitted list or bound screening on nothing, so `{"gics_sectors": ["Energy"]}` is a complete filter and `{}` accepts every company; until now a filter had to list all nine fields. `PeerFilter` and `CompanyMetrics` reject unknown keys, so a misspelt criterion (`gics_sector`) or metric (`ebidta`) is a validation error instead of being dropped. This applies to every host that passes either as JSON (`relative_value_report`, `PeerSet`, `PeerFilter.from_json`, `CompanyMetrics.from_json`, WASM `relativeValueReport` and `peerSetFromUniverse`); the flat-dict constructors, which file an unknown name under `custom`, are unchanged. No value moves.

### Statements: capital structure report in the UI

The `capital-structure-report` registry component, with the `use-capital-structure-summary` hook, edits a `CapitalStructureSummaryConfig` (period, EBITDA node, optional cash node) with a schema form and draws `statements_analytics.capitalStructureSummary` as returned: headline debt, cash, net debt, LTM EBITDA with the LTM periods found, leverage and coverage; the debt stack in Rust's tranche order with the figures through each payment class; and the maturity wall by year. Ratios Rust leaves undefined show as Undefined. In the statements workbench's Metrics & ratios tab it sits in a capital structure disclosure. `labelFor` upper-cases `ebitda` and `ltm`, so labels such as "EBITDA bridge" and "LTM EBITDA" change case.

### Statements: normalization editor in the UI

The `normalization-editor` registry component, with the `use-normalize` and `use-normalization-config-validator` hooks, edits a `NormalizationConfig` (add-backs, deductions and caps) with a schema form validated by `statements.validateNormalizationConfigJson`, and draws `statements.normalize` as returned: a base-to-adjusted bridge for a chosen period, each step between Rust's `adjusted_value`s, and a table of the adjustments by period. In the statements workbench's Metrics & ratios tab it sits in an Adjusted EBITDA disclosure over the reported result.

### Statements: adjusted value through each normalization step

`AppliedAdjustment` gains `adjusted_value` (Python `AppliedAdjustment.adjusted_value`, WASM and JSON `adjusted_value`): the target's value through that adjustment, the period's `base_value` plus the capped amounts of this and every earlier adjustment in declaration order. The last step equals `final_value` exactly, so a base-to-adjusted bridge reads each step's position from the result instead of summing. The field is required in `NormalizationResult` JSON; no existing value moves.

### Models: recovery waterfall in the UI

The `recovery-waterfall` registry component and `use-recovery-waterfall` hooks draw `models.credit.recoveryWaterfall.allocateRecovery` (Rust's per-claim allocations with recovery rates and deficiencies, and the estate's distributed and undistributed totals), `models.credit.lgd.workoutLgd` and `seniorityRecoveryStats`. Collateral types and seniority classes come from the generated `workout_lgd` and `seniority_calibration` contracts, now UI schema roots, and the calibration choice from `seniorityCalibrationIds`.

### Models: seniority calibration ids

`seniority_calibration_ids()` (Python `models.credit.lgd.seniority_calibration_ids`, WASM `models.credit.lgd.seniorityCalibrationIds`) lists the seniority recovery calibrations of the embedded credit registry, the default first, so a host can offer the exact ids `seniority_recovery_stats` accepts without holding its own list.

### Statements: table and CSV export in the UI

The `statement-export` registry component and `useStatementResultTable` hook draw `statements.statementResultToTableWide` and `statementResultToTableLong`, with a CSV download of exactly those cells (RFC 4180; a cell with no value is an empty field; numbers are unrounded). The statements workbench offers it below the grids, over the reported or annual result they show. `TableEnvelope` gains an optional `missingCell`.

### Statements: WACC calculator in the UI

The `wacc-calculator` registry component and `useWacc` hook draw `statements_analytics.wacc`: five decimal inputs, the two capital weights separate, and the rate Rust returns or its rejection. In the statements workbench's Valuation tab, Use as WACC sets the DCF form's WACC field on the user's click; `DcfAssumptionsForm` gains optional `wacc` and `onWaccChange` props for that.

### Comps: relative value report

`relative_value_report(subject, universe, config)` filters the universe and returns what a comps screen draws, so a host computes nothing: `companies` (the subject first, then peers in universe order, with one value per configured multiple), `multiples` (each with the subject's value, peer statistics, percentile and z-score) and `dimensions` (one per configured dimension in config order, excluded ones included, with subject values, peer statistics, percentile, z-score, regression, the direction-adjusted `signal`, `excluded_reason`, and scatter `points` that carry their fitted Y). `composite` is the result of `score_relative_value` on the same peers and dimensions, which now shares one per-dimension evaluation with the report; when it cannot be produced it is null, `composite_excluded_reason` says why and the table still renders. Empty `dimensions` and `multiples` together, or a negative or non-finite weight, are errors. Metrics carry no currency, so normalizing them is the caller's job.

Bound in Python (`relative_value_report`, `RelativeValueReport`, `RelativeValueCompany`, `RelativeValueMultiple`, `RelativeValueDimension`, `RelativeValuePoint`) and WASM (`statements_analytics.relativeValueReport`), with schemas for the request and the result. No value moves.

### Statements: debt stack by seniority

`capital_structure_summary(results, model, config)` answers how much debt sits ahead of each tranche and what leverage and coverage look like through it. It gives one row per bond, convertible, term loan and revolver at its balance at `config.period`, with a revolver at its drawn balance and swaps, cap/floors and swaptions left out; rank and class come from the waterfall's payment classes, or one implicit class when there are none. Tranches in a class are pari passu, so cumulative debt, leverage and coverage are figures through the whole class. It also gives total debt, cash, net debt, LTM EBITDA, total and net leverage, total coverage, and a maturity wall by calendar year of final maturity, which uses the balance at the period and ignores later amortization.

`ebitda_node` is required and never guessed; `cash_node` is optional. LTM EBITDA and interest sum the trailing year of calendar periods, the slots `ttm()` reads. A window short of a year, or with an EBITDA value missing, gives null ratios and `ltm_periods_found` says how many periods held: a quarterly figure is never annualised. Zero or negative LTM EBITDA also gives null ratios. Mixed currencies are an error, since no FX is applied.

Bound in Python (`capital_structure_summary`, `CapitalStructureSummary`, `CapitalStructureTranche`, `MaturityWallBucket`) and WASM (`statements_analytics.capitalStructureSummary`), with schemas for the request and the result. No value moves.

### Convertibles: theta carry no longer counts the issue draw or a same-day coupon

`theta_carry`, and so `theta`, on a `ConvertibleBond` counted the -notional issue draw when valued on its issue date, and a coupon paid on the valuation date, which the tree's PV already leaves out. A bond issued on the valuation date showed theta near -1,000,000. Both now follow `Bond`: carry excludes the draw and receipts fall in `(as_of, horizon]`. Values change on those two dates only.

P&L attribution of a convertible from one of those dates reads the same carry, so it changes too: the UI's fixture, one day from a 1,000 issue on 2025-01-01, moves from total P&L -1,060.42 and carry -999.90 to -60.42 and 0.10.

### Convertibles: value across share prices

`convertible_spot_ladder(bond, market, as_of, spots)` answers how a convertible moves with its stock. Each row reprices on the market with only the share price moved and gives price, delta, hedge ratio, regime, conversion value, parity, conversion premium and the bond floor, in ascending share price. Omit `spots` for 0.25 to 3 times the market's share price. Spots must be finite and positive; they are sorted and duplicates dropped. Price, delta, parity, conversion value, premium and floor are the definitions of the metrics of those names, so the market row equals them.

Regime is new and defined once in Rust, from `hedge_ratio`, delta over the effective conversion ratio: `busted` below 0.40, `balanced` to 0.80, `equity_sensitive` above. The cutoffs are one market convention, the bands Putnam and Lord Abbett publish; MSCI uses thirds (`docs/REFERENCES.md#convertible-delta-bands`). A mandatory-variable bond delivers a moving share count, so its hedge ratio and regime are null.

Bound in Python (`convertible_spot_ladder`, `ConvertibleSpotLadder`, `ConvertibleSpotRow`) and WASM (`valuations.instruments.convertibleSpotLadder`). `metricMetadata` now declares the units of `parity` (dimensionless), `conversion_premium` (decimal), `conversion_value` and `bond_floor` (currency), which were `unknown`. No value moves.

`@finstack/convertible-card` draws it: price, conversion value, floor and regime by share price, parity and premium, one row per share price and metrics by id. A priced convertible in the pricing workbench adds it as an Analytics tab, priced on opening; the ladder and all 17 metric ids take milliseconds. Share prices come from the user or Rust's default ladder.

### UI: bond and loan analytics in the pricing workbench

A priced bond now adds an Analytics result tab with `bond-credit-card`, `yield-workout-ladder` and `quote-converter`, each opening on its own over the completed request; a priced term loan adds one with `loan-yield-card`. No value moved.

### UI: bond credit card, shared metric table, loan default risk

`bond-credit-card` shows a bond's spreads, option value, durations, default risk, carry and breakeven by metric id, each id with its own native error, and offers the schema's form for `theta_period` and `breakeven_config`. `metric-values-table` is the table it shares with `loan-yield-card`; `applicableLoanYieldMetrics` and `LoanYieldRow` give way to its `applicableMetrics` and `MetricValueRow`. `loan-yield-card` adds `recovery01` and `jump_to_default`. No value moved.

### Bonds and loans: recovery01 and jump to default on a hazard curve

`recovery01` and `jump_to_default` are now registered on `Bond`, `TermLoan` and `RevolvingCredit`, in currency, for the whole notional, from the holder's perspective.

`recovery01` is the PV change per +1% (0.01 absolute) recovery move, by central difference of the full PV. It bumps the recovery each pricer reads: the hazard curve's on a bond or term loan, the facility's `recovery_rate` on a revolver. As for a CDS, a curve carrying its calibration recipe is re-bootstrapped to the same par spreads at the bumped recovery, and a hand-built curve keeps its hazard rates. The two differ greatly: at 250bp flat spreads and 40% recovery, a 5% five-year bond on 1mm has 8.03 recalibrated against 1,767.89 frozen, and a premium bond's recalibrated figure is negative. A quoted bond or loan is held at its calibrated spread, as CS01 is.

`jump_to_default` is value on immediate default less current value, and it follows the fractional recovery of par each pricer uses, without accrued interest: `R` times outstanding principal on a bond, `R` times funded balance on a term loan, and `R × drawn + (R − 1) × (leq × undrawn + LC draw)` on a revolver. Notional must be positive on these instruments, so a short is a position with negative quantity.

A bond, term loan or revolver not priced on a hazard curve gets a `Validation` error for either id, never a zero: no `credit_curve_id`, a bond under a model other than `hazard_rate` or `rates_credit`, a term loan under a model other than `tree`, or a revolver with stochastic draws, which takes survival from its simulated spread path. `metricsForInstrument` reads the type, so it lists both for every such instrument; nothing requests them by default. No existing value moves.

### Bonds: G-spread over a named government curve

The new `g_spread` metric is the bond's yield minus the par yield of a named government discount curve, in decimals. It uses the same yield and horizon as `i_spread`, through one shared helper: the worst exit on a bond with exercise rights and a quoted clean price, maturity otherwise. Over the bond's own discount curve it equals `i_spread` bit for bit. This is a working convention, pending the desk's decision on the benchmark: it interpolates the named curve at the horizon and selects no on-the-run bond.

Name the curve in `instrument_pricing_overrides.model_config.government_curve_id`, where `asw_forward_curve_id` already lives. No curve named is a `Validation` error (Python `ValueError`, WASM `kind: "validation"`), never a fallback to the discount curve, and a named curve missing from the market is the usual not-found error. `metricsForInstrument` lists `g_spread` for every bond because it reads the type, so a bond with no curve gets that error only when it asks for the id. Nothing requests it by default: `compute_quotes` and every default metric set are unchanged.

A named curve joins the bond's `market_dependencies` as a discount curve. No price or parallel DV01 moves, with the curve in the market or not, and `bucketed_dv01` gains zero rows for that curve.

### Bonds: an asset-swap quote no longer prices a bond with exercise rights

**Behaviour change.** A bond with exercise rights and `quoted_asw_market`, or `BondQuoteInput::AswMarket` on one, is now an error at every spread, as a Z-spread quote already is. It used to return a price: the inverse runs the swap to maturity, while the `asw_market` metric runs it to the worst exit, which depends on the price, so the returned `asw_market` could differ from the quote (a callable at 108 came back at 119.1566). This reaches every route through the quote path: `value`, `price_instrument`, the price metrics, OAS from a quote and `compute_quotes`. The `asw_market` metric and output field on such a bond are unchanged, and so is the quote on a plain fixed-coupon bond. Quote a clean price, or use OAS.

### Bonds: the whole quote set from any one quote

`compute_quotes` is now bound in Python (`compute_quotes`, `BondQuoteSet`) and WASM (`valuations.instruments.computeQuotes`), with JSON Schemas for `BondQuoteSet` and `BondQuoteInput`. Each yield and spread equals the metric of the same name at that clean price. A field is null when it does not apply to the bond or its metric has no finite value, never infinity or NaN; no finite value moves. A quote kind the bond does not have is an error: `discount_margin` with no floating coupons, `asw_market` or `japanese_simple_yield` on a floating coupon, `z_spread` or `asw_market` with exercise rights. One failed metric fails the whole set. `BondQuoteInput` adds `deny_unknown_fields`; it already rejected an unknown or second key.

`bond_quote_set_field_units(currency)` (Python) and `valuations.instruments.bondQuoteSetFieldUnits` (WASM) state the unit of every field in struct order, including `clean_price_pct` as `% of par`.

The `quote-converter` registry component and `useComputeQuotes` and `useBondQuoteSetFieldUnits` hooks draw it: enter any one quote, read the whole set Rust returns.

### Bonds: yield and spread to every exit

`bond_workout_ladder(bond, market, as_of)` answers which call date is the worst workout and what the yield to each is. It returns one row per admissible call, put and maturity exit: date, kind, redemption price and amount, whether the redemption is make-whole, Street yield, I-spread and whether the row is the worst. The ladder and the `ytw` metric run one walk (`solve_workout_exits`), so the worst row holds that metric's yield and the `i_spread` metric's spread. As that metric does, the spread's par rate runs to the exit date when the bond has an exit other than maturity, and to contractual maturity when it has none. It needs a quoted clean price on a bond with exercise rights and lowers a return floor into calls, as `ytw` does. Yield and spread are null on a path with no finite yield: an exit on the quote date, or same-day cash at or above the price. A worst row can be null, where `ytw` is negative infinity. Z-spread is not reported per exit: no per-exit convention exists.

Bound in Python (`bond_workout_ladder`, `BondWorkoutLadder`, `BondWorkoutRow`) and WASM (`valuations.instruments.bondWorkoutLadder`). No existing value moves.

The `yield-workout-ladder` registry component and `useBondWorkoutLadder` hook draw it, with the row Rust marks as the worst workout.

### Structured credit: a custom waterfall pays a debt class only what a note is owed

Per tranche and date, `interest_flows` plus `principal_flows` now equals `cashflows` with no exception. A note is owed interest at its rate and the return of its balance. A fixed or percentage amount is a fee formula with no contractual basis as either: it cannot be an extra coupon, and treating it as principal would silently retire the notional of what is usually an interest-only strip or a misrouted fee. So these waterfalls are now refused rather than reclassified.

#### Changed

- Breaking: `validate_custom_waterfall` and `validate_tiers` reject a `RecipientType::Tranche` paid by `FixedAmount`, `PercentageOfCollateral`, `PercentageOfSpecialServiced`, `IncentiveFee` or `ReserveReplenishment` (`ValidationError::NonNoteCalculation`), or by an interest, principal or carryover calculation naming another tranche (`ValidationError::TrancheMismatch`). `run_simulation` raises the same error. A fixed periodic paydown has no representation for now: `TranchePrincipal.target_balance` is a single target, not a schedule. Model a class that takes excess cash with `TrancheSeniority::Equity`.
- Breaking: a custom `NetWacCarryover` recipient must be named `net_wac_carryover_<tranche_id>` and the tranche must accrue carryover under `waterfall_rules.afc`.
- A debt class's non-principal cash is booked in full as interest instead of being capped at the claim. Only a coupon rounded above its claim moves: with `RoundingConvention::Ceiling` on a 7,000,000 `CLASS_A`, 2024-04-01 interest gains the 0.0078 that used to reach `cashflows` alone.
- What each rejected case booked as neither interest nor principal over the life of a 10,000,000 CLO with a 2,000,000 `CLASS_B`, in a residual tier ahead of equity: `FixedAmount` 50,000 per period 1,000,000.00 (lifetime cash 3,000,000.00); `PercentageOfCollateral` 1% annualized 446,980.89, 1% per period 1,762,221.97; `PercentageOfSpecialServiced` 10% per period 1,803,433.16; `IncentiveFee` 200,809.17; `ReserveReplenishment` 1,948,016.20; a misnamed `NetWacCarryover` of 10,000 per period 200,000.00. No template waterfall or checked-in fixture used these, so no standard deal's values move.

### Structured credit: residual cash paid to a debt class is a turbo

Moves values for any custom waterfall that pays `PaymentCalculation::ResidualCash` to a debt class. A note is owed its coupon and the return of its balance, so remaining cash directed at one is the turbo feature of ABS and CLO interest waterfalls. An extra coupon has no contractual basis and would not retire the balance the coverage tests read. Model income or subordinated notes that truly take the residual with `TrancheSeniority::Equity`, whose treatment does not change.

#### Changed

- Breaking: residual cash paid to a debt class is now principal. It is booked to `principal_flows` and `total_principal`, retires the balance, is capped at the balance the class has left in the period, and passes the excess to the next recipient or tier. It does not repay deferred interest first. It used to reach `cashflows` only, uncapped, with the balance untouched.
- Values on a 10,000,000 CLO with a 2,000,000 `CLASS_B` that takes the residual: first-period (2024-04-01) `CLASS_B` cash stays 110,769.19, with principal moving from 0 to 110,769.19. Lifetime `CLASS_B` cash moves from 4,004,045.88 to 2,000,000.00 and `total_principal` stays 2,000,000.00. The 2,004,045.88 that was booked as neither interest nor principal now flows on past the class.

### Structured credit: the standard deal families come from Rust

#### Added

- `standard_deal_families()` (`StandardDealFamily`; Python `standard_deal_families`, WASM `valuations.instruments.standardDealFamilies`) returns each family `new_standard` accepts with its registry profile id and an example `StandardDealParams` whose `id`, tranche ids and `pool.deal_type` name the family.

#### Changed

- Breaking: `StructuredCredit::new_standard` returns a validation error when `pool.deal_type` contradicts the family. It must equal the family, and the `abs` family also takes `auto` and `card` pools, which have no constructor of their own.

### Structured credit: absent values are null, not zero or infinity

Wire changes. Each field below is now nullable; every value that exists is unchanged. An engine's pass, fail and pricing logic does not move.

#### Changed

- `CoverageTestDiagnostic.ratio` and `.cushion` are `null` (Python `None`) when the test has no claim outstanding: the notes it covers are retired (OC) or owe no interest (IC). They were `Infinity` in JavaScript and `None` in Python. `passing` is still `true` there. Python `coverage_tests_dataframe` gives `NaN`.
- `AssetPool::wac`, `weighted_avg_spread_bp`, `weighted_avg_maturity` and `diversity_score` (Python alike, WASM `assetPool*` `number | undefined`), `PoolStats` of the same names, `PoolReport.warf` and `PeriodDiagnostics.wac`, `weighted_avg_spread_bp` and `warf` are `null` when their population is empty, so a floating-only pool has no WAC rather than a WAC of zero. `SimulationDiagnostics::to_table` makes those three columns nullable (Python `to_dataframe`: pandas `Float64`, `<NA>`). The `clo_was`, `clo_warf` and `wam` metrics still return `0.0` there, and `clo_warf` is unchanged for any pool with performing balance; RMBS `enable_stochastic` still passes a WAC of `0.0` to the prepayment model.
- `EquityMetrics.moic` and each `cash_on_cash` share are `null` when nothing is invested. A class that receives nothing on a positive investment keeps a real MOIC of `0.0`.
- `pool_report_field_units`: `wac` is `annual decimal, fixed-rate only`, `num_obligors` and `num_industries` are `named obligors` and `named industries`, as an asset naming neither is not counted.
- `scenario_table_field_units`: `price` is `clean, % of current balance`.

#### Added

- `EquityMetricsFieldUnits.purchase_price` states the unit of the `purchase_price_pct` argument and that omitting it means par.

### Structured credit: units of an equity tranche's metrics

#### Added

- `equity_metrics_field_units(currency)` (`EquityMetricsFieldUnits`; WASM `equityMetricsFieldUnits`) states the unit of each `EquityMetrics` number.

#### Changed

- `EquityMetrics` now documents its decimal, percent and multiple conventions and what a zero investment returns.

#### Fixed

- WASM `StructuredCredit.equityMetrics` documented an omitted `purchasePricePct` as investing at model NAV. It invests at par, as Rust and Python state.

### Structured credit: units of a simulation's charted series

#### Added

- `simulation_field_units(currency)` (`SimulationFieldUnits`; WASM `simulationFieldUnits`) states the unit of each `CoverageTestDiagnostic` number, `diverted_cash`, `credit_enhancement` and `excess_spread`.

#### Changed

- `PeriodDiagnostics.excess_spread` now documents its definition; its value is unchanged.

### Structured credit: scenario table currency and units

#### Added

- `ScenarioTable.currency` names the currency of each cell's `writedown`, as `TrancheMetrics.currency` does for its result.
- `scenario_table_field_units(currency)` (`ScenarioTableFieldUnits`; WASM `scenarioTableFieldUnits`) states the unit of every `ScenarioCell` field, split into swept `axes` and reported `measures`.

#### Changed

- `ScenarioTable` JSON now requires `currency`.

### Structured credit: a tranche's cash flows by date in WASM

#### Added

- WASM `valuations.instruments.trancheCashflowsTable(cashflows)` returns Rust `TrancheCashflows::to_table` as a `TableEnvelope`: one row per payment date with cashflow, interest, principal, PIK, deferred and writedown columns. Python already reaches the same table through `TrancheCashflows.to_dataframe`.

### Structured credit: one report for a collateral pool

#### Added

- `pool_report(pool, as_of)` returns a `PoolReport`: `calculate_pool_stats`, Moody's WARF of the performing collateral (the number `clo_warf` and `PeriodDiagnostics.warf` report) and concentration by obligor, industry and rating. Each `PoolConcentrationEntry` holds the key (`null` for assets with no value on the dimension), balance, `balance_pct` in percent points and asset count; tables cover defaulted assets, sum to 100% and are ordered by balance descending, then key ascending. Python `pool_report`, WASM `poolReport`.
- `pool_report_field_units(currency)` (`PoolReportFieldUnits`) states the unit of every report field. Python `pool_report_field_units`, WASM `poolReportFieldUnits`.

#### Changed

- All structured-credit WARF numbers share one function, so `CloWarfCalculator` now skips non-positive-balance rows, as `PeriodDiagnostics.warf` already did. Pools with positive balances are unaffected.

### Structured credit: who got paid each period

#### Added

- `PeriodDiagnostics.waterfall` (`PeriodWaterfall`): each period's tier allocations, `PaymentRecord`s, diversions and carried cash, on the `SimulationDiagnostics.periods` that `StructuredCredit::run_simulation` returns (Python `run_simulation`, WASM `runSimulation`). `PaymentRecord` gains `is_principal`.
- `PeriodDiagnostics.non_waterfall_payments` (`NonWaterfallPayment`, `NonWaterfallSource`): cash paid to a tranche outside the waterfall (routed reserve interest, redemption, terminal releases). Per tranche and date, payment records plus these sum to the tranche's cash flows.
- `PeriodDiagnostics.credit_enhancement` (`TrancheCreditEnhancement`): each tranche's end-of-period share of collateral beneath it, generalising the function the `MinCreditEnhancement` step-down trigger reads.
- `SimulationDiagnostics.first_breaches` (`CoverageTestBreach`; Python `SimulationDiagnostics.first_breaches`): each coverage test's first failing payment date, including tranche triggers that never reach `coverage_tests`.

#### Changed

- A deal with no payment period left that still settles cash now reports one record in `SimulationDiagnostics.periods` holding that settlement.

### UI boundary: rules decided in Rust

`check-worker-compose` (`ui-check`) now flags a worker service that decides from a native result; pure composition takes `// finstack-compose: <reason>`.

#### Changed

- `Performance::lookback_returns` takes `Option<Date>` (Python `ref_date=None`, WASM optional `refDate`) and defaults to the last active date, erroring when none is active; it returns `Result`. `LookbackReturns` gains a required `ref_date` stating the date the windows ended on.
- `generate_tornado_entries` (Python `generate_tornado_entries`, WASM `statements_analytics.generateTornadoEntries`) returns `None` / `null` for a full-grid result instead of an error. A full grid has no tornado by construction, so a host no longer checks the mode first.

#### Removed

- The `rate-input` registry item and the UI's `rateColumn`, `rateToWire`, `convertRate`, `formatRate` and `RatePresentation`. Nothing in the registry used them, and they scaled rate units in JavaScript. Display percent is now `formatPercent`.

#### Added

- `models::credit::merton_report` (Python `models.credit.merton_report`, WASM `models.credit.mertonReport`) returns the full Merton report in one call. It owns the KMV default point of an equity source and the default master scale, so hosts cannot differ on them. A non-positive horizon now fails the whole report, and a measure rejected for the model is null with its message in `errors` rather than a structured error.
- `price_driver_fields()` (Python and WASM `valuations.instruments.price_driver_fields` / `priceDriverFields`) publishes the mutually exclusive price-driving quote fields. `price_driver_count` reads the same definition, and `InstrumentForm` takes the list through `priceDriverFields` (connect `usePriceDriverFields`) instead of holding a copy.
- `pricer::tranche_metric_field_units(currency)` (Python `tranche_metric_field_units`, WASM `valuations.instruments.trancheMetricFieldUnits`) publishes the unit and order of the scalar `TrancheMetrics` fields. `TrancheAnalytics` requires them as `metricUnits` (connect `useTrancheMetricFieldUnits`).
- `MetricMetadata.coordinates`: for each entry of `components`, the `group` and numeric `value` (tenor in years or decimal strike) that order it on its axis. The UI sorts by these instead of parsing labels.
- `PnlAttribution::pct_of_total_by_bucket()` (Python `PnlAttribution.pct_of_total_by_bucket`, WASM `attribution.pnlAttributionPctOfTotalByBucket`) lists every money bucket with its amount and share of total. `PnlAttributionReport` requires it as `buckets` and always shows the share column; `HorizonReturnReport` requires it as `attributionBuckets`. A bucket added to `PnlAttribution` now reaches the report, which previously hid it behind two JavaScript field lists.
- `risk::evaluate_risk_budget_from_decomposition(decomposition, targets, threshold)` (Python `evaluate_risk_budget_from_decomposition`, WASM `models.factor.risk.evaluateRiskBudgetFromDecomposition`) evaluates a budget against a decomposition in one call, joining component VaR and portfolio VaR in Rust. `usePositionRisk` calls it.
- `ApplicationReport::effective_as_of(as_of)` (Python `ApplicationReport.effective_as_of`, WASM `scenarios.applicationReportEffectiveAsOf`) returns the valuation date after a scenario: the time roll's new date, else `as_of`.
- `InstrumentCashflowEnvelope::calendar_year_ladder_by_currency()` (Python `InstrumentCashflowEnvelope.calendar_year_ladder_by_currency`, WASM `valuations.instruments.calendarYearLadderByCurrency`) returns one `CurrencyLadder` per row currency over `native_pv`, so a host no longer partitions the flows or picks the PV column. `useCashflowLadder` calls it.
- `pricer::tranche_solve_field_units()` (Python `tranche_solve_field_units`, WASM `valuations.instruments.trancheSolveFieldUnits`) publishes the units of the break-even CDR, discount margin and `OasResult` fields. `TrancheAnalytics` requires them as `solveUnits` (connect `useTrancheSolveFieldUnits`); `num_paths` now reads "paths".
- `statements::types::ForecastParameters`, published as the `forecast_parameters` schema, states each forecast method's parameters in the wire shape of `ForecastSpec`. The workbench forecast editor renders it with `SchemaForm` instead of a per-method field table, so its field labels are now the Rust parameter names and optional fields appear behind Add.

### UI: schema forms hold errors until an edit or a submit

#### Changed

- `SchemaForm` holds a field's validation issue until an edit touches its path or submit is attempted, and the first attempt shows them all. Choosing a union branch, adding an optional term or adding an array row no longer counts as an edit, so these actions no longer mark the field dirty. A form with `actions={false}` has no submit to attempt and shows its issues as before.

### Statements: rollup methods declared per line

#### Changed

- `StatementResult` has a required `periods` field (Python `StatementResult.periods`): the model's periods for an evaluated result and the target periods for a rollup, each actual only when every source period is. Empty only for hand-built results. JSON without it no longer deserializes.

#### Added

- `NodeSpec.rollup` (Rust `NodeSpec::with_rollup`, Python `NodeSpec(..., rollup=...)`, WASM through the JSON model): each statement line declares its rollup method on the node. `StatementResult::rollup` resolves a line as its entry in `RollupSpec::methods`, then its declaration, then `sum`, so an empty spec gives every host the same numbers. A line resolving to `formula` with no formula is an error naming the node. `RollupMethod` moved from `statements::evaluator` to `statements::types`.
- `ModelBuilder::rollup(node_id, method)` and `MixedNodeBuilder::rollup(method)` (Python `rollup`, WASM `rollup`) declare a line's method from the public builder, so no line has to drop to `NodeSpec` and `insert_node`.
- `RollupSpec::default_for(&model, frequency)` (Python `RollupSpec.default_for`, WASM `statements.rollupSpecDefaultFor`) lists the declared methods so a host can seed its choices. The tag rule it briefly carried is gone: `balance_sheet`, `ratio` and `metric` tags no longer choose a method anywhere, so a model that relied on them sums until its lines declare `rollup`. The statements workbench no longer decides in JavaScript, and it now sends an explicit `sum` so choosing Sum overrides a line's declaration.

### Analytics: one path per capability

#### Changed

- Python and WASM: an unknown `benchmark_ticker` in the `Performance` constructors (Python `Performance()`, `from_arrays`, `from_returns`, `from_returns_arrays`; WASM `new Performance`, `fromReturns`) and in `reset_bench_ticker` / `resetBenchTicker` raises `KeyError` (WASM kind `not_found`), not `AnalyticsError` (kind `validation`). A failed `reset_bench_ticker` leaves the benchmark unchanged.
- `gain_to_pain` and the `PeriodStats` payoff and profit ratios return `NaN` when a sum or a compounded bucket growth overflows `f64`; they previously returned `+inf` or `0.0`.
- The `multi_factor_greeks` tracing span and events carry the target `finstack_quant_analytics::multi_factor` instead of `finstack_quant_analytics::benchmark`.
- Python `Performance.lookback_returns` and `period_stats`, and WASM `lookbackReturns` and `periodStats`, take the core `FiscalConfig` handle (`fiscal_config` / `fiscalConfig`) instead of the `fiscal_year_start_month` / `fiscal_year_start_day` integers. An omitted config is Rust `None`: a calendar-year FYTD window, and Gregorian periods with ISO weeks for `period_stats`. An out-of-range fiscal start is now a `ValueError` from the `FiscalConfig` constructor, not an `AnalyticsError`.

#### Removed

- Core `FiscalConfig::from_parts(start_month, start_day)`, which filled an omitted half of the fiscal start. The bindings take the `FiscalConfig` handle now; build one with `FiscalConfig::new` or use `FiscalConfig::default()` (calendar year).

### Valuations: one path per capability

#### Changed

- Structured credit has one per-tranche API: `tranche_metrics(deal, tranche_id, market, as_of, market_price_pct, metrics)` (was `calculate_tranche_metrics`, and absorbs `value_tranche_with_metrics` / `TrancheValuation`). `TrancheMetrics` renames `price_pct` → `clean_price_pct`, `modified_duration` → `effective_duration`, `convexity` → `effective_convexity`, and gains `dirty_price_pct`, `accrued`, `ytm` and requested registry `metrics`. The other tranche analytics are `tranche_oas`, `tranche_discount_margin`, `tranche_breakeven_cdr` and `tranche_scenario_table` in Rust and Python (was `structured_credit_tranche_*`) and `trancheMetrics` etc. in WASM (was `structuredCreditTranche*`).
- WASM: the `valuations.fx` namespace is folded into `valuations.instruments`, and FX TypeScript types take their Rust names (`FxForward`, `FxOption`, ...).
- `X::builder()` is the one construction entry point: `#[derive(FinancialBuilder)]` no longer emits `XBuilder::new()`, and the `*FutureOption::new`, `EquityOption::new`, `FxSpot::new` and `TrancheBuilder::new` constructors are gone. `PrivateMarketsFund::new` returns `Result`; `CdsTranche::new` runs the full validation.
- `EquityOptionParams::new` defaults settlement to Cash (was Physical), matching the instrument's serde and builder default.
- `CashflowSpec::fixed_rate`, `floating_bp` and `floating_with_reset_lag` are gone; use `fixed` and `floating(.., reset_lag_days: Option<i32>)`.
- Commodity forwards pay on maturity plus the convention's settlement days on a registered exchange calendar (NYMEX, COMEX and CBOT on `cme`, ICE Brent and LME on `gblo`, power on the new `nerc` calendar), so PV and cashflows discount to that payment date.
- MBS Monte Carlo OAS takes its path count and seed from `model_config` (`mc_paths`, `mc_seed`) like the other MC pricers.
- Ten instruments (FX spot, forward, swap, NDF, quanto option; equity TRS, DCF, cliquet, autocallable; real-estate asset) deserialize with `#[serde(remote = "Self")]` and `validate_on_deserialize!` instead of hand-written `*Unchecked` mirrors; their published schema property docs now come from the real structs.
- `BrentSolver::solve_fallible` propagates objective errors; YTM, Z-spread and DM now report the pricer's error instead of the solver's.
- Missing-metric errors use the metric's wire id (`metric:z_spread`).
- Python docstrings come from the `.pyi` stubs for the converted modules (`valuations.market`, `valuations.composite`, the typed instruments and every domain's `schema`); `finstack_quant.valuations.{instruments, composite, market}` are the compiled modules (the `.py` re-export shims are gone).
- Stricter edge cases where duplicate code paths disagreed: an FX variance swap with no return interval is an error, commodity Black-76 rejects degenerate inputs, a configured but missing FI-TRS index yield is NotFound (Python `KeyError`), out-of-range SMM/MDR conversions error, `FxOption::validate` rejects a non-finite or negative strike, and a quanto whose `fx_spot_id` scalar is missing fails instead of using the FX matrix.

#### Removed

- Wire fields and variants that changed no number: `ClawbackSpec.settle_on` and `ClawbackSettle` (clawback settles at fund end), `CdsOption.exercise_style` and `premium_settlement_date`, `CommoditySpotOption.{convention, premium_settlement_days}`, `VolatilityIndexFuture.discount_curve_id`, `BermudanSchedule.notice_days`, and `YieldCompounding::TreasuryActual`. JSON carrying these fields is rejected.
- Always-zero metrics: repo `collateral_haircut01` / `collateral_price01` and CDS tranche `tail_dependence`.
- Setters that shadowed builders or public fields (swaption, cap/floor, IR future, Bermudan schedule, basis swap, structured credit, pool asset, tranche, FX spot, CDS index and option, `ValuationResult::with_covenant(s)`).
- Dead public API with no callers, including `extract_risk_factors`, `ListedDeliveryObligation`, `CdsPricerConfig`, the CDS index `*_detailed` results, `StructuredCredit::{generate_cashflows, apply_deal_defaults}`, `BasketCalculator`, `CompositeInstrument::new`, `instrument_cashflows_json` and `format_bucket_label_cow` (`format_bucket_label` returns `Cow`).
- Python `ValuationResult.{price_decimal, metric_keys, metric_count}`, the composite JSON twins `execution_trades_json` / `trades_json` / `instrument_json` (`CompositeHistoryResult.row` reads a history row), and WASM `weightingMethodFixedQuantity`, `weightingMethodNotionalWeighted`, `rebalanceRuleManual` and the FX bare-spec constructor.

### Statements: one path per capability

#### Changed

- Gaussian Monte Carlo forecasts retain their sampled shocks directly, preserving correlation when small increments round away at large levels. Zero-volatility nodes remain ineligible as stochastic correlation peers.

- Capital-structure residual scaling warnings use `ResidualScaleMismatch { applied_ratio }` (`residual_scale_mismatch` in JSON), replacing the inaccurate `ScaleClamped` warning and its obsolete fields. Cashflow scaling is unchanged.

- Capital-structure runtime state, dated principal claims, and waterfall execution are crate-private. The evaluator owns their lifecycle; the unused cumulative-principal accumulator and redundant waterfall period argument are removed.

- `PikToggleSpec.target_instrument_ids` is a required list across Rust, Python, and JSON. Missing and null target lists are rejected; validation requires at least one borrowing-debt target.

- Waterfall failures leave capital-structure runtime state unchanged. Successful allocations commit balances, PIK state, and carried claims together.

- Accounting identity checks report period-level error findings when sums, differences, tolerances, or materiality calculations overflow. They publish no non-finite comparison payload for that period and continue checking later periods.

- `CapitalStructureCashflows::get_component(component, instrument_or_total, period_id)` replaces the 16 per-component and total getters in Rust and Python; WASM exposes `capitalStructureCashflowsGetComponent`. Instrument lookups retain native currency and `total` reads the reporting-currency aggregate.

- `Evaluator::evaluate_prepared` evaluates a model's capital structure exactly as `Evaluator::evaluate` does (an empty market as of the first period's start), so prepared evaluation now yields `cs_cashflows` and `cs.*` values. Before, it skipped the capital structure.
- `ModelBuilder::with_builtin_metrics` no longer overwrites a node the model already defines with the same id.
- `ModelBuilder` has one mutable configuration API: setters return `&mut Self` or `Result<&mut Self>` and rejected setters preserve the accumulated model. `build` and `mixed` consume the builder; `MixedNodeBuilder::build` returns its parent builder. The consuming setter and `try_*` twins are removed. `ModelBuilder::new` is the construction entry point, and `build` rejects a model without a timeline.
- The statements-analytics entry points take the names the bindings already used: `run_sensitivity`, `run_variance`, `variance_bridge`, `explain_formula`, `render_check_report_text`/`_html`, `evaluate_dcf` (was `evaluate_dcf_with_market`). The engine structs behind them are private.
- `dcf_sensitivity` takes no market argument (Rust, Python and WASM).
- Each statements and statements-analytics item has one public path: internal modules (`checks::{suite,traits,types,helpers}`, `dsl::{ast,compiler,parser}`, `capital_structure::waterfall`, `registry::dynamic`, `evaluator::formula`, `adjustments::{engine,types}`, `forecast`, and the analysis submodules) are private, with their public items re-exported at the parent. `NormalizationEngine` is replaced by `adjustments::normalize` and `adjustments::merge_into_results`.

#### Removed

- Wire fields, variants and types that had no effect: `DcfOptions.discount_curve_id`, `VarianceRow.driver_contribution`, `EvalWarning::NaNPropagated`, `EclRequest`, `EclStageRequest`, `ExposureEclResult` and the `ecl::portfolio` module, and the toggled-PIK interest path in `calculate_period_flows`.
- Forwarders and dead analysis API: `EclEngine`, the `config()` accessors, the comps `extract_metric`/`subject_metric` and `Multiple::is_*`/`label`, the analysis `forecast_covenant` forwarder, `VarianceReport::to_table`/`is_empty`, and `statements::formula`.
- Python `normalize_json` and WASM `normalizeJson`; Python `explain_formula_text`, `pl_summary_report_text` and `validate_scorecard_config`.
- The 20 WASM constructor functions that only built a plain object (`forecastSpec*`, `adjustment*`, `terminalValueSpec*`, `sensitivityConfigAddParameter`). Pass the object literal instead, e.g. `{ method: 'growth_pct', params: { rate: 0.05 } }`.

### Cashflows: one path per capability

#### Changed

- `CFKind`, `CashFlow` and `CashFlowAccrual` bind where Rust defines them: Python `finstack_quant.core.cashflow` (was `finstack_quant.cashflows.primitives`) and WASM `core.cfKindParse` / `core.cfKindIs*` / `core.cashFlowGetBalanceDate` / `core.cashFlowValidate` (were under `cashflows`).
- `CashFlowSchedule::builder()` is the only builder entry point. `schedule_from_dated_flows` / `schedule_from_classified_flows` validate their rows and return `Result`. Python and WASM schedules built from host parts are validated.
- `pv_by_period` drops its unused day-count argument (Rust, Python, WASM); the PV path rejects flows in a currency other than the requested base.
- `weighted_average_life_from_principal` moves from `builder` to `aggregation`. `CFKind::is_principal_repayment()` names the repayment kind set used by schedule WAL, principal-repaid aggregation and statements.
- Accrual items and `PeriodAggregation` are reached through `accrual::` and `aggregation::` only; `PrincipalEventSpec` is exported from `builder`, and `MarginStepSpec` / `PaymentStepSpec` from the crate root. `WEEKENDS_ONLY_ID` lives in `core::dates`.
- `FloatingRateSpec::DEFAULT_GEARING`, `DEFAULT_GEARING_INCLUDES_SPREAD` and `DEFAULT_RESET_LAG_DAYS` are public; the Python constructor uses them. Fee specs default their business-day convention through serde like `ScheduleParams`.
- Term-loan call exercise builds its outstanding path and accrual indexes once per schedule, not on every tree step.

#### Removed

- `finstack_quant_cashflows::primitives` (use `finstack_quant_core::cashflow`).
- `CashFlowSchedule::npv` (use `finstack_quant_core::cashflow::npv` over `dated_flows()`), the `IntoIterator` impls on `CashFlowSchedule` (use `into_flows()` / `get_flows()`), `PeriodAggregation::into_inner`, and the six `CashFlowBuilder::get_*` getters (the builder implements `Display`).
- `builder::emit_inflation_coupons` (inlined at the inflation-linked bond) and `AssetPool::wal_from_cashflows`.
- `clamped_smm_to_cpr`, `clamped_mdr_to_cdr`, `psa_to_cpr` and `cdr_2pct` (Rust, Python, WASM), and the inert SDA registry record (`SDA_PEAK_CDR` replaces it).
- Host `from_parts` constructors, `DateContext`, `valuations::__private`, the valuations re-exports of cashflows types, and the cashflows crate-root re-exports of accrual items.

### Statements: scenario forecast overrides, rollups, capital-structure scenarios

#### Added

- `ScenarioDefinition.forecast_overrides` replaces a node's whole `ForecastSpec` in a scenario: the method and every parameter (growth rates, curves, seeds, volatilities, external series, bounds). Child scenarios replace a parent's spec for the same node, and explicit values still win (`Value > Forecast > Formula`). Python `ScenarioSet` accepts a `ForecastSpec` as an override value.
- `StatementResult::rollup(&model, &RollupSpec)` rolls results up to a coarser frequency (monthly into quarterly, semi-annual or annual; quarterly into semi-annual or annual; semi-annual into annual; fiscal periods keep their `FY` labels). Nodes sum by default; `period_end` nodes take the last source value and `formula` nodes re-evaluate their formula on the rolled-up values. Every target period must be complete. Python `StatementResult.rollup` / `RollupSpec`; WASM `statements.statementResultRollup`.
- `evaluate_scenario_set`, Python `evaluate_scenario_set` and WASM `evaluateScenarioSet` each accept an optional context. Supply market, pricing date and observation cutoff together. Use `full_snapshot` to read every observation with a supplied market.

#### Changed

- `Evaluator::evaluate` (and Rust `evaluate_scenario_set`, Python `evaluate_scenario_set`, WASM `evaluateScenarioSet`) evaluates a model's capital structure from an empty market as of the first period's start, so fixed-rate debt yields `cs_cashflows` and `cs.*` values. Instruments that need market data (floating coupons, swaps, caps, swaptions) now fail with a missing-data error naming the instrument (Python `KeyError`) instead of being skipped silently; evaluate those with `evaluate_with_market`. `evaluate_prepared` still skips the capital structure.
- Python `ScenarioResults.to_arrow(metrics)` returns the native Arrow scenario comparison table.
- Formula checks report a period whose same-period input is missing or non-finite, or whose formula consumes a non-finite value (a `lag` before the first period), as a `warning` "insufficient data" finding that does not fail the check. Such periods previously failed with the configured severity, or aborted the suite when a value was missing. A division by zero over finite inputs still fails.

### Valuations: verified pricing and risk fixes

#### Fixed

- Rates: the default Black cap/floor pricer and the Hull-White cap/floor pricer now subtract an unsettled premium, as `CapFloor::base_value` does; registry prices were gross before. CMS option `Vanna` no longer errors on seasoned options and uses the ATM vol in the convexity adjustment, as the pricer does. `XccySwap::validate` rejects same-currency legs for every swap, not only MtM-resetting ones. Bermudan `ExpectedExerciseTime` is published by the pricer: under the LMM pricer it now errors instead of silently building a Hull-White tree.
- Fixed income: `Bond::metrics_equivalent` converts PIK coupons to cash for step-up, floating and amortizing step-up bonds (it handled only fixed), so their spread and yield metrics are on a cash basis. Convertible `parity`, `conversion_premium` and the conversion-value metric reject a spot price quoted in a currency other than the bond's.
- Credit: the `CdsIndex`, `CdsOption` and `CdsTranche` registry pricers report a missing curve as missing market data (Python `KeyError`) rather than a model failure.
- FX: `FxBarrierOption` and `QuantoOption` vega, vanna and volga bump the implied-volatility override when one is set (they returned 0 or failed). `FxBarrierOption` delta, gamma and vanna work when spot comes from the FX matrix (no `fx_spot_id`). `QuantoOption` vega is a central difference (was one-sided).
- Exotics: a missing curve on `AsianOption`, `BarrierOption`, `LookbackOption` and `QuantoOption` raises `KeyError` instead of `ValueError`. Lookback and expired-barrier spot reads reject a spot price in another currency. Lookback and range-accrual `Rho` reprice with the requested model (a non-default model previously mixed with the default) and are central discount-curve bumps.

### Structured credit: scenario-shock consistency and dead-code removal

#### Fixed

- Pricing a `StructuredCredit` through the registry with `ModelKey::StructuredCreditStochastic` and a `scenario_price_shock_decimal` now shocks the `ValuationDetails::StructuredCreditStochastic` payload (npv, clean/dirty price, standard error, confidence interval, tranche PVs) and the `pv_std_error` / `tranche_npv::<id>` measures once, as `price_stochastic_with_mode` does. Before, only the headline value was shocked.

#### Changed

- `calculate_tranche_metrics` takes a floating tranche's discount margin from the z-spread it already solved instead of re-running the deal waterfall; the ±5000 bp bound still applies. `Severity01` is computed as `-Recovery01` from the same two repricings (bit-identical to before), so requesting both reprices twice instead of four times.

#### Removed

- Unused public structured-credit items: `cmo::tranches::pac_support::allocate_pac_support`, `structured_credit::PaymentMode`, and the constants `MONTHS_PER_YEAR`, `QUARTERLY_PERIODS_PER_YEAR`, `PERCENTAGE_MULTIPLIER`, `MIN_PREPAYMENT_RATE` and the function `pool_balance_cleanup_threshold()` (the simulation reads the threshold from the assumptions registry). `BASIS_POINTS_DIVISOR` stays.

### Valuations metric registration cleanup

#### Changed

- `register_metrics!` takes an optional `custom: [("id", calculator), ...]` list registered under `MetricId::custom`, after the `metrics` list. Metric ids, applicability and values are unchanged.
- `finstack_quant_valuations_rates::{cms_common, forward_swap_rate, cms_swap::pricer}` are `pub(crate)`; nothing outside the crate used them. `cms_option::pricer` and `cms_option::replication_pricer` stay public.

#### Removed

- `FxSpot::new_t1` (use `FxSpot::new(..).with_settlement_days(1)`), `Ndf::effective_fixing_source` and `Ndf::with_quote_convention` (use the builder's `quote_convention`).
- `InstrumentPricingOverrides::with_bk_sigma` and `with_bk_mean_reversion`; set `model_config.bk_sigma` / `model_config.bk_mean_reversion` directly.

### Statements: formula grammar and runnable-model validation follow the accepted contracts

Formulas (STATEMENTS-CONTRACTS-004): `cumsum`, `cumprod`, `cummin`,
`cummax`, `std`, `var` and `median` take exactly one argument; a negative
literal offset to `lag`, `shift`, `diff`, `pct_change` or `growth_rate` is
rejected at compile time; an identifier needs nonempty dot-separated segments
(`a..b` and `a.` are rejected); canonical rendering writes logical negation as
`!`, so `parse_formula("not a > b")` returns `"!(a > b)"`; and `dsl::compile`
validates a caller-built `StmtExpr` (finite literals, names, arity, 256 terms,
320 levels) before lowering it.

Models (STATEMENTS-CONTRACTS-001): a period plan must be canonical and
contiguous, each period with the exact bounds of its identifier (core gains
`PeriodPlan::validate_canonical`), so gapped plans, business-day grids and
re-bounded periods are rejected. A node ID follows the formula identifier
rules (no hyphens or spaces). A `value` node takes observations only and a
`calculated` node needs a formula; attach a forecast to a `mixed` node.
Observations must be finite: leave a missing cell out instead of storing NaN.
Build and load now reject a formula that references an unknown node (it was a
warning until evaluation) and a model with no node and no capital-structure
instrument, so `with_builtin_metrics` needs every catalogue input defined.
An absent observation on a `value` or `mixed` node evaluates as a missing
cell (NaN) with the new cell source `missing`, where it was an evaluation
error.

### Statements: authoring, imports and point-in-time availability follow the accepted contract

STATEMENTS-CONTRACTS-002. Node ids are unique: `value`, `value_money`,
`value_scalar`, `compute`, `insert_node`, `mixed().build()` and imports reject
a repeated id, a repeated period within one call, and a repeated availability
date, where the last definition used to win. Change an existing node with the
new `replace_node` / `remove_node` builder edits or the atomic
`FinancialModelSpec::apply_edits` (Python `FinancialModelSpec.apply_edits`,
WASM `statements.applyModelEdits`), which takes a batch of named `ModelEdit`s
and commits all or none. `where_clause(node_id, clause)` names its target and
validates the predicate; it no longer applies to the last touched node.

Imports need a timeline: Rust `ModelBuilder::import_observations(columns,
rows)` replaces `resolve_period_columns`, and Python `from_dataframe` no longer
infers periods or takes `actuals_until`. Period labels are unique, may be in
any order, and must belong to the timeline; a missing cell stays missing and a
zero stays a known zero.

Point-in-time evaluation is explicit: `evaluate_with_market(model, market,
as_of, cutoff)` takes `ObservationCutoff::FullSnapshot` or `Through(date)`
(Python and WASM: `"full_snapshot"` or a date as the fourth argument). `as_of`
dates pricing only. A cutoff date needs the model's new `source_snapshot`
identity and an availability date on every observation in an actual period;
the default of "visible at the period's end" is removed. Statements analytics
entry points (`evaluate_dcf`, the orchestrator, scenario sets) read the full
snapshot.

### Statements: every unit resolves before a model runs

STATEMENTS-CONTRACTS-005. A model builds only when every node and formula
resolves to `Scalar` or `Monetary(currency)`. A node with no observations and
no declared `value_type` is rejected (declare it, for example with
`value_scalar(id, [])`); so is a formula whose units nothing anchors. A
declared unit must agree with inference. A corkscrew such as
`lag(balance, 1) + flow` resolves from its flow. The variance of a monetary
series (`var`, `rolling_var`, `ewm_var`) is rejected, where it used to leave
the node's units unknown; use the standard deviation or a same-currency ratio.
A formula that reads a `cs` reference with no resolved currency is the one
case that may still carry unresolved units.

### Statements: cells have distinct states; a masked cell is not zero

STATEMENTS-EVALUATION-001. The evaluator tracks each cell as a value, a
missing observation, a masked cell or an unavailable cell with a reason
(`UnavailableReason`). A false `where` mask now leaves the cell without a
value (status `masked`) where it was `0.0`,
so downstream formulas no longer read a masked cell as zero. A mask that has
no value leaves the cell unavailable. An observation hidden by the observation
cutoff with no forecast or formula is unavailable instead of an evaluation
error. A monetary formula or forecast result that cannot be represented as
`Money` is an evaluation error naming the node and period; it was a warning.

`lag(x, n)` / `shift(x, n)` drop the same-period dependency on `x` only for a
positive integer literal `n`; a zero, non-integer or dynamic offset keeps it,
which can surface a same-period cycle that was previously hidden.

`evaluate_prepared` reuses a plan only for payload changes in existing
observation slots. Adding or removing an observation slot, or changing an
availability date, mask, forecast, formula, timeline or the capital structure,
needs a new `prepare`. Sensitivity and goal seek re-prepare when a shock adds
a slot.

### Statements: results are typed cells; `nodes`, `monetary_nodes` and `node_sources` are gone

STATEMENTS-EVALUATION-013. `StatementResult.cells` is the one result: for each
node and each plan period a `ResultCell` with a `status` (`value`, `missing`,
`masked`, `unavailable`), an exact `Money` amount or finite scalar `value`, a
`reason` for an unavailable cell and the `source` that supplied it. The float
map `nodes`, the parallel `monetary_nodes` and `node_sources` are removed, and
the result JSON changes with them. A result can no longer hold `NaN` or an
infinity. `get` returns a value only for a value cell; `get_cell` returns the
typed cell (WASM `statementResultGetCell`). `get_or` substitutes its fallback
only for a missing observation at a known node and period: an unknown node or
period, a masked cell and an unavailable cell are errors.

The long table has one row per node and plan period with columns `node_id`,
`period_id`, `status`, `value`, `amount` (exact decimal text), `currency`,
`value_type`, `reason` and `source`; `value_money` is gone. The wide table is
a nullable float view over the full period index with each column's units in
its metadata.

`StatementResult::to_dated_schedule` (Python `to_dated_schedule`, WASM
`nodeToDatedSchedule`) no longer takes the model and has no default anchor:
pass `"start"` or `"end"`. It returns one dated typed cell per result period,
gaps included. New `StatementResult::to_pricing_flows` (`to_pricing_flows`,
`nodeToPricingFlows`) reads a monetary node for pricing from a
`PricingFlowSelection`: expected currency, sign convention
(`inflow_positive` or `outflow_magnitude`, negated once), required periods
and anchor; any required period without an amount is an error.

Each result carries `provenance`: model id and content hash, source snapshot,
observation cutoff, valuation date and run id.

### Statements: formulas are checked; division by zero and invalid math fail the run

STATEMENTS-EVALUATION-002. Formulas evaluate on typed values: a finite scalar,
exact money, a Boolean or an unavailable value.

- **Errors, not `NaN`.** Division or remainder by zero, `ln` or `log10` of a
  non-positive number, `sqrt` of a negative number, an overflow, mixed units
  and mixed currencies are evaluation errors naming the node and period. They
  used to give `NaN` and a warning. Guard a denominator that can be zero, for
  example `if(sign(ebitda) > 0, debt / ebitda, 0)`.
- **Unavailable propagates.** A missing, masked or unavailable operand makes
  the result unavailable. `sum`, `mean`, `min` and `max` no longer skip it,
  and the `non_finite_skipped` warning is removed. `coalesce` returns the
  first available value, including zero, and does not recover an error.
  `is_missing` is true only for an unavailable value.
- **Three-valued logic.** `false and x` is false and `true or x` is true
  even when `x` is unavailable, in either operand order; otherwise an
  unavailable operand makes the result unavailable.
- **Boolean controls.** `if`, `and`, `or`, `not` and `where` need a Boolean:
  a comparison, a logical operator or `is_missing`. A number is rejected when
  the model is built (`if(flag, a, b)` becomes `if(flag == 1, a, b)`; a
  `where` clause of `0` becomes `1 == 0`). A Boolean is not a number:
  `(a > b) * x` becomes `if(a > b, x, 0)`. A node whose formula is Boolean
  is published as `1` or `0`.
- **Exact comparisons.** `==` and `!=` compare the represented values; the
  `1e-10` tolerance is gone. Same-currency money compares, adds, subtracts,
  sums and averages as exact decimals.
- **Rounding and clamp.** `round` of money needs its decimal places stated;
  `floor`, `ceil` and one-argument `round` of money are rejected when the
  model is built. The digits of `round` and the offset of `shift` must be
  exact integers. `clamp` with a lower bound above its upper bound is an error.
- **Annualization.** `annualize_rate` takes method `0` (simple) or `1`
  (compound); any other value is an error, as is compounding a rate below
  -100%. An annualization factor must be positive and finite.

### Statements: offsets, changes, growth and reporting windows are exact and typed

STATEMENTS-EVALUATION-003. `lag`, `shift`, `diff`, `pct_change` and the
reporting windows read typed history, so money keeps its currency and exact
amount (`lag(cash, 1) + cash` is exact).

- **Offsets** must be exact non-negative integers. A fractional offset and a
  future read (`shift` by a negative amount) are errors; a negative `shift`
  used to give no value. A slot before the first period is unavailable.
- **`pct_change`** is unavailable for an exactly zero base (reason
  `undefined_base`); a base within `1e-10` of zero used to qualify.
- **`growth_rate`** needs an exact positive lookback, a strictly positive
  base and a non-negative ending value; outside that domain it is
  unavailable (`undefined_base`). A zero ending value is -100%. Daily and
  weekly plans measure years as Actual/365 Fixed, where they used
  Actual/Actual.
- **`ytd`, `qtd`, `fiscal_ytd`, `ttm`** sum only complete windows: a window
  with a missing slot is unavailable, where `ytd`, `qtd` and `fiscal_ytd`
  used to sum the values present. `qtd` follows the fiscal quarter on a
  fiscal plan. `fiscal_ytd` is rejected on a fiscal plan; use `ytd`.

### Statements: historical statistics run on calendar slots

STATEMENTS-EVALUATION-004. Rolling, cumulative, full-history and
exponentially weighted functions read the typed value of each calendar slot.

- **Rolling windows** cover the last `window` calendar slots, where they used
  the last `window` observations: a missing period now occupies a slot.
  `min_periods` must be from 1 through the window (`0` is rejected).
- **Cumulative functions** (`cumsum`, `cumprod`, `cummin`, `cummax`) need
  every slot from the model start; a gap makes the result unavailable, where
  it was skipped. Recover a gap explicitly, for example
  `cumsum(coalesce(x, 0))`. A `cumprod` overflow is an error.
- **Full-history statistics** (`std`, `var`, `median`) add a `gapped_sample`
  warning with the sample and slot counts when periods are missing.
- **`rank`** uses exact ties; the `1e-10` tie band is gone.
- **Money** sums and means are exact, and `std`, `quantile`, `median` and
  `ewm_mean` keep the currency.
- **EWM** takes its correction toggle as a Boolean, `0` or `1`; any other
  value is an error.

### Statements: metric registration pins bindings; imports are atomic and reject conflicts

STATEMENTS-CONTRACTS-006.

- **Conflicts are rejected.** `add_metric_from_registry` and
  `with_builtin_metrics` fail when a node with a metric's name (or a
  dependency's) is already defined differently, and import nothing. A
  pre-existing user node used to win silently. To override a metric, import
  it and then call `replace_node`. A node that holds the same unchanged
  template is shared.
- **Bindings are pinned at registration.** An unqualified reference binds in
  the metric's own namespace, an exact qualified reference (`other.metric`)
  in any namespace, and anything else is a model input. A metric registered
  later does not capture an earlier metric's reference.
  `Registry.get_dependencies` now returns the closure across namespaces and
  through historical references.
- **Registration is atomic** for a document and for the whole built-in
  catalogue: `load_builtins` adds nothing if any built-in identifier is
  already registered.
- **Names.** Namespaces follow the formula identifier grammar and `cs` is
  reserved. A metric may share its name with a function (`mean`): references
  are qualified in the parsed formula, not in its text.
- `StoredMetric` gains `qualified_formula`, `dependencies` and
  `requirements`.

### Statements: bundled earnings use reported costs; margins need positive revenue

STATEMENTS-CONTRACTS-007. **The bundled `fin.*` convention flips.** `cogs`
and `opex` are now the reported costs, with their depreciation and
amortization included; they used to exclude D&A. `depreciation` and
`amortization` are the D&A included in those lines.

| Metric | Was | Now |
| --- | --- | --- |
| `fin.operating_income` | `revenue - cogs - opex - depreciation - amortization` | `gross_profit - opex` |
| `fin.ebit` | `ebitda - depreciation - amortization` | `operating_income` |
| `fin.ebitda` | `revenue - cogs - opex` | `ebit + depreciation + amortization` |
| `fin.ebt` | inlined chain | `ebit - interest_expense` |
| `fin.net_income` | inlined chain | `ebt - tax_expense` |

A model that feeds ex-D&A operating expenses must restate `opex` to include
D&A, or define its own metrics in another namespace. `fin.roe`, `fin.roa`,
`fin.roic` and `fin.roce` drop their separate D&A deductions for the same
reason. `fin.ebitda` now needs `depreciation` and `amortization` inputs.

The four margins and two cost ratios are `ratio(numerator, revenue)`: they are
unavailable when revenue is zero or negative (`undefined_base`) or missing,
where a zero revenue used to give no value or fail the run.

New formula function `ratio(numerator, base)`: a decimal ratio over a strictly
positive base in the same units, unavailable for a non-positive base. The
reason `undefined_change` is renamed `undefined_base`.

### Statements: one typed forecast specification; seeds are exact strings on the wire

STATEMENTS-CONTRACTS-003. `ForecastSpec` is now a closed typed enum (a method
with its typed parameters) and replaces the free-form parameter map.
`ForecastParameters` is renamed `ForecastSpec`; `ForecastSpec::parameters()`
and the public `method` / `params` fields are gone (`method()` and `params()`
are accessors, `from_params` and `with_param` build checked specifications).
The schema `forecast_parameters` is renamed `forecast_spec`.

- **Rejected on read.** An unknown, duplicate, `null` or method-inapplicable
  field fails when the document is read or the parameter is set, where it
  used to fail when the forecast ran.
- **No default choices.** `time_series` needs its `method`, `bootstrap` its
  `mode`, and `fade_to_target` its `shape`. The constructors take them:
  `ForecastSpec.time_series(history, "linear")`,
  `ForecastSpec.bootstrap(history, "growth", seed)`,
  `ForecastSpec.fade_to_target(target, "linear")`.
- **Seeds are exact.** In JSON a seed is a canonical decimal string
  (`"seed": "42"`); a JSON number is rejected, including an integer-valued
  float. Rust and Python pass an integer. Only stochastic methods take one.
- **Static checks at build and load**, even when observations cover every
  forecast period: finite numbers, `min` not above `max`, non-negative
  standard deviations, `half_life` only with the exponential fade, smoothing
  factors only with the exponential trend, a moving-average `window`, a
  growth curve with one rate per forecast period, override keys that are
  periods of the model, and a correlation peer that is another stochastic
  forecast node.

### Statements: one forecast suffix per node, an explicit base and recorded clipping

STATEMENTS-EVALUATION-005. A forecast is generated once per node and run over
the model's forecast periods, one step per period.

- **Base.** A method that steps from a level (`growth_pct`, `curve_pct`,
  `fade_to_target`, `normal`, `log_normal`, `mean_reverting`, `bootstrap`)
  takes an optional `start` level. Without it the base is the visible value
  in the period just before the first forecast period. A forecast with
  neither is unavailable with reason `missing_forecast_base`, where it used to
  search further back or fail the run.
- **Explicit values do not restart the forecast.** A value published in a
  forecast period replaces that cell only; later cells follow the same
  recurrence, seasonal phase and draws. A model whose periods are all
  forecast periods needs `start`, since an explicit value in a forecast
  period is no longer a base.
- **Hidden actuals.** An actual hidden by the observation cutoff is
  unavailable (`hidden_by_cutoff`); it is not forecast, and the forecast that
  follows it has no base.
- **Bounds.** `min` / `max` clip the published value only, for every method;
  later steps build on the unclipped level. Each clipped cell adds a
  `forecast_clipped` warning with the raw and published values.

### Statements: signed growth, keyed override carry and exact fade targets

STATEMENTS-EVALUATION-006.

- **Override keys are canonical.** An `override` forecast key must be the
  canonical text of its period (`"2025M02"`, not `"2025m2"`); another
  spelling is rejected when the model is built.
- **Override without a base.** Slots before the first key carry the base
  when there is one and are otherwise unavailable (`missing_forecast_base`);
  the run no longer fails.
- **Fades.** Linear and geometric fades return the exact target in the final
  period. The geometric fade interpolates log magnitudes, so extreme
  endpoints no longer overflow. A geometric fade to zero, a `start` across
  zero from the target and an exponential fade without `half_life` are
  rejected when the model is built.
- **Growth.** Rates below -100% flip the sign of the level, as before; the
  log advisories about negative bases and large rates are removed.

### Statements: stochastic forecasts on versioned random streams

STATEMENTS-EVALUATION-007. **Every seeded forecast value changes**: normal,
log-normal, mean-reverting and bootstrap forecasts, single-run and Monte
Carlo, now draw from a stream derived from a versioned key (the seed, the
node, the evaluation mode, and the run seed and path on a Monte Carlo path).
Re-pin any stored stochastic numbers.

- **Replay.** A single run records `provenance.forecast_streams`: per
  stochastic node the `seed`, `stream_version` and the PCG64 `state` and
  `stream` (decimal strings), enough to replay its draws.
- **Log-normal.** The step is taken in log space with no exponent clipping.
  A level that is not finite and strictly positive is an error (it used to be
  clipped, or underflow to an absorbing zero); a positive subnormal is valid.
  A `start` level must be strictly positive.
- **Bootstrap.** Index draws are unbiased. Growth mode needs strictly positive
  history, `start` and base; fewer than two history levels fail at build.
- **Zero volatility.** A zero `std_dev` is the deterministic transition and
  consumes no draws.
- **Mean reversion.** `reversion_speed` outside `(0, 1]` fails at build.

### Statements: correlated forecasts need Monte Carlo and no longer depend on node order

STATEMENTS-EVALUATION-008.

- **Breaking: ordinary runs.** `Evaluator.evaluate` on a model with a non-zero
  forecast `correlation` now fails with an error naming Monte Carlo; it used
  to ignore the correlation. Use `evaluate_monte_carlo`, or set the
  coefficient to zero.
- **Order.** A correlated node no longer needs its peer declared or evaluated
  first; the helper formula that forced the order (`peer * 0 + ...`) is not
  needed.
- **Build checks.** A non-zero correlation needs a positive `std_dev` on both
  nodes, and peer cycles are rejected.
- **Exact cases.** A zero coefficient is an uncorrelated node (same draws);
  `1` copies and `-1` negates the peer shock exactly.
- New unavailable reason `missing_peer_shock`.

### Statements: trend forecasts check their parameters at build

STATEMENTS-EVALUATION-009.

- **Rejected at build.** An exponential trend without `alpha` and `beta`, a
  smoothing factor of exactly 1 (the range is the open interval), a history
  of fewer than two observations and a moving-average `window` longer than
  the history now fail when the model is built; they used to fail when the
  forecast ran, and a smoothing factor of 1 passed the build.
- **Numerics.** The linear trend is fitted on centered and scaled
  coordinates with compensated sums, so a small slope at a large level is
  kept; moving-average windows of extreme finite levels no longer overflow.
  Ordinary results change only in the last digits.

### Statements: seasonal forecasts state their multiplicative domain

STATEMENTS-EVALUATION-010.

- **Rejected at build.** A seasonal history shorter than two complete
  seasons, and multiplicative `growth` at or below -1, fail when the model is
  built.
- **Multiplicative mode.** The trend must be non-zero with one sign and every
  observation must share it or be exactly zero. A wholly negative series is
  now accepted; an observation against the trend's sign is rejected, where
  it used to produce a negative factor.
- **Edges.** Edge trend slopes are used as computed; slopes below 1e-10 were
  snapped to zero. The log advisory comparing the history with the node's
  last actual is removed.

### Statements: bond and swap construction helpers removed

STATEMENTS-CAPITAL-001. **Breaking.** `ModelBuilder.add_bond`,
`add_bond_with_convention`, `add_swap` and `add_swap_with_conventions`
(`addBond`, `addBondWithConvention`, `addSwap`, `addSwapWithConventions` in
WASM) are removed, with the `BondConventionParams`, `SwapParams` and
`SwapConventions` types and their schemas. Build the instrument through its
own Valuations API and attach it:

```python
bond = Bond.fixed("SENIOR", Money(1_000_000.0, usd), 0.05, issue, maturity, "short_front", "USD-OIS")
builder.add_debt("SENIOR", bond)
swap = InterestRateSwap.from_conventions({...})
builder.add_debt("IRS", swap)
```

`Bond.fixed` uses the same US corporate conventions `add_bond` did.
`InterestRateSwap.from_conventions` takes its conventions from the named
index, which may differ from the fixed semi-annual 30/360 against quarterly
ACT/360 legs `add_swap` used; author the legs explicitly where they matter.

### Statements: capital cash is classified by name and sign; distress cash is reported

STATEMENTS-CAPITAL-002.

- **Distress cash.** Recoveries, accrual paid on default and protection
  payments are reported in `cs_cashflows.distress_cash`: per period, each row
  has its instrument, payment date, kind and the company's signed amount.
  They are outside debt service, totals and the waterfall. They used to be
  dropped with a `cashflow_ignored` warning, which is removed.
- **Rejected instead of ignored or absolute-valued.** A cashflow kind with no
  capital-structure classification (margin, collateral, unknown) fails the
  run. A fee or repayment row that is a company receipt fails instead of
  being counted as a claim. An empty or reversed reporting period fails
  before a schedule is read. A zero opening balance in another currency than
  the schedule's fails.
- **Inflation coupons** are netted with the other coupons; they used to be
  ignored.
- **PIK** is its signed principal effect, so a correction reduces the
  capitalized total.
- **Rust.** `calculate_period_flows` takes a supplied schedule as
  `SuppliedSchedule { schedule, perspective }`
  (`SuppliedSchedule::holder(&schedule)` for the canonical form).

### Statements checks: exact by default, four outcomes, verified results

STATEMENTS-CONTRACTS-014. **Breaking.**

- **Tolerance.** `CheckConfig` defaults are `default_tolerance = 0` and
  `default_relative_tolerance = 0` (they were `0.01` and `1e-9`): an identity
  must hold exactly unless a tolerance is stated. State one where floating
  point noise matters, for example
  `CheckConfig(default_tolerance=0.01, default_relative_tolerance=1e-9)`.
- **Outcomes.** `CheckResult.passed` is replaced by `outcome` (`pass`,
  `fail`, `incomplete`, `unevaluated`) and `evaluated`; `CheckReport` gains
  `outcome`, and its summary `incomplete` and `unevaluated`. A check that
  lacked required data is incomplete, and an empty suite or a check with
  nothing to examine is unevaluated; neither is a pass. Python
  `CheckReport.passed` is true only for the outcome `pass`, and
  `to_dataframe()` has `outcome` and `evaluated` in place of `passed`.
- **Filters.** `min_severity` and `materiality_threshold` hide advisory
  findings only. Error-severity findings, coverage findings (new
  `CheckFinding.coverage`) and comparisons are always reported.
- **Identifiers.** A suite with two checks of one identifier is rejected.
  `CheckSuiteBuilder::build`, `CheckSuite::merge` and the analytics suite
  factories return `Result`; a merge needs equal configurations.
  `TrendCheck` has a required `id`, and the credit suite's non-finite check
  is `credit_inputs_non_finite`.
- **Supplied results.** Results passed to a check run must be an evaluated
  run of the same model; hand-built or stale results are rejected. Rust
  `CheckSuite::run_model` takes the requested observation cutoff.

### Statements checks: accounting identities reconcile every period from explicit openings

STATEMENTS-CONTRACTS-010, -011 and -012. **Breaking.**

- **Openings.** `cash_reconciliation` and `retained_earnings_reconciliation`
  need `opening_balance: {"date", "value"}` dated at the first period start,
  and reconcile every period including the first (they used to start in the
  second). `ThreeStatementPolicy` takes `opening_cash` and
  `opening_retained_earnings`; without them that roll-forward, and the
  suite, is incomplete.
- **Cash adjustments.** `cash_reconciliation.adjustment_nodes` lists signed
  FX and cash-scope adjustments.
- **Rejected as configuration errors.** An unknown node, an account listed
  twice or in two groups, only one or two of CFO/CFI/CFF, and a negative
  dividend magnitude (select `inflow_positive` for signed dividends). These
  used to warn and skip.
- **Incomplete, not skipped.** A period with a missing input is a coverage
  finding naming the nodes, and the check is `incomplete`.
- **Arithmetic.** Money is summed exactly and scalars with compensated sums;
  references have no floor. A sum that cannot be represented is an error
  instead of a failed finding.

### Statements capital: fee rebates, repayment refunds and funding amounts

- A fee row or repayment row that is a company receipt is reported as a
  receipt: `fee_rebates` and `repayment_refunds` on the cashflow breakdown.
  Such a row used to fail the evaluation (STATEMENTS-CAPITAL-002).
- The breakdown of a borrowing reports `funding_proceeds`, the signed company
  cash of funding settled in the period, apart from `funding_principal`, the
  principal that funding established.
- All four are selectable as `cs.<component>.<scope>` and appear in the
  capital long tables.

### Statements capital: dated sweeps with arrears, PIK notice periods

- `EcfSweepSpec.payment_lag_days` (optional) makes the measured sweep a dated
  obligation due that many days after the close of the measured period. It
  is paid in the period that contains its due date, oldest first, and what
  cannot be paid is carried as arrears. `PrepaymentOutcome` gains `carried`:
  the part of `unpaid` carried forward (zero without a lag, as before)
  (STATEMENTS-CAPITAL-007).
- `PikElectionSpec.notice_days` (default 0): an election takes effect at the
  first coupon period starting at least that many days after the close of
  the period that observed the metric (STATEMENTS-CAPITAL-008).

### Statements capital: contractual PIK toggles count in the forecast exercise

- A PIK toggle recorded on a term loan (`covenants.pik_toggles`) that is in
  force when the forecast begins is PIK in force for the modeled exercise: a
  metric at or above the threshold ends it at the next coupon period, after
  the election's minimum number of coupon periods counted from the toggle's
  date. The exercise used to read only its own elections, so such a loan
  stayed PIK (STATEMENTS-CAPITAL-008).

### Loans: scheduled principal after a posting

- A revolving credit's contractual repayment dated after a principal posting
  repays what is left of the drawn balance; it used to fail the rebuild when
  a sweep had left less than the scheduled repayment.
- A term loan's amortization is capped at the principal outstanding
  including capitalized interest, in exact decimal arithmetic. On a loan
  that capitalizes interest a capped amortization used to stop at the funded
  balance and leave the capitalized interest to maturity.

### Statements capital: exact table amounts, typed host lookup

- `CapitalStructureCashflows::to_table` and `to_totals_table` (Python
  `to_dataframe` / `to_totals_dataframe`) report each amount twice: `value`,
  its float view, and `amount`, the exact amount as decimal text. `amount`
  used to be the float (STATEMENTS-CAPITAL-009).
- Python `CapitalStructureCashflows.get_money(component, scope, period_id)`
  and WASM `capitalStructureCashflowsGetMoney` return a component as exact
  money, the typed twin of `get_component`.

### Statements checks: typed comparisons, coverage in the analytics checks

Breaking, with no compatibility path (STATEMENTS-CONTRACTS-014).

- `CheckComparison` records `actual`, `expected`, `difference` and
  `tolerance` as typed values: a number for a scalar, `{amount, currency}`
  for money. `difference` is a recorded field (the exact residual), not a
  method, and the verdict is judged on the exact values.
  `CheckComparison::from_floats` builds one from float views in one unit.
- `Materiality.relative_pct` is optional: absent when the percentage is
  undefined (a zero reference) or does not apply. It used to be `0.0`.
- Python `CheckReport.to_dataframe()` gains `comparison_currency` and
  `to_comparisons_dataframe()` gains `currency`; their value columns stay
  float views.
- The statements-analytics checks (leverage, coverage, liquidity, FCF sign,
  trend, growth, tax rate, working capital, capex, depreciation, dividends,
  interest) report a configured input without a value as a coverage finding
  and are incomplete; they used to skip the period and could pass. An
  optional component node that is configured but has no value is a gap too
  (it was read as zero). `checks::coverage_finding` is public.

### Statements: checks on rolled-up results, `bigint` seeds

- A check suite runs against a rollup at its target periods:
  `CheckSuite::run_rolled(model, rolled)`, and `run_model` (the entry point
  behind Python and WASM `run_checks`) when the supplied results are a
  rollup. The rollup must come from a verified run of the model
  (STATEMENTS-EVALUATION-014). Checks iterate the period plan of the results
  they are given (`CheckContext::periods`).
- WASM Statements inputs accept a JavaScript `bigint` for a seed in a plain
  object; it is read as the seed's decimal wire text
  (STATEMENTS-CONTRACTS-003).

### Statements: located load diagnostics, typed waterfall inputs, `numeric_series`

Breaking, with no compatibility path.

- A model that decodes but is not runnable now fails on load with a located
  diagnostic: `ContractError::Report` whose code is `statements/<failure>`
  and whose pointer is the offending node, period plan or capital-structure
  field (STATEMENTS-CONTRACTS-016). Python raises `ContractValidationError`
  for it (a `ValueError`; a dependency cycle used to raise `RuntimeError`),
  and WASM throws `ContractValidationError` with kind `validation`.
- The message of every contract report error now ends with its first error
  diagnostic's text: `validation failed with 1 error(s): <message>`.
- Waterfall inputs (the cash pool, prepayment amounts, ECF terms, the PIK
  metric) are evaluated as typed values. Money keeps its exact amount and
  must be in the waterfall currency; an input in another currency, a
  condition, or an input with no value is an error naming the expression.
- Python `StatementResult.get_node` is renamed `numeric_series` and WASM
  `statementResultGetNode` is renamed `statementResultNumericSeries`,
  matching the Rust accessor they wrap.
- `EvaluationContext::get_cs_value`, a float reader of a capital reference,
  is removed; capital references are typed.
- Monetary rounding in formulas keeps its one mode, midpoint ties away from
  zero (owner resolution; STATEMENTS-EVALUATION-002).

### Statements: fixes from the branch review

- A run's provenance records the content identity of the validated model, so
  a hand-built model whose value types were not yet inferred keeps a run that
  verifies against it (rollups and supplied-results checks rejected it).
- `lag`, `diff` and the other history functions over a consolidated
  `cs.<component>.total` are unavailable for a period whose close FX quote is
  missing, as the same-period read is; the evaluation used to fail.
- A formula check rejects a reference to an unknown node inside `lag` or
  `shift` when it is built; it used to report every period incomplete.
- `MonteCarloResults.breach_probability` refuses a restored result whose path
  count is zero or above 4,294,967,295.
- The P&L summary, the credit assessment and the variance and scenario
  comparison tables treat a cell without a value as a gap or as missing data;
  they showed `NaN`.
- A principal posting may repay interest a term loan has capitalized; it was
  refused as exceeding the funded principal.
- An excess-cash-flow sweep request is rounded to the currency's minor unit
  (half away from zero) before it is paid; it used to be truncated.
- `CapitalStructureCashflows.periods()` lists every period an instrument has,
  including one that could not be consolidated.
- WASM `applyScenario` reports a model that fails to load as a
  `ContractValidationError` with its `report`, as every other entry point does.

### Statements models: one bounded loading path, identity after validation, decimal-string seeds

Breaking, with no compatibility path (STATEMENTS-CONTRACTS-016).

- `FinancialModelSpec::from_json` is now the bounded loader every host uses:
  at most 64 MiB and 96 levels of nesting, no repeated key, no unknown field,
  and `schema_version` as the integer `1`. It returns `ContractError`
  (it returned the statements `Error`), and `from_slice_strict` returns the
  model alone (it returned a pair with an empty report).
  `FinancialModelSpec::from_value` is removed.
- A decode failure is a contract diagnostic with a code and, where one exists,
  a JSON pointer: Python raises `ContractValidationError` (a `ValueError`)
  with `report`, and `ContractLimitExceededError` for an oversized or
  over-nested input; WASM throws `ContractValidationError` with `code` and
  `report`. A model that decodes but is not runnable still raises by kind
  (`ValueError`, `KeyError`, `RuntimeError`; `kind` in WASM), now through the
  core error, so its message gains the core prefix.
- A document that repeats a key inside a map (for example two entries for one
  node) is rejected; the last entry used to win silently.
- `FinancialModelSpec.content_hash` validates the model first and hashes the
  validated model. A model that is not runnable has no hash (it used to hash),
  and a hand-built model whose value types were not yet inferred now hashes
  the same as its validated form.
- `MonteCarloConfig.seed` is a canonical decimal string in JSON (`"42"`), as
  forecast seeds and the result seed already were; the number `42` is
  rejected. The Python constructor still takes an `int`.
- `GoalSeekResult::from_json` parses under the same limits, rejects repeated
  keys and validates its embedded model, which must carry `schema_version: 1`.
- The published `financial_model_spec` schema example is a runnable model with
  a value node and a formula node.

### Statements Monte Carlo: explicit metrics, one entry point with the evaluation context, typed samples

Breaking, with no compatibility path (STATEMENTS-EVALUATION-011).

- `MonteCarloConfig` requires `metrics`: the node identifiers to report, at
  least one, each a node of the model, none repeated. Only these are sampled
  and stored (every node was). `MonteCarloConfig::new(n_paths, seed, metrics)`
  in Rust; `MonteCarloConfig(n_paths, seed, metrics, percentiles=None,
  include_path_data=False)` in Python.
- `n_paths` must be 1 to 4,294,967,295, and paths x metrics x forecast periods
  may not exceed 100,000,000 samples. Both are checked before a path runs.
- Requested percentiles must be distinct; a repeated level is an error (it was
  dropped).
- `Evaluator::evaluate_monte_carlo(model, config, context)` takes an optional
  market, valuation date and observation cutoff, the context of
  `evaluate_with_market`. A model with floating-rate debt can now be
  simulated. Python: `evaluate_monte_carlo(model, config, market=None,
  as_of=None, observation_cutoff=None)`; WASM: `evaluateMonteCarlo(model,
  config, market?, asOf?, observationCutoff?)`.
- A requested sample without a value no longer fails the run. The run is
  incomplete: `percentile_results` is empty and `incomplete` names the first
  such sample, its reason and the count. A value that is not finite is still
  an error.
- `MonteCarloResults` gains `incomplete`, `seed` (a decimal string in JSON),
  `stream_version` and `metrics`; each `PercentileSeries` gains `value_type` and `sample_count`.
- `percentile_by_period` matches the probability level exactly (it matched
  within 1e-12).
- `breach_probability(metric, threshold)` takes a typed threshold: a number
  for a scalar metric, money in the metric's currency for a monetary one. A
  threshold in other units or not finite is an error, as is a restored path
  table without exactly one finite sample per path and forecast period. In
  Rust it returns `Result<Option<f64>>`.

### Statements capital: a period's debt state commits once, and the PIK metric is a traced input

Breaking, with no compatibility path (STATEMENTS-EVALUATION-012).

- `pik_toggle.liquidity_metric` may not depend on a same-period `cs` output,
  directly or through other nodes; the run is rejected before it starts, like
  the cash pool and the prepayment sizing inputs. Read a prior period with
  `lag(...)` and state the first period's fallback (for example
  `coalesce(lag(cs.debt_balance.total, 1), 0)`).
- A period now works on a staged copy of the debt state. The ledger, the
  coupon elections and the rebuilt schedules replace the committed state only
  after the formulas that read final capital amounts have evaluated, so a
  period that fails leaves the state of the last committed period.

### Statements metrics: bundled leverage and coverage use `ratio`, complete windows and due-date service

Breaking, with no compatibility path (STATEMENTS-CONTRACTS-008).

- The six `fin_leverage` metrics divide with `ratio`: a missing input and a
  zero or negative denominator are unavailable, where an exactly zero
  denominator failed the run and a negative one produced a negative multiple.
  Zero debt is a valid zero; a negative EBITDA still gives signed coverage over
  a positive denominator.
- `fin.debt_service_coverage` is
  `ratio(ttm(ebitda), ttm(scheduled_cash_interest_due + scheduled_principal_due))`.
  It no longer reads `interest_expense` or `principal_payment`: supply the two
  new inputs, the scheduled cash interest and scheduled principal recognized
  once on their contractual due dates.
- New capital components `cs.scheduled_cash_interest_due.<scope>` and
  `cs.scheduled_principal_due.<scope>` report those amounts from each
  borrowing's contractual schedule: a missed installment is recognized on its
  due date, and arrears settlements, prepayments, sweeps, PIK, fees and hedge
  flows are excluded. `CashflowBreakdown` gains the two fields.
- The bundled descriptions and the metrics README no longer state leverage or
  coverage thresholds.

### Statements capital: typed `cs` selectors, three reporting scopes and period-close FX with provenance

Breaking, with no compatibility path (STATEMENTS-CAPITAL-009,
STATEMENTS-CONTRACTS-004, STATEMENTS-CONTRACTS-005).

- A capital reference has three exact scopes: `cs.<component>.<instrument_id>`
  (the instrument's native currency), `cs.<component>.total.<CCY>` (the total
  of the instruments in one native currency, new) and `cs.<component>.total`
  (the consolidated total in the reporting currency). `total` is reserved and
  cannot be an instrument id.
- New components: `net_interest_expense_cash`, `scheduled_principal`,
  `mandatory_prepayment`, `voluntary_prepayment`, `sweep_prepayment` and
  `opening_balance`.
- An unknown component or a malformed scope fails when the formula is parsed.
  An unknown instrument, a native currency no instrument uses, a consolidated
  total with instruments in more than one currency and no reporting currency,
  and any `cs` reference in a model without a capital structure fail when the
  model is built (they failed at evaluation, or resolved to an unknown unit).
- A `cs` reference evaluates to exact money in the scope's currency.
- `capital_structure.fx_policy` accepts only `period_end`; `cashflow_date` is
  removed. A model whose instruments differ from its reporting currency must
  set it: there is no default.
- Each native total converts at one rate read on the inclusive period-close
  date. `CapitalStructureCashflows.fx_conversions` records the pair, rate,
  date and source per period.
- A missing quote or FX matrix no longer fails the run. The period's
  consolidated total is unavailable (`consolidation_unavailable` gives the
  reason), a formula reading it gets an unavailable cell with the new reason
  `missing_fx_quote`, and per-instrument and native-currency values stay.
- `CapitalStructureCashflows::set_period` replaces a period as a whole, clears
  rows the replacement omits, returns an error for a conflicting reporting
  currency and keeps periods in chronological order.
- Rust: `CsComponent`, `CsScope`, `FxConversionRecord`,
  `CapitalStructureCashflows::get_money` and `types::CapitalFxPolicy`;
  `StmtExpr::CsRef` holds `{component, scope}`; `ModelBuilder::fx_policy`
  takes `CapitalFxPolicy`.
- Python: `CapitalStructureCashflows.fx_conversions` and
  `consolidation_unavailable`; `get_component` accepts the new scopes and
  components.

### Statements capital: PIK is elected per loan and applied by the loan's coupon terms

Breaking, with no compatibility path (STATEMENTS-CAPITAL-008).

- `PikToggleSpec` is `{liquidity_metric, threshold, elections}`.
  `target_instrument_ids` and `min_periods_in_pik` are removed. Each election
  is `{instrument_id, pik_fraction, min_coupon_periods}`: `pik_fraction` is the
  share of each elected coupon that capitalizes, an exact decimal in `(0, 1]`,
  and `min_coupon_periods` (default 0) counts the loan's coupon periods, not
  reporting periods.
- An election may name only a term loan of the capital structure (it could
  name a revolver or a bond). The threshold must be finite.
- A request takes effect at the start of the loan's next coupon period after
  the period that observes the metric. The waterfall no longer moves the
  coupon due in the current period into PIK or capitalizes at the period
  close: the elected share is zero cash and capitalizes once on the coupon
  date, through the loan's own coupon terms.
- Overdue cash interest is never transferred into PIK. It stays a cash claim
  and is carried as arrears.
- The toggle is not exercised in actual periods; record a historical election
  on the loan (`covenants.pik_toggles`).
- A request made when no coupon period is left, including after a full payoff,
  elects nothing (in the maturity period it failed the run since the previous
  entry).
- Python: `PikToggleSpec` takes keyword-only `liquidity_metric`, `threshold`
  and `elections`; the `elections` property replaces `target_instrument_ids`
  and `min_periods_in_pik`.
- Rust: `loan_terms::CouponElection` and `TermLoan::coupon_period_starts` in
  `finstack-quant-valuations-fixed-income`;
  `TermLoan::cashflow_schedule_with_postings` takes the elections.

### Statements capital: coupons are rebuilt by the instrument after a principal change

Breaking, with no compatibility path (STATEMENTS-CAPITAL-005).

- After a waterfall prepayment or a toggled PIK coupon, the term loan or
  revolver recompiles its own schedule from its terms and the dated principal
  changes. Statements no longer infers a coupon rate from schedule rows.
  Coupons, the contractual cash/PIK split, balance-based fees, later
  amortization and the terminal repayment all follow the dated principal.
- A change posted at a period close earns from the following day. Interest
  earned before a change inside a coupon is kept whole in `cs.accrued_interest`.
- Revolver commitment and usage fees now respond to a sweep (they were left on
  the original balance), and a swept revolver keeps its commitment and terms
  for a contractual redraw.
- The debt ledger and the rebuilt schedules commit together. A period fails,
  changing nothing, when a schedule cannot be rebuilt or does not carry the
  ledger's closing balance.
- `pik_toggle.target_instrument_ids` may name only term loans and revolvers;
  a bond target is rejected when the model is validated. A revolver rejects a
  principal change on or before its balance anchor (the later of the valuation
  date and the commitment date). A coupon toggled to PIK in the period in which
  its loan matures fails that period (it was capitalized after maturity).
- The ledger and schedule agreement bounds are half of the currency's minor
  unit (they were 0.005 in every currency).
- Rust: `loan_terms::PrincipalPosting`, `TermLoan::cashflow_schedule_with_postings`
  and `RevolvingCredit::cashflow_schedule_with_postings` in
  `finstack-quant-valuations-fixed-income`. A revolver emits one interest row
  per stretch between postings inside a coupon period.

### Statements capital: prepayments elect their facilities; the sweep formula is authored term by term

Breaking, with no compatibility path (STATEMENTS-CAPITAL-007).

- `WaterfallSpec.mandatory_prepay_node` and `voluntary_prepay_node` are
  replaced by `mandatory_prepayment` and `voluntary_prepayment`, each
  `{"amount": <formula>, "facilities": ...}`. `facilities` is required:
  `"all_eligible"` or `{"named": ["TL-A", ...]}`.
- `EcfSweepSpec` is `{cash_measure, deductions, credits, sweep_fraction,
  facilities}`. `ebitda_node`, `taxes_node`, `capex_node`,
  `working_capital_node`, `cash_interest_node` and `target_instrument_id` are
  removed. A deduction or credit is `{"type": "input", "expression": ...}`,
  `{"type": "paid_cash_interest"}`, `{"type": "paid_fees"}` or
  `{"type": "paid_scheduled_principal"}`; the paid terms are the cash earlier
  priorities actually paid this period. Nothing is deducted unless listed, so
  a sweep that relied on the automatic interest, fee and scheduled-principal
  deductions must now list them.
- ECF is exact money in the waterfall currency:
  `cash_measure - deductions + credits`. The percentage applies to positive
  ECF; a non-positive ECF requests nothing.
- A negative mandatory or voluntary request is an error (it was floored to
  zero). A sizing expression that reads a same-period `cs` output is rejected
  when the run starts.
- A named facility must be a debt instrument of the capital structure. A term
  loan with a call schedule cannot be elected by any prepayment: the waterfall
  repays at par and does not price the call premium or make-whole.
- Each rung reports its requested, paid and unpaid amounts:
  `CapitalStructureCashflows.prepayments` maps a period to its
  `PrepaymentOutcome` list. Python gains `CapitalStructureCashflows.prepayments`
  and `retained_cash`; `EcfSweepSpec` takes its fields as
  keyword-only arguments and the `WaterfallSpec` prepayment arguments take the
  wire mappings.

### Statements capital: waterfall allocation is exact; residual cash is equity or retained

STATEMENTS-CAPITAL-006. **Breaking.**

- **Whole minor units.** When a class's cash does not cover its claims, each
  pro-rata quota is floored to the currency's minor unit and the units left
  over go to the largest fractional remainders, ties by instrument id. Five
  cents across three two-cent claims pay 2, 2 and 1. Allocation used
  floating-point shares with the rounding residue on the last row.
- **Every unpaid amount is carried.** The `1e-6` materiality threshold on
  interest, fee and principal shortfalls is removed.
- **Negative claims are rejected.** A negative fee or interest claim fails
  the period. The `negative_claim_neutralized` warning and
  `CapitalStructureClaimCategory` are removed.
- **Retained cash.** The residual is an equity distribution only when
  `Equity` is the terminal priority. Otherwise it is
  `CapitalStructureCashflows.retained_cash` (Python `retained_cash`), and
  `equity_distribution` is zero. It used to go to equity either way.
- **Cash pool independence is transitive.** `available_cash_node` may not
  reach any same-period `cs` component through the formulas and masks of the
  nodes it names; the error names the chain. Only four components were
  checked, and only in the pool's own text.
- **Debt-free periods run.** With no debt claims the whole pool is residual,
  in the model's capital currency.
- **Exact conservation.** A period whose uses do not equal its available
  cash exactly fails.

### Statements capital: principal follows effective dates; unpaid principal is arrears

STATEMENTS-CAPITAL-004. **Breaking.**

- **`debt_balance` is economic principal.** A scheduled reduction takes
  effect on its contractual date whether or not its cash was paid. Unpaid
  scheduled principal no longer stays in the balance and no longer rebuilds
  interest on it; it is `principal_arrears`.
- **Three new amounts** on `CashflowBreakdown`, as `cs.<component>` and as
  rows of `flows`: `principal_pending` (cash owed for a reduction already
  effective and not yet due), `principal_arrears` (cash due and unpaid) and
  `principal_advance_reserve` (face paid for whose reduction is still to
  come, excluded from prepayment capacity).
- **A sweep cannot prepay scheduled principal.** Principal a scheduled
  reduction removes in the period is not prepayable, so a sweep ordered ahead
  of amortization goes to other debt.
- **Dated claims are required.** A waterfall fails for an instrument without
  dated principal claims; the aggregate same-period fallback is removed.
  Claims must equal the contractual principal cash exactly, and scheduled
  principal beyond the balance is rejected instead of clamped.

### Statements capital: the ledger must agree with its schedule; arrears are separate from accrued interest

STATEMENTS-CAPITAL-003. **Breaking.**

- **No rescaling.** `calculate_period_flows` fails when the opening balance
  it is given disagrees with the principal the dated schedule carries into
  the period, naming the instrument, period, currency and both amounts. It
  used to scale the period's coupons, fees and capitalization by the ratio
  and warn. `scheduled_opening_principal(schedule, period_start)` returns the
  agreeing opening. The `residual_scale_mismatch` warning is removed from
  `CapitalStructureWarning`.
- **One balance clock.** Every debt balance closes on the dated schedule:
  newly issued and redrawn debt moves on balance-effective dates, as carried
  debt does. A schedule whose opening notional and funding row both hold the
  same principal now reports their sum.
- **Contractual accrual.** `accrued_interest` is calculated from the
  instrument's own earning terms
  (`Instrument::contractual_accrual_config`), so ACT/ACT ISMA debt accrues
  instead of failing. An instrument that states no terms cannot be accrued.
- **Arrears.** Cash interest due and unpaid is `interest_arrears`
  (`cs.interest_arrears.<instrument or total>`, and a row of
  `CashflowBreakdown::flows`). It is no longer added to `accrued_interest`.

### Statements metrics: bundled returns use average balances and explicit ROIC inputs

STATEMENTS-CONTRACTS-009. **Breaking.**

- **Average balances.** `fin.roe`, `fin.roa`, `fin.roce` and `fin.roic`
  divide same-period earnings by the average of the opening balance (the
  prior period's close) and the closing balance. They used the period-end
  balance. The first period of a model is unavailable.
- **Shared earnings.** ROE and ROA read `fin.net_income` (after
  `tax_expense`); ROCE and ROIC read `fin.ebit`. The `taxes` input is no
  longer read.
- **ROIC inputs.** `fin.roic` is `(ebit - operating_tax) / average
  operating_invested_capital`. A model that loads it supplies
  `operating_tax` (signed; a credit is negative) and
  `operating_invested_capital`; it no longer reads `total_debt +
  total_equity`.
- **Unavailable, not an error.** A zero or negative average balance or a
  missing input leaves the return unavailable; a loss stays negative.

### Statements normalization: an ordered bridge to a new adjusted node

STATEMENTS-EVALUATION-015. **Breaking.**

- **`output_node` is required** on `NormalizationConfig`
  (`NormalizationConfig::new(target, output)`, Python
  `NormalizationConfig(target_node, output_node)`). The adjusted metric is
  published under that new id; the reported node is never overwritten.
- **`merge_into_results(results, config)`** calculates the bridge and
  publishes it. It no longer takes result rows and a node id, rejects any id
  the result already holds, needs a source run, keeps the check report and
  records the configuration in `StatementResult.normalizations`.
- **Typed amounts.** A fixed amount is a scalar for a scalar target and money
  in its currency for a monetary one (`{"amount": "5", "currency": "USD"}`;
  Python accepts `Money`). Bridge values (`base_value`, `raw_amount`,
  `capped_amount`, `adjusted_value`, `final_value`) are typed the same way on
  the wire; the Python accessors return floats.
- **Caps are one of two forms**: `{"type": "absolute", "amount": ...}` or
  `{"type": "reference", "base_node": ..., "fraction": ..., "base_mode":
  ...}`. The `{base_node, value}` form is removed. Rust:
  `AdjustmentCap::Absolute` / `AdjustmentCap::Reference` and
  `Adjustment::with_cap(cap)`; Python `Adjustment.with_cap(cap)` takes the
  mapping and `Adjustment.cap` replaces `cap_base_node`, `cap_value` and
  `cap_base_mode`. Rows record `cap_base` and `cap_limit`.
- **Validated before calculation.** Unknown references, nodes without recorded
  units, unit or currency mismatches, fixed amounts keyed outside the result's
  periods, non-finite numbers and negative caps are rejected up front.
- **Unavailable, not an error.** A target, percentage reference or cap base
  without a value leaves the period `unavailable` with its reason
  (`base_value` and `final_value` may be absent). A row whose arithmetic
  cannot be represented is an error and nothing is published.
- **Rollup.** A result holding a published adjusted node cannot be rolled
  up; normalize the rolled result.

### Statements rollup: every line needs a method and results are typed

STATEMENTS-EVALUATION-014. **Breaking.**

- **No automatic sum.** A line rolls up by its `RollupSpec.methods` entry or
  else its declared `NodeSpec.rollup`; a line with neither fails the rollup,
  naming every such line. Declare `sum` on flows. The bundled flow metrics
  (`fin.gross_profit`, `fin.ebitda` and the rest of `fin_basic`) now declare
  it.
- **Verified source.** `StatementResult::rollup` accepts only a result that
  is a run of the given model (content, source snapshot, period plan and run
  identity); a hand-built result or another model's result is rejected.
- **`sum`.** Money is summed exactly and scalars with a Neumaier compensated
  sum, which the formula functions `sum()` and `mean()` now use too (they
  used Kahan summation). A
  source cell that is missing, masked or unavailable leaves the target
  `unavailable` (it used to be absent); a sum that cannot be represented is
  an error (it used to be dropped).
- **`period_end`.** The final source cell is copied with its status.
- **`formula`.** The mask and formula are re-evaluated on typed cells: a
  false mask is a `masked` cell (it used to be `0`), and an input without a
  value leaves the result `unavailable` instead of failing the rollup.
- **Provenance.** A rolled result has `rollup_provenance` (source run,
  frequency, the method used for each node, the source periods of each
  target) and no run `provenance`. Python: `StatementResult.rollup_provenance`.

### Statements checks: formula checks state their mode and scope

STATEMENTS-CONTRACTS-015. **Breaking.**

- **`mode` and `scope` are required** on every `FormulaCheckSpec`
  (`"mode": "predicate" | "residual"`, `"scope": "all_periods" |
  "actuals_only" | "forecast_only"`). The mode is no longer inferred from the
  tolerance.
- **A predicate is Boolean.** `revenue > 0`, not `revenue`; a numeric
  predicate, a Boolean residual (`a == b` with a tolerance: write `a - b`) and
  a tolerance on a predicate are rejected. A residual without a tolerance is
  an exact comparison with zero.
- **`eligibility`.** An optional Boolean formula; a period in which it is
  false is out of scope.
- **Lazy evaluation.** `coalesce(a, b)` uses `b` when `a` has no value and an
  untaken `if` branch does not read its inputs; the check no longer skips a
  period because some referenced cell is missing.
- **Incomplete, not a warning.** A period whose formula or eligibility
  condition needed an observation without a value is a coverage finding and
  the check is `incomplete`. A reference to a node the model does not have is
  an error.
- **Python.** `FormulaCheckSpec(spec)` takes the canonical fields as one
  mapping and has `mode`, `scope` and `eligibility` properties; the positional
  constructor is removed.

### Statements checks: data-quality coverage and validity are separate

STATEMENTS-CONTRACTS-013. **Breaking.**

- **`non_finite` needs a selection.** `nodes` is required: `"all"` or a list
  of node ids (`{"type": "non_finite", "nodes": "all"}`). The empty list no
  longer means all nodes. Rust: `NodeSelection::all()` /
  `NodeSelection::named(..)`.
- **Unavailable is not invalid.** `non_finite` fails only on a NaN or
  infinity in a value cell. A missing or unavailable cell is coverage:
  require it with `missing_value`.
- **`missing_value`.** A missing required observation is a coverage finding
  and the check is `incomplete`, in actual and forecast periods alike (it
  used to be an error in actuals and a warning in forecasts). An empty scope
  is `unevaluated`.
- **Configuration errors.** Unknown or duplicate node ids in any of the three
  checks, overlapping sign groups, and a result cell outside the model's
  periods.

### Notebook workarounds replaced by library calls

- **fixed income:** `ConvertibleBond` registers `jump_to_default` on the `tree` model: the
  instrument's `recovery_rate` times the outstanding principal (or a pending settlement's
  recovery basis) less current value, with the shares at zero after default. It is an
  error under `tsiveriotis_fernandes` or without a credit curve.
- **credit:** `CdsOption` registers `jump_to_default`: for a single name, `-PV` on a
  knockout option or a receiver and the discounted front-end protection `(1-R) N` less PV
  on a non-knockout payer; for an index option the change in value when one name
  of the pool defaults (factor down `1/N`, confirmed loss up `(1-R)/N`). New optional field
  `CdsOption.num_constituents` (Python builder `num_constituents`, WASM
  `numConstituents`), required for the index case.
- **structured credit, FI index TRS:** `jump_to_default` stays unregistered and is
  documented as inapplicable (pool exposure, no single reference entity).
- **core:** `PriceCurve::flat` (Python `PriceCurve.flat`, WASM `core.PriceCurve.flat`)
  builds a price or volatility-index curve at one level for every date.
- **core:** `PriceCurve::net_convenience_yield` (Python `net_convenience_yield`, WASM
  `netConvenienceYield`) gives the cost-of-carry net convenience yield,
  `-ln(DF(t) F(t) / F(0)) / t`, against a discount curve on the same clock.
- **exotics:** the Schwartz-Smith Monte Carlo commodity option pricer publishes its
  position estimate as the `mc_*` measures (`mc_stderr`, `mc_ci_95_low`,
  `mc_ci_95_high`, path counts) like every other Monte Carlo pricer.
- **valuations:** `ValuationResult::estimates` (Python `ValuationResult.estimates`,
  WASM `valuations.valuationResultEstimates`) returns the named `MoneyEstimate`s a
  pricer reports; a stochastic revolver reports `pv` and `draw_option_cost`. The
  stochastic revolver also publishes its value's `mc_*` measures.
- **valuations:** `InstrumentCashflowEnvelope::cash_amount` (Python `cash_amount`,
  WASM `valuations.instruments.cashAmount`) totals the undiscounted cash of chosen
  kinds paid in `(start, end]`, such as a revolver's fees over a year.
- **fixed income:** convertible spot ladder rows carry `pnl`, `hedge_pnl` and
  `hedged_pnl` (wire fields): the price change from the market share price, the
  gain on a short of the market-spot delta and their sum.
  `ConvertibleSpotLadder::change_from` (Python `change_from`, WASM
  `valuations.instruments.convertibleSpotLadderChangeFrom`) tabulates the row-by-row
  change in price, delta, bond floor and conversion value between two ladders.
- **models:** `CreditExposure::one_factor` (Python `CreditExposure.one_factor`, WASM
  `models.correlation.creditExposureOneFactor`) builds a name on one common factor
  from its asset correlation (loading `sqrt(rho)`); `LatentTwoFactor::credit_loadings`
  (Python `credit_loadings`, WASM `creditLoadings`) gives a name's two loadings
  `sqrt(rho) * [L10, L11]` on the CLO/RMBS two-factor model's shocks.
- **models:** `PathSummary::strong_error` (Python `PathSummary.strong_error`, WASM
  `models.monteCarlo.strongError`) is the root-mean-square terminal difference of one
  factor between a simulation and a reference on the same random numbers, the
  pathwise error of a discretization scheme.
- **calibration:** `recalibration::quote_coordinates` (Python
  `calibration.quote_coordinates`, WASM `calibration.quoteCoordinates`) returns the
  `{quote_id, pillar_date}` coordinates a calibrated discount, forward or hazard
  curve recorded: the `quote` of a `GirrQuoteTarget` and the `vertices` values of a
  `CsrQuoteSource`, with one record shape for rate and credit curves.
- **calibration (Python):** `CalibrationEnvelope(prior_market=...)` takes curve and
  surface handles (`DiscountCurve`, `ForwardCurve`, `HazardCurve`, `InflationCurve`,
  `BaseCorrelationCurve`, `PriceCurve`, `VolSurface`) as well as `{"kind": ...}`
  dicts, and `market_data` takes a typed `CreditIndexState` (new class in
  `core.market_data`, the Rust `CreditIndexState`: a credit index described by its
  curve identifiers; WASM uses the generated `CreditIndexState` type).
- **curve_fit:** `Diagnostics::get_cohort_rows`, `get_constraint_rows` and
  `get_constraint_grid_rows` (Python `Diagnostics.get_cohort_rows` / ... returning
  an `ArrowTable`; WASM `curve_fit.diagnosticsCohortRows`,
  `diagnosticsConstraintRows`, `diagnosticsConstraintGridRows`) lay a fit's
  diagnostics out as rows: one per cohort (outcome status, check, failure, knots),
  one per comparison (sides, status, reason, grid and binding points,
  max_violation) and one per constraint grid row (slack, binding, multiplier).
- **portfolio:** `FactorPnlProfile` carries `bump_size` and `bump_units` (wire
  fields, required), and its table adds a `move` column, `shift * bump_size` in
  those units; Python `FactorPnlProfile.to_pandas` is indexed by `move`, and
  `FactorPnlProfile.plot()` draws P&L against the market move (`F move (bp)`) instead of
  bump multiples.
- **statements_analytics:** `covenant_bridge` (WASM `covenantBridge`) splits the change in a
  covenant ratio between two assessments, such as a filing and its restatement, into
  numerator, denominator and interaction, with the headroom on each side.
- **statements_analytics:** `credit_watchlist` (WASM `creditWatchlist`) ranks borrowers for
  follow-up from their filings and covenant tests against caller-set limits, with a reason for
  each entry. Missing evidence ranks above a pass.
- **statements_analytics (breaking wire):** each `credit_downside` path carries
  `first_constraint`: the first date on which the covenant breaks, cash falls short or a
  maturity is unfunded, with every constraint reached that day.
- **portfolio:** `credit_policies` (WASM `creditPolicies`) compares no trade, equal amounts,
  the incumbent rule and the recommended ticket under one mandate, with each policy's limit
  breaches and, when supplied, its outcome on realized returns.
- **examples:** `10_capstone/credit_review` adds the covenant bridge, watchlist, cash
  break-even, both loans in the downside, a repriced ticket and the policy comparison. The
  installed wheel and npm package checks run the same borrower case.
- **examples:** new `10_capstone/credit_pilot` works through a pilot of the credit workflow on
  six invented borrowers: a baseline year, a blind replay and a live shadow quarter. Its 38
  cases are in `scripts/tests/fixtures/credit-pilot.csv` for `measure_credit_coverage.py`.
- **econ:** `releases_as_of` (Python `econ.releases_as_of`, WASM `econ.releasesAsOf`)
  returns the values, source IDs and publication days of chosen series visible at one
  cutoff, one row per quarter. The quarterly borrower examples use it to replay every
  decision in Rust (`--example quarterly_borrower`), Python and JavaScript.
- **econ:** `splice_drivers` (Python `econ.splice_drivers`, WASM `econ.spliceDrivers`)
  appends one `conditional_var` path's mean driver rows to the released rows, in a
  fit's driver order, giving `predict_ardl` its `drivers` for a scenario.
- **econ:** `SpreadStudySpec.weights` fixes the hedge vector of `spread_study`
  (for example to stress the hedge ratio); omitted, the hedge is estimated on the
  training window as before.
- **reporting (Python plots):** monetary axes carry thousands separators and never an
  offset or exponent; amounts from one million read in millions ("USD m") and from one
  billion in billions ("USD bn"), with the scale in the axis label (ticks only; plotted
  data stay in currency units). Bar and cell labels follow the same scale.
- **reporting (Python plots):** `StatementResult.plot()`, `CorporateValuationResult.plot()`
  and its `cashflows()`, `DcfSensitivityGridResult.plot()` and `DcfDistributionResult.plot()`
  take `unit=` to name values entered in another
  unit (for example "USD m") without scaling; `scenario_comparison` takes `ylabel=`
  (for example "Position").
- **reporting (Python plots):** the P&L waterfall (`PnlAttribution.plot()` and
  `PortfolioAttribution.plot()`) omits factors that round to zero at the currency's
  minor unit, so a 1e-24 residual no longer draws a "-0.00" bar.
- **reporting (Python plots):** `SimulatedPaths.plot()` draws the asset paths of a
  `MertonModel` (state "Asset value"); `RecoveryWaterfallResult.plot()` draws an
  `allocate_recovery` estate allocation (`currency=` for the label).
- **reporting (Python plots):** new `PortfolioLossResult.plot()` (the losses as a path
  histogram or exceedance curve on a log scale with the engine's VaR and ES, optionally
  as a percentage of pool notional with tranche attachment lines),
  `FrtbSensitivities.plot(risk_class)` (one risk class by risk factor and vertex, tenors
  in maturity order), `NormalizationResult.plot()` (from reported to adjusted value)
  and `CapitalStructureCashflows.plot()` (cash interest, principal, equity
  distribution and unpaid principal by period).
- **reporting (Python plots):** `curve.plot(smooth=True, label=...)` draws a discount
  curve's forwards on a 200-step grid from `DiscountCurve.rate_table`, so interpolation
  shapes between pillars show without a Python forward loop; new `execution_cost`
  (Almgren-Chriss `ImpactEstimate`s by liquidation horizon: expected cost, permanent
  impact, execution risk) and `SimulationDiagnostics.plot.pool_balances()` (a collateral
  balance with the reserve, spread and funding accounts that hold cash).
- **Margin presets take their collateral curve (breaking):**
  `CsaSpec::usd_regulatory(collateral_curve_id)`,
  `CsaSpec::eur_regulatory(collateral_curve_id)` and
  `OtcMarginSpec::usd_bilateral(collateral_curve_id)` no longer carry the
  literal `"USD-OIS"` / `"EUR-ESTR"`; Python `CsaSpec.usd_regulatory("USD-OIS")`,
  WASM `margin.csaSpecUsdRegulatory("USD-OIS")`. `CsaSpec::regulatory`'s
  curve argument is renamed `collateral_curve_id` to match.
- **Historical risk from scenario P&L:** `portfolio::scenarios::historical_risk_source(batch, position_ids)`
  arranges `scenario_pnl` results as the position-major `PositionRiskSource::Historical`
  (Python `finstack_quant.portfolio.historical_risk_source`, WASM `portfolio.historicalRiskSource`);
  a position missing from a scenario is an error, never zero.
- **`ScenarioPnl` carries the unstressed value (wire change):** new `base_value` field and
  `ScenarioPnl::total_return()` (`total / base_value`; Python `pnl.total_return()`, WASM
  `portfolio.scenarioPnlTotalReturn`).
- **Scenario tables:** `ScenarioSpec::to_operations_table()` lists a spec's operations (one row per
  operation, one per node of a node shock: kind, target, curve kind, discount curve, tenor, value,
  unit), and `ApplicationReport::to_shocks_table()` lists the applied shocks (one row per delivered
  size: target, shape, knot time or node tenor, value, unit, levels). Python `to_operations_table()` /
  `to_shocks_table()`.
- **Structured-credit assumption scenarios (wire addition):** `OperationSpec::StructuredCreditAssumptions`
  (`kind: "structured_credit_assumptions"`) replaces the prepayment, default and/or recovery spec of every
  structured-credit deal and note in the instrument inventory; Python
  `OperationSpec.structured_credit_assumptions(prepayment_spec=, default_spec=, recovery_spec=)`.
  A request without a matching deal or note now fails. Reports identify
  each selected model before and after replacement, including unchanged models.
- **Scenario correlation targets (breaking)** require a bound credit index
  for base correlation and explicit ordered top-level `instrument_ids` for
  `asset_correlation_pts`. The latter shifts the selected stochastic default
  copula. A missing or inactive target fails even at zero. The withdrawn
  prepayment/default coefficient remains unsupported.
- **Instrument-level schedule IM:** `valuations::margin::calculate_schedule_im(instruments, market, as_of, currency)`
  prices and classifies each trade (`schedule_im_terms`: regulatory notional, schedule asset class,
  residual maturity) and applies the BCBS-IOSCO schedule with the NGR factor; the portfolio margin
  aggregator now uses the same classification. Python `valuations.calculate_schedule_im`, WASM
  `valuations.calculateScheduleIm`.
- **`ImCollateralResult` tables:** `ImCollateralResult::to_table()`; Python `to_arrow`/`to_pandas`/
  `to_polars`/`to_pyarrow`.
- **Portfolio metric tables are typed (breaking):** the metric basis column of
  `aggregated_metrics_to_table`, `metrics_to_table` and `PortfolioMetrics::bucketed_table` is split into
  `aggregation` and `shock` label columns instead of JSON text, and the bucket key components of
  `bucketed_table` become `component_1` ... `component_k` text columns instead of a JSON array.
- **Per-position metrics table:** `PortfolioMetrics::position_metrics_table(metric_ids)` gives one row per
  position and one column per requested metric (Python `position_metrics_table([...])`).
- **Typed factor-model configuration:** `FactorModelConfig::new(factors, covariance, matching,
  risk_measure, bump_config, unmatched_policy)` assembles and validates a configuration; Python
  `FactorModelConfig(factors, covariance, matching, *, risk_measure=, bump_config=, unmatched_policy=)`,
  WASM `models.factor.factorModelConfig`.
- **Schedule IM charges production trades (fix):** new `Marginable::regulatory_notional` (default
  `None`), the notional schedule IM scales; interest-rate swaps, CDS, CDS indices (outstanding
  notional), equity TRS and fixed-income index TRS state their contract notional through it, and the
  schedule calculator and portfolio schedule branch read it instead of `im_exposure_base` (which stays
  the CCP-proxy and haircut base). Before, no instrument stated one, so every position under a Schedule
  CSA was degraded with "requires regulatory notional" and charged zero.
- **Typed historical-VaR scenarios (Python):** `RiskFactorType` (factories `discount_rate`,
  `forward_rate`, `credit_spread`, `equity_spot`, `fx_spot`, `implied_vol`), `RiskFactorShift(factor,
  shift)` and `MarketScenario(date, shifts, *, unshifted_hazard_policies=)` in
  `valuations.instruments`; `MarketHistory(base_date, scenarios)` takes them (or their wire
  form). WASM uses the generated types.
- **Liquidity VaR from a return VaR:** `models::liquidity::lvar_bangia_from_return_var(var_return,
  position_value, stressed_spread)` states the VaR as `var_return × |position_value|` before the Bangia
  spread charge (Python `lvar_bangia_from_return_var`, WASM `models.liquidity.lvarBangiaFromReturnVar`).

- **portfolio (wire break):** `TwrrPeriod` is dated: `start`, `end` and flows
  `{date, amount}` in `(start, end]` replace `fraction_of_period_remaining`;
  `twrr_modified_dietz` (Python and WASM `twrrModifiedDietz`) weights each flow by the
  calendar days from its date to `end` over the period's days.
- **analytics:** the fixed performance summary (`Performance::summary`, Python
  `to_pandas` / `summary`, WASM `summary`) ends with a 23rd metric, `total_return`, the
  compounded return over each ticker's span.
- **statements (Python):** `ModelBuilder.from_dataframe(..., currency=, scale=)` imports
  cells as money in a currency, scaled from thousands or millions, so credit context,
  capital structure and scores accept nodes loaded from a frame.
- **statements:** `MonteCarloBreachResult::to_table` (Python `to_pandas`, `to_arrow`,
  `to_polars`, `to_pyarrow`) gives the per-period breach probabilities as a
  period-indexed table.
- **statements (Python):** `SourceMapping(mapping)` builds and validates a mapping from
  a dict; `from_json` is no longer needed.
- **statements-analytics:** `CreditScoringModel::OhlsonO { price_level_index }` (Python
  `CreditScoringModel.ohlson_o`, WASM `{"model": "ohlson_o", ...}`) scores Ohlson's
  O-score from two years of statements; the size predictor is
  `ln(total_assets / price_level_index)`.
- **statements-analytics:** `CorporateValuationResult::implied_exit_multiple` (Python
  property, WASM wire field) is the terminal value over the trailing-year metric of
  `DcfOptions::exit_multiple_metric_node`, for any terminal method.
- **statements:** `ModelBuilder::import_observations` takes `ObservationUnits { currency,
  scale }`; the Python frame import passes its `currency` and `scale` through it, and a
  currency sets the model currency (another model currency rejects the import).
- **statements-analytics (wire break):** `Exposure` has a required `currency` (no
  default), echoed as `currency` on `EclResult` and `WeightedEclResult` and as a column of
  `Exposure.to_table`; Python `Exposure(currency=...)` and `.currency` getters.
- **statements:** `StatementResult::to_table_dated` (Python `to_arrow_dated`, WASM
  `statementResultToTableDated`) puts chosen nodes on each period's last day, the frame
  `CovenantEngine.evaluate_series(..., date_col="as_of")` and `forecast_covenant` read.
- **statements-analytics:** `RecoveryWaterfallReport::cases_table` (Python `cases_table`,
  WASM `recoveryWaterfallCasesTable`) gives one row per valuation case.
- **statements:** `SourceTable::to_table` (Python `to_pandas` / `to_arrow`, WASM
  `sourceTableTable`) tabulates the layout by section; `MappingDiff::to_table` (Python
  `to_pandas` / `to_arrow`, WASM `mappingDiffTable`) lists every change as a row.
- **econ:** `EvaluateSignalsFit::to_table` (Python `EvaluateSignalsFit.to_arrow`, WASM
  `signalsTable`) and `NowcastFit::to_table` (Python `econ.nowcast_table`, WASM
  `nowcastTable`) tabulate signal evaluations by horizon and delay and nowcasts by target.
- **reporting (Python):** `WeightedEclResult.plot()` and its `profile()` label amounts with
  the result's `currency` instead of "base currency".
- **reporting (Python):** `PathDataset.plot.payoff_distribution(outcome=..., estimate=...)`
  draws any per-path outcome column (such as `draw_option_cost`) with the run's estimate,
  and reads amounts in millions or billions from one million.
- **reporting (Python):** `ForwardCurve.plot()` and `HazardCurve.plot.survival()` take `label=`
  for overlays; `paths.plot.state_distribution(percent=True)` labels decimal states in
  percent; `StressAttribution.plot()` names tail rows by their `scenario_id` (such as a
  date) when the source carried one;
  the `PortfolioLossResult.plot()` exceedance legend sits beside the panel.
- **reporting (Python):** new `PikToggle.plot` (PIK share and default rate across a sweep
  of `Bond.price_merton_mc` results), `HorizonSweep.plot` (total return across a sweep of
  `compute_horizon_return` results, to read a breakeven) and `ArdlSimulation.plot()`
  (median and quantile band by period, overlaying scenarios with reference levels).
- **reporting (Python):** `tables.show(scale=...)` divides displayed amounts by one divisor
  or per-column divisors, such as `1e6` for millions, in the text and notebook views.
- **scenarios:** `ApplicationReport.to_warnings_table()` lists the nonfatal warnings, one row
  each, with `kind`, `target` (the equity, curve, surface, node or instrument; null when none)
  and `message`; Rust `Warning::kind()` and `Warning::target()` give the same two values.
- **portfolio:** `ReplayResult.to_attribution_table()` lists the step-over-step factor
  attribution of a `full_attribution` replay, one dated row per step that has one.
- **portfolio:** `PortfolioValuation.to_entity_table()` (entity subtotals in base currency) and
  `PortfolioCashflows.to_position_table()` (schedule representation and event count per
  position) replace reading the `by_entity` and `position_summaries` dictionaries.
- **portfolio:** `ScenarioPnlBatchItem.concat(items)` tabulates a `scenario_pnl` batch, one row
  per scenario with `scenario_id`, the book `total`, `warning_count` and one P&L column per
  position; `ScenarioPnlBatchItem.concat_warnings(items)` lists the batch's warnings with their
  `scenario_id`.
- **factor (breaking wire):** a historical `PositionRiskSource` takes optional
  `scenario_ids` (Python `PositionRiskSource.historical(pnls, scenario_ids=...)`, WASM
  `positionRiskSourceHistorical(pnls, scenarioIds)`; Rust `historical` gains the argument),
  and `portfolio.historical_risk_source` fills them from the batch's scenario ids. Each tail
  scenario of the stress attribution carries its `scenario_id`, and
  `StressAttribution.to_scenario_table()` gains `scenario_id` and `portfolio_pnl` columns: the
  order is `scenario_index`, `scenario_id`, `weight`, `portfolio_pnl`, then the positions.
- **models (breaking, Python):** `days_to_liquidate` returns a typed `LiquidationHorizon` with
  `kind` and `days` (`None` without capacity) instead of a dictionary.
- **models:** `trading_liquidity(closes, volumes)` (WASM `tradingLiquidity`) reads the Roll
  spread, Amihud illiquidity, Kyle proxy, average daily volume and last close from a daily
  price and volume history, pairing each simple return with its day's volume;
  `TradingLiquidity.units_for_value(value)` (WASM `tradingLiquidityUnitsForValue`) converts a
  position value to shares at the last close. Core gains `math::stats::simple_returns`.
- **scenarios:** `horizon_breakeven(instrument, market, as_of, scenario, shift)` (WASM
  `horizonBreakeven`) solves for the size of a `curve_parallel_bp` move, between 0 and the
  shift's `bp`, at which the horizon P&L is zero; on a `par_cds` curve that is the spread
  widening on the CDS-quote basis, with recalibration. Returns `HorizonBreakeven` with
  `shift_bp` and the `result` there.
- **portfolio (breaking, Python):** `credit_allocation` returns a typed `CreditAllocation`
  (attributes for the decision; `before`, `after` and `alternatives` as dictionaries) whose
  `to_pandas()` lists the selected ticket and the alternatives, `to_book_table()` the book
  totals before and after, and `to_position_table()` each facility's contribution and room
  under the parent, sector and rating caps.
- **statements:** `normalization_table(walk)` and `normalization_adjustments_table(walk)`
  (WASM `normalizationTable`, `normalizationAdjustmentsTable`) tabulate a whole
  normalization bridge: one row per period (reported, applied, haircut, adjusted) and one
  row per applied add-back across every period.
- **statements:** `CapitalStructureCashflows.to_totals_table()` now follows each period's
  totals with the waterfall's uses of cash, `available_cash`, `equity_distribution` and
  `retained_cash`, in a period where a waterfall ran (more rows than before).
- **statements:** `suggestions_table(rows)` (WASM `suggestionsTable`) tabulates
  `Taxonomy.suggest` with the best candidates joined and the best score and alias.
- **statements analytics:** `evaluate_dcf_scenarios(model, scenario_set, request, market)`
  (WASM `evaluateDcfScenarios`) values every scenario of a `ScenarioSet` with one DCF
  request and returns `DcfScenarioResults` (new schema `dcf_scenario_results`) with
  `to_pandas()` (WASM `dcfScenarioResultsTable`); `evaluate_scenario_set` shares its
  scenario preparation.
- **statements analytics:** `WeightedEclResult.to_scenarios_table()` (WASM
  `weightedEclResultScenariosTable`) gives one row per scenario (weight, status, allowance
  alone, weighted contribution); `WeightedImpairedEclResult.to_pandas()` / `to_arrow()`
  (WASM `weightedImpairedEclResultTable`) does the same for Stage 3 recovery scenarios.
- **statements analytics:** `financial_review_table`, `financial_review_variance_table`
  and `credit_downside_table` (WASM `financialReviewTable`, `financialReviewVarianceTable`,
  `creditDownsideTable`) tabulate review quarters (with free cash flow and peer margin
  quartiles), plan and prior-period gaps with the sales bridge, and downside paths with
  their tests, expected loss and estate recovery.
- **portfolio:** `mwr_xirr_from_period(period)` (WASM `mwrXirrFromPeriod`) solves the
  investors' money-weighted return of the same `TwrrPeriod` Modified Dietz takes, flipping
  the signs inside.
- **equity (behaviour change):** an `EquityTotalReturnSwap` with an authored `initial_level`
  is struck before its first period starts: a forward-starting trade now carries the
  struck return (PV, `delta` and the SIMM equity sensitivity move with spot) instead of
  pricing as fully future. An omitted `initial_level` still leaves an unstarted first
  period spot-neutral. Dividend pass-through of a struck forward-start period runs from
  its start.
- **portfolio (defect fixed):** `portfolio_exposure_profile` records instrument-held
  observations each path crosses (an equity TRS reset level, a variance-swap close) at
  the path's level on the earlier grid date, so seasoned resets no longer fail with "no
  observed level is available".
- **portfolio (breaking wire):** `ExposureSimulationConfig.simulation` is an
  `ExposurePathSpec` without `time_grid`; the process runs on `dates` as ACT/365F year
  fractions from the valuation date.
- **core:** `DiscountCurve::rate_change_table(moved, times, compounding)` and
  `HazardCurve::rate_change_table(moved, times)` (Python `rate_change_table`, WASM
  `rateChangeTable`) tabulate zero, forward and hazard rate changes between two curves in bp.
- **valuations:** `InstrumentCashflowEnvelope::totals_by_kind` (Python `totals_by_kind`,
  WASM `valuations.instruments.totalsByKind`) sums amount and PV per cashflow kind and
  currency.
- **structured credit:** `FacilityProjection::totals` (Python `totals`, WASM
  `facilityProjectionTotals`) totals every projection column (interest, principal, fees,
  draws, lender total, residual).
- **fixed income:** `Bond::fixed_coupon` / `Bond::floating_coupon` (Python `fixed_coupon`,
  `floating_coupon`; WASM `fixedCoupon`, `floatingCoupon`) return the typed coupon terms,
  including the base of an amortizing bond.
- **models:** `PathSummary::statistics(quantiles)` (Python `statistics`, WASM
  `models.monteCarlo.pathStatistics`) tabulates mean, deviation, extremes, quantiles and
  the share below zero per factor and time, with running lows and the share of paths that
  ever went below zero.
- **models (breaking):** `nearest_correlation` and `cholesky_psd` (WASM
  `nearestCorrelation`, `choleskyPsd`) return the matrix as rows in both hosts, and
  WASM matrix inputs also take rows.
- **models:** `PathDataset::statistics(quantiles)` and `PathDataset::outcome_statistics()`
  (Python same names; WASM `models.capture.pathDatasetStatistics`, `pathOutcomeStatistics`)
  summarize captured paths, counting early-terminated paths only at the knots they reach,
  and each outcome's count, mean, extremes and zero share; Merton
  `SimulatedPaths::statistics` (WASM method `statistics`) gives the same table for asset
  values. All share one engine, `monte_carlo::simulate::path_statistics`, which adds a
  `count` column.
- **models:** `estimate_panel(estimates, reference)` (Python `models.monte_carlo.estimate_panel`,
  WASM `models.monteCarlo.estimatePanel`) groups separate Monte Carlo runs by path count:
  mean reported standard error, spread of the estimates and RMS error against a reference.
- **rates:** `InterestRateFutureOption::rate_shifted(shift_bp)` (Python `rate_shifted`,
  WASM `rateShifted`) moves the stored futures price by the contract's price change per
  bp for a parallel rate shift.
- **econ:** table views of econometric results, each a Rust `to_table` with Python
  and WASM bindings: `ConditionalVarFit::to_table` (`conditional_var_table`,
  `conditionalVarTable`: driver means per path and quarter), `ArdlSimulation::to_table`
  (`simulation.to_arrow()` and `ardlSimulationTable` for P10/P50/P90 per quarter), `ForecastEvaluation::to_scores_table`
  and `to_errors_table` (`ForecastEvaluation.to_arrow`, `ForecastEvaluation.to_errors_table`),
  `EventEvaluation::to_table` (`event_reviews_table`), `VecmFit::to_table` (`vecm_table`),
  `VarianceRatioTest::to_table` (`variance_ratio_table`), `ReversionReport::to_table`
  (`reversion_table`), `SignalStudy::to_table` (`SignalStudy.to_arrow`),
  `FamaMacBethFit::to_table` (`fama_macbeth_table`), `PredictiveFit::to_table`
  (`predictive_table`) and `EventStudyFit::to_table` (`event_study_table`).
- **econ (breaking wire):** `Sample.exclusions` lists only the left-out releases, in input
  order, as `SampleExclusion { source_row, id, reason }` instead of one nullable reason
  per input row.
- **factor:** the risk-budget tables (`RiskBudgetResult.to_pandas()`,
  `PositionBudgetEntry.to_pandas()`) gain a `breach` column, true where utilization is above
  the budget's threshold.
- **statements:** `SourceMapping::from_suggestions` (Python
  `SourceMapping.from_suggestions`, WASM `statements.sourceMappingFromSuggestions`)
  writes a mapping's rows from `Taxonomy::suggest` output and a new `RowDecision` per
  source label (item, sign, scale, kind, unit, total or reason to ignore), translating
  section ids through `sections` and keeping only `exact` targets undecided.
- **statements analytics:** `FinancialReview::to_table` (Python
  `financial_review_table`) carries the trailing four quarters as `ttm_*` columns and
  no longer joins the warning flags into one text column; the new
  `FinancialReview::to_flags_table` (Python `financial_review_flags_table`, WASM
  `statements_analytics.financialReviewFlagsTable`) lists one row per quarter and flag.
- **statements analytics:** `ScoreSeries::to_table` exports `period`, `model`,
  `score`, `zone` and `implied_pd` in request order.
- **statements analytics:** `DcfShockReport::to_table` reports `enterprise_value` and
  `change` as floats in the baseline currency, like the DCF grid, instead of decimal text.
- **reporting plots:** `ExposureProfile.plot()` and `XvaResult.plot.effective_exposure()`
  take `markers=` (default: markers on grids of up to 40 dates only) and `legend_loc=`
  (default `"outside"`, to the right of the data); the running maximum is drawn as a wide
  band under a thin dashed effective EPE line so both stay visible.
- **reporting plots:** `ReplayResult.plot(series="daily_mtm_pnl")` draws one bar per
  snapshot instead of a line across non-business days; P&L series carry a zero line.
- **reporting plots:** `RiskBudgetResult.plot()` draws the breach line at the result's
  `utilization_threshold` instead of 100%.
- **reporting plots:** `DcfSensitivityGridResult.plot()` writes each WACC and terminal level in full
  (10.76875%, not 10.7688%); `TreeDataset.plot()` writes node spot and value in currency
  units with thousands separators, and in marker mode enlarges action markers (exercise,
  call, put) with a dotted guide at each step where one occurs.
- **reporting plots:** `InstrumentCashflowEnvelope.plot.outstanding_balance()`
  starts from the balance outstanding before the first principal event (the event's
  `beginning_balance`, from the earliest accrual start), such as a revolver's opening draw.
- **reporting tables:** `tables.show` writes `na_rep` (default an em dash) for `pd.NA` in
  nullable columns in the plain-text view too, not `<NA>`.
- **reporting plots:** `ArdlSimulation.plot(references=)` accepts a `(period, level)` pair
  to mark a level on one period, and `legend_loc=`; `DcfDistributionResult.plot(references=)`
  and `PriceProfile.plot(references=)` mark labelled levels.
- **reporting plots:** `logx=` on `McConvergence.plot` and `PriceProfile.plot`;
  `McConvergence.plot` accepts repeated path counts and `intervals=False` to show the
  spread of seeded runs; `paths.plot()` on simulated paths takes `color=` and `alpha=`.
- **reporting plots:** `plots.scenario_comparison` takes `currency=` to scale plain amounts
  to millions or billions; `ScenarioPnl.plot()` draws one scenario's P&L by position.
- **reporting plots:** `plots.coefficients` compares one coefficient across a mapping of
  labelled fits (`term=`, `reference=`, `xlabel=`).
- **reporting plots:** new `EstimateProfile.plot` (Monte Carlo estimates with their 95%
  intervals against an input level), `plots.metric_tests` (forest plot of
  `econ.metric_test` results), `SabrSmile.plot(strikes)` (fitted SABR smile with its
  quotes), `YieldForecast.plot()` (Diebold-Li forecast with its band and the last observed
  curve) and `YieldPca.plot()` (moves along each leading component in bp).
- **factor (breaking wire):** `RiskBudgetResult.utilization_threshold` (Python property,
  WASM field `utilization_threshold`) keeps the breach threshold the budget was evaluated
  with, so a chart draws its breach line there.
- **portfolio:** a constraint whose slack is within `SLACK_TOL` of zero is binding and its
  slack in `constraint_slacks` is stored as exactly `0.0` (no more `1.1e-16` budget slack).
- **portfolio:** `ReplaySummary::to_table` (Python `ReplaySummary.to_pandas` and the other
  table exits) gives the replay's totals and drawdown dates as one row.
- **portfolio:** `PortfolioAttribution::compare` (Python `PortfolioAttribution.compare`) puts
  several attributions side by side, one row each.
- **portfolio (breaking wire):** `ScenarioPnlBatchItem.scenario_name` carries the scenario's
  display name, and `ScenarioPnlBatchItem::concat` adds a `scenario_name` column.
- **portfolio:** `PortfolioMetrics::bucketed_wide_table` (Python `bucketed_wide_table`) shows a
  two-level bucket series as a ladder, one row per curve and shock, tenors across from
  shortest to longest.
- **scenarios:** `HorizonResult::compare` (Python `HorizonResult.compare`) stacks horizon
  results, and every horizon table gains `<factor>_contribution` columns (each factor's P&L
  as a fraction of the initial value).
- **scenarios:** `builtin_template_table()` (Python `builtin_template_table`) lists the
  built-in stress templates with their event date, severity, asset classes and components.
- **calibration:** `CalibrationValidationReport::to_dependency_table` (Python
  `to_dependency_table`) gives the `dry_run` dependency graph as one row per step.
- **factor:** `FactorCovarianceMatrix::variance_table` (Python `variance_table`) lists each
  factor's variance and volatility.
- **models:** `liquidation_table` and `lvar_bangia_table` (Python
  `models.liquidity.liquidation_table`, `lvar_bangia_table`) tabulate days to exit with the
  liquidity tier, and Bangia LVaR, for several positions at once.
- **econ:** new result tables (Python `econ.<name>`, WASM `econ.<camelName>`, Rust method on the
  result): `VarFit.to_arrow` (`VarFit::to_fevd_table`), `penalized_table`, `encompassing_table`
  (adds a Holm `adjusted_p_value` per group), `model_confidence_set_table`, `mixed_effects_table`,
  `news_table`, `dynamic_factor_table` (release id per month and series), `quantile_table`,
  `PcaFit.to_arrow`, `equilibrium_table`, `balance_table`, `ForecastExplanation.to_arrow`, `dcc_scores_table`
  (`DccFit::to_scores_table`, mean holdout losses per model) and `joint_metric_table`.
- **econ:** `DynamicFactorFit` carries `names` and `first_month` (wire fields) so its release ids
  can be read as a month-by-series grid.
- **econ:** `VecmSpec.levels` is one row per date (wire break; was a flat buffer). A
  two-dimensional array is accepted directly.
- **econ:** `trial_std_dev(returns)` (Python `econ.trial_std_dev`, WASM `econ.trialStdDev`) gives
  the cross-trial sample standard deviation of per-period Sharpe ratios for `deflated_sharpe`.
- **statements-analytics:** `credit_downside_table` and `DownsidePeriodResult` add a signed
  `cash_headroom` (available cash plus refinancing less uses and principal; negative is the shortfall).
- **core:** `ForwardCurve::rate_change_table(moved, periods, day_count)` (Python
  `rate_change_table`, WASM `rateChangeTable`) tabulates both curves' simple forward rates over
  date periods and the basis in bp; `Schedule::distinct_payment_dates` (Python
  `distinct_payment_dates`, WASM `distinctPaymentDates`) lists each adjusted payment date once.
- **models (breaking):** `FiniteDiffEstimate` gains `independent_stderr`, the stencil's standard
  error on independent draws per spot; Python reads the interval as `ci_lower` / `ci_upper`
  instead of `ci_95`.
- **models:** `PathDataset::outcome_statistics` adds `q25`, `q50` and `q75` columns;
  `PathDataset::event_counts` (Python `event_counts`, WASM `models.capture.pathEventCounts`)
  counts path events and paths by kind.
- **models:** `Copula::conditional_default_curve` (WASM `conditionalDefaultCurve`) and
  `RecoveryModel::conditional_recovery_curve` (WASM `conditionalRecoveryCurve`) evaluate a grid of
  the market factor; `SviParams::smile_table(strikes, forward, t)` (WASM `sviSmileTable`) gives
  log-moneyness, volatility and Durrleman `g` by strike; `strong_error_table(spec, schemes,
  steps, factor)` (WASM `strongErrorTable`) measures schemes against the exact step.
- **valuations:** `StochasticPricingResult.draw_option_cost_std_error` reports the standard error
  of the structured-credit draw option cost; `EquityOption::option_market_params(market, as_of)`
  (WASM `optionMarketParams`) returns the Black-Scholes inputs the Black pricer reads.
- **valuations (breaking, Python):** `TermLoan.rate` and `RevolvingCredit.rate` return the fixed
  decimal or a typed `FloatingRateSpec`, which the builders' `rate` also accept.
- **valuations:** `ValuationResult::metric_series_table` and `to_series_rows` list each curve's
  buckets from the shortest tenor to the longest.
- **statements analytics:** `credit_downside` reports `cash_headroom` (and `cash_shortfall`) as
  `+0.0`, not `-0.0`, when cash and refinancing exactly cover a period's payments.
- **reporting (Python):** `plots.scenario_comparison` labels the rows of a `scenario_pnl` batch by
  each scenario's name, falling back to its ID, as `ScenarioPnlBatchItem.concat` tables do.
- **WASM docs:** the 161 `Currency` factories no longer show stray `r"` text at the start of
  each line of their TypeScript documentation.
- **WASM docs:** each argument of the `core` namespace is documented once, in its `@param` tag, which
  now carries the fuller of the two former texts. The curve options types list every accepted label.
- **core (breaking, Rust):** `math::solver_multi::finite_diff_column` differentiates a residual
  vector in one coordinate and replaces the public `plan_finite_diff_stencil`,
  `fornberg_three_point_derivative`, `one_sided_derivative` and `FiniteDiffStencil`.
  `FiniteDiffError` gains `ProbeFailed`.
- **calibration (breaking, Rust):** `CachedRecalibrationProvider` is the one route for a quote
  shock. `recalibration::bump_hazard_spreads`, `bump_discount_rate_quote`,
  `bump_forward_rate_quote` and `bump_linked_ois_rate_quote` are removed.
  `DiscountCurveRecalibrationRequest` no longer carries `recipe`, which is read from the curve.
- **calibration:** hazard recovery-rate and dependency-market replays are cached like spread
  replays. A horizon replay with a deal quote override is rejected before any curve is solved.
- **valuations rates (breaking):** `InterestRateSwap::from_conventions` (Python
  `InterestRateSwap.from_conventions`, WASM `InterestRateSwap.fromConventions`) rolls both legs at
  month end when the index convention sets `swap_end_of_month`, the start is the last business day
  of its month and the maturity is a calendar month end. The 2028 coupon of a SOFR swap from
  28 February 2025 to 28 February 2030 now ends on 29 February, not 28 February. Calibration swap
  quotes with explicit dates follow the same rule.
- **valuations rates (breaking, Rust):** `IrsLegConventions` is removed; read
  `RateIndexConventions`, which gains `rolls_at_month_end`.
- **calibration:** with `use_parallel`, a plan reports the earliest failing step. A later step's
  hard error no longer hides an earlier step that missed its tolerance.
- **calibration (breaking, Rust):** `SolverMethod`, `ResidualUnits`, `DiagnosticUnavailableReason`,
  `FittedExpiryExtrapolation` and `ExecutionStage` lose `as_str`; use
  `finstack_quant_core::wire::serde_label`. `EnvelopeError::to_json_pretty`,
  `CalibrationValidationReport::to_json_pretty` and the unreachable `EnvelopeError::JsonSerialize`
  (wire kind `json_serialize`) are removed.
- **calibration (WASM):** `calibrationEnvelopeContentHash`, `calibrationEnvelopeWithoutQuote` and
  `calibrationEnvelopeBumpQuotesBp` load the envelope as `calibrate` does and throw
  `CalibrationEnvelopeError` for one that is malformed, oversized or carries a wrong schema marker.
- **calibration:** explain traces drop two constant details: the `surface_built` entry of
  volatility-surface steps and the `approximate` field of bootstrap knots, which was always `false`.
- **calibration (breaking wire):** base-correlation steps drop `detachment_points`, `frequency`,
  `day_count`, `business_day_convention` and `calendar_id`. The quotes set the fitted knots and the
  CDS convention registry sets the schedule.
- **calibration (breaking):** `MarketQuote` is a Rust container with no JSON form, and
  `market_quote.schema.json` is removed. Quotes travel as `MarketDatum` entries or as their own
  quote types.
- **calibration (breaking, WASM):** `calibrationPlanStepIds` and
  `calibrationValidationReportIsValid` are removed; read `plan.steps` and `report.errors`.
- **calibration (Python stubs):** `ForwardCurveParams` no longer lists a `method` field Rust
  rejects, `InflationCurveParams.calendar_id` is optional and `BaseCorrelationParams.date_regime`
  is required.
