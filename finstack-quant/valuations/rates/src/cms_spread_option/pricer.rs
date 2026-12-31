//! Gaussian-copula pricer for CMS spread options.
//!
//! Each CMS rate has a lognormal payment-measure marginal with its mean set by
//! the shared first-order CMS convexity approximation. The two rates are coupled
//! by a Gaussian copula. Only Black volatility surfaces constant across strike
//! at the requested expiry are supported; tenor-axis ATM surfaces are also valid.
//! Smile cubes and nonflat smiles are rejected because a smile-to-payment-measure
//! distribution is not implemented. This is a flat-volatility approximation,
//! not SABR static replication. Conditional Black integration of the short rate
//! leaves one 20-node Gaussian quadrature over the long rate.

use crate::cms_spread_option::CmsSpreadOption;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::VolSurfaceAxis;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::integration::GaussHermiteQuadrature;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::black76_price;
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::{VolBoundary, VolPoint, VolSource, VolatilityConvention};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::ValuationResult;

const DEFAULT_QUADRATURE_ORDER: usize = 20;
const FLAT_VOL_TOLERANCE: f64 = 1.0e-12;

#[derive(Debug, Clone, Copy)]
struct CmsSpreadLeg {
    forward_rate: f64,
    adjusted_forward_rate: f64,
    convexity_adjustment: f64,
    atm_volatility: f64,
    time_to_expiry: f64,
}

#[derive(Debug, Clone, Copy)]
struct CmsSpreadPricingData {
    long_leg: CmsSpreadLeg,
    short_leg: CmsSpreadLeg,
    discount_factor: f64,
    expected_payoff: f64,
}

/// CMS spread option pricer using Gaussian copula and flat-volatility lognormal marginals.
///
/// The payment-measure means use the shared first-order CMS convexity
/// approximation. Nonflat strike smiles and SABR cubes return a validation error;
/// this engine does not transform smile distributions between measures.
#[derive(Debug, Clone)]
pub struct CmsSpreadOptionPricer {
    quadrature_order: usize,
}

impl CmsSpreadOptionPricer {
    /// Create a pricer with the default quadrature order.
    pub fn new() -> Self {
        Self {
            quadrature_order: DEFAULT_QUADRATURE_ORDER,
        }
    }

    fn price_data(
        &self,
        inst: &CmsSpreadOption,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<CmsSpreadPricingData> {
        inst.validate()?;
        if inst.payment_date <= as_of {
            return Ok(CmsSpreadPricingData {
                long_leg: CmsSpreadLeg::zero(),
                short_leg: CmsSpreadLeg::zero(),
                discount_factor: 0.0,
                expected_payoff: 0.0,
            });
        }

        let discount_curve = market.get_discount(inst.discount_curve_id.as_ref())?;
        let discount_factor = discount_curve
            .as_ref()
            .df_between_dates(as_of, inst.payment_date)?;

        // Seasoned options (expiry already past) have zero time to expiry;
        // the year fraction is only defined for `as_of <= expiry`.
        let time_to_expiry = if inst.expiry <= as_of {
            0.0
        } else {
            // Option expiry is calendar time: ACT/365F, not the accrual day count.
            DayCount::Act365F
                .year_fraction(as_of, inst.expiry, DayCountContext::default())?
                .max(0.0)
        };

        let long_leg = self.resolve_leg(
            inst,
            market,
            as_of,
            CmsSpreadLegRequest {
                tenor: inst.long_cms_tenor,
                fixing_index_id: inst.long_cms_fixing_index_id.as_ref(),
                time_to_expiry,
                surface_id: inst.long_vol_surface_id.as_str(),
            },
        )?;
        let short_leg = self.resolve_leg(
            inst,
            market,
            as_of,
            CmsSpreadLegRequest {
                tenor: inst.short_cms_tenor,
                fixing_index_id: inst.short_cms_fixing_index_id.as_ref(),
                time_to_expiry,
                surface_id: inst.short_vol_surface_id.as_str(),
            },
        )?;

        let expected_payoff = if long_leg.time_to_expiry <= 0.0 && short_leg.time_to_expiry <= 0.0 {
            cms_spread_payoff(
                long_leg.forward_rate,
                short_leg.forward_rate,
                inst.strike_rate(),
                inst.option_type,
            )
        } else {
            self.expected_payoff(inst, &long_leg, &short_leg)?
        };

        Ok(CmsSpreadPricingData {
            long_leg,
            short_leg,
            discount_factor,
            expected_payoff,
        })
    }

    fn resolve_leg(
        &self,
        inst: &CmsSpreadOption,
        market: &MarketContext,
        as_of: Date,
        leg: CmsSpreadLegRequest<'_>,
    ) -> Result<CmsSpreadLeg> {
        let tenor = leg.tenor;
        let time_to_expiry = leg.time_to_expiry;
        let tenor_years = tenor.to_years_approx();

        // Seasoned option: both CMS rates fixed at the (past) expiry. Resolve
        // the leg from the recorded fixing (mirroring the cap/floor pricer) —
        // never re-project from the live curve, which books phantom P&L. The
        // rate is known, so there is no convexity adjustment and the payoff
        // collapses to intrinsic on the observed rates.
        if crate::cms_common::cms_fixing_published(market, as_of, inst.expiry, leg.fixing_index_id)
        {
            let observed = crate::cms_common::historical_cms_fixing(
                market,
                leg.fixing_index_id,
                &inst.forward_curve_id,
                inst.index_id.as_ref(),
                inst.expiry,
            )?;
            return Ok(CmsSpreadLeg {
                forward_rate: observed,
                adjusted_forward_rate: observed,
                convexity_adjustment: 0.0,
                atm_volatility: 0.0,
                time_to_expiry: 0.0,
            });
        }

        let tenor_months = crate::cms_common::cms_tenor_months(tenor, "CmsSpreadOption tenor")?;
        // Project the CMS forward swap rate on the instrument's resolved swap
        // conventions (explicit fields override the required index identifier).
        let reference_swap = inst.reference_swap();
        let (swap_start, forward_rate) =
            reference_swap.forward_at_fixing(market, as_of, inst.expiry, tenor_months)?;
        if forward_rate <= 0.0 || !forward_rate.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CmsSpreadOption forward CMS rate must be positive and finite, got {}",
                forward_rate
            )));
        }

        // Only a live, unfixed marginal needs volatility. CMS supports a
        // sigma grid in the surface namespace, never a cube or a delta smile.
        let atm_volatility = if time_to_expiry > 0.0 {
            let source = VolSource::Surface(market.get_surface(leg.surface_id)?);
            let sigma = clean_volatility(&source, time_to_expiry, tenor_years, forward_rate)?;
            validate_flat_marginal(&source, time_to_expiry, tenor_years, sigma)?;
            sigma
        } else {
            0.0
        };
        let payment_delay = (inst.payment_date - swap_start).whole_days() as f64 / 365.0;
        let convexity = if time_to_expiry > 0.0 {
            crate::cms_option::pricer::convexity_adjustment(
                atm_volatility,
                time_to_expiry,
                tenor_years,
                forward_rate,
                reference_swap.payments_per_year()?,
                payment_delay,
            )
        } else {
            0.0
        };
        let adjusted_forward_rate = forward_rate + convexity;
        if adjusted_forward_rate <= 0.0 || !adjusted_forward_rate.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CmsSpreadOption convexity-adjusted CMS rate must be positive and finite, got {}",
                adjusted_forward_rate
            )));
        }

        Ok(CmsSpreadLeg {
            forward_rate,
            adjusted_forward_rate,
            convexity_adjustment: convexity,
            atm_volatility,
            time_to_expiry,
        })
    }

    fn expected_payoff(
        &self,
        inst: &CmsSpreadOption,
        long_leg: &CmsSpreadLeg,
        short_leg: &CmsSpreadLeg,
    ) -> Result<f64> {
        let quadrature = GaussHermiteQuadrature::new(self.quadrature_order)?;
        let rho = inst.correlation;
        let short_stddev = short_leg.atm_volatility * short_leg.time_to_expiry.sqrt();
        let conditional_stddev = short_stddev * (1.0 - rho * rho).sqrt();

        let strike = inst.strike_rate();
        let expected = quadrature.integrate(|z_long| {
            let long_rate = quantile_from_gaussian(long_leg, z_long);
            let short_conditional_mean = short_leg.adjusted_forward_rate
                * (short_stddev * rho * z_long - 0.5 * (short_stddev * rho).powi(2)).exp();
            // Conditional on the long-rate normal, the short rate is
            // lognormal. Integrating it with Black removes the payoff kink
            // from the inner dimension and leaves one Gaussian expectation.
            conditional_spread_payoff(
                short_conditional_mean,
                long_rate - strike,
                conditional_stddev,
                inst.option_type,
            )
        })?;

        if !expected.is_finite() || expected < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CmsSpreadOption expected payoff is invalid: {}",
                expected
            )));
        }
        Ok(expected)
    }

    pub(crate) fn price_internal(
        &self,
        inst: &CmsSpreadOption,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        let pv = self.price_internal_raw(inst, market, as_of)?;
        Money::from_model_value(pv, inst.notional.currency())
    }

    pub(crate) fn price_internal_raw(
        &self,
        inst: &CmsSpreadOption,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        let data = self.price_data(inst, market, as_of)?;
        Ok(data.expected_payoff * data.discount_factor * inst.notional.amount())
    }
}

struct CmsSpreadLegRequest<'a> {
    tenor: Tenor,
    fixing_index_id: Option<&'a finstack_quant_core::types::IndexId>,
    time_to_expiry: f64,
    surface_id: &'a str,
}

impl Default for CmsSpreadOptionPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl CmsSpreadLeg {
    fn zero() -> Self {
        Self {
            forward_rate: 0.0,
            adjusted_forward_rate: 0.0,
            convexity_adjustment: 0.0,
            atm_volatility: 0.0,
            time_to_expiry: 0.0,
        }
    }
}

impl Pricer for CmsSpreadOptionPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::CmsSpreadOption, ModelKey::StaticReplication)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let option = finstack_quant_valuations_core::pricer::expect_inst::<CmsSpreadOption>(
            instrument,
            InstrumentType::CmsSpreadOption,
        )?;
        let data = self.price_data(option, market, as_of).map_err(|e| {
            PricingError::model_failure_with_context(
                e.to_string(),
                PricingErrorContext::from_instrument(instrument)
                    .model(ModelKey::StaticReplication)
                    .curve_ids([
                        option.discount_curve_id.as_str().to_string(),
                        option.forward_curve_id.as_str().to_string(),
                        option.long_vol_surface_id.as_str().to_string(),
                        option.short_vol_surface_id.as_str().to_string(),
                    ]),
            )
        })?;

        let value = Money::from_model_value(
            data.expected_payoff * data.discount_factor * option.notional.amount(),
            option.notional.currency(),
        )
        .map_err(|error| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(
                error,
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                    instrument,
                ),
            )
        })?;
        let mut result = ValuationResult::stamped(option.id.as_str(), as_of, value);
        result.set_measure(
            MetricId::custom("long_cms_forward"),
            data.long_leg.forward_rate,
        )?;
        result.set_measure(
            MetricId::custom("short_cms_forward"),
            data.short_leg.forward_rate,
        )?;
        result.set_measure(
            MetricId::custom("long_cms_convexity_adjustment"),
            data.long_leg.convexity_adjustment,
        )?;
        result.set_measure(
            MetricId::custom("short_cms_convexity_adjustment"),
            data.short_leg.convexity_adjustment,
        )?;
        result.set_measure(
            MetricId::custom("cms_spread_forward"),
            data.long_leg.adjusted_forward_rate - data.short_leg.adjusted_forward_rate,
        )?;
        result.set_measure(
            MetricId::custom("cms_spread_correlation"),
            option.correlation,
        )?;
        Ok(result)
    }

    fn price_raw_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
        let option = finstack_quant_valuations_core::pricer::expect_inst::<CmsSpreadOption>(
            instrument,
            InstrumentType::CmsSpreadOption,
        )?;
        self.price_internal_raw(option, market, as_of).map_err(|e| {
            PricingError::model_failure_with_context(
                e.to_string(),
                PricingErrorContext::from_instrument(instrument).model(ModelKey::StaticReplication),
            )
        })
    }
}

pub(super) fn cms_spread_payoff(
    long_rate: f64,
    short_rate: f64,
    strike: f64,
    option_type: OptionType,
) -> f64 {
    let spread = long_rate - short_rate;
    match option_type {
        OptionType::Call => (spread - strike).max(0.0),
        OptionType::Put => (strike - spread).max(0.0),
    }
}

fn conditional_spread_payoff(
    short_mean: f64,
    long_less_strike: f64,
    short_stddev: f64,
    option_type: OptionType,
) -> Result<f64> {
    if long_less_strike <= 0.0 {
        return Ok(match option_type {
            OptionType::Call => 0.0,
            OptionType::Put => short_mean - long_less_strike,
        });
    }
    // A spread call is a put on the conditional short rate and vice versa.
    let side = match option_type {
        OptionType::Call => OptionType::Put,
        OptionType::Put => OptionType::Call,
    };
    black76_price(short_mean, long_less_strike, short_stddev, 1.0, side)
}

fn quantile_from_gaussian(leg: &CmsSpreadLeg, z: f64) -> f64 {
    let variance = leg.atm_volatility * leg.atm_volatility * leg.time_to_expiry;
    // Exact lognormal quantile: E[exp(sigma Z - sigma^2/2)] = 1. The
    // distribution's mean is therefore the same CMS forward reported to callers.
    leg.adjusted_forward_rate * (variance.sqrt() * z - 0.5 * variance).exp()
}

fn validate_flat_marginal(
    provider: &VolSource,
    expiry: f64,
    tenor: f64,
    atm_volatility: f64,
) -> Result<()> {
    let unsupported = || {
        finstack_quant_core::Error::Validation(format!(
            "CmsSpreadOption requires a flat-strike Black volatility surface; source {} has an unsupported smile (SABR/payment-measure smile mapping is not implemented)",
            provider.get_id()
        ))
    };
    let VolSource::Surface(surface) = provider else {
        return Err(unsupported());
    };
    // A tenor axis already represents one strike-independent volatility per
    // expiry/tenor. For strike surfaces, every knot must agree; linear strike
    // interpolation and flat extrapolation then preserve that constant slice.
    if surface.secondary_axis() == VolSurfaceAxis::Strike {
        for &strike in surface.secondary_values() {
            let vol = clean_volatility(provider, expiry, tenor, strike)?;
            if (vol - atm_volatility).abs() > FLAT_VOL_TOLERANCE {
                return Err(unsupported());
            }
        }
    }
    Ok(())
}

fn clean_volatility(vol_provider: &VolSource, expiry: f64, tenor: f64, strike: f64) -> Result<f64> {
    let VolSource::Surface(surface) = vol_provider else {
        return Err(finstack_quant_core::Error::Validation(
            "CmsSpreadOption requires a flat-strike Black volatility surface".into(),
        ));
    };
    let point = match surface.secondary_axis() {
        VolSurfaceAxis::Strike => VolPoint::Strike { expiry, strike },
        VolSurfaceAxis::Tenor => VolPoint::Tenor { expiry, tenor },
    };
    let quote = vol_provider.quote(point, VolBoundary::Flat)?;
    if quote.convention != VolatilityConvention::Lognormal {
        return Err(finstack_quant_core::Error::Validation(
            "CmsSpreadOption requires unshifted Black volatility quotes".into(),
        ));
    }
    let vol = quote.sigma;
    if vol <= 0.0 || !vol.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CmsSpreadOption volatility source {} returned invalid vol {}",
            vol_provider.get_id(),
            vol
        )));
    }
    Ok(vol)
}

#[cfg(test)]
mod tests {
    use finstack_quant_valuations_test_support::date as date_support;
    use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;

    use super::*;
    use date_support::date;
    use discount_forward_curve_support::flat_discount_with_tenor;
    use finstack_quant_core::market_data::fixings::fixing_series_id;
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface,
    };
    use finstack_quant_core::types::CurveId;

    fn flat_vol_surface(id: &str, vol: f64) -> VolSurface {
        let strikes = vec![0.005, 0.02, 0.04, 0.08];
        let expiries = vec![0.25, 1.0, 5.0, 10.0];
        let mut builder = VolSurface::builder(CurveId::new(id))
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&expiries)
            .secondary_values(&strikes);
        for _ in 0..expiries.len() {
            builder = builder.row(&vec![vol; strikes.len()]);
        }
        builder.build().expect("vol surface")
    }

    /// A seasoned CMS spread option (expiry in the past, payment in the
    /// future) must resolve both legs from the recorded fixings — and a
    /// missing fixing series must be a hard error, never silent live-curve
    /// projection.
    #[test]
    fn seasoned_spread_option_uses_recorded_fixings() {
        let expiry = date(2024, 12, 1);
        let as_of = date(2025, 1, 1);
        let payment = date(2025, 3, 1);

        let mut inst = CmsSpreadOption::example().expect("example");
        inst.expiry = expiry;
        inst.payment_date = payment;
        inst.strike = rust_decimal::Decimal::ZERO;
        inst.option_type = OptionType::Call;

        let market = MarketContext::new()
            .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.03, 1.0))
            .expect("insert market curve");

        // Without the fixing series the seasoned option must hard-error.
        let err = CmsSpreadOptionPricer::new()
            .price_internal(&inst, &market, as_of)
            .expect_err("missing CMS fixing series must be a hard error");
        assert!(
            err.to_string().contains("FIXING:USD-SOFR-CMS-10Y"),
            "error must name the missing series: {err}"
        );

        // With both fixings recorded, the PV is the discounted intrinsic on
        // the observed spread.
        let long_observed = 0.045;
        let short_observed = 0.040;
        let market = market
            .insert_series(
                ScalarTimeSeries::new(
                    fixing_series_id("USD-SOFR-CMS-10Y"),
                    vec![(expiry, long_observed)],
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("long fixing series"),
            )
            .insert_series(
                ScalarTimeSeries::new(
                    fixing_series_id("USD-SOFR-CMS-2Y"),
                    vec![(expiry, short_observed)],
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("short fixing series"),
            );

        let pv = CmsSpreadOptionPricer::new()
            .price_internal(&inst, &market, as_of)
            .expect("seasoned spread option PV")
            .amount();
        // USD 50,000 observed spread payment, 59 days at 3% ACT/365F.
        let expected = 49_758.121_193_843_82;
        assert!(
            (pv - expected).abs() < 0.01,
            "seasoned spread option must price intrinsic on the recorded \
             fixings: expected {expected}, got {pv}"
        );
    }

    fn future_market(as_of: Date) -> MarketContext {
        use finstack_quant_core::market_data::term_structures::ForwardCurve;
        MarketContext::new()
            .insert(flat_discount_with_tenor("USD-OIS", as_of, 0.02, 30.0))
            .expect("insert market curve")
            .insert(
                ForwardCurve::flat("USD-SOFR-3M", as_of, 0.04, DayCount::Act360).expect("forward"),
            )
            .expect("insert market curve")
            .insert_surface(flat_vol_surface("USD-SWAPTION-VOL-10Y", 0.30))
            .insert_surface(flat_vol_surface("USD-SWAPTION-VOL-2Y", 0.20))
    }

    #[test]
    fn flat_marginals_match_reported_mean_and_spread_put_call_parity() {
        let as_of = date(2025, 1, 2);
        let mut inst = CmsSpreadOption::example().expect("example");
        inst.expiry = date(2026, 1, 2);
        inst.payment_date = date(2026, 1, 12);
        inst.strike = rust_decimal::Decimal::new(25, 4);
        let market = future_market(as_of);
        // Independent NumPy Gauss–Hermite calculation on the long rate
        // with a conditional lognormal short rate. Annual Hagan means at
        // 30% and 20% volatility, 6 day delay. Each order has its own
        // USD reference because the conditional payoff can have a kink.
        // The per-leg bound preserves the 1e-6 put-call parity budget.
        for (order, correlation, strike, call_usd, put_usd) in [
            (10, -1.0, -25, 98527.4076309515, 67677.0023856895),
            (10, -1.0, 0, 86281.6360651291, 79922.7739515119),
            (10, -1.0, 25, 74035.8644993068, 92168.5455173342),
            (10, -0.8, -25, 92649.7507962184, 61799.3455509565),
            (10, -0.8, 0, 80154.6226897141, 73795.7605760968),
            (10, -0.8, 25, 68319.3306812110, 86452.0116992384),
            (10, 0.0, -25, 73897.8994777963, 43047.4942325343),
            (10, 0.0, 0, 61039.1590491240, 54680.2969355068),
            (10, 0.0, 25, 49888.7984336142, 68021.4794516416),
            (10, 0.85, -25, 43849.4888972014, 12999.0836519395),
            (10, 0.85, 0, 30237.8170171620, 23878.9549035447),
            (10, 0.85, 25, 20274.3174329888, 38406.9984510162),
            (10, 1.0, -25, 33858.5476568823, 3008.1424116204),
            (10, 1.0, 0, 20068.6515125386, 13709.7893989213),
            (10, 1.0, 25, 10293.6960348845, 28426.3770529119),
            (15, -1.0, -25, 94261.6922020162, 63411.2869567543),
            (15, -1.0, 0, 79271.2733980277, 72912.4112844104),
            (15, -1.0, 25, 70922.8351914601, 89055.5162094875),
            (15, -0.8, -25, 91582.6287456286, 60732.2235003667),
            (15, -0.8, 0, 78775.4730873359, 72416.6109737186),
            (15, -0.8, 25, 67584.1959027183, 85716.8769207457),
            (15, 0.0, -25, 73895.0190272514, 43044.6137819895),
            (15, 0.0, 0, 61035.5483378728, 54676.6862242555),
            (15, 0.0, 25, 49888.6335631094, 68021.3145811368),
            (15, 0.85, -25, 43849.4244044127, 12999.0191591508),
            (15, 0.85, 0, 30237.7027855416, 23878.8406719243),
            (15, 0.85, 25, 20275.3010875519, 38407.9821055793),
            (15, 1.0, -25, 34155.6833191803, 3305.2780739183),
            (15, 1.0, 0, 19165.2645151917, 12806.4024015745),
            (15, 1.0, 25, 10816.8263086241, 28949.5073266515),
            (20, -1.0, -25, 96840.2020974067, 65989.7968521448),
            (20, -1.0, 0, 84594.4305315844, 78235.5684179671),
            (20, -1.0, 25, 72348.6589657620, 90481.3399837894),
            (20, -0.8, -25, 91918.2366074777, 61067.8313622158),
            (20, -0.8, 0, 79267.5035311084, 72908.6414174911),
            (20, -0.8, 25, 67735.2100778724, 85867.8910958998),
            (20, 0.0, -25, 73895.0806348363, 43044.6753895744),
            (20, 0.0, 0, 61035.6300731921, 54676.7679595748),
            (20, 0.0, 25, 49888.5620485129, 68021.2430665403),
            (20, 0.85, -25, 43849.4247442076, 12999.0194989457),
            (20, 0.85, 0, 30237.7032102238, 23878.8410966065),
            (20, 0.85, 25, 20275.2803048672, 38407.9613228946),
            (20, 1.0, -25, 34262.5313836346, 3412.1261383726),
            (20, 1.0, 0, 19740.7359754487, 13381.8738618314),
            (20, 1.0, 25, 11052.7578755209, 29185.4388935482),
        ] {
            let pricer = CmsSpreadOptionPricer {
                quadrature_order: order,
            };
            inst.correlation = correlation;
            inst.strike = rust_decimal::Decimal::new(strike, 4);
            inst.option_type = OptionType::Call;
            let call = pricer.price_dyn(&inst, &market, as_of).expect("call");
            inst.option_type = OptionType::Put;
            let put = pricer.price_dyn(&inst, &market, as_of).expect("put");
            let mean = call.get_measures()[&MetricId::custom("cms_spread_forward")];
            assert!((mean - 0.000_649_087_531_912_312_4).abs() < 1e-14);
            assert!(
                (call.value.amount() - call_usd).abs() < 5e-7,
                "order {order}, correlation {correlation}, strike {strike}, call {}",
                call.value.amount()
            );
            assert!(
                (put.value.amount() - put_usd).abs() < 5e-7,
                "order {order}, correlation {correlation}, strike {strike}, put {}",
                put.value.amount()
            );
        }
    }

    #[test]
    fn conditional_payoff_handles_nonpositive_threshold_and_zero_variance() {
        for (threshold, call_target, put_target) in [
            (-0.02, 0.0, 0.06),
            (0.0, 0.0, 0.04),
            (0.02, 0.0, 0.02),
            (0.06, 0.019_999_999_999_999_997, 0.0),
        ] {
            let mean = 0.04;
            let call = conditional_spread_payoff(mean, threshold, 0.0, OptionType::Call)
                .expect("conditional price");
            let put = conditional_spread_payoff(mean, threshold, 0.0, OptionType::Put)
                .expect("conditional price");
            assert_eq!(call, call_target);
            assert_eq!(put, put_target);
            if threshold <= 0.0 {
                assert_eq!(
                    conditional_spread_payoff(mean, threshold, 0.8, OptionType::Call)
                        .expect("conditional price"),
                    0.0
                );
                assert_eq!(
                    conditional_spread_payoff(mean, threshold, 0.8, OptionType::Put)
                        .expect("conditional price"),
                    put_target
                );
            }
        }
    }

    #[test]
    fn identical_perfectly_correlated_legs_have_no_spread_option_value() {
        let leg = CmsSpreadLeg {
            forward_rate: 0.04,
            adjusted_forward_rate: 0.041,
            convexity_adjustment: 0.001,
            atm_volatility: 0.30,
            time_to_expiry: 2.0,
        };
        let mut inst = CmsSpreadOption::example().expect("example");
        inst.correlation = 1.0;
        inst.strike = rust_decimal::Decimal::ZERO;
        for option_type in [OptionType::Call, OptionType::Put] {
            inst.option_type = option_type;
            let expected = CmsSpreadOptionPricer::new()
                .expected_payoff(&inst, &leg, &leg)
                .expect("identical legs");
            assert!(expected < 1.0e-15, "expected zero, got {expected}");
        }
    }

    #[test]
    fn conditional_quadrature_matches_independent_cms_fixture_integral() {
        // Independent 1000-node Gauss-Legendre integral over [-10, 10], with
        // the conditional lognormal expectation evaluated using math.erfc.
        // Reproducible in audit evidence/implementation-cms-oracle.py.
        let reference = 0.001_625_713_844_676_493_9;
        let long_leg = CmsSpreadLeg {
            forward_rate: 0.04,
            adjusted_forward_rate: 0.041_670_924_675_754_06,
            convexity_adjustment: 0.0,
            atm_volatility: 0.20,
            time_to_expiry: 3.252_054_794_520_548,
        };
        let short_leg = CmsSpreadLeg {
            adjusted_forward_rate: 0.040_912_523_730_776_02,
            ..long_leg
        };
        let mut inst = CmsSpreadOption::example().expect("example");
        inst.correlation = 0.85;
        inst.strike = rust_decimal::Decimal::new(5, 3);
        let mut estimates = Vec::new();
        for order in [10, 15, 20] {
            let pricer = CmsSpreadOptionPricer {
                quadrature_order: order,
            };
            let estimate = pricer
                .expected_payoff(&inst, &long_leg, &short_leg)
                .expect("conditional expectation");
            assert!(
                (estimate - reference).abs() < 1.0e-9,
                "order {order}: {estimate} versus {reference}"
            );
            estimates.push(estimate);
        }
        assert!((estimates[2] - estimates[1]).abs() < 1.0e-9);
    }

    #[test]
    fn flat_lognormal_quantiles_are_monotone_and_integrate_to_the_declared_mean() {
        let leg = CmsSpreadLeg {
            forward_rate: 0.04,
            adjusted_forward_rate: 0.041,
            convexity_adjustment: 0.001,
            atm_volatility: 0.30,
            time_to_expiry: 2.0,
        };
        let quadrature = GaussHermiteQuadrature::new(20).expect("quadrature");
        assert!((quadrature.integrate(|_| Ok(1.0)).unwrap() - 1.0).abs() < 1.0e-14);
        let mean = quadrature
            .integrate(|z| Ok(quantile_from_gaussian(&leg, z)))
            .unwrap();
        assert!((mean - leg.adjusted_forward_rate).abs() < 1.0e-12);
        let mut previous = 0.0;
        for z in [-8.0, -4.0, -1.0, 0.0, 1.0, 4.0, 8.0] {
            let rate = quantile_from_gaussian(&leg, z);
            assert!(rate > previous);
            previous = rate;
        }
    }

    #[test]
    fn nonflat_smiles_are_rejected_by_public_pricing() {
        let as_of = date(2025, 1, 2);
        let mut inst = CmsSpreadOption::example().expect("example");
        inst.expiry = date(2026, 1, 2);
        inst.payment_date = date(2026, 1, 12);
        let smile = VolSurface::builder("USD-SWAPTION-VOL-10Y")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.5, 2.0])
            .secondary_values(&[0.01, 0.04, 0.10])
            .row(&[0.20, 0.30, 0.20])
            .row(&[0.20, 0.30, 0.20])
            .build()
            .expect("smile");
        let market = future_market(as_of).insert_surface(smile);
        let error = CmsSpreadOptionPricer::new()
            .price_dyn(&inst, &market, as_of)
            .expect_err("unsupported smile must fail");
        assert!(error.to_string().contains("flat-strike Black"), "{error}");
    }

    #[test]
    fn sabr_cube_smiles_are_rejected_instead_of_using_a_flat_vol_cdf() {
        use finstack_quant_core::market_data::surfaces::{SabrParameterData, VolCube};
        let params = SabrParameterData::new(0.05, 0.5, 0.4, -0.2, None).expect("SABR");
        let cube = VolCube::from_grid("SABR", &[0.5, 2.0], &[2.0, 10.0], &[params; 4], &[0.04; 4])
            .expect("cube");
        let error =
            validate_flat_marginal(&VolSource::Cube(std::sync::Arc::new(cube)), 1.0, 10.0, 0.25)
                .expect_err("unsupported cube must fail");
        assert!(error.to_string().contains("flat-strike Black"));
    }

    #[test]
    fn tenor_surface_can_have_distinct_volatilities_for_distinct_cms_tenors() {
        let surface = VolSurface::builder("ATM")
            .secondary_axis(VolSurfaceAxis::Tenor)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.5, 2.0])
            .secondary_values(&[2.0, 10.0])
            .row(&[0.2, 0.3])
            .row(&[0.2, 0.3])
            .build()
            .expect("ATM surface");
        let source = VolSource::Surface(std::sync::Arc::new(surface));
        validate_flat_marginal(&source, 1.0, 2.0, 0.2).expect("short tenor");
        validate_flat_marginal(&source, 1.0, 10.0, 0.3).expect("long tenor");
    }

    #[test]
    fn shifted_quotes_cannot_feed_unshifted_cms_marginals() {
        let surface = VolSurface::builder("SHIFTED")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::ShiftedBlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[1.0])
            .secondary_values(&[0.03])
            .displacements(&[0.02])
            .row(&[0.20])
            .build()
            .expect("surface");
        let source = VolSource::Surface(std::sync::Arc::new(surface));
        assert!(
            clean_volatility(&source, 1.0, 5.0, 0.03)
                .expect_err("unshifted marginal rejects displaced quote")
                .to_string()
                .contains("unshifted Black")
        );
    }
}
