# finstack-quant-core

Foundation crate for the Finstack Quant workspace. It owns the vocabulary every
other crate speaks: currency-tagged money, dates and calendars, market data
containers, numerical routines, a scalar expression engine, and the serde /
schema / canonicalization plumbing that keeps wire formats stable.

Directory: `finstack-quant/core`. Package / import name: `finstack-quant-core` /
`finstack_quant_core`.

Shared numerical and statistical calculation ownership is indexed in [`ARCHITECTURE.md`](../../ARCHITECTURE.md#calculation-index).

## Position in the workspace

`finstack-quant-core` depends on **no** other workspace crate. Domain crates consume it, as do `finstack-quant-arrow`,
`finstack-quant-py`, and `finstack-quant-wasm`. Adding a dependency here is
therefore a workspace-wide decision.

Reach it either directly or through the umbrella crate, which re-exports it
unconditionally as `finstack_quant::core`:

```toml
[dependencies]
finstack-quant-core = { path = "../finstack-quant/core" }
# or
finstack-quant = { path = "../finstack-quant" }
```

Its only dev-dependency inside the workspace is
[`finstack-quant-test-utils`](../test-utils/README.md), the golden-fixture
harness.

## Public surface

Full item documentation is in the rustdoc (`cargo doc -p finstack-quant-core
--open`). This is the map of where to look.

### Money, currency, and FX

| Path | What it is |
|------|------------|
| `currency::Currency` | ISO 4217 deliverable currencies, generated from `data/iso_4217.csv`; identity and ordering by alphabetic code, ISO numeric code as metadata (unique-only numeric lookup), case-insensitive parsing. `XXX`, `XAU`/`XAG`/`XPT`/`XPD`, and `XDR` are deliberately excluded. |
| `money::Money` | Decimal-backed, currency-tagged amount. `checked_add`/`checked_sub` refuse to mix currencies. |
| `money::FormatOpts` | Formatting options behind `Money::format_with`. |
| `money::fx::FxProvider` | Conversion interface. |
| `money::fx::{FxMatrix, SimpleFxProvider}` | Concrete providers; `FxMatrix` also carries `FxMatrixState` for serialization. |
| `money::fx::{FxConfig, FxConversionPolicy, FxPolicyMeta, FxQuery, FxRateResult}` | Policy selection and the stamped result of a conversion. |
| `decimal::{parse_decimal, f64_to_decimal}` | Exact decimal-text parsing and the sanctioned `f64 -> Decimal` bridge; both return `Result` instead of collapsing non-finite or unrepresentable input to zero. |

### Dates, calendars, and schedules

| Path | What it is |
|------|------------|
| `dates::Date` | Re-export of `time::Date`; import `Month`, `Duration` and other `time` types from `time`. |
| `dates::{create_date, parse_iso_date}` | Fallible constructors (no `unwrap` on `from_calendar_date`). `parse_iso_date` takes `YYYY-MM-DD` only. |
| `dates::DayCount` | Day-count conventions, plus `DayCountContext` for conventions (Act/Act ICMA, Bus/252) that need a coupon period or calendar. |
| `dates::{adjust, BusinessDayConvention, HolidayCalendar, CalendarMetadata}` | Business-day rolling. |
| `dates::{calendar_by_id_strict, available_calendars, WEEKENDS_ONLY}` | Calendar registry by ID. The built-in calendars are generated from `data/calendars/*.json` at build time, and a `+`-joined id (`"nyse+gblo"`) resolves to their union. |
| `dates::{Schedule, ScheduleBuilder, ScheduleSpec, StubKind}` | Schedule generation with stub handling and EOM rules; a build returns a complete schedule or an error. |
| `dates::{Tenor, TenorUnit}` | Tenor arithmetic. |
| IMM / roll helpers on `dates` | `next_imm`, `third_wednesday`, `third_friday`, `is_cds_date`, `next_cds_date`, `sifma_settlement_date`, `SifmaSettlementClass`, equity and IMM option expiries. |
| `dates::{Period, PeriodId, PeriodKind, PeriodPlan, build_periods, build_fiscal_periods, FiscalConfig}` | Calendar and fiscal period identifiers and planning. |
| `dates::DateExt` | `quarter()`, fiscal helpers, weekday predicates. |

#### Maintaining historical calendar dates

Add a dated entry to the relevant market’s `exceptions` list in
`data/calendars/<id>.json`. For example, the London bank calendar records
the royal wedding with the following entry.

```json
{
  "date": "2011-04-29",
  "status": "closed",
  "reason": "Royal wedding",
  "source": "https://www.thegazette.co.uk/notice/L-59637-1268656"
}
```

Use `open` for an exceptional session or the original date of a moved holiday.
The dated entry takes precedence over both the normal weekend and the holiday
rules. For a change in recurring practice, give the rule its effective years.
Each named calendar declares its `purpose` (`banking_centre`,
`exchange_trading`, `settlement`, `reference_rate`, `public_holidays`,
`holiday_labels` or `date_convention`) and its inclusive `supported_periods`.
Each period carries a `basis`: `published` for dates from issued holiday
notices pinned in the calendar's `sources`, `recurring_rule` for statutory
rules plus dated exceptions, `secondary` for dated closures known only from
secondary reports, and `projected` for rules applied past the authority's
published horizon. Extend a
period after reconciling its open and closed dates with that service’s
published records. For a calendar published one year at a time, end coverage
with the last known schedule. When rules are projected, start a `projected`
period after the final published year. Rolls, business-day addition and joint
calendars reject a `holiday_labels` calendar. A count or roll that needs a
date in a historical gap returns an error in Rust, Python and WASM.

### Market data

| Path | What it is |
|------|------------|
| `market_data::context::MarketContext` | Immutable container keyed by curve id, with typed getters (`get_discount`, `get_forward`, …) returning `Arc<T>`. Bumping returns a new context. |
| `market_data::term_structures` | `DiscountCurve`, `ForwardCurve`, `HazardCurve`, `InflationCurve`, `BaseCorrelationCurve`, `PriceCurve` (signed prices or, via `PriceCurveKind::VolIndex`, non-negative volatility-index levels), `ParametricCurve` (Nelson-Siegel / Svensson), `ForwardVarianceCurve`, `CreditIndexData`, plus builders and rate-calibration helpers. |
| `market_data::surfaces` | `VolSurface`, `VolCube`, `FxDeltaVolSurface` (validated ATM / risk-reversal / butterfly quotes; conversion lives in `finstack-quant-models::volatility`). |
| `market_data::scalars` | `MarketScalar`, `ScalarTimeSeries`, `SeriesInterpolation`, plus `InflationIndex` with its `InflationLag` convention. |
| `market_data::dividends` | `DividendEvent`, `DividendSchedule`. |
| `market_data::bumps` | `BumpSpec`, `BumpType`, `BumpUnits`, `BumpMode`, `MarketBump`, and the `Bumpable` trait — the scenario/greeks perturbation vocabulary. |
| `market_data::diff` | Curve and scalar shift measurements between two contexts; volatility-surface evaluation and shift measurement live in models. |
| `market_data::hierarchy` | Tree of tagged nodes referencing `CurveId`s, for scenario targeting and factor scoping. |
| `market_data::fixings` | The `FIXING:{forward_curve_id}` lookup convention. |
| `market_data::traits` | `Discounting` — the minimal trait surface for polymorphic discount curve code; concrete curve types carry the rest. |

### Math

`math` holds anything numerically general enough that more than one domain could
want it; domain-specific numerics (stochastic processes, payoffs) belong in
`finstack-quant-models` or `valuations`.

| Path | What it is |
|------|------------|
| `math::stats` | `mean`, `variance`, `population_variance`, `std_dev`, `mean_var`, `correlation`, `covariance`, `quantile`, `median`, `finite_min`/`finite_max`/`finite_count`, streaming `OnlineStats`/`OnlineCovariance`, realized-variance estimators. |
| `math::summation` | Compensated sums with `kahan_sum`, `neumaier_sum` and `NeumaierAccumulator`. Use `scaled_dot` for aligned slices, `scaled_dot_pairs` for products with offsets or shocks, and `log_add_exp` or `log_sum_exp` for addition in log space. |
| `math::special_functions` | `norm_cdf`, `norm_pdf`, `erf`, `ln_gamma`, `standard_normal_inv_cdf`, Student-t CDF/inverse. |
| `math::linalg` | Cholesky (`cholesky_decomposition`, `cholesky_correlation`), `symmetric_eigen`, correlation-matrix construction and validation. |
| `math::interp` | `Interpolator`, `InterpStyle`, `ExtrapolationPolicy` and the strategies (`LinearStrategy`, `LogLinearStrategy`, `CubicHermiteStrategy`, `MonotoneConvexStrategy`, `PiecewiseQuadraticForwardStrategy`). |
| `math::solver` / `math::solver_multi` | `BrentSolver` and `LevenbergMarquardtSolver` for root finding and least-squares calibration. |
| `math::integration` | Gauss-Legendre (fixed, composite, adaptive), Gauss-Hermite. |
| `math::random` | `Pcg64Rng`, `SobolRng` (up to `MAX_SOBOL_DIMENSION` = 40), Poisson inversion, `box_muller`. |
| `math::distributions` / `math::probability` | Binomial and chi-squared helpers, `CorrelatedBernoulli`, `correlation_bounds`. |
| `math::Compounding` | `Compounding` conversions between simple, periodic, and continuous rates. |
| `math::{time_grid, piecewise, fractional}` | `TimeGrid` for uniform or explicit model times; validated left-continuous piecewise-constant curves; `HurstExponent` and fractional-Brownian-motion increment covariances (scalar and matrix). |

### Types, errors, and configuration

| Path | What it is |
|------|------------|
| `types::{Rate, Bps}` | Rate wrappers. See "Rate units" below. |
| `types::{Id, CurveId, InstrumentId, IssuerId, IndexId, DealId, PoolId, PriceId, CalendarId, UnderlyingId}` | Phantom-typed identifiers; `#[serde(transparent)]`, so they stay plain strings on the wire. |
| `types::CreditRating` | Neutral rating enum, parsing, ordering, and stable labels. Rating-factor calculations live in `finstack-quant-models`. |
| `types::{Attributes, BarrierType}` | Attribute bags for matching/metadata; barrier taxonomy. |
| `{Error, ErrorKind, InputError, NonFiniteKind, Result, format_chain}` (crate root) | The unified error type, re-exported at the crate root. `Error` and `InputError` are `#[non_exhaustive]`; match with a wildcard arm. |
| `config::{FinstackConfig, RoundingMode, RoundingPolicy, CurrencyScalePolicy, ToleranceConfig, ConfigExtensions}` | Explicit, caller-supplied configuration — there is no global state. |
| `config::{RoundingContext, ZeroKind, ResultsMeta, NUMERIC_MODE_F64, results_meta}` | Policy stamps attached to result envelopes. |
| `validation::{require_or, require_with, validate_*}` | Convention-agnostic invariant checks returning `Result`. |
| `explain::{ExplainOpts, ExplanationTrace, TraceEntry}` | Opt-in computation tracing, off and zero-cost by default. |

`rating_scales` holds the caller-supplied scorecard-scale registry: no scale
is embedded, every registry is supplied directly or through the
`core.rating_scales.v1` configuration extension. Product-independent credit engines and assumptions
live in `finstack-quant-models::credit`.

### Expression engine

`expr` holds the expression AST shared with `statements` and a scalar DAG
evaluator over `&[f64]` columns. `Expr`/`ExprNode` build the AST and
`Function` enumerates every operator; `CompiledExpr::new` compiles the
elementwise subset (`abs`, `pow`, `round`, `clamp`, operators, conditionals)
and rejects the windowed, cumulative, reducing and period-aware functions,
which only the `statements` per-period evaluator runs. `SimpleContext` maps
column names to positions. `eval(ctx, cols, num_rows)` requires all columns to
match the declared row count. NaN inputs represent missing data. Invalid
finite computations report their row and DAG node, including computations in
unselected branches. The
in-workspace caller of `CompiledExpr::eval` is the valuations
composite instrument.

### Serialization, schema, and contracts

| Path | What it is |
|------|------------|
| `table::{TableEnvelope, TableColumn, TableColumnData, TableColumnRole}` | The canonical columnar interchange type. |
| `canonical::{to_canonical_bytes, content_hash, CANONICAL_VERSION}` | Deterministic JSON bytes (recursively key-sorted, array order preserved, non-finite floats rejected) and versioned content hashes. |
| `contract::{ContractDescriptor, LoadLimits, Diagnostic, Severity, LoadPhase, ValidationReport, ContractError}` | Shared vocabulary for loading persisted artifacts under resource limits. |
| `schema` | Deterministic JSON Schema assembly: `SerdeSchema`, `SchemaArtifact`, `ARTIFACTS`, `COMMON_SCHEMA_DEFINITIONS`, `run_schema_generator`, `project_llm`. |
| `wire` | Canonical serde representations for types whose storage form cannot describe its own JSON contract to `schemars`. |
| `serde_guard::UnknownFieldGuard` | Restores `deny_unknown_fields` strictness for structs that use `#[serde(flatten)]`, which serde cannot do natively. |

Note that `finstack_quant::schema` (on the umbrella crate) is a different,
higher-level module that indexes artifacts across all domains;
`finstack_quant_core::schema` is the assembly machinery those generators use.

`FxHashMap`/`FxHashSet` are re-exported at the crate root from `rustc_hash`
(deterministic hashing). Use sorted maps or explicit sorting for canonical
serialization; hash-map iteration is not a canonical ordering.

## Example

`dates` re-exports the `time` types rather than wrapping them, so a caller that
writes date literals needs `time = "0.3"` (with the `macros` feature) as its own
dependency; `dates::create_date` avoids that.

```rust
use finstack_quant_core::cashflow::npv;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use time::macros::date;

fn main() -> finstack_quant_core::Result<()> {
    let base = date!(2025 - 01 - 01);

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.952), (5.0, 0.78)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()?;

    // MarketContext is immutable; `insert` returns a new context.
    let market = MarketContext::new().insert(curve)?;
    let usd_ois = market.get_discount("USD-OIS")?; // Arc<DiscountCurve>

    let flows = [
        (date!(2025 - 07 - 01), Money::new(25_000.0, Currency::USD)?),
        (date!(2026 - 01 - 01), Money::new(1_025_000.0, Currency::USD)?),
    ];

    // Past flows are excluded; whether a flow dated `base` counts is an
    // explicit choice (`include_today`).
    let pv = npv(usd_ois.as_ref(), base, &flows, false)?;
    assert_eq!(pv.currency(), Currency::USD);

    // Currency safety is enforced, not converted away.
    assert!(pv.checked_add(Money::new(1.0, Currency::EUR)?).is_err());
    Ok(())
}
```

## Conventions that will bite you

**Decimal vs f64.** `Money` stores `rust_decimal::Decimal` plus a `Currency`.
`Money::new` accepts `f64` and `amount()` returns `f64`;
`Money::from_decimal`/`amount_decimal()` are the lossless path. Curves, rates,
vols, correlations, greeks, and solver internals use `f64`. Wrapping an `f64`
result in `Money` gives it currency semantics and Decimal storage — it does not
make the preceding arithmetic Decimal-exact. See
[INVARIANTS.md §1](../../INVARIANTS.md).

**Money construction does not round.** `Money::new` preserves the raw
finite amount; ISO 4217 minor-unit quantization must be asked for explicitly via
`Money::new_with_config` or a `RoundingContext`.
Construction returns `Result`; non-finite and unrepresentable amounts are rejected.

**Currency safety.** `Money` arithmetic is fallible and refuses mixed
currencies. Cross-currency work goes through an `FxProvider`, and the applied
`FxConversionPolicy` is recorded in the result rather than left implicit.

**Rate units.** `Rate` holds decimals (5% is `0.05`; `Rate::from_percent(5.0)` and
`Rate::as_percent` are the percent-point view). `Bps` holds basis points (25 bp
is `25`). Curve knot values are decimals. Fields and parameters named
`*_bp`/`*_bps` are the exception and carry basis points.

**Day-count context.** Some conventions cannot be evaluated from two dates
alone. `DayCount::ActActIsma` needs frequency and an unadjusted regular reference
period for partial or irregular accrual. `DayCount::Act365L` needs the actual
enclosing coupon period (its end year selects 365 or 366), including for
partial accrual, while
`DayCount::Bus252` needs a calendar. Supply these through `DayCountContext`;
missing required context returns an error. Split ACT/365L spans at coupon
boundaries so each slice retains its own coupon's denominator.

**Determinism.** `parallel::try_map_ordered` is core's only parallel path: native
builds run it on Rayon (a native-only dependency) and return outputs in input
order with the lowest-index error; wasm32 runs the same map serially, so both
targets agree. (Its types are still `Send + Sync`; the FX providers guard their
caches with `std::sync` locks.) Randomness is explicitly seeded: `Pcg64Rng` and `SobolRng` are
constructed with a seed and never read the system clock or a thread-local
generator. Hash containers use the `FxHashMap`/`FxHashSet` aliases.
Canonical JSON sorts keys recursively and rejects non-finite floats instead of
emitting `null`.

**Serde strictness.** Inbound types carry `#[serde(deny_unknown_fields)]`;
structs that use `#[serde(flatten)]` cannot, so they end with a
`serde_guard::UnknownFieldGuard` field that restores the same behavior. Field
names are stable wire contract, not an
implementation detail — see [docs/SERDE_STABILITY.md](../../docs/SERDE_STABILITY.md)
and [docs/CONTRACTS.md](../../docs/CONTRACTS.md).

**No DataFrame dependency.** There is no Polars (or pandas-equivalent) type in
this crate. `core::table::TableEnvelope` is the canonical serializable columnar
surface; bindings convert it to a host table type at the boundary, and
[`finstack-quant-arrow`](../arrow-interchange/README.md) converts it to an Arrow
`RecordBatch`. Do not introduce ad-hoc series types.

## Generated assets

Generated Rust reaches this crate two ways, and the difference matters when you
change a data file.

**Derived by `build.rs` into `OUT_DIR`.** These are read on every build, so
editing the input changes the next build:

| Input | Generated into `OUT_DIR` | Included by |
|-------|--------------------------|-------------|
| `data/calendars/*.json` | `calendars.rs` — per-calendar `Rule` tables and the registry, evaluated at runtime (there are no precomputed holiday bitsets) | `src/dates/calendar/mod.rs` |

**Committed under `src/generated/`.** `build.rs` does not derive these from the
data files, so editing the CSV alone changes nothing:

| File | Regenerated by | Paired data |
|------|----------------|-------------|
| `currency_generated.rs` (`Currency` enum and its code, numeric-code and minor-unit metadata table) | `build/generate_reference_data.py`; included directly by `src/currency.rs` | `data/iso_4217.csv` |
| `cny_generated.rs` (Chinese New Year dates) | `build/generate_reference_data.py` | `data/chinese_new_year.csv` |
| `festivals_generated.rs` (Chinese festivals and Japanese equinoxes) | `build/generate_reference_data.py` | `data/*` festival/equinox CSVs |
| `sifma_settlements_generated.rs` (SIFMA MBS settlement days) | `build/generate_reference_data.py` | `data/sifma_settlements.csv` |

`currency_generated.rs` is `include!`d from `src/currency.rs`. `cny_generated.rs`
and `festivals_generated.rs` are `include!`d from `src/dates/calendar/algo.rs`.
`sifma_settlements_generated.rs` is `include!`d from `src/dates/imm.rs`.
`data/sifma_settlements.provenance.json` pins the SIFMA workbook the CSV is
transcribed from (URL, edition, retrieval date, SHA-256) and each class's
maintained month range.
Regenerate currency, Chinese New Year, festival and equinox tables with
`uv run --no-project python finstack-quant/core/build/generate_reference_data.py`
(add `--check` to verify); `mise run gen-write` and `mise run gen-check` include
this step. The same command also regenerates WASM currency factories from the
currency CSV when the sibling WASM crate is present. Use `--crate-root` and
`--wasm-root` to redirect both output roots for isolated checks.
`mise run core-lunar-tables` runs `build/gen_lunar_festivals.py` with the
pinned `lunar_python` to rewrite the Chinese New Year, festival and equinox
CSVs and refresh their ranges and SHA-256 in
`data/lunar_tables.provenance.json`, which also records each table's civil
time, primary-source verification and projected years. The renderer rejects a
CSV whose bytes differ from that file, so edit the generator, not the CSVs.

JSON Schemas for the market-data contracts are checked in under `schemas/` and
produced by the `gen_core_schemas` binary. Regenerate with
`mise run gen-write`; verify with `mise run gen-check`.

## Cargo features

The crate has no Cargo features. `schemars` derives, the `schema` generation
module and the `jsonschema` validator behind `schema::diagnostics` always
compile. Serde and tracing hooks compile unconditionally; there is no `std`/`no_std`
split (the crate uses the standard library). Golden-test helpers live in
`finstack-quant-test-utils`, not behind a feature here.

## Bindings

- **Python**: `finstack_quant.core`, with submodules `config`, `currency`,
  `dates`, `market_data`, `math`, `money`, `rating_scales`,
  `schema`, `table`, `types`, plus the `FinstackError` exception class. Binding
  source is `finstack-quant-py/src/bindings/core/`.
- **WASM**: the `core` namespace exported from `finstack-quant-wasm/index.js`
  (`core.Currency`, `core.Money`, `core.DayCount`, `core.createDate`,
  `core.DiscountCurve`, …). Binding source is
  `finstack-quant-wasm/src/api/core/`.

Not every Rust item is bound. `finstack-quant-py/parity_contract.toml` is the
authority on what the namespaces must contain.

## Testing and benchmarks

- Integration tests: [`tests/README.md`](tests/README.md)
- Goldens: [`goldens/data/core/README.md`](../../goldens/data/core/README.md)
- Criterion suites: [`benches/README.md`](benches/README.md)

## Verification

```bash
mise run rust-test-crate -- finstack-quant-core
mise run rust-lint-crate -- finstack-quant-core
mise run rust-doc
mise run gen-check
```

Workspace-wide equivalents: `mise run rust-test`, `mise run rust-lint`,
`mise run rust-doc`. Do not run a bare `cargo test`; it pulls in doc tests
across the workspace.

## References

Quantitative and standards references: [`docs/REFERENCES.md`](../../docs/REFERENCES.md).

## License

MIT OR Apache-2.0
