# Metrics

Risk and analytics measures computed on demand, separate from core NPV pricing.
Calculators run through `Instrument::price_with_metrics` or directly against a
`MetricRegistry`, and `ValuationResult::get_measures()` returns their outputs.

## Layout

```
metrics/
├── ids/                  # MetricId, MetricGroup, MetricUnit, the standard catalogue
├── traits.rs             # MetricCalculator, MetricContext
├── registry/             # MetricRegistry: dependency resolution, strict errors
├── registration_macro.rs # register_metrics!
├── universal.rs          # calculators every family registry shares
├── finite_difference.rs  # curve and scalar bump helpers
├── sensitivities/        # DV01, CS01 (curve), theta, FD Greeks,
│                         # FX01, carry decomposition, breakeven, cross-factor
└── risk/                 # MarketHistory/Scenario/RiskFactorType wire types and VarConfig/VarMethod
```

`ids`, `traits`, `registry`, `universal` and `finite_difference` are private modules. `sensitivities` is public but hidden from the rendered docs. The instrument families and umbrella crate register its calculators. Each registration declares how to size and combine its results. `MetricRegistry::metric_basis_in_market` resolves the financial experiment, including the product's risk convention and any input quote replay. A replaced calculator loses the previous owner's declaration. The full VaR/Expected-Shortfall engine lives in `finstack_quant_valuations::metrics`.
Everything supported is re-exported from `crate::metrics`. `risk` is public.

## Public surface

| Item | What it is |
|------|------------|
| `MetricId` | Strongly typed metric name; also the key type of `ValuationResult::get_measures()` |
| `MetricGroup` | Ten logical groups covering every standard metric |
| `MetricCalculator` | `fn calculate(&self, &mut MetricContext) -> Result<f64>` plus `dependencies()` / `dynamic_dependencies()` |
| `MetricContext` | Instrument, `MarketContext`, `as_of`, base PV, and the `computed` cache |
| `MetricRegistry` | Calculator store with dependency resolution and strict, fail-fast errors |
| `finstack_quant_valuations::pricer::STANDARD.metrics()` | Process-wide metric registry containing every built-in family, exposed by the umbrella crate |
| `bump_surface_vol_absolute` | Absolute vol-point surface bump helper |
| `STANDARD_BUCKETS_YEARS`, `STANDARD_BUCKET_LABELS`, `format_bucket_label` | Canonical key-rate bucket grid and labels |
| `collect_period_cash`, `PeriodCash` | Period economic cash (total and income) for theta carry and attribution |
| `risk::{VarConfig, VarMethod}` | Historical VaR configuration and method wire types |
| `risk::{MarketHistory, MarketScenario, RiskFactorShift, UnshiftedHazardPolicy}` | Scenario inputs |
| `risk::RiskFactorType` | Risk-factor categories historical scenarios shift |

## MetricId

Standard IDs live in [`ids/`](ids/) and are enumerated by
`MetricId::get_standard()` — **218 metrics** partitioned across the ten
`MetricGroup` values (`Pricing`, `Carry`, `Sensitivity`, `Greeks`, `Credit`,
`Rates`, `Fx`, `Equity`, `StructuredCredit`, `Alternatives`). Every standard
metric belongs to exactly one group, and the union of the group slices equals
`get_standard()` (enforced by a test in `ids/tests.rs`).

Units, sign conventions, and bump definitions are documented per-ID in
`ids/` and in the instrument-specific metric modules. Measures are raw
`f64` but are not unitless: some are currency amounts, some currency-per-bump,
some decimal rates, some ratios or counts. Always read a value through its
`MetricId` contract.

Custom IDs (`MetricId::custom("dv01::USD-OIS")`) and composite IDs
(`MetricId::composite`) are for caller-owned bucket keys; they are not part of
the grouped cross-language contract.

Discovery:

- Rust: `MetricGroup::ALL`, `MetricGroup::metrics()`
- Registry: `MetricRegistry::available_metrics_grouped()` — registered standard
  metrics only, deterministic and sorted within each group
- Python: `finstack_quant.valuations.instruments.list_standard_metrics_grouped()`
- Per instrument type: `finstack_quant_valuations::pricer::metrics_for_instrument("fx_option")`
  (Python `metrics_for_instrument`, WASM `valuations.instruments.metricsForInstrument`)
  keeps only the grouped metrics `MetricRegistry::is_applicable` allows for that type
  and lists the applicable metrics outside every group under
  `MetricGroup::INSTRUMENT_SPECIFIC_DISPLAY_NAME`

At API boundaries, parse user-supplied names with `MetricId::parse_strict`,
which rejects anything not in `get_standard()`.

## Holding size and aggregation

A registration names the calculator and, for a linear measure, its
`MetricAggregation`. A declaration belongs to that calculator, so an
instrument override cannot inherit the universal owner's units. Series
coordinates inherit their producer's declaration unless an exact owner
exists. Replacing a calculator also replaces its declaration.

| Output | Unit and basis |
| --- | --- |
| DV01 and PV01 | Signed monetary change per positive basis point for direct curve shifts. Keep combined, discount-only, projection-only, independently shifted curves and calibrated quote replay separate. A quoted or callable bond can select workout yield or a rate move at fixed OAS. |
| FRA with `short_rate_quotes` | `dv01` measures the gain per 1 bp decrease in primary quotes. For a term basis curve, `pv01` measures the gain per 1 bp decrease in cash and basis quotes at a fixed primary curve. `forward_pv01` retains the direct projection rate increase convention. |
| FRA `gamma` | PV curvature in native currency per bp² for the same primary quote or direct curve shock as `dv01`. |
| CS01 and Hazard01 | Signed monetary change per positive basis point in the specified par spread, Z-spread, option-adjusted spread or hazard intensity. |
| Theta, carry and their monetary components | Signed totals over a common horizon. `theta_period_days` gives the realized calendar days, including fractional analytical days. For an analytical theta requested with calendar carry it describes theta. Request carry separately to inspect its calendar horizon. |
| Linear breakeven | Signed target move equal to `-carry_total / sensitivity`. A zero exposure has no unique breakeven. Composites solve on net amounts with a compatible shock and horizon. |
| Equity spot delta | Shares. Only a named coordinate such as `delta::AAPL` can form a total. |
| Bucketed vega | Money per absolute volatility point. Each cell retains the surface, expiry and strike. |
| FX01, rho, dividend and inflation risk | Money per published move. FX01 uses a relative one-percent move. Rho, Dividend01 and Inflation01 use a positive basis point. |
| Leg PV, accrued interest, `clean_price`, `dirty_price` | Amounts in the instrument's value currency. |
| `clean_price_pct`, `dirty_price_pct` | Per 100 of contractual face for bonds, or current aggregate or tranche face for structured credit. A clean amount of 995,000 on 1,000,000 face is 99.5. |
| `embedded_option_vega` | Native currency change per absolute 0.01 of short-rate model sigma. |
| `abs_delinquency`, `abs_charge_off`, `abs_excess_spread`, `abs_payment_rate` | Percent of pool balance. Annual excess spread and monthly payment rate keep their respective periods. A 5% charge-off reads 5.0. |
| `abs_ce_level` | Percent of current collateral value supporting senior notes. |
| `gross_basis`, `net_basis`, `implied_repo` | Cheapest deliverable of a bond future: basis in points per 100 face, implied repo rate as a simple annual decimal on the contract's repo day count. |
| `futures_price` | Lifecycle quote. Bond futures use points per 100 contract face, rate futures use 100 minus adjusted rate in percent, equity futures use underlying price points and total-return futures use clearing index points. FX futures quote currency per base unit and commodity futures quote currency per contract pricing unit. |
| Unqualified option Greeks, spot and FX cross-gammas, index delta and anonymous leg exposures | Apply signed holding size and retain the value at the position. |
| Yields, quotes and ratios | Preserve their quoted level through position sizing and FX translation. Omit from portfolio sums. |

`MetricRegistry::declared_convention` resolves the unit, normalization and
denominator for a specific producer. `metric_metadata` lists contract-specific
overrides in `by_instrument`. A generic `futures_price` has unit `unknown` until
the contract type is known. Priced results expose the resolved conventions through
`get_metric_conventions()` and report the producer's unit in `metric_units()`.

The `breakeven_config.target` determines the output unit at pricing time.
Each row lists the signed sensitivity used for one unit of movement.

| Target | Exposure | Unit |
| --- | --- | --- |
| `ytm` | `dv01` | 1 bp on the declared rate or yield basis |
| `z_spread`, `oas` | `cs01` | 1 bp on the instrument’s credit basis |
| `implied_vol`, `base_correlation` | `vega`, `correlation01` | 1 absolute percentage point |
| `price`, `vol_index` | `delta`, `delta_vol` | One underlying quote point or volatility index point |
| `fx`, `nav`, `basket_mark` | `fx01`, `nav01`, `basket_mark_shock` | 1% relative change in the FX quote, fund proceeds and NAV, or basket marks |
| `wacc`, `discount_rate` | `dcf::wacc01`, `real_estate::discount_rate01` | 1 bp on the embedded appraisal rate |

Use a target whose sensitivity prices the intended move. For example, a
currency option’s spot delta and a bond future’s rate sensitivity describe
different experiments. The linear estimate holds the initial sensitivity
fixed. Only instruments with a matching repricing path can use iterative
mode. Read the `BreakevenTarget` variants for the supported combinations.

`metric_bases_in_market` resolves the experiment under the original
instrument and market. The portfolio holds the reporting FX rate and lot
scale alongside those declarations. Only monetary contributions use that
FX rate. The full metric key, declared basis and any theta horizon must
agree before contributions can form a total.

## Dependencies

The registry topologically sorts calculators so dependencies run first (for
example YTM before Macaulay duration). Results land in `context.computed` for
downstream calculators to read.

A calculator whose dependency set varies at runtime — because it reads a
pricing override, say — must implement `dynamic_dependencies`, not just
`dependencies`. The registry only calls `dynamic_dependencies` when building the
computation order, so a config-dependent input declared only in `dependencies`
will be missing whenever the caller did not request it earlier in the list.

## Bucketed metrics

- 1-D: `MetricContext::store_bucketed_series` — key-rate DV01, bucketed CS01.

`store_bucketed_series` flattens every cell into `computed` under a stable composite key built
by `MetricId::composite` (`base::bucket`); 2-D matrix metrics (such as vega by expiry x strike)
insert `MetricId::composite(&base, &[row, col])` directly. Labels are written literally (`bucketed_dv01::USD-OIS::10y`, `pv01::USD-OIS`); only the `::` delimiter, a literal `_x` and the reserved `_empty` spelling are escaped as `_xHH`. The flattened cells
use custom `MetricId`s. They appear in `get_measures()`
alongside the scalar metrics and can be read back with
`ValuationResult::metric_series`.

Bucketed CS01 and DV01 require strictly increasing key-rate grids; duplicate or
unsorted tenors return `Validation` errors. Bucket totals use Neumaier
compensated summation so parallel totals reconcile to the scalar metric where
the implementation defines that invariant.

## Finite differences

`finite_difference.rs` is reachable only through the hidden `metrics::*` re-exports and holds the curve and scalar
bump helpers plus `CORRELATION_BUMP`. Spot, volatility, rate, credit-spread and
yield bump sizes are never hard-coded: calculators resolve them with
`sensitivities::bump_config::resolve(context)`, which layers
`metric_pricing_overrides.bump_config` over the `valuations.sensitivities.v1`
config extension. The extension overrides the instrument's default for the
selected pricing model. For example, normal USD overnight swaptions use
10 bp for rate differences. The shared default is 1 bp. DV01 remains the
signed change per 1 bp increase in either case. Option-greek providers
receive the resolved sizes as `GreekBumps`. The only
public item from `finite_difference.rs` is `bump_surface_vol_absolute`.

## Adding a metric

1. Add the `MetricId` constant in `ids/`, assign it to a `MetricGroup`, in
   `ids/group.rs`. `get_standard()` derives the discovery catalogue from
   those named group slices.
2. Implement `MetricCalculator`, usually under
   `../instruments/<asset_class>/<instrument>/metrics/`.
3. Register it in that instrument's `register_<name>_metrics` function, which is
   called from `register_metrics` in the family's `family.rs`.
4. Add tests next to the calculator or under `../../tests/metrics/`.

## Verification

```bash
cargo nextest run -p finstack-quant-valuations --test valuations metrics
mise run rust-bench-crate -- finstack-quant-valuations-fixed-income metrics
mise run rust-bench-crate -- finstack-quant-valuations bucketed_risk
```

## Related

- [`../results/README.md`](../results/README.md) — `ValuationResult::get_measures()`
- [`../instruments/README.md`](../instruments/README.md) — pricing entry points
- [`../calibration/README.md`](../calibration/README.md) — recalibration bumps
  used by CS01, key-rate DV01, and vega
