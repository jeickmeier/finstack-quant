//! Cliquet option metrics module.
//!
//! Provides full greek coverage for cliquet options using finite difference methods.
//! Delta, Gamma and Vanna run against the spot-pinned instrument (see
//! [`crate::spot_pinned`]).

use crate::cliquet_option::CliquetOption;
use crate::spot_pinned::{SpotPinnable, SpotPinnedFd};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::PriceId;
use finstack_quant_valuations_core::metrics::MetricRegistry;

impl SpotPinnable for CliquetOption {
    fn unpinned_spot(&self) -> Option<(&PriceId, Currency)> {
        self.initial_level
            .is_none()
            .then(|| (&self.spot_id, self.notional.currency()))
    }

    /// A reset on `as_of` observes today's spot as that reset's fixing (kept
    /// if one is already recorded); otherwise the spot becomes the initial level.
    fn pinned_at(&self, spot: f64, as_of: Date) -> Self {
        let mut pinned = self.clone();
        if pinned.reset_dates.contains(&as_of) {
            if crate::past_fixings::fixing_on(&pinned.past_fixings, as_of).is_none() {
                pinned.past_fixings.push((as_of, spot));
            }
        } else {
            pinned.initial_level = Some(spot);
        }
        pinned
    }
}

/// Register cliquet option metrics with the registry.
pub(crate) fn register_cliquet_option_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::{
        GenericFdDelta, GenericFdGamma, GenericFdVanna, GenericFdVolga,
    };
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::CliquetOption,
        metrics: [
            (Vega, finstack_quant_valuations_core::metrics::sensitivities::fd_greeks::GenericFdVega, PositionOnly),
            (Rho, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_discount_only()), NativeMoney),
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined()), NativeMoney),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate()), NativeMoney),
            (Delta, SpotPinnedFd::<CliquetOption, _>::new(GenericFdDelta), PositionOnly),
            (Gamma, SpotPinnedFd::<CliquetOption, _>::new(GenericFdGamma), PositionOnly),
            (Vanna, SpotPinnedFd::<CliquetOption, _>::new(GenericFdVanna), PositionOnly),
            (Volga, GenericFdVolga, PositionOnly),
        ]
    }
    Ok(())
}

#[cfg(test)]
mod rho_tests {
    use crate::cliquet_option::CliquetOption;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::VolSurface;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides;
    use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
    use std::sync::Arc;
    use time::Month;

    fn date(y: i32, m: Month, d: u8) -> Date {
        Date::from_calendar_date(y, m, d).expect("valid date")
    }

    fn market(as_of: Date) -> MarketContext {
        // Log-linear discount factors keep the zero rate flat between knots, so
        // a parallel continuously compounded shock multiplies every DF by
        // exp(-δr·t) exactly, not only at the knots.
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (5.0, (-0.04_f64 * 5.0).exp())])
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let surface = VolSurface::builder("SPX-VOL")
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 100.0, 120.0, 140.0])
            .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
            .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .row(&[0.20, 0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20, 0.20])
            .row(&[0.20, 0.20, 0.20, 0.20])
            .build()
            .expect("surface");
        MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(surface)
            .insert_price(
                "SPX-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "SPX-DIV",
                MarketScalar::unitless(0.01).expect("valid scalar"),
            )
    }

    /// A cliquet whose resets are all observed but that settles later.
    fn fully_observed_option() -> CliquetOption {
        let mut option = CliquetOption::builder()
            .id(InstrumentId::new("CLIQ-RHO"))
            .underlying_ticker("SPX".to_string())
            .reset_dates(vec![
                date(2024, Month::June, 30),
                date(2024, Month::December, 31),
            ])
            .expiry(date(2025, Month::December, 31))
            .local_cap(0.05)
            .local_floor(0.0)
            .global_cap(0.20)
            .global_floor(0.0)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .path_model(crate::EquityPathModel::AtmTermGbm)
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .attributes(Attributes::new())
            .build()
            .expect("cliquet option");
        option.initial_level = Some(100.0);
        option.past_fixings = vec![
            (date(2024, Month::June, 30), 103.0),
            (date(2024, Month::December, 31), 105.06),
        ];
        option
    }

    fn rho(option: &CliquetOption, market: &MarketContext, as_of: Date) -> (f64, f64) {
        let pv = option.value(market, as_of).expect("pv");
        let mut ctx = MetricContext::new(
            Arc::new(option.clone()),
            Arc::new(market.clone()),
            as_of,
            pv,
            MetricContext::default_config(),
        );
        ctx.set_metric_pricing_overrides(Some(option.metric_pricing_overrides.clone()));
        let res = crate::EQUITY
            .metrics()
            .compute(&[MetricId::Rho], &mut ctx)
            .expect("rho");
        (pv.amount(), res[&MetricId::Rho])
    }

    /// A fully observed cliquet is a fixed cashflow at `expiry`, so its rho is
    /// the central-difference discount sensitivity
    /// `PV·(exp(−δr·τ) − exp(+δr·τ)) / (2·δr_bp)` per bp of δr, with τ the
    /// curve time from `as_of` to `expiry`. Tolerance `1e-9·|PV|` covers only
    /// f64 rounding of the repricing (the log-linear curve makes the shock exact).
    #[test]
    fn fully_observed_cliquet_rho_is_discount_sensitivity() {
        let as_of = date(2025, Month::January, 10);
        let mkt = market(as_of);
        let tau = DayCount::Act365F
            .year_fraction(
                as_of,
                date(2025, Month::December, 31),
                DayCountContext::default(),
            )
            .expect("tau");

        for bump_bp in [None, Some(10.0)] {
            let mut option = fully_observed_option();
            if let Some(bp) = bump_bp {
                option.metric_pricing_overrides =
                    MetricPricingOverrides::default().with_rate_bump_bp(bp);
            }
            let (pv, rho) = rho(&option, &mkt, as_of);
            let bp = bump_bp.unwrap_or(1.0);
            let expected = pv * ((-bp * 1e-4 * tau).exp() - (bp * 1e-4 * tau).exp()) / (2.0 * bp);
            assert!(pv > 0.0, "locked-in payoff must be positive: {pv}");
            assert!(
                (rho - expected).abs() <= 1e-9 * pv.abs(),
                "rho at {bp}bp: expected {expected}, got {rho}"
            );
        }
    }

    #[test]
    fn expired_cliquet_rho_is_zero() {
        let mkt = market(date(2025, Month::January, 10));
        let option = fully_observed_option();
        let (_, expired_rho) = rho(&option, &mkt, option.expiry);
        assert_eq!(expired_rho, 0.0);
    }
}
