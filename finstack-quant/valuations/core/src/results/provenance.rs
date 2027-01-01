//! Provenance stamped on a valuation result: which model, dates, market data and
//! bump sizes produced it.

use crate::instruments::MarketDependencies;
use crate::pricer::ModelKey;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;

/// Finite-difference bump sizes in force for a metric request.
///
/// These are the values after layering the `valuations.sensitivities.v1`
/// configuration extension and the instrument's
/// `metric_pricing_overrides.bump_config` over the library defaults. Bumped
/// sensitivities are reported per unit bump (per 1bp, per 1 vol point), so
/// these sizes describe how the difference was taken, not the reporting unit.
///
/// A calculator with a fixed, documented shock of its own (for example an
/// analytic greek, or a metric whose rustdoc names its shock) does not read
/// these values.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SensitivityBumps {
    /// Named risk profile in force (`"standard"` when default controls apply,
    /// `"custom"` when overridden by config or metric pricing overrides).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Parallel interest-rate bump in basis points (1.0 = 1bp).
    pub rate_bump_bp: f64,
    /// Credit-spread bump in basis points (1.0 = 1bp).
    pub credit_spread_bump_bp: f64,
    /// Spot bump as a decimal fraction of spot (0.01 = 1%).
    pub spot_bump_decimal: f64,
    /// Absolute volatility bump in decimal volatility (0.01 = 1 vol point).
    pub vol_bump_decimal: f64,
    /// Yield bump in basis points for numerical yield duration and convexity.
    /// Absent when each calculator keeps its own default shock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ytm_bump_bp: Option<f64>,
    /// Effective DV01 key-rate bucket grid in years.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dv01_buckets_years: Option<Vec<f64>>,
    /// Effective CS01 key-rate bucket grid in years.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cs01_buckets_years: Option<Vec<f64>>,
    /// Effective horizon period (e.g. `"1D"`) in force for theta/carry/breakeven.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub horizon_period: Option<String>,
}

/// Concrete market-data source namespace resolved for an active binding.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ActiveBindingNamespace {
    /// Discount curve from `MarketContext::curves`.
    DiscountCurve,
    /// Forward/projection curve from `MarketContext::curves`.
    ForwardCurve,
    /// Credit/hazard curve from `MarketContext::curves`.
    HazardCurve,
    /// Inflation curve from `MarketContext::curves`.
    InflationCurve,
    /// Published inflation index from `MarketContext::inflation_indices`.
    InflationIndex,
    /// Forward price or volatility-index curve from `MarketContext::curves`.
    PriceCurve,
    /// Credit-index aggregate from `MarketContext::credit_indices`.
    CreditIndex,
    /// Implied volatility surface from `MarketContext::surfaces`.
    VolSurface,
    /// Swaption or option volatility cube from `MarketContext::vol_cubes`.
    VolCube,
    /// FX delta-space volatility surface from `MarketContext::fx_delta_vol_surfaces`.
    FxDeltaVolSurface,
    /// Market scalar (`MarketScalar`) from `MarketContext::prices`.
    MarketScalar,
    /// FX spot pair from `MarketContext::fx`.
    FxPair,
    /// Scalar time series from `MarketContext::series`.
    TimeSeries,
    /// Instrument-level override (for example scalar implied volatility) that
    /// bypassed a market source.
    InstrumentOverride,
}

/// Active market binding resolved during valuation, distinct from static
/// [`MarketDependencies`] declarations.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ActiveMarketBinding {
    /// Resolved source namespace / concrete artifact kind.
    pub namespace: ActiveBindingNamespace,
    /// Source identifier (curve ID, surface ID, scalar ID, series ID, or `BASE/QUOTE` FX pair).
    pub id: String,
    /// Financial role in which the valuation consumed this source
    /// (`"discount"`, `"forward"`, `"credit"`, `"inflation"`, `"credit_index"`,
    /// `"volatility"`, `"scalar"`, `"fx"`, or `"series"`).
    pub role: String,
    /// Optional basis or provenance qualifier (such as day count, scalar kind,
    /// strike/spot coordinate, or override provenance).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basis: Option<String>,
}

/// How a valuation result was produced.
///
/// Stamped by [`crate::pricer::PricerRegistry::price_with_metrics`] on every
/// result so the number can be reproduced from the result plus the archived
/// market: the model that priced it, the date the caller asked for, the market
/// data the instrument declares, any scenario adjustment applied to the value,
/// and the bump sizes behind its sensitivities.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValuationProvenance {
    /// Registered pricing model that produced `value`.
    pub model: ModelKey,
    /// Valuation date the caller requested.
    ///
    /// The result's `as_of` is the effective date after the instrument resolved
    /// it (for example to the market's spot date); the two differ only when
    /// the instrument moved it.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub requested_as_of: Date,
    /// Name of the effective-date rule applied by
    /// [`crate::instruments::Instrument::resolve_pricing_as_of`]
    /// (for example `"requested_as_of"` or `"instrument_valuation_date"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_as_of_rule: Option<String>,
    /// Curves, surfaces, scalars, FX pairs and series the instrument declares
    /// it reads. Identifiers refer to the `MarketContext` the result was
    /// priced against.
    pub market_dependencies: MarketDependencies,
    /// Active market bindings resolved from the valuation market snapshot and
    /// instrument overrides, kept distinct from declared `market_dependencies`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_bindings: Vec<ActiveMarketBinding>,
    /// Scenario price shock already applied to `value`, as a decimal
    /// (`-0.10` = the model value was multiplied by 0.90). Absent when the
    /// value is the unadjusted model value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_price_shock_decimal: Option<f64>,
    /// Unshocked model present value in the reporting currency before any
    /// scenario price shock was applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unshocked_value: Option<Money>,
    /// Bump sizes in force for the requested metrics. Absent when no metric
    /// was requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sensitivity_bumps: Option<SensitivityBumps>,
}
