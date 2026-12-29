# finstack-quant-portfolio

Positions, entities, and books; deterministic base-currency valuation and
rollups with explicit FX; and the portfolio-level analytics that sit on top —
attribution, factor risk, margin, optimization, scenario P&L, and
historical replay. Shared calculation ownership is indexed in [`ARCHITECTURE.md`](../../ARCHITECTURE.md#calculation-index).

## Where it sits

Top of the Rust stack. It depends on `finstack-quant-core`,
`finstack-quant-valuations`, `finstack-quant-attribution`,
`finstack-quant-calibration`, `finstack-quant-cashflows`,
`finstack-quant-factor`, `finstack-quant-margin`, `finstack-quant-models`,
and `finstack-quant-scenarios`. No other domain crate
depends on it; only the `finstack-quant` umbrella crate and the Python/WASM
binding crates do.

The crate has no Cargo features: `schemars` derives, the schema registry, the
`gen_portfolio_schemas` binary and Rayon parallelism are unconditional.

## Public surface

Headline types are re-exported at the crate root; everything else is reachable
through its module path. See the rustdoc for detail (`mise run rust-doc`).

### Container and construction

| Item | Purpose |
|------|---------|
| `Portfolio`, `Portfolio::builder` | Entities, positions, books, base currency, `as_of` |
| `PortfolioBuilder` | Fluent construction; auto-creates the dummy entity when positions use `DUMMY_ENTITY_ID` |
| `position::Position`, `position::PositionUnit` | A held instrument (`Arc<dyn Instrument>`) plus signed quantity and its scaling unit |
| `types::Entity`, `types::EntityId`, `types::PositionId` | Ownership and identity types |
| `book::Book`, `book::BookId` | Optional parent/child book hierarchy |
| `types::AttributeValue`, `AttributeTest`, `ComparisonOp` | Position attributes and filters |
| `PortfolioSpec`, `Portfolio::to_spec` / `from_spec` | Portable JSON interchange |
| `materialization` | Strict, versioned bulk-load bundle with a content-addressed instrument cache |

### Valuation and repricing

| Item | Purpose |
|------|---------|
| `valuation::value_portfolio` | Full valuation; returns `PortfolioValuation` |
| `valuation::value_portfolio_at` | Same, at an explicit `as_of` |
| `valuation::revalue_affected` | Selective repricing driven by changed `MarketFactorKey`s |
| `valuation::PortfolioValuationOptions`, `RequestedMetrics` | Strict-risk policy and metric selection |
| `dependencies::DependencyIndex`, `dependencies::MarketFactorKey`, `dependencies::flatten_dependencies` | Market-factor → position inverted index |
| `metrics::aggregate_metrics` | Signed holdings, complete totals and subtotals by financial basis |
| `grouping::aggregate_by_book` | Book-tree rollup including descendants |
| `cashflows::aggregate_full_cashflows` | Currency-preserving cashflow ladder (`PortfolioCashflows`) |
| `dataframe::positions_to_table`, `dataframe::metrics_to_table`, `dataframe::aggregated_metrics_to_table` | `core::table::TableEnvelope` exports |

### Analytics

| Module | Entry points |
|--------|--------------|
| `attribution` | `attribute_portfolio_pnl` → `PortfolioAttribution`, `ReconciliationReport` |
| `brinson` | `brinson_fachler`, `carino_link`, `brinson_linked` |
| `fi_attribution` | `campisi_attribution`, `campisi_carino_link` |
| `grid_attribution` | `grid_attribution`, `grid_carino_link` |
| `factor_brinson` | `factor_brinson_attribution` |
| `excess_return` | `excess_returns`, `cell_returns_from_curves`, `cell_returns_from_reference` |
| `performance` | `twrr_modified_dietz`, `twrr_linked`, `mwr_xirr`, `mwr_xirr_from_period` |
| `factor_model` | `FactorModel` (`assign_factors` / `compute_sensitivities` / `analyze`), `build_credit_vol_report` |
| `allocation` | `allocate_weights` for fixed, equal, inverse-volatility and risk-budget allocations |
| `primitive` | `primitive_exposures` → `PortfolioPrimitiveExposureReport` (composite look-through) |
| `credit_decision` | `credit_allocation` for a single cash-funded credit decision |
| `sensitivity` | `compute_factor_sensitivities`, `compute_pnl_profiles`, `FactorPnlProfile` |
| `optimization` | `PortfolioOptimizationProblem`, `PortfolioOptimizationSpec`, `optimize`, `optimize_portfolio`, `rebalance`, `rebalance_from_spec`, `PortfolioOptimizationResult` |
| `margin` | `portfolio_margin`, `NettingSetMargin`, `PortfolioMarginResult` — see [`src/margin/README.md`](src/margin/README.md) |
| `frtb` | `girr_quote_delta`, `csr_quote_delta`, `portfolio_frtb_sensitivities` |
| `exposure` | `portfolio_exposure_profile`, `instrument_exposure_profile` |
| `scenarios` | `apply_scenario_and_revalue`, `scenario_pnl`, `attribute_scenario_pnl`, `historical_risk_source` |
| `replay` | `replay_portfolio` over a `ReplayTimeline` of dated market snapshots |

## Quick start

```rust
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::decimal::f64_to_decimal;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::valuation::{value_portfolio, PortfolioValuationOptions};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use std::sync::Arc;
use time::macros::date;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let as_of = date!(2024 - 01 - 01);
    // The context must carry every curve the instruments declare — here the
    // "USD" discount curve named by the deposit below.
    let discount_curve = DiscountCurve::builder("USD")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.9559974818331),
            (2.0, 0.9139311852712282),
        ])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()?;
    let market = MarketContext::new().insert(discount_curve)?;
    let config = FinstackConfig::default();

    let deposit = Deposit::builder()
        .id("DEP_1M".into())
        .notional(Money::new(1_000_000.0, Currency::USD)?)
        .start_date(as_of)
        .maturity(date!(2024 - 02 - 01))
        .day_count(DayCount::Act360)
        .discount_curve_id("USD".into())
        // Required: a Deposit prices off its own quoted rate.
        .fixed_rate_opt(Some(f64_to_decimal(0.045)?))
        .build()?;

    let position = Position::new(
        "POS_001",
        "ACME_FUND",
        "DEP_1M",
        Arc::new(deposit),
        1.0,
        PositionUnit::Units,
    )?
    .with_attribute("asset_class", "cash");

    let portfolio = Portfolio::builder("MY_FUND")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("ACME_FUND"))
        .position(position)
        .build()?;

    let valuation = value_portfolio(
        &portfolio,
        &market,
        &config,
        &PortfolioValuationOptions::default(),
    )?;
    // USD 1,003,875 redemption at the 31-day linearly interpolated discount.
    assert!((valuation.total_base_currency.amount() - 1_000_123.318_176_25).abs() < 1e-8);
    assert!((valuation.position_values["POS_001"].value_base.amount() - 1_000_123.318_176_25).abs() < 1e-8);
    Ok(())
}
```

A larger end-to-end program lives in
[`examples/portfolio_optimization.rs`](examples/portfolio_optimization.rs).

## Sizing a credit opportunity

Use [`credit_allocation`](src/credit_decision/sizing.rs) to compare one change
at a time with leaving the book unchanged. Supply a common currency,
decision date and forecast horizon. Identify each facility separately and
tag every row with its ultimate parent, sector and rating. The opening
book must satisfy all limits. Include a new candidate with zero funded
balance. Lock an existing balance by setting both bounds to that balance.

The [input example](schemas/portfolio/1/credit_allocation_spec.schema.json)
has 100 million of capital and 8 million funded under a 10% parent cap.
This leaves 2 million for the parent. The downside limit leaves only
150,000 of loss capacity. At a 10% stress loss rate the
[decision](schemas/portfolio/1/credit_allocation.schema.json) buys
1.5 million. A 2 million minimum ticket would require passing.
The 8% holding-period return less 1% expected loss, 2% cash return
and 0.1% trading cost earns an incremental 73,500. Fees, funding and
hedging must already be included in the 8%. Trading costs reduce horizon
profit. The cash floor measures uninvested principal before that profit.

All alternatives draw on the same capacity, so their amounts cannot be
added. The loss contributions are linear scenario estimates. For a
multi-position portfolio use `optimization::optimize` and
`optimization::rebalance`. Reprice and check factor risk, correlated
default losses and execution restrictions before trading.

Use [`credit_policies`](src/credit_decision/policies.rs) to see whether the
recommendation beats something simpler on the same date and mandate. It returns
no trade, equal new tickets, the balances of the policy in use today and the
recommended ticket. Equal amounts shrink together until the whole book fits.
In the [example](schemas/portfolio/1/credit_policies.schema.json) the incumbent
funds 3 million and breaks both the parent cap and the stress limit. Add
realized returns by facility to compare outcomes. For several dates, call it
once per date and read the results side by side: the dates do not compound.

## From an instrument measure to a portfolio total

1. Each product declares which requested metrics apply to its terms. The
   selected calculator owns the computation and the output unit. Valuations
   core orchestrates dependencies and admits a canonical base mark before
   enrichment. Product registrations and the actual pricing path identify
   the financial shock. A composite preserves the compatible bases of its
   children when reporting their exposures.
2. The portfolio executor keeps the unscaled instrument result, signed lot
   scale, metric bases and reporting FX evidence together on each holding.
   `aggregate_metrics(&valuation)` applies the scale once to linear measures.
   Prices, yields and ratios retain their instrument values. A qualified
   `delta::AAPL` in shares needs no FX conversion. A monetary contribution
   uses the spot recorded at valuation, even for a position with zero PV.
3. Read `PortfolioMetrics.by_position` for native holding values and failure
   diagnostics. Use `require_total` for a complete, unambiguous sum. For
   example, workout-yield and curve DV01 can share a key but cannot be added.
   Inspect `subtotals` for the separate bases, realized theta horizons and
   missing positions. A published zero is a contribution. An empty group has
   no total. Table exports and series retain these distinctions.

## Conventions that bite

- **Base currency.** `Portfolio::base_currency` is the reporting currency for
  totals and every portfolio-level analytic. Position values are kept in both
  native and base currency. Summable monetary metrics are FX-converted before
  aggregation. `aggregate_metrics` takes the base currency from the valuation
  it is handed and needs no market.
- **Spot FX for NAV, P&L, and risk.** Position PV, attribution, scenario P&L,
  margin, and factor endpoints convert native amounts to base with the market
  FX-matrix spot at `as_of`. Valuation stamps that spot on each out-of-base
  position (`PositionValue.fx_rate`), and `aggregate_metrics` converts the
  position's monetary metrics with that rate, so a position's PV and monetary risk
  are always converted alike. A non-base position without a stamped rate fails
  with `FxConversionFailed`.
- **`quantity` is a lot multiplier under `Notional`.** Instruments carry
  deal notional. `Position.quantity` scales the already-built instrument:
  - `Units` — share or contract count.
  - `Notional(Option<Currency>)` — lots (`1` = one deal, `2` = two deals).
    Scale is `quantity`. When present, the optional currency is validated
    against the instrument's valuation currency during scaling
    (`Position::scale_value`).
  - `FaceValue` — held face amount.
  - `Percentage` — percentage points (`50.0` → `0.50` internally).
- **CIP forwards for future cashflow collapse.** `PortfolioCashflows` is
  currency-preserving. `collapse_to_base_by_date_kind` uses spot at `as_of`
  when `payment_date <= as_of`, and the covered-interest-parity forward
  `F(T) = S × DF_from(T) / DF_base(T)` when `payment_date > as_of`. Discount
  curves come from a required `Currency → CurveId` map; a currency code is
  never taken as a curve id. An unmapped currency, a missing curve or a zero
  DF fails closed.
- **Multi-currency factor risk.** Factor stress, delta, and full-reprice
  engines price each instrument native, then convert through that (possibly
  bumped) market's spot FX at `as_of`, so FX factors flow through. A missing
  cross-currency spot fails the same way NAV does.
- **`strict_risk` defaults to true.** A standard-metric risk run fails if a
  requested metric cannot be computed. With `strict_risk = false`, an isolated
  risk failure retains the canonical PV, model measures and required details.
  `valuation_result.metric_failure` identifies the failed calculator or
  dependency, its error category and the withheld batch. The same diagnostic
  is available on `PortfolioMetrics.by_position[id].metric_failure`. Inspect
  `degraded_positions` separately from structural `inapplicable_metrics`.
  Base pricing, sizing and FX failures abort either policy. Cashflow
  aggregation is fail-closed unless the caller sets `allow_partial`.
- **Selective repricing.** `revalue_affected` verifies the prior valuation,
  ordered holdings, date, configuration and requested risk against the
  target. It checks changes against both market states, including linked
  overnight projections and credit-index bindings. A changed-key list alone
  cannot authorize reuse. Unresolved positions are repriced. A restored
  valuation lacks live provenance and requires a fresh run. A changed FX
  route refreshes reporting values and invalidates native marks that consume
  FX, including conversions inside a composite.
- **Serialization.** `Portfolio` intentionally has no direct
  `Serialize`/`Deserialize` — positions hold `Arc<dyn Instrument>`. Use
  `to_spec` / `from_spec`. `to_spec` records `instrument_spec: None` for any
  instrument that does not implement `to_instrument_json()`, and `from_spec`
  then returns an error for that position; there is no external-registry hook.
- **Shared lots.** Within a valuation job, positions holding the same immutable
  instrument allocation share its unscaled pricing result. Each lot retains
  its own quantity, entity, FX conversion and risk scaling. Matching IDs alone
  do not establish that two instruments have the same terms. In Rust,
  `PositionValue::valuation_result` holds an `Option<Arc<ValuationResult>>`.
  Use `Arc::make_mut` to edit one result without affecting another lot or
  the prior valuation.
- **Determinism.** Automatic valuation uses Rayon from 16 distinct instruments
  requiring pricing, including sparse updates. A batch using state-level
  parallelism keeps each job serial. Workers return results in portfolio order
  and a serial pass applies lot scaling and FX refreshes. Exact checked Money
  summation (`Money::checked_sum`) preserves entity and portfolio totals
  without floating-point rounding drift. All evaluation state and caches are
  request-local. See [INVARIANTS.md §2.6](../../INVARIANTS.md) for the full
  portfolio-evaluation contract.

## Bindings

- **Python:** `finstack_quant.portfolio` — `Portfolio`, `value_portfolio`,
  `aggregate_metrics`, `attribute_portfolio_pnl`, `replay_portfolio`,
  `optimize_portfolio`, the attribution/factor-model/optimization result
  classes, and `finstack_quant.portfolio.schema`.
- **WASM:** the `portfolio` namespace from `finstack-quant-wasm/index.js`
  (`exports/portfolio.js`).

Both are thin adapters over this crate; no portfolio logic lives in them.

## Schemas

The [schema index](schemas/index.json) lists the checked-in
[portfolio contracts](schemas/portfolio/1/), including credit allocation
inputs and decisions. Regenerate and verify them with

```bash
mise run gen-write
mise run gen-check
```

## Verification

```bash
mise run rust-test                                                                 # whole workspace, cargo-nextest
mise run rust-test-crate -- finstack-quant-portfolio                               # this crate only
mise run rust-test-filter -- finstack-quant-portfolio selective_repricing --integration portfolio
cargo run -p finstack-quant-portfolio --example portfolio_optimization
mise run rust-lint-crate -- finstack-quant-portfolio
```

Do not invoke `cargo test` directly in this workspace — it pulls in doc tests.
Benchmarks are documented in [`benches/README.md`](benches/README.md).

## References

Quantitative references (Brinson-Fachler, Carino, Campisi, Bangia LVaR,
Almgren-Chriss, Kyle, Tasche Euler allocation, ISDA SIMM):
[`docs/REFERENCES.md`](../../docs/REFERENCES.md).
