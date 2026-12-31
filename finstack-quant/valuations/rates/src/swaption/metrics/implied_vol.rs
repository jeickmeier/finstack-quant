//! Implied volatility metric for swaptions.
//!
//! Solves for the configured quoted volatility that reproduces the observed
//! option premium in `instrument_pricing_overrides.market_quotes.quoted_premium`
//! using the `/math` solvers. Uses a robust
//! non-negative volatility bracket. If inversion is not possible (solver
//! failure or non-converged residual) an error is returned rather than a
//! fabricated bound value, so risk systems never receive a fake vol.

use crate::VolatilityModel;
use crate::swaption::Swaption;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Implied volatility in the configured normal or displaced Black quote units.
pub(crate) struct ImpliedVolCalculator;

impl MetricCalculator for ImpliedVolCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let option: &Swaption = context.instrument_as()?;
        if context.as_of >= option.expiry {
            return Err(Error::Validation(format!(
                "swaption implied vol is undefined at or after expiry ({} >= {})",
                context.as_of, option.expiry
            )));
        }
        let target = option
            .instrument_pricing_overrides
            .market_quotes
            .required_quoted_premium()?;
        let notional = option.notional.amount();
        if !target.is_finite() || target < 0.0 || notional <= 0.0 {
            return Err(Error::Validation(
                "swaption implied vol requires finite non-negative PV and positive notional"
                    .to_owned(),
            ));
        }
        let price = |sigma: f64| match option.vol_model {
            VolatilityModel::Normal => {
                option.price_normal(context.curves.as_ref(), sigma, context.as_of)
            }
            VolatilityModel::Black | VolatilityModel::ShiftedBlack => {
                option.price_black(context.curves.as_ref(), sigma, context.as_of)
            }
        };
        // Check model/domain errors before entering the scalar solver.
        price(0.0)?;
        let objective = |sigma: f64| price(sigma).map(|pv| (pv.amount() - target) / notional);
        let upper = match option.vol_model {
            VolatilityModel::Normal => 1.0,
            VolatilityModel::Black | VolatilityModel::ShiftedBlack => 5.0,
        };
        let sigma = BrentSolver::new(1e-12, 100)?.solve_in_bracket(objective, 0.0, upper)?;
        let residual = price(sigma)?.amount() - target;
        let tolerance = 1e-8 * target.abs().max(1.0);
        if residual.abs() > tolerance {
            return Err(Error::Validation(format!(
                "swaption implied vol price residual {residual} exceeds {tolerance}"
            )));
        }
        Ok(sigma)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VolatilityModel;
    use crate::swaption::CashSettlementMethod;
    use crate::{FixedLegSpec, FloatLegSpec};
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::SettlementType;
    use std::sync::Arc;
    use time::macros::date;

    fn flat_market(as_of: Date, rate: f64, vol: f64) -> MarketContext {
        let disc = DiscountCurve::builder("USD_OIS")
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .knots([
                (0.0, 1.0),
                (
                    1.0,
                    finstack_quant_core::math::Compounding::Continuous
                        .df_from_rate(rate, 1.0)
                        .expect("continuous zero rate"),
                ),
                (
                    5.0,
                    finstack_quant_core::math::Compounding::Continuous
                        .df_from_rate(rate, 5.0)
                        .expect("continuous zero rate"),
                ),
                (
                    10.0,
                    finstack_quant_core::math::Compounding::Continuous
                        .df_from_rate(rate, 10.0)
                        .expect("continuous zero rate"),
                ),
            ])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let fwd = ForwardCurve::flat("USD_LIBOR_3M", as_of, rate, DayCount::Act360)
            .expect("forward curve");
        let surface = VolSurface::builder("USD_SWAPTION_VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 1.0, 5.0, 10.0])
            .secondary_values(&[0.02, 0.03, 0.05, 0.07])
            .row(&[vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol])
            .row(&[vol, vol, vol, vol])
            .build()
            .expect("vol surface");
        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
            .insert(fwd)
            .expect("insert market curve")
            .insert_surface(surface)
    }

    /// 1Y-into-5Y payer swaption on USD_OIS / USD_LIBOR_3M with the standard
    /// semi-annual 30/360 versus quarterly ACT/360 vanilla legs.
    fn payer_swaption(strike: f64) -> Swaption {
        let start = date!(2025 - 01 - 01);
        let end = date!(2030 - 01 - 01);
        let fixed = FixedLegSpec {
            discount_curve_id: CurveId::new("USD_OIS"),
            rate: rust_decimal::Decimal::try_from(strike).expect("strike"),
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            start,
            end,

            payment_lag_days: 0,
            end_of_month: false,
        };
        let float = FloatLegSpec {
            discount_curve_id: CurveId::new("USD_OIS"),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: CurveId::new("USD_LIBOR_3M"),
            spread_bp: rust_decimal::Decimal::ZERO,
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            start,
            end,
            compounding: FloatingLegCompounding::Simple,
            payment_lag_days: 0,
            end_of_month: false,
        };
        Swaption::builder()
            .id(InstrumentId::new("SWAPTION_IV_TEST"))
            .option_type(OptionType::Call)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .expiry(start)
            .settlement(SettlementType::Physical)
            .cash_settlement_method(CashSettlementMethod::CollateralizedCashPrice)
            .vol_model(VolatilityModel::Black)
            .vol_surface_id(CurveId::new("USD_SWAPTION_VOL"))
            .underlying_fixed_leg(fixed)
            .underlying_float_leg(float)
            .build()
            .expect("valid swaption")
    }

    fn context_with_target(target_pv: f64, strike: f64) -> MetricContext {
        let as_of = date!(2024 - 01 - 01);
        let market = flat_market(as_of, 0.05, 0.20);
        let mut swaption = payer_swaption(strike);
        swaption.instrument_pricing_overrides = swaption
            .instrument_pricing_overrides
            .with_quoted_premium(target_pv);
        // The calculator inverts quoted_premium; the context base value is unused.
        MetricContext::new(
            Arc::new(swaption),
            Arc::new(market),
            as_of,
            Money::new(target_pv, Currency::USD).expect("valid money fixture"),
            MetricContext::default_config(),
        )
    }

    /// A target PV below the discounted intrinsic value has no Black-vol root;
    /// the calculator must return an error rather than a fabricated bound
    /// endpoint (the previous behavior returned 1e-6 or 3.0 silently).
    #[test]
    fn target_below_intrinsic_returns_error() {
        // Deep ITM payer (forward ~5%, strike 1%): intrinsic PV is large; a
        // 1-dollar target is unreachable for any non-negative vol.
        let mut ctx = context_with_target(1.0, 0.01);
        let result = ImpliedVolCalculator.calculate(&mut ctx);
        assert!(
            result.is_err(),
            "expected solver-failure error, got {result:?}"
        );
    }

    /// Round-trip sanity: a genuine Black PV must still invert cleanly.
    #[test]
    fn round_trip_recovers_vol() {
        let as_of = date!(2024 - 01 - 01);
        let market = flat_market(as_of, 0.05, 0.20);
        let mut swaption = payer_swaption(0.05);
        let target = swaption
            .price_black(&market, 0.25, as_of)
            .expect("black price");
        swaption.instrument_pricing_overrides = swaption
            .instrument_pricing_overrides
            .with_quoted_premium(target.amount());
        let mut ctx = MetricContext::new(
            Arc::new(swaption),
            Arc::new(market),
            as_of,
            target,
            MetricContext::default_config(),
        );
        let sigma = ImpliedVolCalculator
            .calculate(&mut ctx)
            .expect("implied vol");
        assert!((sigma - 0.25).abs() < 1e-6, "expected ~0.25, got {sigma}");
    }
}
