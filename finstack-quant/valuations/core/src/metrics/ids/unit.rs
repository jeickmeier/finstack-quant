//! Unit classification for standard metrics.
//!
//! `ValuationResult::get_measures` is heterogeneous by design (`ytm` is a decimal
//! rate, `par_spread` is basis points, `dv01` is currency per basis point).
//! [`MetricUnit`] labels each standard metric so host consumers can attach a
//! unit column or convert between representations without re-reading the
//! per-metric documentation.

use super::MetricId;
use serde::{Deserialize, Serialize};

/// Unit family of a metric value.
///
/// The classification follows the unit documented on each `MetricId`
/// constant. Currency-per-bump sensitivities (`dv01`, `cs01` and `rho` per
/// 1bp, `vega` per volatility point) are reported as
/// [`MetricUnit::Currency`]: the value is a currency amount and the bump is
/// part of the metric's definition, not of its unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MetricUnit {
    /// Amount in the result currency (PV components, jump-to-default) or a
    /// currency amount per bump of the metric's driver: DV01 and rho per
    /// 1bp, vega per vol point, delta per one unit move of the underlying's
    /// price. A sensitivity whose bump is not in its name declares it in its
    /// [`MetricConvention`].
    Currency,
    /// Decimal rate, probability, fraction or spread (`0.05` = 5%,
    /// `0.01` = 100bp).
    Decimal,
    /// Basis points (`164.7` = 164.7bp).
    BasisPoints,
    /// Years (durations, WAL/WAM, time to maturity, calendar-day counts
    /// expressed in years).
    Years,
    /// Percent or percentage-point value (`5.0` = 5%), such as a price quoted
    /// as a percentage of par.
    Percent,
    /// Exchange price points in the underlying quote convention.
    PricePoints,
    /// Exchange index points, including rate indices quoted as 100 minus rate.
    IndexPoints,
    /// Quote currency per one unit of base currency.
    FxRate,
    /// Currency for one unit of a quoted commodity or price index.
    CurrencyPerUnit,
    /// Pure number: ratios, multiples, counts, discount factors, flags, epoch
    /// days, index levels, and FX rates.
    Dimensionless,
    /// Custom metric or a standard metric whose unit depends on the producing
    /// calculator.
    Unknown,
}

impl MetricUnit {
    /// Serde/wire name of the unit (`"currency"`, `"basis_points"`, …).
    pub const fn as_str(&self) -> &'static str {
        match self {
            MetricUnit::Currency => "currency",
            MetricUnit::Decimal => "decimal",
            MetricUnit::BasisPoints => "basis_points",
            MetricUnit::Years => "years",
            MetricUnit::Percent => "percent",
            MetricUnit::PricePoints => "price_points",
            MetricUnit::IndexPoints => "index_points",
            MetricUnit::FxRate => "fx_rate",
            MetricUnit::CurrencyPerUnit => "currency_per_unit",
            MetricUnit::Dimensionless => "dimensionless",
            MetricUnit::Unknown => "unknown",
        }
    }
}

impl std::fmt::Display for MetricUnit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Scale of the value relative to its denominator. A quote or fraction
/// remains unchanged when a portfolio sizes the holding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MetricNormalization {
    /// Full instrument amount in the stated currency.
    Amount,
    /// Ratio on the unit scale (0.05 is 5%).
    Fraction,
    /// Ratio or quote scaled to a base of 100 (5.0 is 5%).
    PerHundred,
    /// Quote, or sensitivity to a one-unit price move, per single unit of
    /// its denominator.
    PerUnit,
    /// Value change for one absolute point of the specified volatility.
    PerVolPoint,
    /// Index level quoted by the exchange.
    IndexLevel,
}

/// Quantity or reference level underlying a normalized metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MetricDenominator {
    /// Outstanding principal at the valuation date.
    CurrentFace,
    /// Face value specified by the listed bond contract.
    ContractFace,
    /// Rate index convention of 100 minus the adjusted rate in percent.
    RateIndex,
    /// Single stock or equity index quoted by the contract.
    EquityUnderlying,
    /// Exchange total-return clearing index.
    TotalReturnIndex,
    /// One unit of the FX pair's base currency.
    BaseCurrency,
    /// One exchange-quoted commodity or price-index unit.
    CommodityUnit,
    /// Current balance of the receivables pool.
    PoolBalance,
    /// Current collateral including funded accounts and claims.
    CollateralValue,
    /// Absolute 0.01 change in short-rate model sigma.
    ShortRateSigma,
    /// Absolute 0.01 change in market volatility.
    MarketVolatility,
    /// One unit of annualized variance in squared decimal returns.
    AnnualizedVariance,
    /// Present value of the no-default benchmark.
    NoDefaultPv,
    /// Principal at issuance.
    InitialFace,
}

/// Economic interpretation owned by a metric calculator, independent of
/// whether its output can be sized or aggregated in a portfolio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MetricConvention {
    /// Native unit before any reporting conversion.
    pub unit: MetricUnit,
    /// Scale of a declared amount, quote or normalized ratio.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normalization: Option<MetricNormalization>,
    /// Economic base used in normalization, if applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub denominator: Option<MetricDenominator>,
}

impl MetricId {
    /// Interpretation shared by all calculators of this key. An instrument
    /// owner resolves a contract-specific quote such as `futures_price`.
    pub fn convention(&self) -> MetricConvention {
        use MetricDenominator as D;
        use MetricNormalization as N;
        let (normalization, denominator) = match self.base_str() {
            "clean_price" | "dirty_price" => (Some(N::Amount), None),
            "clean_price_pct" | "dirty_price_pct" => (Some(N::PerHundred), None),
            "abs_delinquency" | "abs_charge_off" | "abs_excess_spread" | "abs_payment_rate" => {
                (Some(N::PerHundred), Some(D::PoolBalance))
            }
            "abs_ce_level" => (Some(N::PerHundred), Some(D::CollateralValue)),
            "gross_basis" | "net_basis" => (Some(N::PerHundred), Some(D::ContractFace)),
            "embedded_option_vega" | "hw_sigma_vega" => {
                (Some(N::PerVolPoint), Some(D::ShortRateSigma))
            }
            "vega" => (Some(N::PerVolPoint), Some(D::MarketVolatility)),
            "variance_vega" => (Some(N::PerUnit), Some(D::AnnualizedVariance)),
            "expected_shortfall_95" | "path_pv_dispersion_fraction" => {
                (Some(N::Fraction), Some(D::InitialFace))
            }
            _ => (None, None),
        };
        MetricConvention {
            unit: self.unit(),
            normalization,
            denominator,
        }
    }

    pub(crate) fn convention_for(&self, kind: crate::pricer::InstrumentType) -> MetricConvention {
        use crate::pricer::InstrumentType as I;
        use MetricDenominator as D;
        use MetricNormalization as N;
        use MetricUnit as U;
        let (unit, normalization, denominator) = match (self.base_str(), kind) {
            ("clean_price_pct" | "dirty_price_pct", I::Bond) => {
                (U::Percent, N::PerHundred, D::InitialFace)
            }
            (
                "clean_price_pct" | "dirty_price_pct",
                I::StructuredCredit | I::StructuredCreditTranche,
            ) => (U::Percent, N::PerHundred, D::CurrentFace),
            ("futures_price", I::BondFuture) => (U::PricePoints, N::PerHundred, D::ContractFace),
            ("futures_price", I::InterestRateFuture) => {
                (U::IndexPoints, N::IndexLevel, D::RateIndex)
            }
            ("futures_price", I::EquityFuture) => (U::PricePoints, N::PerUnit, D::EquityUnderlying),
            ("futures_price", I::EquityTotalReturnFuture) => {
                (U::IndexPoints, N::IndexLevel, D::TotalReturnIndex)
            }
            ("futures_price", I::FxFuture) => (U::FxRate, N::PerUnit, D::BaseCurrency),
            ("futures_price", I::CommodityFuture) => {
                (U::CurrencyPerUnit, N::PerUnit, D::CommodityUnit)
            }
            ("expected_loss", I::Bond) => (U::Decimal, N::Fraction, D::NoDefaultPv),
            // dPV/dS: currency per one unit move of the share or index price,
            // numerically the underlying-equivalent quantity.
            ("delta", I::Equity | I::EquityOption) => {
                (U::Currency, N::PerUnit, D::EquityUnderlying)
            }
            _ => return self.convention(),
        };
        MetricConvention {
            unit,
            normalization: Some(normalization),
            denominator: Some(denominator),
        }
    }

    /// Borrow the base identifier without copying qualified coordinates.
    pub fn base_str(&self) -> &str {
        self.as_str()
            .split_once("::")
            .map_or(self.as_str(), |(base, _)| base)
    }

    /// Base metric of a composite key (`bucketed_dv01::USD-OIS::10y` →
    /// `bucketed_dv01`); a scalar key is returned unchanged.
    pub fn base(&self) -> MetricId {
        match self.as_str().split_once("::") {
            Some((base, _)) => MetricId::lookup_standard(base)
                .cloned()
                .unwrap_or_else(|| MetricId(std::borrow::Cow::Owned(base.to_string()))),
            None => self.clone(),
        }
    }

    /// Unit family of this metric's value.
    ///
    /// Registered names such as `real_estate::ltv` have their own units.
    /// Other composite keys inherit the unit of their base metric. Undeclared
    /// custom metrics and calculator-dependent keys such as `breakeven`
    /// return [`MetricUnit::Unknown`].
    pub fn unit(&self) -> MetricUnit {
        let base = self.base_str();
        if let Some(unit) = explicit_unit(self.as_str()) {
            return unit;
        }
        if base != self.as_str()
            && let Some(unit) = explicit_unit(base)
        {
            return unit;
        }
        if Self::lookup_standard(base).is_none() {
            return MetricUnit::Unknown;
        }
        // Everything not listed explicitly is a PV component or a
        // currency amount per bump of its driver (DV01 per bp, vega per vol
        // point, delta per one unit move of the underlying's price).
        MetricUnit::Currency
    }
}

/// Explicit overrides for metrics whose name does not encode the unit.
fn explicit_unit(name: &str) -> Option<MetricUnit> {
    use MetricUnit::*;
    Some(match name {
        // Product-specific amounts, including PV changes for a 1 bp bump.
        // The FX swap converts its discounted base cash to quote currency.
        "base_leg_pv"
        | "available_capacity"
        | "draw_spread_attribution"
        | "exposure_at_default"
        // Currency per unit decimal spread (Record 06 / Record 08).
        | "financing_annuity"
        | "dcf::wacc01"
        | "real_estate::discount_rate01"
        | "real_estate::cap_rate01"
        | "real_estate::debt_payoff_at_exit" => Currency,
        // Far minus near outright, in quote currency per unit of base.
        "forward_points" => FxRate,
        // Yields, rates, spreads and probabilities as decimals.
        "ytm"
        | "option_free_ytm"
        | "ytw"
        | "japanese_simple_yield"
        | "moosmuller_ytm"
        | "xirr"
        | "xirr_to_worst"
        | "z_spread"
        | "oas"
        | "implied_hazard_spread"
        | "i_spread"
        | "g_spread"
        | "asw_par"
        | "asw_market"
        | "discount_margin"
        | "dm3y"
        | "dm4y"
        | "call_probability"
        | "default_probability"
        | "maturity_probability"
        | "par_rate"
        | "quote_rate"
        | "implied_forward"
        | "convexity_adjustment"
        | "cpr"
        | "cdr"
        | "real_yield"
        | "breakeven_inflation"
        | "lp_irr"
        | "effective_rate"
        | "implied_financing_rate"
        | "implied_repo"
        | "equity_dividend_yield"
        | "implied_vol"
        | "variance_strike_vol"
        | "expected_shortfall_95"
        | "path_pv_dispersion_fraction"
        | "abf_facility_irr"
        | "abf_residual_irr"
        | "variance_expected"
        | "variance_realized"
        | "ytc"
        | "yt2y"
        | "yt3y"
        | "yt4y"
        | "all_in_rate"
        | "oid_eir_rate"
        | "utilization_rate"
        | "weighted_average_cost"
        | "real_estate::going_in_cap_rate"
        | "real_estate::exit_cap_rate"
        | "real_estate::ltv"
        | "real_estate::ltv_at_origination"
        | "real_estate::levered_irr"
        | "real_estate::unlevered_irr"
        | "real_estate::unlevered_cash_on_cash_first"
        | "conversion_premium" => Decimal,
        // Basis points.
        "par_spread"
        | "basis_par_spread"
        | "incremental_par_spread"
        | "roll_specialness"
        | "clo_was" => BasisPoints,
        // Years.
        "duration_mac"
        | "duration_mod"
        | "effective_duration"
        | "real_duration"
        | "spread_duration"
        | "wal"
        | "wam"
        | "time_to_maturity"
        | "variance_time_to_maturity"
        | "expected_exercise_time"
        | "expected_call_time"
        | "expected_life"
        | "yf" => Years,
        // Pure numbers.
        "convexity"
        | "effective_convexity"
        | "conversion_factor"
        | "moic"
        | "moic_to_worst"
        | "dpi_lp"
        | "tvpi_lp"
        | "df_start"
        | "df_end"
        | "df_end_from_quote"
        | "annuity"
        | "annuity_primary"
        | "annuity_reference"
        | "risky_annuity"
        | "spot_rate"
        | "inverse_rate"
        | "index_ratio"
        | "constituent_count"
        | "equity_shares"
        | "clo_warf"
        | "cmbs_dscr"
        | "real_estate::dscr_min"
        | "real_estate::dscr_min_interest_only"
        | "real_estate::equity_multiple"
        | "real_estate::unlevered_multiple"
        | "collateral_coverage"
        | "variance_notional"
        | "theta_period_days"
        | "carry_period_days"
        | "carry_decomposition_degenerate"
        | "parity"
        | "abf_advance_rate_utilization" => Dimensionless,
        // Percentages.
        "abs_payment_rate"
        | "abs_delinquency"
        | "abs_charge_off"
        | "abs_excess_spread"
        | "abs_ce_level"
        | "clean_price_pct"
        | "dirty_price_pct"
        | "price_from_dm"
        | "abf_borrowing_base_cushion" => Percent,
        // Points per 100 face.
        "gross_basis" | "net_basis" => PricePoints,
        // Unit depends on the contract or the configured breakeven target.
        "futures_price" | "breakeven" => Unknown,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desk_metrics_carry_their_documented_units() {
        assert_eq!(
            MetricId::VarianceVega.convention(),
            MetricConvention {
                unit: MetricUnit::Currency,
                normalization: Some(MetricNormalization::PerUnit),
                denominator: Some(MetricDenominator::AnnualizedVariance),
            }
        );
        assert_eq!(MetricId::Ytm.unit(), MetricUnit::Decimal);
        assert_eq!(MetricId::ParRate.unit(), MetricUnit::Decimal);
        assert_eq!(MetricId::ZSpread.unit(), MetricUnit::Decimal);
        assert_eq!(MetricId::ParSpread.unit(), MetricUnit::BasisPoints);
        assert_eq!(MetricId::Dv01.unit(), MetricUnit::Currency);
        assert_eq!(MetricId::Cs01.unit(), MetricUnit::Currency);
        assert_eq!(MetricId::Vega.unit(), MetricUnit::Currency);
        assert_eq!(MetricId::DurationMod.unit(), MetricUnit::Years);
        assert_eq!(MetricId::EffectiveDuration.unit(), MetricUnit::Years);
        assert_eq!(MetricId::Convexity.unit(), MetricUnit::Dimensionless);
        assert_eq!(
            MetricId::EffectiveConvexity.unit(),
            MetricUnit::Dimensionless
        );
        assert_eq!(MetricId::CleanPrice.unit(), MetricUnit::Currency);
        assert_eq!(MetricId::Accrued.unit(), MetricUnit::Currency);
        assert_eq!(MetricId::IrConvexity.unit(), MetricUnit::Currency);
        assert_eq!(MetricId::Breakeven.unit(), MetricUnit::Unknown);
    }

    #[test]
    fn loan_asset_backed_and_convertible_metrics_carry_their_units() {
        for (id, unit) in [
            (MetricId::Ytc, MetricUnit::Decimal),
            (MetricId::Yt2y, MetricUnit::Decimal),
            (MetricId::Yt3y, MetricUnit::Decimal),
            (MetricId::Yt4y, MetricUnit::Decimal),
            (MetricId::Dm3y, MetricUnit::Decimal),
            (MetricId::Dm4y, MetricUnit::Decimal),
            (MetricId::CallProbability, MetricUnit::Decimal),
            (MetricId::DefaultProbability, MetricUnit::Decimal),
            (MetricId::MaturityProbability, MetricUnit::Decimal),
            (MetricId::ExpectedCallTime, MetricUnit::Years),
            (MetricId::ExpectedLife, MetricUnit::Years),
            (MetricId::AllInRate, MetricUnit::Decimal),
            (MetricId::OidEirRate, MetricUnit::Decimal),
            (MetricId::EffectiveInterestAdjustment, MetricUnit::Currency),
            (MetricId::Parity, MetricUnit::Dimensionless),
            (MetricId::ConversionPremium, MetricUnit::Decimal),
            (MetricId::ConversionValue, MetricUnit::Currency),
            (MetricId::BondFloor, MetricUnit::Currency),
            (MetricId::AbsDelinquency, MetricUnit::Percent),
            (MetricId::AbsChargeOff, MetricUnit::Percent),
            (MetricId::AbsExcessSpread, MetricUnit::Percent),
            (MetricId::AbsCreditEnhancement, MetricUnit::Percent),
            (MetricId::CleanPricePct, MetricUnit::Percent),
            (MetricId::DirtyPricePct, MetricUnit::Percent),
            (MetricId::EmbeddedOptionVega, MetricUnit::Currency),
            (MetricId::AbsPaymentRate, MetricUnit::Percent),
            (MetricId::AbfBorrowingBaseCushion, MetricUnit::Percent),
            (
                MetricId::AbfAdvanceRateUtilization,
                MetricUnit::Dimensionless,
            ),
            (MetricId::AbfFacilityIrr, MetricUnit::Decimal),
            (MetricId::AbfResidualIrr, MetricUnit::Decimal),
        ] {
            assert!(!id.is_custom(), "{id}");
            assert_eq!(id.unit(), unit, "{id}");
        }
    }

    #[test]
    fn model_loss_fractions_keep_their_distinct_denominators() {
        use crate::pricer::InstrumentType;
        let loss = MetricId::ExpectedLoss.convention_for(InstrumentType::Bond);
        assert_eq!(loss.unit, MetricUnit::Decimal);
        assert_eq!(loss.denominator, Some(MetricDenominator::NoDefaultPv));
        assert_eq!(
            MetricId::ExpectedLoss
                .convention_for(InstrumentType::StructuredCredit)
                .unit,
            MetricUnit::Currency
        );
        for name in ["expected_shortfall_95", "path_pv_dispersion_fraction"] {
            let convention = MetricId::custom(name).convention();
            assert_eq!(convention.unit, MetricUnit::Decimal);
            assert_eq!(convention.denominator, Some(MetricDenominator::InitialFace));
        }
    }

    #[test]
    fn product_metrics_use_the_calculators_native_units() {
        use MetricUnit::{Currency, Decimal, Dimensionless, FxRate, Percent};
        for (name, unit) in [
            ("base_leg_pv", Currency),
            ("forward_points", FxRate),
            ("available_capacity", Currency),
            ("draw_spread_attribution", Currency),
            ("exposure_at_default", Currency),
            ("utilization_rate", Decimal),
            ("weighted_average_cost", Decimal),
            ("price_from_dm", Percent),
            ("dcf::wacc01", Currency),
            ("real_estate::cap_rate01", Currency),
            ("real_estate::discount_rate01", Currency),
            ("real_estate::debt_payoff_at_exit", Currency),
            ("real_estate::going_in_cap_rate", Decimal),
            ("real_estate::exit_cap_rate", Decimal),
            ("real_estate::ltv", Decimal),
            ("real_estate::ltv_at_origination", Decimal),
            ("real_estate::levered_irr", Decimal),
            ("real_estate::unlevered_irr", Decimal),
            ("real_estate::unlevered_cash_on_cash_first", Decimal),
            ("real_estate::equity_multiple", Dimensionless),
            ("real_estate::unlevered_multiple", Dimensionless),
            ("real_estate::dscr_min", Dimensionless),
            ("real_estate::dscr_min_interest_only", Dimensionless),
        ] {
            assert_eq!(MetricId::custom(name).convention().unit, unit, "{name}");
        }
    }

    #[test]
    fn composite_keys_inherit_base_unit_and_custom_is_unknown() {
        let bucketed = MetricId::composite(&MetricId::BucketedDv01, &["USD-OIS", "10y"]);
        assert_eq!(bucketed.base(), MetricId::BucketedDv01);
        assert_eq!(bucketed.unit(), MetricUnit::Currency);
        let pv01 = MetricId::composite(&MetricId::Pv01, &["USD-OIS"]);
        assert_eq!(pv01.unit(), MetricUnit::Currency);
        let spread = MetricId::composite(&MetricId::ParSpread, &["5y"]);
        assert_eq!(spread.unit(), MetricUnit::BasisPoints);
        for name in [
            "my_metric",
            "dcf::other",
            "real_estate::other",
            "desk::cap_rate01",
        ] {
            assert_eq!(MetricId::custom(name).unit(), MetricUnit::Unknown, "{name}");
        }
        assert_eq!(MetricId::Dv01.base(), MetricId::Dv01);
    }

    #[test]
    fn every_standard_metric_classifies_and_wire_names_round_trip() {
        for metric in MetricId::get_standard() {
            let unit = metric.unit();
            let json = serde_json::to_string(&unit).expect("serialize");
            assert_eq!(json.trim_matches('"'), unit.as_str());
            let back: MetricUnit = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back, unit);
        }
    }
}
