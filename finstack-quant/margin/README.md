# finstack-quant-margin

Margin agreement terms, collateral rules, VM/IM calculators, XVA formulas, and
standardized regulatory capital engines.

The crate is standalone from `finstack-quant-valuations` so consumers can share
CSA terms, IM/VM engines, registry-backed defaults, and capital helpers without
pulling in the instrument stack.

Shared calculation ownership is indexed in [`ARCHITECTURE.md`](../../ARCHITECTURE.md#calculation-index).

## Position in the stack

Depends only on `finstack-quant-core` (plus `serde`, `serde_json`, `time`,
`tracing`, and `schemars`).
It does **not** depend on `finstack-quant-valuations` or
`finstack-quant-models`; the [`Marginable`](src/traits.rs) trait is the seam,
and valuations implements it as a bridge layer.

Consumed by `finstack-quant-valuations`, re-exported from the umbrella crate as
`finstack_quant::margin`, and bound in both Python and WASM.

## Workflows

- **OTC agreements** — CSA terms, VM parameters, IM methodology and
  eligible collateral schedules (`OtcMarginSpec`, `CsaSpec`).
- **Margin calculators** — variation margin, ISDA SIMM, BCBS-IOSCO schedule IM,
  collateral-haircut IM, and CCP proxy IM.
- **Regulatory capital** — FRTB sensitivity-based approach and SA-CCR EAD
  (`regulatory::frtb`, `regulatory::sa_ccr`).
- **XVA** — CVA/DVA/FVA/MVA over caller-supplied exposure profiles
  (`xva::{cva, mva, types}`).

## Public modules

| Module | Role |
|--------|------|
| `types` | CSA, collateral, SIMM, netting, margin-call, and threshold types |
| `calculators` | `VmCalculator` plus the four IM engines and the `ImCalculator` trait |
| `metrics` | `MarginUtilization`, `ExcessCollateral`, `MarginFundingCost`, `Haircut01` — the two-`Money` constructors return `Result` and reject cross-currency inputs |
| `regulatory` | `frtb` (SBA) and `sa_ccr` (EAD) |
| `xva` | `types`, `cva`, `mva` |
| `table` | `SensitivityRow`, `ExposureRow`, and `to_table()`/`to_rows()`/`from_rows()` tabular exports |
| `schema` | `MarginEnvelope`, `MarginSchema`, and the generated JSON Schema contract |
| `constants` | Shared heuristics (`ONE_BP`, standard tenor buckets, IG spread threshold, …) |

The crate root re-exports [`Marginable`](src/traits.rs) and `SimmVersion`
(`finstack_quant_margin::{Marginable, SimmVersion}`). The registry module is
`pub(crate)`. Configured defaults are reached through public constructors such
as `CsaSpec::regulatory`, `SimmCalculator::from_finstack_config`, and
`calculators::im::ScheduleImCalculator::from_finstack_config`.

## Quick examples

### Bilateral OTC spec

```rust
use finstack_quant_margin::types::{CsaSpec, OtcMarginSpec};

let csa = CsaSpec::usd_regulatory("USD-OIS")?;
let spec = OtcMarginSpec::bilateral_simm(csa);

assert!(spec.csa.requires_im());
assert_eq!(spec.csa.vm_params.frequency.to_string(), "daily");
# Ok::<(), finstack_quant_core::Error>(())
```

`OtcMarginSpec::usd_bilateral("USD-OIS")` is the one-call equivalent that resolves the CSA
from the embedded registry.

### SIMM from sensitivities

```rust
use finstack_quant_core::currency::Currency;
use finstack_quant_margin::SimmVersion;
use finstack_quant_margin::calculators::im::SimmCalculator;
use finstack_quant_core::dates::Date;
use finstack_quant_margin::types::SimmSensitivities;
use time::Month;

let calc = SimmCalculator::new(SimmVersion::V2_6)?;

let mut sensitivities = SimmSensitivities::new(Currency::USD);
sensitivities.add_ir_delta(Currency::USD, "5Y", 50_000.0);
sensitivities.add_equity_delta("AAPL", 100_000.0);

let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
let result = calc.calculate_from_sensitivities(&sensitivities, Currency::USD, as_of)?;
// ISDA SIMM v2.6 D, G and K. Weights 60 bp and 50%, correlation 7%.
// Allow one cent of rounding in the correlated USD amount.
assert_eq!(result.breakdown["IR_Delta"].amount(), 3_000_000.0);
assert_eq!(result.breakdown["Equity_Delta"].amount(), 5_000_000.0);
assert!((result.amount.amount() - 6008327.554319921).abs() < 0.01);
# Ok::<(), finstack_quant_core::Error>(())
```

`calculate_from_sensitivities(&sens, currency, as_of)` is the canonical entry
point: it validates the container (unknown tenors and commodity buckets are
rejected rather than priced as zero) and returns the computed total and
breakdown wrapped in an `ImResult` with methodology and MPOR stamped.

### Variation margin

```rust
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use time::Month;
use finstack_quant_core::money::Money;
use finstack_quant_margin::types::CsaSpec;
use finstack_quant_margin::calculators::VmCalculator;

let calc = VmCalculator::new(CsaSpec::usd_regulatory("USD-OIS")?);

let exposure = Money::new(5_000_000.0, Currency::USD)?;
let posted = Money::new(3_000_000.0, Currency::USD)?;
let as_of = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");

let result = calc.calculate(exposure, posted, as_of)?;
assert!(result.requires_call());
assert_eq!(result.collect_amount, Money::from((2_000_000_i64, Currency::USD)));
assert_eq!(result.post_amount, Money::zero(Currency::USD));
# Ok::<(), finstack_quant_core::Error>(())
```

`VmCalculator::calculate` rejects an exposure or collateral amount whose currency
differs from `csa.base_currency` — it never converts implicitly. `VmResult`
carries `gross_exposure`, `net_exposure`, `post_amount`, `collect_amount`, and
the `settlement_date` derived from the VM parameters' `settlement_lag` on the
CSA calendar.

### `Marginable` integration

```rust
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::types::{NettingSetId, OtcMarginSpec, SimmSensitivities};

struct ExampleTrade {
    id: String,
    spec: OtcMarginSpec,
    mtm: Money,
    sensitivities: SimmSensitivities,
}

impl Marginable for ExampleTrade {
    fn id(&self) -> &str {
        &self.id
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        Some(&self.spec)
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        None
    }

    fn simm_sensitivities(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<SimmSensitivities> {
        Ok(self.sensitivities.clone())
    }

    fn mtm_for_vm(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Ok(self.mtm)
    }
}
```

Only `id`, `margin_spec`, `netting_set_id`, `simm_sensitivities`, and
`mtm_for_vm` are required. Both `im_exposure_base` and `regulatory_notional`
default to `Ok(None)`.

## Conventions

- Rates, spreads, and haircuts are decimal fractions unless a field name says
  otherwise — for example `funding_spread_bp` and `funding_benefit_bp` on
  `xva::types::FundingConfig`, and `spread_bp` / `knots` on
  `xva::mva::MarginFundingSpread`, are basis points.
- VM/IM thresholds, MTAs, independent amounts, and all calculator results are
  `Money`. Currency mismatches error rather than converting.
- `Marginable::simm_sensitivities` expects currency-denominated risk measures
  per 1bp rate/credit move or per 1% relative equity/FX/commodity price move.
  Vegas are `sigma * dPV/dsigma`, before VRW, HVR and concentration; non-IR
  sigma follows paragraph 10(b). Concentration uses raw sensitivities, in the
  units of the official USD-million threshold tables. The supported
  v2.6 calculation is an indicative USD-only approximation: product-class,
  subcurve delta/vega, equity classification, non-qualifying credit classification,
  commodity within-bucket factor detail and IR vega underlying-maturity dimensions
  remain incomplete. Unclassified equity and non-qualifying credit use the
  published residual parameters. Curvature uses `SimmCurvatureSensitivity` to
  retain risk tenor, factor and option expiry, applying expiry scaling before
  netting. Curvature no longer accepts a scalar per class. FX vega and
  curvature inter-pair correlation is parameterized separately via
  `fx_vega_correlation` (default `0.50`). `SimmSensitivities::scaled_to_currency`
  is fallible (`Result<Self>`) and rejects cross-currency scaling when
  `fx_delta` is populated. Results carry `approximation = true`; this is not a
  current regulatory SIMM implementation.
- **FRTB risk weights reproduce the Basel tables as published, so the expected
  sensitivity scale varies by risk class**: GIRR/CSR/equity/commodity/FX delta
  weights are in percent (so feed `$` per 1 percentage-point or 1 % move — GIRR
  delta is 100× DV01), while vega weights are decimal and multiply volatility-scaled vega
  (`sigma * dV/dsigma`). Pre-scale your sensitivity feed; do not edit the weight tables. The full
  table is in the [`regulatory::frtb`](src/regulatory/frtb/mod.rs) module docs.
- Invoked through the `ImCalculator` trait, schedule IM requires
  `Marginable::regulatory_notional`, whereas the cleared-IM proxy and haircut
  IM require `Marginable::im_exposure_base`. Both paths fail closed rather than
  falling back to MtM as a pseudo-notional.
- `CsaSpec::apply_im_terms` applies the CSA's allocated threshold and MTA once
  to summed gross IM already calculated for the elected MPOR. It returns
  `ImCollateralResult` with gross model IM, target collateral, current balance,
  signed transfer and segregation. Positive transfers post additional IM;
  negative transfers return excess. MTA equality triggers a transfer. IM and VM
  remain separate; segregated IM cannot be reused to meet VM. The caller allocates
  any group-wide threshold across CSAs.
- XVA adjustments are positive when they cost the desk and compose as
  `total_xva = CVA − DVA + FVA + MVA`. `ExposureProfile::validate` requires
  `dates[0] == as_of`, `times[0] == 0.0`, strictly increasing dates and times,
  and ACT/365F or ACT/360 reconciliation between `dates` and `times`;
  `ImProfile::validate` likewise requires at least two strictly increasing dates
  anchored at `as_of`.
- Persisted SIMM and FRTB tuple-keyed sensitivities serialize as deterministic
  sorted entry arrays (`SimmSensitivitiesJson`, the FRTB wire type), because
  tuple keys were never representable as JSON object keys.

See [`INVARIANTS.md`](../../INVARIANTS.md) for the workspace-wide Decimal/f64,
currency-safety, and serde rules.

## Calculators

| Calculator | Entry point | Notes |
|------------|-------------|-------|
| `VmCalculator` | `calculate(exposure, posted, as_of)` | Applies CSA threshold, MTA, rounding, and settlement dating. `generate_margin_calls` enforces frequency, strictly increasing dates, and settlement-lag pending transfers; `margin_call_dates` returns inclusive window call dates. |
| `SimmCalculator` | `calculate_from_sensitivities` | Indicative historical v2.6 parameters from the registry; USD inputs only and results explicitly approximate. Risk-class aggregation reduces in a canonical order so the quadratic form is bit-reproducible. |
| `ScheduleImCalculator` | `calculate_for_notional`, `calculate_netting_set_with_ngr` | Re-exported at `calculators::im::ScheduleImCalculator`. BCBS-IOSCO grid (`BCBS_IOSCO_SCHEDULE_ID = "bcbs_iosco"`); `calculate_netting_set_with_ngr` takes `&[ScheduleNettingPosition]`; the `ImCalculator` path reads `regulatory_notional`. |
| `ClearingHouseImCalculator` | `calculate_conservative` | Scales an explicit exposure base by registry-backed conservative proxy rates (`lch_swapclear`, `ice_clear_credit`, `cme`, `generic_proxy`). |
| `HaircutImCalculator` | `calculate_for_collateral` | Uses `with_collateral_terms` to match maturity/rating eligibility and the matching entry’s haircut and FX add-on; rejects ineligible or negative collateral. |

The signed VM balance is positive collateral held and negative collateral posted,
including pending agreed calls. `post_amount` is desk cash paid; `collect_amount`
is desk cash received, including returns in either direction.

## Regulatory capital

`FrtbSbaEngine::default()` runs all scenarios and risk classes;
`FrtbSbaEngine::new(scenarios, risk_classes)` and
`FrtbSbaEngine::with_selection(selection)` restrict either.
`calculate(&FrtbSensitivities)` returns an
`FrtbSbaResult` with delta/vega/curvature by risk class, DRC, RRAO, the binding
correlation scenario, per-scenario charges, and stamped `ResultsMeta`.

`SaCcrEngine::default()` (or `SaCcrEngine::with_alpha(alpha)`) plus
`calculate_ead(&[SaCcrTrade], &SaCcrNettingSetConfig)` returns an `EadResult`
with replacement cost, PFE, multiplier, add-on breakdown, alpha, reporting
maturity factor, `pre_cap_ead`, `unmargined_cap`, and `is_capped`. Per Basel
CRE52.10/23, the unmargined cap excludes collected VM while retaining NICA and
posted collateral. Note that `EadResult::maturity_factor` is a **reporting
summary only** for unmargined sets — a tenor-weighted average, not the
per-trade factors actually used inside the add-on.

## XVA scope

`xva::types::ExposureProfile` is a container: callers supply the EPE/ENE grid
from their own simulation or valuation stack, and `xva::cva::{compute_cva,
compute_dva, compute_fva, compute_bilateral_xva}` and `xva::mva::compute_mva`
turn it into adjustments. `xva::mva::im_profile_from_simm` builds an IM profile
from a SIMM amount and an `ImDecayProfile`.

Exposure *generation* — rolling curves forward and repricing instruments — is out
of scope: it needs the pricing stack, which sits above this crate. Wrong-way risk
and scenario carry are also out of scope.

## Embedded data and configuration

Reference data lives in five JSON files under `data/margin/`. Four are embedded
at build time via `include_str!` (`src/registry/embedded.rs`) and overlayable
at runtime; `ccp_methodologies.v1.json` and the `asset_class_defaults` array in
`collateral_schedules.v1.json` are compiled into `const` tables in
`src/registry/generated_defaults.rs` by
`scripts/codegen/generate_embedded_defaults.py` (`mise run gen-write`):

| File | Loading | Purpose |
|------|---------|---------|
| [`data/margin/defaults.v1.json`](data/margin/defaults.v1.json) | Embedded + overlayable | Default VM/IM parameters, `cleared_settlement` (`mta: 0.0`), and `currency_overrides` (e.g. `JPY` JFSA ceilings) |
| [`data/margin/schedule_im.v1.json`](data/margin/schedule_im.v1.json) | Embedded + overlayable | Schedule IM grids (e.g. `bcbs_iosco`) |
| [`data/margin/collateral_schedules.v1.json`](data/margin/collateral_schedules.v1.json) | `entries` embedded + overlayable; `asset_class_defaults` codegen-only | Eligible collateral schedules and haircuts |
| [`data/margin/ccp_methodologies.v1.json`](data/margin/ccp_methodologies.v1.json) | Codegen-only (`generated_defaults.rs`) | CCP proxy rates and MPOR |
| [`data/margin/simm.v1.json`](data/margin/simm.v1.json) | Embedded + overlayable | SIMM weights, correlations (including `fx_vega_correlation`), concentration thresholds |

Overlays go in the `FinstackConfig` extension key `margin.registry.v1`. The
overlay is a deep object merge over a root supporting the four sections
`defaults`, `schedule_im`, `collateral_schedules`, and `simm` — each section
mirroring its file, so overriding a VM default nests `defaults` twice:

```json
{
  "extensions": {
    "margin.registry.v1": {
      "defaults": {
        "defaults": {
          "vm": { "mta": 250000.0 }
        }
      }
    }
  }
}
```

Every wire struct denies unknown fields, and top-level overlay keys are
validated strictly (`ccp`, `collateral_schedules.asset_class_defaults`, and any
unknown top-level key are explicitly rejected), so a mis-nested or unsupported
overlay errors instead of being silently ignored. Objects merge key-by-key;
arrays and scalars are replaced wholesale, and `null` replaces rather than
deletes.

## JSON Schema contract

`MarginEnvelope` is the strict root: exactly one of an `OtcMarginSpec`, a
`CsaSpec`, or a `MarginCall`, each carrying the required marker
`"schema": "finstack_quant.margin/1"`. The generated schema is checked in at
[`schemas/margin/1/margin.schema.json`](schemas/margin/1/margin.schema.json) and
indexed by [`schemas/index.json`](schemas/index.json).

```bash
cargo run -p finstack-quant-margin --bin gen_margin_schema -- --write   # regenerate
cargo run -p finstack-quant-margin --bin gen_margin_schema -- --check   # verify
```

Both are wired into `mise run gen-write` and `mise run gen-check`.
See [`docs/SERDE_STABILITY.md`](../../docs/SERDE_STABILITY.md) and
[`docs/CONTRACTS.md`](../../docs/CONTRACTS.md).

## Bindings

- **Python** — `finstack_quant.margin` exposes `CsaSpec`, `CsaSpecBuilder`,
  `OtcMarginSpec`, `EligibleCollateralSchedule`, the domain enums and
  identifiers (`ImMethodology`, `MarginTenor`, `MarginCallType`,
  `ClearingStatus`, `CollateralAssetClass`, `NettingSetId`,
  `SimmCreditClassification`), `VmCalculator`/`VmResult`,
  `SimmCalculator`/`SimmSensitivities`/`SimmCurvatureSensitivity`,
  `ScheduleImCalculator`, `HaircutImCalculator`, `ImResult`,
  `ImCollateralResult`, the XVA surface (`FundingConfig`, `ExposureProfile`,
  `ExposureDiagnostics`, `XvaResult`, `ImProfile`, `ImDecayProfile`,
  `ImProjectionSpec`, `MarginFundingSpread`, `MvaResult`, `compute_cva`,
  `compute_dva`, `compute_fva`, `compute_bilateral_xva`, `compute_mva`,
  `im_profile_from_simm`), the four metrics types,
  `FrtbSensitivities`/`DrcPosition`/`FrtbSbaEngine`/`FrtbSbaResult`,
  `SaCcrTrade`/`SaCcrNettingSetConfig`/`SaCcrEngine`/`EadResult`, `CONSTANTS`,
  and a `schema` submodule.
- **WASM** — the `margin` namespace in
  [`exports/margin.js`](../../finstack-quant-wasm/exports/margin.js) binds the
  same surface. Engines and builders are classes (`CsaSpecBuilder`,
  `VmCalculator`, `SimmSensitivities`, `SimmCalculator`,
  `ScheduleImCalculator`, `HaircutImCalculator`, `FrtbSensitivities`,
  `FrtbSbaEngine`, `SaCcrEngine`). Specs, configs, results and enum labels are
  plain JSON values typed by the schema-generated TypeScript; the Python
  factories and methods on those classes are free functions named
  `<type><Method>` (`csaSpecUsdRegulatory`, `csaSpecToBuilder`,
  `imDecayProfileFactor`, `marginUtilizationShortfall`, …), with
  money-returning helpers (`vmResultNetMargin`, `imResultBreakdownAmount`,
  `marginUtilizationShortfall`, `marginFundingCostCostForPeriod`) returning
  currency-tagged `MoneyValue` objects. `constants()` returns
  `MarginConstants::current()`, and `computeCva`, `computeDva`, `computeFva`,
  `computeBilateralXva`, `computeMva`, and `imProfileFromSimm` are the module
  functions. The `schema` submodule mirrors Python's `schema` API (`index()`,
  `get()`, `validate()`).

## Verification

```bash
mise run rust-test-crate -- finstack-quant-margin
mise run rust-lint-crate -- finstack-quant-margin
RUSTDOCFLAGS='-D warnings' cargo doc -p finstack-quant-margin --no-deps
```

Integration suites in [`tests/margin/`](tests/margin):

| Test | Covers |
|------|--------|
| `audit_regressions.rs` | Economic boundary regressions across VM, IM, FRTB, SA-CCR, and XVA |
| `frtb_engine.rs` | FRTB SBA engine filtering, validation, and risk-class orchestration |
| `frtb_sba_charges.rs` | End-to-end FRTB SBA charges with hand-written Basel MAR21 derivations |
| `production_simm_csa_audit.rs` | SIMM v2.6 formula vectors and CSA production audit checks |
| `regulatory_determinism.rs` | Bit-deterministic FRTB, SA-CCR, and schedule IM wire/aggregation output |
| `schema_parity.rs` | Checked-in JSON Schema matches the Rust types and examples |
| `simplification_contracts.rs` | Contract invariants across margin calculators, registry overlays, and metrics |
| `table_results.rs` | Columnar `TableEnvelope` schemas across all margin result types |

Unit table-pinning tests for ISDA SIMM v2.6 weights, correlations, and
concentration thresholds live in `src/calculators/im/simm/tests.rs`
(`simm_schedule_parity_tests`).

The gate is `mise run all`. Do not run `cargo test` directly — it pulls in doc
tests the gate runs separately.

## References

- [ISDA SIMM](../../docs/REFERENCES.md#isda-simm)
- [ISDA 2016 VM CSA](../../docs/REFERENCES.md#isda-vm-csa-2016)
- [ISDA 2018 IM CSA](../../docs/REFERENCES.md#isda-im-csa-2018)
- [ISDA 2002 Master Agreement](../../docs/REFERENCES.md#isda-2002-master-agreement)
- [BCBS-IOSCO uncleared margin](../../docs/REFERENCES.md#bcbs-iosco-uncleared-margin)
- [BCBS 279 SA-CCR](../../docs/REFERENCES.md#bcbs-279-saccr)
- [BCBS FRTB minimum capital requirements (d457)](../../docs/REFERENCES.md#bcbs-frtb-minimum-capital-requirements)
- [Gregory XVA Challenge](../../docs/REFERENCES.md#gregory-xva-challenge)
- [Green XVA](../../docs/REFERENCES.md#green-xva)

Regulatory input boundaries: SA-CCR credit, equity and commodity trades require
an explicit supervisory category; options require their expiry separately from
the underlying maturity. MPOR is at least ten business days for bilateral sets
or five for cleared sets, and the caller must supply any applicable longer
period. Margined EAD is capped by its unmargined counterpart (excluding
collected VM while retaining NICA and posted collateral per Basel CRE52.10/23);
`EadResult` exposes `pre_cap_ead`, `unmargined_cap`, and `is_capped`, while
reported RC/PFE are the components before that cap. FRTB CSR/commodity delta
keys include spread basis/delivery location; equity repo-rate delta is separate
from equity spot.
DRC inputs include residual maturity and seniority, with corporate, sovereign
and local-government buckets. Securitization DRC is explicitly unsupported.
