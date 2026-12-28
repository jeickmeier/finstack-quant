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
| Factor identity | `FactorId`, `FactorType` (`Rates`, `Credit`, `Equity`, `Fx`, `Volatility`, `Commodity`, `Inflation`, `Custom(String)`), `FactorDefinition` |
| Market mapping | `MarketMapping` (`CurveParallel`, `CurveBucketed`, `EquitySpot`, `FxRate`, `VolShift`), `MarketDependency`, `DependencyType`, `CurveType` |
| Run configuration | `FactorModelConfig`, `RiskMeasure`, `BumpSizeConfig`, `UnmatchedPolicy` |
| Covariance | `FactorCovarianceMatrix` |
| Persistence | `FactorModelConfigEnvelope`, `FactorModelConfigSchema` |
| Matching | `MatchingConfig`, `MappingRule`, `DependencyFilter`, `AttributeFilter`, `FactorMatcher`, `FactorNode`, `HierarchicalConfig`, `CreditHierarchicalConfig`, `FactorMatchEntry`, `FactorMatchError`, `bucket_factor_id`, `parse_bucket_factor_id`, `CREDIT_GENERIC_FACTOR_ID`, `ISSUER_ID_META_KEY` |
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

### Errors

The crate defines no root `Error`; fallible entry points return
`finstack_quant_core::Result`. Two scoped `thiserror` enums exist for domains
core cannot express: `matching::FactorMatchError` and
`credit::decomposition::DecompositionError`.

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

`g` is a generic (PC) factor common to all issuers, `L_k(·)` are per-bucket
factors at hierarchy level `k` (e.g. rating → region → sector), and `adder_i`
is the per-issuer idiosyncratic residual at the calibration anchor. The same
identity holds for first differences. `decompose_period` is algebraic
differencing of two snapshots; it does not numerically enforce a tolerance.
Callers checking the identity typically use absolute tolerance `1e-10`.

Callers pass **decimal** spreads (`0.01` = 100 bp). Calibration and
`decompose_levels` convert `× 10_000` at entry. Artifact internals, factor
histories, anchor/decompose outputs, and `Σ` stay in **bp** so they match
CS01 (P&L per bp). Values that look like bp (e.g. `100.0`) are rejected.

Issuers are classified as either `IssuerBeta` (fits a per-level β) or
`BucketOnly` (β fixed at `1.0`) according to an `IssuerBetaPolicy` plus
per-issuer `IssuerBetaOverride` entries. The default policy is
`GloballyOff`. When `IssuerBeta` is on, OLS uses the **leave-one-out**
bucket mean so β is not biased toward 1; the stored/peeled factor is the
**full-bucket** weighted mean so `S_i = β g + Σ β_k L_k + adder` holds.

Bucket means default to **DTS** weights (`SD_years × spread_bp`, Ben Dor /
Barclays). This is the factor-construction weight for risk forecast and
contribution. Position exposure remains `β × CS01`; DTS does not replace
CS01. `BucketWeighting::Equal` is the opt-out for tests and simple books.

### Calibration

`CreditCalibrator::new(config).calibrate(inputs)` runs a deterministic
sequential peel:

1. Classify each issuer (`IssuerBeta` vs `BucketOnly`).
2. Optionally difference the spread panel into returns (`PanelSpace`).
3. Inventory hierarchy buckets and fold up under-populated buckets.
4. **PC peel** — regress each `IssuerBeta` issuer's series on the generic
   factor; the residual propagates forward.
5. **Per-level peel** — bucket means become factor returns; `IssuerBeta`
   issuers fit a per-level β against the bucket factor and the residual
   propagates.
6. Adder series → per-issuer idiosyncratic vol through a
   caller-override → history → bucket-peer-proxy → global-mean → zero cascade.
7. **Anchor** every factor's level value at `as_of`, applying the same peeling
   logic to a single observation in level space.
8. Per-factor variance forecast via the configured `VolModelChoice`:
   `Sample` (unbiased sample variance) or `Ewma { lambda }` (RiskMetrics
   exponentially weighted, λ ∈ (0, 1)).
9. Correlation and covariance per `CovarianceStrategy`:
   - `Diagonal` — identity ρ, `Σ = diag(σ²)`.
   - `Ridge { alpha }` — sample ρ (PSD-repaired if needed), `Σ = D·ρ·D + α·I`.
   - `FullSampleRepaired` (default) — sample ρ repaired via nearest-correlation
     projection, `Σ = D·ρ_repaired·D`.
   - `LedoitWolf` — identity-target shrinkage; Σ and ρ both come from the
     shrunk estimator over complete-case dates.
10. Assemble `FactorModelConfig` with `MatchingConfig::CreditHierarchical`,
    build `CreditCalibrationDiagnostics`, and run `CreditFactorModel::validate()`
    before returning.

For a small monthly panel, use one rating bucket and take the last observation
as the anchor. The two issuers have spread durations of 2.5 and 4 years.

```rust
use std::collections::BTreeMap;
use finstack_quant_core::types::IssuerId;
use finstack_quant_factor::credit::calibration::{
    BucketSizeThresholds, CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator,
    GenericFactorSeries, HistoryPanel, IssuerTagPanel,
};
use finstack_quant_factor::credit::hierarchy::{
    CreditHierarchySpec, GenericFactorSpec, HierarchyDimension, IssuerTags,
};
use time::macros::date;

let a = IssuerId::new("A");
let b = IssuerId::new("B");
let panel = HistoryPanel {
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
    spec: GenericFactorSpec { name: "CDX IG 5Y".into(), series_id: "cdx.ig.5y".into() },
    values: vec![0.0090, 0.0095, 0.0092, 0.0100],
};
let durations = BTreeMap::from([(a, 2.5), (b, 4.0)]);
let inputs = CreditCalibrationInputs::from_panel(panel, tags, generic, durations)?;
let config = CreditCalibrationConfig {
    hierarchy: CreditHierarchySpec { levels: vec![HierarchyDimension::Rating] },
    min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![2] },
    ..CreditCalibrationConfig::default()
};
let model = CreditCalibrator::new(config).calibrate(inputs)?;
assert_eq!(model.as_of, date!(2024-04-30));
// DTS weights are 300 and 600. The spreads above the generic are 20 and 50 bp.
assert!((model.anchor_state.by_level[0].values["IG"] - 40.0).abs() < 1e-10);
# Ok::<(), Box<dyn std::error::Error>>(())
```

`CreditCalibrationConfig::default()` uses `IssuerBetaPolicy::GloballyOff`,
`VolModelChoice::Sample`, `CovarianceStrategy::FullSampleRepaired`,
`BetaShrinkage::None`, `PanelSpace::Returns`, `PanelFrequency::Monthly`
(annualizes with 12), and `BucketWeighting::Dts`. The history panel must be
a complete regular grid of that frequency with no `None` issuer observations.
`FullSampleRepaired` rather than `Diagonal` is deliberate: an
identity-correlation default silently drops cross-factor correlation and
understates the vol of a correlated long book.

Embedded `factor_histories` are dense bp series (no `None → 0.0`) kept as
calibration provenance. Parametric `sᵀΣs` is the portfolio risk engine.

### Determinism

Every keyed map is a `BTreeMap`, every iteration order is stable, and
peer-proxy vol lists are sorted. Two calibrations with byte-identical inputs
serialize to byte-identical JSON.

### Decomposition

`decompose_levels(model, spreads, generic, date, runtime_tags)` takes a
calibrated `CreditFactorModel` plus observed issuer spreads at a date and
returns a `LevelsAtDate` — the generic factor, per-level bucket values, and
per-issuer adders. Issuers absent from the model can still be decomposed under
bucket-only semantics by supplying `runtime_tags`.

`decompose_period(levels_t0, levels_t1)` differences two snapshots into a
`PeriodDecomposition` (`d_generic`, per-level deltas, `d_adder`). The
linear identity on `ΔS_i` is algebraic when both snapshots share the same
model vintage and tags; the function does not enforce a numerical tolerance.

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

Failure modes surface through `DecompositionError`: `UnknownIssuer`,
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
- Credit callers pass decimal spreads; internals and `Σ` are bp. DTS weights
  bucket factors; position exposure is `β × CS01`.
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
