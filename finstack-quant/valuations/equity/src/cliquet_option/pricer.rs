//! Cliquet option Monte Carlo pricer.

use crate::cliquet_option::types::{CliquetOption, CliquetPayoffType};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::payoff::cliquet::CliquetCallParams;
use finstack_quant_models::monte_carlo::payoff::cliquet::CliquetCallPayoff;
use finstack_quant_models::monte_carlo::pricer::path_dependent::PathDependentPricerConfig;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Cliquet option Monte Carlo pricer.
pub struct CliquetOptionMcPricer {
    config: PathDependentPricerConfig,
}

impl CliquetOptionMcPricer {
    /// Create a cliquet MC pricer with antithetic variance reduction.
    pub fn new() -> Self {
        Self {
            config: PathDependentPricerConfig::default().with_antithetic(true),
        }
    }

    /// Price a cliquet option using Monte Carlo.
    fn price_internal(
        &self,
        inst: &CliquetOption,
        curves: &MarketContext,
        as_of: Date,
    ) -> Result<(
        finstack_quant_core::money::Money,
        Option<finstack_quant_models::monte_carlo::results::MoneyEstimate>,
    )> {
        inst.validate()?;
        if as_of > inst.expiry {
            return Ok((Money::from((0_i64, inst.notional.currency())), None));
        }
        let initial_spot =
            finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                curves.get_price(&inst.spot_id)?,
                inst.notional.currency(),
            )?;

        let disc_curve = curves.get_discount(inst.discount_curve_id.as_str())?;

        // Deterministic evaluation of past reset periods (seasoned trade).
        //
        // Reset dates on or before as_of are fully observed: their period
        // returns are locked in and must come from recorded fixings, never
        // from simulated spot (the old `t > 0` filter silently repriced a
        // mid-life cliquet as a shorter new contract).
        let n_past = inst.reset_dates.iter().take_while(|&&d| d <= as_of).count();
        let has_strictly_past = inst.reset_dates.iter().take(n_past).any(|&d| d < as_of);
        if has_strictly_past && inst.initial_level.is_none() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CliquetOption '{}' has reset dates before as_of {} but no initial_level; \
                 the strike-set level is required to compute locked-in period returns",
                inst.id, as_of
            )));
        }

        // Walk the observed anchor chain: strike-set level, then each past
        // reset fixing. A reset date equal to as_of may fall back to the
        // current spot (today's level is observable). When no initial_level
        // is given (fresh trade), a reset at as_of is a strike-set event,
        // not a period observation (W-36).
        let mut anchor: Option<f64> = inst.initial_level;
        let mut locked_sum = 0.0;
        let mut locked_growth = 1.0;
        for &d in &inst.reset_dates[..n_past] {
            let level = match crate::past_fixings::fixing_on(&inst.past_fixings, d) {
                Some(v) => v,
                None if d == as_of => initial_spot,
                None => {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "CliquetOption '{}': reset date {} is before as_of {} but has no \
                         entry in past_fixings; provide the observed fixing to price this \
                         seasoned trade",
                        inst.id, d, as_of
                    )));
                }
            };
            if let Some(prev) = anchor {
                let period_return = (level / prev - 1.0)
                    .max(inst.local_floor)
                    .min(inst.local_cap);
                locked_sum += period_return;
                locked_growth *= 1.0 + period_return;
            }
            anchor = Some(level);
        }
        // Anchor for the first simulated period: last observed reset level,
        // else the strike-set level, else (fresh trade) the current spot.
        let sim_anchor = anchor.or(inst.initial_level).unwrap_or(initial_spot);

        let future_resets = &inst.reset_dates[n_past..];

        // All periods observed: the payoff is fully determined; discount the
        // known cashflow from the contract expiry.
        if future_resets.is_empty() {
            let total_return = match inst.payoff_type {
                CliquetPayoffType::Additive => locked_sum,
                CliquetPayoffType::Multiplicative => locked_growth - 1.0,
            };
            let clamped = total_return
                .max(inst.global_floor)
                .min(inst.global_cap)
                .max(0.0);
            let df = if as_of == inst.expiry {
                1.0
            } else {
                disc_curve.df_between_dates(as_of, inst.expiry)?
            };
            return Ok((
                Money::from_model_value(
                    clamped * inst.notional.amount() * df,
                    inst.notional.currency(),
                )?,
                None,
            ));
        }

        let div_yield = finstack_quant_valuations_core::instruments::pricing::market_inputs::resolve_optional_dividend_yield(
            curves,
            inst.div_yield_id.as_ref(),
        )?;

        // Bootstrap, simulation and payoff use the same ordered reset knots.
        // A future date mapped onto zero or an earlier knot fails admission.
        let check_points = future_resets
            .iter()
            .map(|&date| {
                let t = inst
                    .day_count
                    .year_fraction(as_of, date, DayCountContext::default())?;
                Ok((t, date))
            })
            .collect::<Result<Vec<_>>>()?;
        let reset_times: Vec<_> = check_points.iter().map(|&(t, _)| t).collect();

        let process = crate::piecewise_gbm::bootstrap_forward_gbm(
            disc_curve.as_ref(),
            crate::piecewise_gbm::GbmVolSource {
                curves,
                market_quotes: &inst.instrument_pricing_overrides.market_quotes,
                vol_surface_id: inst.vol_surface_id.as_str(),
            },
            as_of,
            initial_spot,
            div_yield,
            &check_points,
            &format!("CliquetOption {}", inst.id),
        )?;

        let merged_cfg =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::merged_path_config(
                &self.config,
                &inst.instrument_pricing_overrides,
                &inst.id,
            )?;

        // PiecewiseExactGbm is exact across each constant-parameter checkpoint
        // interval and CliquetCallPayoff observes only at reset_times, so
        // stepping directly across `[0, check_points...]` reproduces the exact
        // joint reset distribution without unobserved daily sub-steps.
        let grid_times = std::iter::once(0.0)
            .chain(reset_times.iter().copied())
            .collect();
        let time_grid = finstack_quant_core::math::time_grid::TimeGrid::from_times(grid_times)?;
        let dates =
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::observation_dates(
                &time_grid,
                as_of,
                future_resets[future_resets.len() - 1],
                check_points,
            );

        // Build payoff (consumes reset_times via move). The first simulated
        // period anchors to the last observed level (`sim_anchor`), and the
        // locked-in past returns seed the global cap/floor aggregation.
        let payoff = CliquetCallPayoff::new(CliquetCallParams {
            reset_dates: reset_times,
            local_cap: inst.local_cap,
            local_floor: inst.local_floor,
            global_cap: inst.global_cap,
            global_floor: inst.global_floor,
            notional: inst.notional.amount(),
            initial_spot: sim_anchor,
            payoff_type: inst.payoff_type,
        })?
        .with_prior_locked_returns(locked_sum, locked_growth)
        .with_observation_dates(dates);

        // The payoff is FIXED on the last reset date but PAID at the contract
        // expiry (settlement), so the terminal cashflow is discounted from
        // `expiry` — matching the fully-observed branch above. Validation
        // guarantees `last_reset <= expiry`, so this never shortens the
        // discount window.
        let discount_factor = disc_curve.df_between_dates(as_of, inst.expiry)?;

        let result = crate::piecewise_gbm::PiecewiseGbmMc {
            config: &merged_cfg,
            overrides: &inst.instrument_pricing_overrides,
            time_grid,
            process: &process,
            initial_spot,
            currency: inst.notional.currency(),
            settlement_date: inst.expiry,
            discount_factor,
        }
        .price(&payoff)?;

        let mean = result.mean;
        Ok((mean, Some(result)))
    }
}

impl Default for CliquetOptionMcPricer {
    fn default() -> Self {
        Self::new()
    }
}

impl Pricer for CliquetOptionMcPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::CliquetOption, ModelKey::MonteCarloGBM)
    }

    #[tracing::instrument(
        name = "cliquet_option.mc.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn finstack_quant_valuations_core::instruments::Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let cliquet = expect_inst::<CliquetOption>(instrument, InstrumentType::CliquetOption)?;

        let (pv, estimate) = self.price_internal(cliquet, market, as_of).map_err(|e| {
            PricingError::model_failure_with_context(
                e.to_string(),
                PricingErrorContext::from_instrument(cliquet).model(ModelKey::MonteCarloGBM),
            )
        })?;

        let mut result = ValuationResult::stamped(cliquet.id(), as_of, pv);
        if let Some(estimate) = estimate {
            finstack_quant_valuations_core::instruments::pricing::monte_carlo::attach_mc_diagnostics(&mut result, &estimate);
        }
        Ok(result)
    }
}

/// Present value using Monte Carlo.
pub(crate) fn compute_pv(
    inst: &CliquetOption,
    curves: &MarketContext,
    as_of: Date,
) -> Result<Money> {
    let pricer = CliquetOptionMcPricer::new();
    Ok(pricer.price_internal(inst, curves, as_of)?.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cliquet_option::types::{CliquetOption, CliquetPayoffType};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::VolSurface;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_core::types::Attributes;
    use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};
    use time::Month;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
            .expect("valid date")
    }

    fn market(as_of: Date) -> MarketContext {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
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

    fn live_option() -> CliquetOption {
        CliquetOption::builder()
            .id(InstrumentId::new("CLIQ-TEST"))
            .underlying_ticker("SPX".to_string())
            .reset_dates(vec![date(2024, 6, 30), date(2024, 12, 31)])
            .expiry(date(2024, 12, 31))
            .local_cap(0.05)
            .local_floor(0.0)
            .global_cap(0.20)
            .global_floor(0.0)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .attributes(Attributes::new())
            .build()
            .expect("cliquet option")
    }

    #[test]
    fn capture_cliquet_dates_separate_reset_grid_from_deferred_payment() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        let as_of = date(2024, 1, 1);
        let market = market(as_of);
        let mut option = live_option();
        option.reset_dates = vec![
            date(2024, 3, 31),
            date(2024, 6, 30),
            date(2024, 9, 30),
            date(2024, 12, 31),
        ];
        option.expiry = date(2025, 2, 1);
        option.instrument_pricing_overrides.model_config.mc_paths = Some(16);
        let price = || compute_pv(&option, &market, as_of);
        let ordinary = price().unwrap();
        let request = CaptureRequest {
            paths: Some(PathRequest::sample(3, 17)),
            tree: None,
        };
        let (observed, capture) = with_capture(Some(&request), price).unwrap();
        assert_eq!(ordinary, observed);
        let data = capture.unwrap().paths.unwrap();
        assert_eq!(data.as_of, Some(as_of));
        let expected = std::iter::once(Some(as_of))
            .chain(option.reset_dates.iter().copied().map(Some))
            .collect::<Vec<_>>();
        for path in &data.paths {
            assert_eq!(path.dates, expected);
            assert_eq!(path.times.len(), 5);
            assert_eq!(path.cashflows[0].payment_date, Some(option.expiry));
            assert_eq!(
                path.cashflows[0].discount_factor,
                Some(data.parameters["settlement_discount_factor"])
            );
        }
    }

    /// A negative `global_floor` is a silently-inert knob on this instrument:
    /// the engine prices the LONG OPTION LEG, whose payoff is floored at zero,
    /// so a capital-at-risk floor like −20% can never bind. Accepting it would
    /// let a user believe they modelled a 20%-max-loss note while the engine
    /// silently prices full downside protection. Validation must fail closed.
    #[test]
    fn negative_global_floor_is_rejected_as_inert_config() {
        let mut option = live_option();
        option.global_floor = -0.20;

        let err = option
            .validate()
            .expect_err("negative global_floor must be rejected, not silently ignored");
        assert!(
            err.to_string().contains("global_floor"),
            "error must name the field: {err}"
        );
    }

    #[test]
    fn live_zero_cap_preserves_absolute_uncertainty_on_json_round_trip() {
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = date(2024, 1, 1);
        let mut option = live_option();
        option.global_cap = 0.0;
        option.instrument_pricing_overrides.model_config.mc_paths = Some(32);
        let result = CliquetOptionMcPricer::new()
            .price_dyn(&option, &market(as_of), as_of)
            .expect("live cliquet with zero cap and floor");
        let wire = serde_json::to_string(&result).expect("serialize zero price");
        let restored: ValuationResult =
            serde_json::from_str(&wire).expect("restore numeric diagnostics");
        assert_eq!(restored.value.amount(), 0.0);
        for id in ["mc_stderr", "mc_ci_95_low", "mc_ci_95_high"] {
            assert_eq!(restored.measures.get(&MetricId::custom(id)), Some(&0.0));
        }
        assert!(
            !restored
                .measures
                .contains_key(&MetricId::custom("mc_relative_stderr"))
        );
    }

    #[test]
    fn expired_cliquet_returns_zero_for_price_and_unitless_spot() {
        let as_of = date(2025, 1, 1);
        let option = CliquetOption::example().expect("example");

        let unitless_market = market(as_of);
        let price_market = unitless_market.clone().insert_price(
            "SPX-SPOT",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        );

        let pv_unitless = compute_pv(&option, &unitless_market, as_of).expect("unitless pv");
        let pv_price = compute_pv(&option, &price_market, as_of).expect("price pv");

        assert_eq!(pv_unitless.amount(), 0.0);
        assert_eq!(pv_price.amount(), 0.0);
    }

    #[test]
    fn cliquet_rejects_missing_dividend_yield_when_id_is_configured() {
        let as_of = date(2024, 1, 1);
        let option = live_option();
        let err = compute_pv(&option, &market(as_of), as_of).expect("base case should succeed");
        assert!(err.amount().is_finite());

        let missing_div_market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94)])
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve")
            .insert_surface(
                VolSurface::builder("SPX-VOL")
                    .expiries(&[0.25, 0.5, 1.0, 2.0])
                    .secondary_values(&[80.0, 100.0, 120.0, 140.0])
                    .secondary_axis(
                        finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
                    )
                    .quote_type(
                        finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
                    )
                    .interpolation_mode(
                        finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
                    )
                    .row(&[0.20, 0.20, 0.20, 0.20])
                    .row(&[0.20, 0.20, 0.20, 0.20])
                    .row(&[0.20, 0.20, 0.20, 0.20])
                    .row(&[0.20, 0.20, 0.20, 0.20])
                    .build()
                    .expect("surface"),
            )
            .insert_price(
                "SPX-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            );

        let err =
            compute_pv(&option, &missing_div_market, as_of).expect_err("missing div should error");
        assert!(err.to_string().contains("Failed to fetch dividend yield"));
    }

    #[test]
    fn cliquet_rejects_price_scalar_dividend_yield_and_keeps_multiplicative_seeded() {
        let as_of = date(2024, 1, 1);
        let mut option = live_option();
        option.payoff_type = CliquetPayoffType::Multiplicative;

        let bad_market = market(as_of).insert_price(
            "SPX-DIV",
            MarketScalar::price(Money::from((1_i64, Currency::USD))),
        );
        let err = compute_pv(&option, &bad_market, as_of).expect_err("price div should error");
        assert!(err.to_string().contains("unitless scalar"));

        let good_market = market(as_of);
        let pv1 = compute_pv(&option, &good_market, as_of).expect("pv1");
        let pv2 = compute_pv(&option, &good_market, as_of).expect("pv2");
        assert_eq!(pv1.amount(), pv2.amount());
    }

    /// Calendar-arbitrageable total variance must fail pricing rather than
    /// being floored into an internally inconsistent path process.
    #[test]
    fn cliquet_rejects_non_monotone_total_variance_surface() {
        let as_of = date(2024, 1, 1);

        // Steeply *inverted* vol term structure: short-dated vol far exceeds
        // long-dated vol, so total variance σ²·t is NON-monotone in maturity.
        //   t = 0.5: σ = 0.60 => total var = 0.36 * 0.5 = 0.18
        //   t = 1.0: σ = 0.20 => total var = 0.04 * 1.0 = 0.04  (< 0.18!)
        let tv_short = 0.60_f64 * 0.60 * 0.5;
        let tv_long = 0.20_f64 * 0.20 * 1.0;
        assert!(
            tv_long < tv_short,
            "test surface must be non-monotone in total variance: \
             short={tv_short} long={tv_long}"
        );

        let inverted_surface = VolSurface::builder("SPX-VOL")
            .expiries(&[0.25, 0.5, 1.0, 2.0])
            .secondary_values(&[80.0, 100.0, 120.0, 140.0])
            .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
            .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            .row(&[0.80, 0.80, 0.80, 0.80])
            .row(&[0.60, 0.60, 0.60, 0.60])
            .row(&[0.20, 0.20, 0.20, 0.20])
            .row(&[0.15, 0.15, 0.15, 0.15])
            .build()
            .expect("inverted surface");
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve")
            .insert_surface(inverted_surface)
            .insert_price(
                "SPX-SPOT",
                MarketScalar::unitless(100.0).expect("valid scalar"),
            )
            .insert_price(
                "SPX-DIV",
                MarketScalar::unitless(0.01).expect("valid scalar"),
            );

        // Reset dates at ~0.5y and ~1.0y exercise the non-monotone period.
        let option = CliquetOption::builder()
            .id(InstrumentId::new("CLIQ-NONMONO"))
            .underlying_ticker("SPX".to_string())
            .reset_dates(vec![date(2024, 7, 1), date(2024, 12, 31)])
            .expiry(date(2024, 12, 31))
            .local_cap(0.05)
            .local_floor(0.0)
            .global_cap(0.20)
            .global_floor(0.0)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .attributes(Attributes::new())
            .build()
            .expect("non-monotone cliquet");

        let error =
            compute_pv(&option, &market, as_of).expect_err("non-monotone total variance must fail");
        assert!(error.to_string().contains("total variance is non-monotone"));
    }

    /// Seasoned cliquet: reset dates strictly before as_of without fixings
    /// (or without the strike-set level) must error, never silently reprice
    /// as a shorter new contract.
    #[test]
    fn seasoned_cliquet_requires_initial_level_and_fixings() {
        let as_of = date(2024, 9, 1); // first reset (2024-06-30) is past
        let option = live_option();
        let mkt = market(as_of);

        let err = compute_pv(&option, &mkt, as_of).expect_err("missing initial_level");
        assert!(
            err.to_string().contains("initial_level"),
            "expected initial_level error, got: {err}"
        );

        let mut with_level = live_option();
        with_level.initial_level = Some(100.0);
        let err = compute_pv(&with_level, &mkt, as_of).expect_err("missing fixing");
        assert!(
            err.to_string().contains("past_fixings"),
            "expected past_fixings error, got: {err}"
        );
    }

    /// A seasoned cliquet must carry its locked-in past period returns: with a
    /// positive locked-in return it is worth strictly more than the identical
    /// contract whose past period return was zero.
    #[test]
    fn seasoned_cliquet_carries_locked_in_returns() {
        let as_of = date(2024, 9, 1);
        let mkt = market(as_of);

        // Past period 100 -> 104 (capped at 5%): locked-in +4%.
        let mut up = live_option();
        up.initial_level = Some(100.0);
        up.past_fixings = vec![(date(2024, 6, 30), 104.0)];

        // Past period flat: locked-in 0%.
        let mut flat = live_option();
        flat.initial_level = Some(100.0);
        flat.past_fixings = vec![(date(2024, 6, 30), 100.0)];

        let pv_up = compute_pv(&up, &mkt, as_of).expect("pv up");
        let pv_flat = compute_pv(&flat, &mkt, as_of).expect("pv flat");
        assert!(
            pv_up.amount() > pv_flat.amount(),
            "locked-in +4% must be worth more than locked-in 0%: up={} flat={}",
            pv_up.amount(),
            pv_flat.amount()
        );
        // The locked-in return is worth roughly 4% of notional discounted; it
        // must not have been silently discarded (old behavior: identical PVs).
        assert!(
            pv_up.amount() - pv_flat.amount() > 0.01 * 100_000.0,
            "locked-in return contribution too small: diff={}",
            pv_up.amount() - pv_flat.amount()
        );
    }

    /// A cliquet whose reset dates are all observed is a deterministic
    /// cashflow: clamp the locked-in returns and discount from expiry.
    #[test]
    fn fully_observed_cliquet_is_deterministic() {
        let as_of = date(2025, 1, 10);
        let mkt = market(as_of);

        let mut option = live_option();
        option.expiry = date(2025, 1, 31); // settlement after last reset
        option.initial_level = Some(100.0);
        // Periods: 100->103 (+3%), 103->105.06 (~+2%); both inside the 5% cap.
        option.past_fixings = vec![(date(2024, 6, 30), 103.0), (date(2024, 12, 31), 105.06)];

        let pv = compute_pv(&option, &mkt, as_of).expect("deterministic pv");

        let r1 = 0.03_f64.clamp(0.0, 0.05);
        let r2 = (105.06_f64 / 103.0 - 1.0).clamp(0.0, 0.05);
        let total = (r1 + r2).clamp(0.0, 0.20);
        let disc = mkt.get_discount("USD-OIS").expect("curve");
        let df = disc.df_between_dates(as_of, option.expiry).expect("df");
        let expected = total * 100_000.0 * df;
        assert!(
            (pv.amount() - expected).abs() < 1e-9,
            "fully observed cliquet must be deterministic: pv={} expected={expected}",
            pv.amount()
        );
    }

    /// A cliquet's return is fixed on the final reset date but the contract
    /// pays at `expiry` (settlement), so the live MC branch must discount the
    /// terminal payoff with `DF(as_of, expiry)` — exactly like the
    /// fully-observed branch of the same pricer. Two otherwise-identical
    /// cliquets whose expiry differs only by a settlement gap after the last
    /// reset simulate identical paths (same id-derived seed, same reset
    /// schedule and horizon), so their PVs must differ by exactly the
    /// discount-factor ratio between the two settlement dates.
    ///
    /// Before the fix the MC branch discounted at `reset_dates.last()`, so the
    /// two PVs were identical and the settlement gap was silently ignored.
    #[test]
    fn live_cliquet_discounts_terminal_payoff_at_expiry_not_last_reset() {
        let as_of = date(2024, 1, 1);
        let mkt = market(as_of);

        let pay_at_reset = live_option(); // expiry == last reset (2024-12-31)
        let mut deferred = live_option();
        deferred.expiry = date(2025, 6, 30); // six-month settlement gap

        let pv_at_reset = compute_pv(&pay_at_reset, &mkt, as_of).expect("pv at reset");
        let pv_deferred = compute_pv(&deferred, &mkt, as_of).expect("pv deferred");
        assert!(
            pv_at_reset.amount() > 0.0,
            "capped cliquet PV must be positive"
        );

        let disc = mkt.get_discount("USD-OIS").expect("curve");
        let df_reset = disc
            .df_between_dates(as_of, date(2024, 12, 31))
            .expect("df to last reset");
        let df_expiry = disc
            .df_between_dates(as_of, date(2025, 6, 30))
            .expect("df to expiry");
        assert!(df_expiry < df_reset, "test needs a genuine settlement gap");

        let expected = pv_at_reset.amount() / df_reset * df_expiry;
        assert!(
            (pv_deferred.amount() - expected).abs() < 1e-6 * expected.max(1.0),
            "deferred-settlement cliquet must discount at expiry: got {}, \
             expected {} (pv_at_reset={})",
            pv_deferred.amount(),
            expected,
            pv_at_reset.amount()
        );
    }

    /// W-36: a reset date at the contract start (`t == 0`) is a strike-set
    /// event, not a period observation. The payoff already anchors period 1 to
    /// `initial_spot`, so a t=0 reset must be economically a no-op: the cliquet
    /// must price identically to the same contract without that redundant reset.
    ///
    /// Before the fix, `reset_times` was built from ALL `reset_dates` with no
    /// `t > 0` filter, so the t=0 reset recorded `initial_spot` as
    /// `reset_spots[0]`. With a *positive* `local_floor` that phantom period
    /// contributes a guaranteed `local_floor` of fake return (`0.max(floor)`),
    /// inflating every path's payoff and making the two prices diverge.
    #[test]
    fn cliquet_t0_reset_is_a_strike_set_not_a_period() {
        // as_of coincides with the first reset date.
        let as_of = date(2024, 1, 1);

        // Positive local floor: a guaranteed-zero phantom period would pay
        // `local_floor`, so the bug is observable as a price difference.
        let local_floor = 0.01;

        // Contract WITH a redundant strike-set reset at the contract start.
        let with_t0 = CliquetOption::builder()
            .id(InstrumentId::new("CLIQ-T0"))
            .underlying_ticker("SPX".to_string())
            .reset_dates(vec![as_of, date(2024, 6, 30), date(2024, 12, 31)])
            .expiry(date(2024, 12, 31))
            .local_cap(0.05)
            .local_floor(local_floor)
            .global_cap(0.50)
            .global_floor(0.0)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .attributes(Attributes::new())
            .build()
            .expect("with-t0 cliquet");

        // Same contract WITHOUT the redundant t=0 reset.
        let without_t0 = CliquetOption::builder()
            .id(InstrumentId::new("CLIQ-T0"))
            .underlying_ticker("SPX".to_string())
            .reset_dates(vec![date(2024, 6, 30), date(2024, 12, 31)])
            .expiry(date(2024, 12, 31))
            .local_cap(0.05)
            .local_floor(local_floor)
            .global_cap(0.50)
            .global_floor(0.0)
            .notional(Money::from((100_000_i64, Currency::USD)))
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .spot_id("SPX-SPOT".into())
            .vol_surface_id(CurveId::new("SPX-VOL"))
            .div_yield_id_opt(Some(PriceId::new("SPX-DIV")))
            .attributes(Attributes::new())
            .build()
            .expect("without-t0 cliquet");

        let mkt = market(as_of);
        let pv_with = compute_pv(&with_t0, &mkt, as_of).expect("pv with t0 reset");
        let pv_without = compute_pv(&without_t0, &mkt, as_of).expect("pv without t0 reset");

        assert_eq!(
            pv_with.amount(),
            pv_without.amount(),
            "a t=0 strike-set reset must not change the cliquet price; \
             with={} without={}",
            pv_with.amount(),
            pv_without.amount()
        );
    }
    #[test]
    fn future_resets_must_bind_to_distinct_positive_model_times() {
        let as_of = date(2024, 1, 30);
        let market = market(as_of);
        let mut option = live_option();
        option.day_count = finstack_quant_core::dates::DayCount::ThirtyE360;
        for dates in [
            vec![date(2024, 1, 31), option.expiry],
            vec![date(2024, 3, 30), date(2024, 3, 31), option.expiry],
        ] {
            option.reset_dates = dates;
            assert!(
                CliquetOptionMcPricer::default()
                    .price_internal(&option, &market, as_of)
                    .is_err()
            );
        }
    }

    #[test]
    fn fixed_run_checks_precision_only_after_using_the_entire_budget() {
        let as_of = date(2024, 1, 1);
        let market = market(as_of);
        let mut option = live_option();
        option.instrument_pricing_overrides.model_config.mc_paths = Some(5_100);
        let pricer = CliquetOptionMcPricer::default();
        let baseline = pricer.price_internal(&option, &market, as_of).unwrap();
        option
            .instrument_pricing_overrides
            .model_config
            .mc_target_ci_half_width = Some(f64::MAX);
        let (pv, estimate) = pricer.price_internal(&option, &market, as_of).unwrap();
        assert_eq!(pv, baseline.0);
        assert_eq!(estimate.unwrap().num_paths, 5_100);
        option
            .instrument_pricing_overrides
            .model_config
            .mc_target_ci_half_width = Some(f64::MIN_POSITIVE);
        let err = pricer.price_internal(&option, &market, as_of).unwrap_err();
        assert!(err.to_string().contains("fixed budget of 5100"));
    }

    #[test]
    fn registry_result_reports_monte_carlo_uncertainty() {
        let as_of = date(2024, 1, 1);
        let mut option = live_option();
        option.instrument_pricing_overrides.model_config.mc_paths = Some(64);
        let result = CliquetOptionMcPricer::default()
            .price_dyn(&option, &market(as_of), as_of)
            .expect("cliquet result");

        for key in [
            "mc_stderr",
            "mc_ci_95_low",
            "mc_ci_95_high",
            "mc_num_paths",
            "mc_num_simulated_paths",
            "mc_relative_stderr",
        ] {
            assert!(result.measures.contains_key(
                &finstack_quant_valuations_core::metrics::MetricId::custom(key)
            ));
        }
        assert_eq!(
            result.measures
                [&finstack_quant_valuations_core::metrics::MetricId::custom("mc_num_paths")],
            64.0
        );
        assert_eq!(
            result.measures[&finstack_quant_valuations_core::metrics::MetricId::custom(
                "mc_num_simulated_paths"
            )],
            128.0
        );

        option
            .instrument_pricing_overrides
            .model_config
            .mc_antithetic = Some(false);
        let unpaired = CliquetOptionMcPricer::default()
            .price_dyn(&option, &market(as_of), as_of)
            .expect("unpaired cliquet result");
        assert_eq!(
            unpaired.measures[&finstack_quant_valuations_core::metrics::MetricId::custom(
                "mc_num_simulated_paths"
            )],
            64.0
        );
    }
}
