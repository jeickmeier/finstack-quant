# Factor models

Canonical multi-asset factor-modelling primitives: factor definitions and
market mappings, dependency-to-factor matching, factor covariance, the
positions × factors `SensitivityMatrix`, and a deterministic hierarchical
credit calibrator with its decomposition counterpart.

Credit has the deepest implementation today: a sequential peel that calibrates
a `CreditFactorModel` from complete, aligned issuer-spread history and decomposes
observed spreads into level factor values. Rates, equity, FX, volatility,
commodity, and inflation factors are first-class through the generic
`FactorType`, `FactorDefinition`, `MarketMapping`, `MatchingConfig`, and
`FactorModelConfig` types, but have no calibrator of their own yet.

Shared calculation ownership is indexed in [`ARCHITECTURE.md`](../../ARCHITECTURE.md#calculation-index).

## Position in the stack

Package `finstack-quant-factor`. Depends only on `finstack-quant-core` among
workspace crates (using `nearest_correlation` / `validate_correlation_matrix`
from `core::math::linalg` in covariance assembly and `SimpleLinearFit` /
`ScaledSumOfSquares` from `core::math` in the peel). Consumed by
`finstack-quant-attribution` (credit-factor P&L
decomposition), `finstack-quant-portfolio` and the Python/WASM bindings.

It is a crate of its own, not a module of `finstack-quant-models`, so that a
factor edit does not rebuild the pricing stack: `finstack-quant-models` and every
valuations crate must never depend on it. The umbrella crate still exposes it
at its old public path, `finstack_quant::models::factor`, and the bindings keep
the `models.factor` namespace.

Pricing engines that take `&dyn Instrument` — the delta-based and
full-repricing factor sensitivity engines — live in
[`finstack-quant-portfolio`](../portfolio/README.md)'s `sensitivity` module,
because they depend on the instrument trait surface. This crate provides only
the storage type they fill in.

## Public surface

The crate root exports configuration, covariance, envelope, factor,
dependency, matching config, and sensitivity types. The public submodules are
`credit`, `risk`, and `schema`.

| Group | Items |
|-------|-------|
| Factor identity | `FactorId`, `FactorType` (`Rates`, `Credit`, `Equity`, `Fx`, `Volatility`, `Commodity`, `Inflation`, `Custom { name, units }`), `FactorDefinition` |
| Market mapping | `MarketMapping` (`AssignmentCredit`, `CreditSpread`, `CurveParallel`, `CurveBucketed`, `EquitySpot`, `FxRate`, `VolShift`), `MarketDependency`, `DependencyType`, `CurveType` |
| Run configuration | `FactorModelConfig`, `FactorBasis`, `FactorCoordinate`, `RiskMeasure`, `BumpSizeConfig`, `UnmatchedPolicy` |
| Covariance | `FactorCovarianceMatrix`, `FactorCovarianceOrigin` |
| Persistence | `FactorModelConfigEnvelope`, `FactorModelConfigSchema` |
| Matching | `MatchingConfig`, `MappingRule`, `DependencyFilter`, `AttributeFilter`, `FactorMatcher`, `FactorNode`, `HierarchicalConfig`, `CreditHierarchicalConfig`, `FactorMatch`, `FactorMatchEntry`, `MatchEvidence`, `MatchSelection`, `FactorMatchError`, `bucket_factor_id`, `parse_bucket_factor_id`, `CREDIT_GENERIC_FACTOR_ID`, `ISSUER_ID_META_KEY` |
| Sensitivity | `SensitivityMatrix`, `SensitivityMatrixJson` |
| Credit (`credit`) | `credit::hierarchy`, `credit::calibration`, `credit::decomposition` |
| Risk (`risk`) | `decompose_factors`, `position_risk_report`, `evaluate_risk_budget`, `build_stress_attribution` |
| Schemas (`schema`) | `ARTIFACTS` |

```rust
use finstack_quant_factor::{FactorDefinition, FactorId, FactorType, MarketMapping};
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::types::CurveId;

let def = FactorDefinition {
    id: FactorId::new("USD_10Y_SWAP"),
    factor_type: FactorType::Rates,
    market_mapping: MarketMapping::CurveParallel {
        curve_ids: vec![CurveId::new("USD-OIS")],
        units: BumpUnits::RateBp,
    },
    description: Some("USD 10Y swap rate".to_string()),
};
assert_eq!(def.factor_type, FactorType::Rates);
```

`FactorModelConfig::new` and deserialization check the same contract. Specify
`risk_measure` and `horizon_years` explicitly. A zero horizon requires zero
covariance. Every finite-difference run needs a positive finite step for each
active factor. Asset-class settings apply only when supplied. An override
names one declared factor and takes precedence. Custom additive curve
factors require both an explicit unit and an override.

Use `AssignmentCredit` for issuer loadings and `CreditSpread` for explicit
CDS par-spread quote replay. Both use `credit_bp` coordinates. Direct
`CurveParallel` and `CurveBucketed` credit factors use `hazard_bp` for
native annual intensity at fixed recovery. A market mapping needs distinct
nonblank targets. Bucket tenors increase strictly and the finite signed
weights include at least one nonzero entry. `VolShift` adds volatility
points (one adds 0.01 to decimal sigma). Equity and FX move by relative
percent. `FactorBasis` identifies the reporting currency, covariance horizon
and both ordered sets of coordinates for risk aggregation. Calibrated and
forecast covariance matrices retain their original ordered coordinates and
horizon through serialization. External raw matrices take their declared
basis from the enclosing configuration or risk request.

### Errors

The crate defines no root `Error`; fallible entry points return
`finstack_quant_core::Result`. Two scoped `thiserror` enums exist for domains
core cannot express: `FactorMatchError` and
`credit::decomposition::DecompositionError`.

## Dependency assignment

Compile a `MatchingConfig` with `build_matcher(covariance.factor_ids())`.
Admission checks every declared branch, including shadowed rules and
authorized proxies. Cascades and trees share a depth limit of 32 and a
100,000-item budget for nodes, rules, attribute predicates and credit
loadings. A credit hierarchy counts toward the nesting limit.

`match_factor` returns the ordered exposures and `MatchEvidence` for a hit.
Cascade and child paths use zero-based indices. Table evidence names the
first eligible rule and every later overlapping rule for that dependency.
Credit evidence records the exact issuer ID, any new-issuer proxy source,
and separate lists for omitted zero and folded loadings. Generic credit
remains present even at zero. An unknown issuer without authorization
stops a cascade with `FactorMatchError::UnmatchedCreditIssuer`. A later
wildcard cannot assign that issuer a loading.

## Factor risk

Pass the weighted sensitivity matrix, covariance, requested measure and
`FactorBasis` to `decompose_factors`. The basis declares the reporting
currency, the covariance horizon in years and the ordered coordinates of
both matrices. Generated matrices also retain their source units. A
forecast already includes the time scale.

`RiskDecomposition` retains the systematic variance, the derivative of
variance and the signed variance allocations. A raw amount outside direct
binary64 representation is stored as `significand × 2^exponent`. Its
nullable numeric table cell is empty when the amount cannot be represented.
For one overlay, supply independent net source variances and signed
position allocations to `apply_residual_contributions`. The currency
and horizon must match and zero cross-covariance must be explicit.
Each position can appear once per source. The operation checks the
combined measure before changing the result, even when every residual is zero.

## Position risk and historical stress

Supply unique position identifiers in source order and a decimal confidence
strictly between 0.5 and 1. A budget also requires an explicit positive
utilization threshold. For example, 1.2 flags consumption above 120% of the
target. Parametric inputs and historical P&Ls must be finite before serialization.
An exactly zero total has no relative contributions. A nonzero total retains
its contributions even when quoted in very large currency units. Joined VaR and
ES tables reject duplicate position IDs on either side of the join.

For a nonempty historical book, both the report and standalone stress require
at least two observations of tail mass. At 99% confidence with 250 scenarios,
the worst 2.5 observations contribute. If the third and fourth worst scenarios
tie at the boundary, their weights are 0.25 each. The report publishes
`tail_mass = 2.5`, `n_tail_scenarios = 4` and each scenario's `weight`.
Hosts supply one row per position. The low-level Rust stress kernel accepts
a flat scenario-major buffer.

## Credit model

Each issuer spread `S_i` decomposes linearly over a hierarchy of factors:

```text
S_i ≡ β_i^PC · g
      + Σ_k β_i^level_k · L_k(g_i^k)
      + adder_i
```

`g` is the supplied generic series. `L_k` is a bucket factor at level
`k` of the ordered hierarchy, such as rating → region → sector. `adder_i`
is the final issuer residual. Callers supply decimal spreads in `(-0.5, 2)`,
where `0.01` means 100 bp. Spreads, changes, factors and adders are measured
in bp after conversion. Annualized covariance is in bp² per year. Position
exposure is `β × CS01` in reporting currency per bp.

### Calibration

`CreditCalibrator::new(config).calibrate(inputs)` requires an explicit
configuration and a complete panel of at least three dates. Supply the same
nonblank `observation_cut` on `HistoryPanel` and `GenericFactorSeries`. Daily
observations cover every business day of the registered `daily_calendar`.
Monthly and quarterly panels omit that calendar, step from the first date
and preserve month ends. The annualization factors are 252, 12 and 4,
respectively. The anchor date and issuer spreads must match the last panel
observation exactly.

1. Choose levels or consecutive bp changes. Choose equal weights or DTS.
   Each DTS weight uses a fixed positive supplied spread duration in years
   times the opening spread for changes or the contemporaneous spread for
   levels and snapshots. All weights must be finite and positive. With
   equal weights, missing durations remain absent from the issuer rows.
2. Supply one positive membership threshold per hierarchy level. Count
   every issuer in the original bucket, including `BucketOnly` members.
   Folding a small bucket sets its loading to zero and skips that level.
   Narrower buckets are assessed independently.
3. Choose `GloballyOff` to elect unit loadings on the generic and active
   levels, or `Dynamic` to select issuer fits by history and overrides.
   Overrides must identify issuers in the observed panel.
   Fit the generic by centered OLS. Subtract only the applied slope times
   the factor. In hierarchy order, fit each active slope against the
   weighted **leave-one-out** mean of pre-step residuals. Apply it to the
   **inclusive** bucket mean. `TowardOne` shrinks fitted slopes only.
4. Each fit needs at least three aligned observations. A constant predictor,
   predictor variance at most `1e-12` times response variance, singleton
   bucket or unchanged membership from the nearest active ancestor requires
   explicit `allow_unit_beta_proxy` or calibration fails. The model records
   loadings, raw fitted slopes and proxy reasons. Fitted diagnostics use
   the applied residuals, so R² can be negative.
5. Estimate variance on **changes**, differencing peeled levels once.
   `Sample` uses demeaned changes and divisor `n−1`. `Ewma` uses a
   zero-mean second moment with normalized weights proportional to
   `λ^age`, with `0 < λ < 1`.
6. An annualized decimal volatility override takes priority, including zero.
   Otherwise use qualified issuer history, including a measured zero.
   Singleton self-peeling erases the residual mechanically. For unavailable
   history, `min_residual_peers` of at least two authorizes the deepest
   qualifying bucket's arithmetic mean of annualized historical volatilities.
   Overrides and proxies never enter the pool. A global mean requires
   `allow_global_residual_proxy` and the same minimum. If no source
   qualifies, calibration fails.
7. Choose `Diagonal`, `FullSampleRepaired`, `Ridge` or `LedoitWolf`.
   The middle two use sample Pearson correlations on positive-variance
   factors and explicit projection controls. Ridge adds the declared bp²
   amount to the diagonal. Ledoit–Wolf shrinks toward a scaled identity.
   The stored covariance determines annual systematic risk, including any
   regularization. Correlations with a zero-variance factor are undefined.

For a small monthly panel, use one rating bucket and take the last observation
as the anchor. The two issuers have spread durations of 2.5 and 4 years.

```rust
use std::collections::BTreeMap;
use finstack_quant_core::types::IssuerId;
use finstack_quant_factor::credit::calibration::{
    BetaShrinkage, BucketSizeThresholds, BucketWeighting, CorrelationRepairConfig,
    CovarianceStrategy, CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator,
    GenericFactorSeries, HistoryPanel, IssuerTagPanel, PanelFrequency, PanelSpace, VolModelChoice,
};
use finstack_quant_factor::credit::hierarchy::{
    CreditHierarchySpec, GenericFactorSpec, HierarchyDimension, IssuerBetaPolicy, IssuerTags,
};
use time::macros::date;

let a = IssuerId::new("A");
let b = IssuerId::new("B");
let panel = HistoryPanel {
    observation_cut: "New York close".into(),
    dates: vec![date!(2024-01-31), date!(2024-02-29), date!(2024-03-31), date!(2024-04-30)],
    spreads: BTreeMap::from([
        (a.clone(), vec![Some(0.0110), Some(0.0115), Some(0.0108), Some(0.0120)]),
        (b.clone(), vec![Some(0.0140), Some(0.0135), Some(0.0142), Some(0.0150)]),
    ]),
};
let ig = IssuerTags(BTreeMap::from([("rating".into(), "IG".into())]));
let tags = IssuerTagPanel {
    tags: BTreeMap::from([(a.clone(), ig.clone()), (b.clone(), ig)]),
};
let generic = GenericFactorSeries {
    observation_cut: "New York close".into(),
    spec: GenericFactorSpec { name: "CDX IG 5Y".into(), series_id: "cdx.ig.5y".into() },
    values: vec![0.0090, 0.0095, 0.0092, 0.0100],
};
let durations = BTreeMap::from([(a, 2.5), (b, 4.0)]);
let inputs = CreditCalibrationInputs::from_panel(panel, tags, generic, durations)?;
let config = CreditCalibrationConfig {
    hierarchy: CreditHierarchySpec { levels: vec![HierarchyDimension::Rating] },
    min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![2] },
    policy: IssuerBetaPolicy::GloballyOff,
    allow_unit_beta_proxy: false,
    min_residual_peers: None,
    allow_global_residual_proxy: false,
    beta_shrinkage: BetaShrinkage::None,
    use_returns_or_levels: PanelSpace::Returns,
    panel_frequency: PanelFrequency::Monthly,
    daily_calendar: None,
    bucket_weighting: BucketWeighting::Dts,
    vol_model: VolModelChoice::Sample,
    covariance_strategy: CovarianceStrategy::FullSampleRepaired,
    correlation_repair: CorrelationRepairConfig {
        max_iter: 200,
        tol: 1e-10,
        max_distance: 0.25,
    },
};
let model = CreditCalibrator::new(config).calibrate(inputs)?;
assert_eq!(model.as_of, date!(2024-04-30));
// DTS weights are 300 and 600. The spreads above the generic are 20 and 50 bp.
assert!((model.anchor_state.by_level[0].values["IG"] - 40.0).abs() < 1e-10);
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Replay and decomposition

Calibrated artifacts preserve the source inputs, settings, method version
and dense `factor_histories` in the chosen peel space. Restoring an artifact
checks its current financial state and replays calibrated estimates. An
externally supplied model has no calibration history to replay.

`decompose_levels(model, spreads, generic, date, proxies)` applies the frozen
issuer loadings, tags and folds to the observed population. New issuers
require a sourced `IssuerProxy` with declared factors and finite loadings.
DTS snapshots also need a positive duration for each contributor.

`decompose_period(levels_t0, levels_t1)` requires ordered snapshots on one
model basis and consistent continuing issuer metadata. It reports bp changes
for common issuer and bucket keys, entries, exits and membership changes in
continuing buckets.

The following example loads the crate's calibrated model and reconciles one
issuer's 12 bp widening over a month, including a 5 bp generic move.

```rust
use std::collections::BTreeMap;
use finstack_quant_factor::credit::decomposition::{decompose_levels, decompose_period};
use finstack_quant_factor::credit::hierarchy::CreditFactorModel;
use time::macros::date;

let model = CreditFactorModel::from_json(include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"), "/tests/data/canonical/credit_factor_model.json"
)))?;
let row = &model.issuer_betas[0];
let spreads_t0 = BTreeMap::from([(row.issuer_id.clone(), 0.0120)]);
let spreads_t1 = BTreeMap::from([(row.issuer_id.clone(), 0.0132)]);
let levels_t0 = decompose_levels(&model, &spreads_t0, 0.0100, date!(2024-04-30), None)?;
let levels_t1 = decompose_levels(&model, &spreads_t1, 0.0105, date!(2024-05-31), None)?;
let period = decompose_period(&levels_t0, &levels_t1)?;
assert!((period.d_generic - 5.0).abs() < 1e-10);

// The canonical A issuer is the sole name in IG and IG.EU. The fixed
// basis-point changes below use the two dates and its published loadings.
assert_eq!(row.issuer_id.as_str(),"ISSUER-A");
assert_eq!(period.by_level.len(),2);
assert!((period.by_level[0].deltas["IG"]-(8.511032862914766)).abs()<1e-10);
assert!((period.by_level[1].deltas["IG.EU"]-(7.486874455890274)).abs()<1e-10);
assert!((period.d_adder[&row.issuer_id]-(0.0)).abs()<1e-10);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Failure modes include `DecompositionError` variants `UnknownIssuer`, `InvalidProxy`,
`MissingTag`, `ModelInconsistent`, `SnapshotShapeMismatch`,
`DateMismatchInPeriod`, `InvalidDecimalSpread`, and `InvalidDtsWeight`.

## Sensitivity matrix

`SensitivityMatrix` is the canonical row-major dense layout
(positions × factors). It is storage plus accessors only — `zeros`,
`position_ids`, `factor_ids`, `n_positions`, `n_factors`, `delta`, `set_delta`,
`position_deltas`, `factor_deltas`, `as_slice`. The engines that fill it live
in `finstack-quant-portfolio`'s `sensitivity` module
([`delta_engine.rs`](../portfolio/src/sensitivity/delta_engine.rs),
[`repricing_engine.rs`](../portfolio/src/sensitivity/repricing_engine.rs)).

## Conventions

- `FactorId` is string-backed and case-sensitive.
- Calibrated covariance entries are annualized (co)variances in each factor's canonical
  bump unit: bp for rates and credit, % for equity/commodity/FX, vol points for
  volatility. `FactorCovarianceMatrix` documents the units contract.
- A restored `CreditFactorModel` must retain its annual horizon. For a portfolio
  forecast over a year fraction `t`, `factor_model_at` supplies covariance `t Σ`
  and records `horizon_years = t` on the matching config. Annual issuer
  volatilities stay unchanged. The portfolio engine scales their variances by `t` once.
- Credit spread inputs use decimals. Bucket weights use equal weights or DTS.
  Position exposure is `β × CS01` and annual covariance is in bp² per year.
- `decompose_period` is algebraic differencing; it does not enforce `1e-10`.
- Spec types are `#[serde(deny_unknown_fields)]`; see
  [`docs/SERDE_STABILITY.md`](../../docs/SERDE_STABILITY.md).
- This crate is `f64` throughout; it holds no `Money` and performs no FX. See
  [`INVARIANTS.md`](../../INVARIANTS.md).

## JSON schemas

Every v1 artifact is generated and checked in under
[`schemas/factor_model/1/`](schemas/factor_model/1), indexed by
[`schemas/index.json`](schemas/index.json). The `gen_factor_schemas` binary writes
them from `schema::ARTIFACTS`:

| File | Rust type |
|------|-----------|
| `factor_model_config.schema.json` | `FactorModelConfigEnvelope` |
| `credit_factor_model.schema.json` | `credit::hierarchy::CreditFactorModel` |
| `credit_calibration_config.schema.json` | `credit::calibration::CreditCalibrationConfig` |
| `credit_calibration_inputs.schema.json` | `credit::calibration::CreditCalibrationInputs` |
| `sensitivity_matrix_json.schema.json` | `SensitivityMatrixJson` |
| `market_dependency.schema.json` | `MarketDependency` |
| `levels_at_date.schema.json` | `credit::decomposition::LevelsAtDate` |
| `period_decomposition.schema.json` | `credit::decomposition::PeriodDecomposition` |
| `risk_decomposition.schema.json` | `risk::RiskDecomposition` |
| `position_risk_request.schema.json` | `risk::PositionRiskRequest` |
| `position_risk_report.schema.json` | `risk::PositionRiskReport` |
| `position_risk_decomposition.schema.json` | `risk::PositionRiskDecomposition` |
| `risk_budget_result.schema.json` | `risk::RiskBudgetResult` |
| `stress_attribution.schema.json` | `risk::StressAttribution` |

The published base URI is
`https://finstack_quant.dev/schemas/factor_model/1/`. Regenerate and verify with:

```bash
cargo run -p finstack-quant-factor --bin gen_factor_schemas -- --write
cargo run -p finstack-quant-factor --bin gen_factor_schemas -- --check
```

`mise run gen-write` and `mise run gen-check` do this for every
crate at once. The Rust serde types and strict loaders remain authoritative for
semantic validation.

## Bindings

Python (`finstack_quant.models.factor`) and WASM (`models.factor`) bind factor
configuration/covariance wrappers, credit hierarchy calibration and
decomposition (`credit`), factor/position risk and budget kernels (`risk`), and
JSON schemas (`schema`), while matching internals and `SensitivityMatrix`
builder details remain Rust-owned.

The authoritative contract is
[`parity_contract.toml`](../../finstack-quant-py/parity_contract.toml).

## Tests and benchmarks

| Path | Contents |
|------|----------|
| [`tests/factor/credit_calibration.rs`](tests/factor/credit_calibration.rs) | Credit calibrator end to end |
| [`tests/factor/credit_holdout.rs`](tests/factor/credit_holdout.rs) | Frozen loadings, held-out residual moves, singleton peer selection and signed R² |
| [`tests/factor/credit_decomposition.rs`](tests/factor/credit_decomposition.rs) | Level and period decomposition |
| [`tests/factor/host_bridges.rs`](tests/factor/host_bridges.rs) | Accessors and labels the Python and WASM bindings call |
| [`tests/factor/canonical_contract.rs`](tests/factor/canonical_contract.rs) | Serialization matches the checked-in `credit_factor_model.json` and `factor_model_config.json` goldens byte for byte |
| [`tests/factor/credit_peel_parity.rs`](tests/factor/credit_peel_parity.rs) | Calibration peel vs. decomposition agreement |
| [`tests/factor/multi_asset_config.rs`](tests/factor/multi_asset_config.rs) | Generic `FactorModelConfig` across asset classes |
| [`tests/factor/strictness.rs`](tests/factor/strictness.rs) | `deny_unknown_fields` behavior |
| [`tests/factor/schema_contract.rs`](tests/factor/schema_contract.rs) | Generated schemas match the Rust types |
| [`tests/data/canonical/`](tests/data/canonical) | `credit_factor_model.json` and `factor_model_config.json` with SHA-256 sidecars |
| [`benches/factor_model.rs`](benches/factor_model.rs) | Calibration and decomposition throughput |

## References

Entries live in [`docs/REFERENCES.md`](../../docs/REFERENCES.md):

- Factor models and exposure-based risk —
  [`#meucci-risk-and-asset-allocation`](../../docs/REFERENCES.md#meucci-risk-and-asset-allocation)
- Euler capital allocation —
  [`#tasche-2008-capital-allocation`](../../docs/REFERENCES.md#tasche-2008-capital-allocation)
- Ledoit-Wolf shrinkage —
  [`#ledoitwolf2004`](../../docs/REFERENCES.md#ledoitwolf2004)

## Verification

```bash
mise run rust-lint-crate -- finstack-quant-factor
mise run rust-test-crate -- finstack-quant-factor
mise run rust-bench-crate -- finstack-quant-factor factor_model
```

Workspace gates (`mise run rust-lint`, `mise run rust-test`, `mise run rust-doc`
— the last one runs doctests) are what CI enforces. Use `cargo nextest`, not
`cargo test`, for crate-scoped runs; see
[`CONTRIBUTING.md`](../../CONTRIBUTING.md).
