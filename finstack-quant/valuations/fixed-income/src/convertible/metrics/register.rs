//! Metric registration and calculators.

use crate::convertible::ConvertibleBond;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricRegistry;

/// Settlement dirty value in currency implied by the quoted clean price
/// (percent of par, scaled to notional) plus accrued, or `None` on or after
/// maturity.
///
/// # Errors
///
/// Returns `InputError::NotFound` when the bond has no
/// `quoted_clean_price_pct`, or an error when accrued interest fails.
pub(super) fn quoted_dirty_target(
    bond: &ConvertibleBond,
    market: &finstack_quant_core::market_data::context::MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> Result<Option<f64>> {
    if as_of >= bond.maturity {
        return Ok(None);
    }
    let quoted_clean_price_pct = bond
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct
        .ok_or_else(|| {
            finstack_quant_core::Error::from(finstack_quant_core::InputError::NotFound {
                id: "instrument_pricing_overrides.market_quotes.quoted_clean_price_pct".to_string(),
            })
        })?;
    let accrued = crate::convertible::pricing::calculate_accrued_interest(bond, market, as_of)?;
    // `quoted_clean_price_pct` is percentage-of-par (e.g. 99.5 = 99.5% of face);
    // `accrued` and model prices are notional-scaled currency amounts.
    Ok(Some(
        quoted_clean_price_pct * bond.notional.amount() / 100.0 + accrued,
    ))
}

/// Register convertible bond metrics into the registry.
pub(crate) fn register_convertible_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::metrics::sensitivities::cross_factor::{
        CrossFactorCalculator, make_credit_bumper, make_rates_bumper, make_spot_bumper,
        make_vol_bumper,
    };
    use finstack_quant_valuations_core::pricer::InstrumentType;

    // Standard metrics using macro
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::Convertible,
        metrics: [
            (Delta, super::greeks::DeltaCalculator),
            (Gamma, super::greeks::GammaCalculator),
            (Vega, super::greeks::VegaCalculator),
            (Rho, super::greeks::RhoCalculator),
            (Cs01, super::cs01::Cs01Calculator),
            (BucketedCs01, super::cs01::BucketedCs01Calculator),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            (Accrued, super::accrued_interest::AccruedInterestCalculator),
            (CleanPrice, super::accrued_interest::CleanPriceCalculator),
            (Dividend01, super::dividend_risk::DividendRiskCalculator),
            (Conversion01, super::conversion01::Conversion01Calculator),
            (Oas, super::oas::OasCalculator),
            (ImpliedHazardSpread, super::cs01::ImpliedHazardSpreadCalculator),
            (CrossGammaSpotVol, CrossFactorCalculator::new(make_spot_bumper, make_vol_bumper)),
            (CrossGammaSpotCredit, CrossFactorCalculator::new(make_spot_bumper, make_credit_bumper)),
            (CrossGammaRatesCredit, CrossFactorCalculator::new(make_rates_bumper, make_credit_bumper)),
            (CrossGammaCreditVol, CrossFactorCalculator::new(make_credit_bumper, make_vol_bumper)),
            (ImpliedVol, super::implied_vol::ImpliedVolCalculator),
            (Parity, ParityCalculator),
            (ConversionPremium, ConversionPremiumCalculator),
            (ConversionValue, ConversionValueCalculator),
            (BondFloor, BondFloorCalculator),
            (JumpToDefault, super::default_risk::ConvertibleJumpToDefaultCalculator),
        ]
    }
    Ok(())
}

/// Bond floor (investment value) calculator for convertible bonds.
///
/// The bond floor is the present value of the convertible's cash flows (coupons
/// and principal redemption) discounted at the appropriate rate, ignoring the
/// conversion option entirely. It represents the "straight bond" value -- what
/// the instrument would be worth if it had no equity conversion feature.
///
/// For live debt, `tree` uses survival-weighted payments plus explicit principal
/// recovery. `tsiveriotis_fernandes` discounts all payments at the risky rate
/// without a separate recovery leg. Both preserve contractual payment dates.
///
/// # Use Cases
///
/// - Assessing downside protection (bond floor vs market price)
/// - Computing the "equity option value" = CB price - bond floor
/// - Monitoring busted convertibles (trading near bond floor)
pub(crate) struct BondFloorCalculator;

impl MetricCalculator for BondFloorCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond: &ConvertibleBond = context.instrument_as()?;
        crate::convertible::pricing::price_bond_floor(
            bond,
            &context.curves,
            context.as_of,
            super::model::selected_model(context)?,
        )
    }
}

/// Calculator for conversion premium.
///
/// Computes conversion premium = bond_price / (spot * conversion_ratio) - 1.
pub(crate) struct ConversionPremiumCalculator;

impl MetricCalculator for ConversionPremiumCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond = context.instrument_as::<ConvertibleBond>()?;
        let bond_price = context.base_value.amount();
        bond.conversion_premium_as_of(&context.curves, bond_price, context.as_of)
    }
}

/// Conversion value calculator.
///
/// For standard policies: `conversion_ratio * spot` using anti-dilution
/// adjustments effective on or before `as_of`.
/// For `MandatoryVariable` (PERCS/DECS/ACES): variable delivery ratio based
/// on spot relative to upper/lower conversion prices.
///
/// Reports the absolute conversion value based on the current spot price and
/// conversion terms. Delegates to the canonical `compute_conversion_value_as_of`
/// function which handles all policies including `MandatoryVariable`
/// (PERCS/DECS/ACES).
pub(crate) struct ConversionValueCalculator;

impl MetricCalculator for ConversionValueCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond: &ConvertibleBond = context.instrument_as()?;

        let spot = bond.spot_value(context.curves.get_price(&bond.spot_id)?)?;

        crate::convertible::pricing::compute_conversion_value_as_of(bond, spot, context.as_of)
    }
}

/// Calculator for convertible bond parity.
///
/// Computes the parity ratio: equity conversion value divided by bond face value
/// using anti-dilution adjustments effective on or before `as_of`.
pub(crate) struct ParityCalculator;

impl MetricCalculator for ParityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let bond = context.instrument_as::<ConvertibleBond>()?;
        bond.parity_as_of(&context.curves, context.as_of)
    }
}
