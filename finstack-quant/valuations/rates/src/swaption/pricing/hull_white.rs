//! Hull-White 1-factor tree pricer for European swaptions.
//!
//! Prices a European swaption by building a calibrated Hull-White trinomial
//! tree and performing backward induction with a single exercise date at
//! expiry. This is the short-rate analogue of the Black-76 pricer and is
//! particularly useful when consistent pricing with Bermudan swaptions
//! (which also use the HW tree) is required.
//!
//! # Algorithm
//!
//! 1. Calibrate a Hull-White tree to the discount curve over the swap
//!    maturity horizon.
//! 2. At the terminal step, compute continuation values of zero.
//! 3. During backward induction, at the tree step corresponding to the
//!    swaption expiry, take the kink-smoothed maximum of the continuation
//!    and the exercise value across the level:
//!    - Payer: max(0, (S - K) * A * N)
//!    - Receiver: max(0, (K - S) * A * N)
//!
//!    where S is the forward swap rate, A the annuity, N the notional.
//! 4. The root node value is the present value.
//!
//! # References
//!
//! - Hull, J. & White, A. (1994). "Numerical Procedures for Implementing
//!   Term Structure Models I: Single-Factor Models", *Journal of Derivatives*. `docs/REFERENCES.md#hull-white-1994-numerical-procedures`
//! - Brigo, D. & Mercurio, F. (2006). *Interest Rate Models - Theory and
//!   Practice*, Chapter 4. `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`

use crate::swaption::types::Swaption;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
use finstack_quant_models::trees::kink_smoothing::smoothed_max;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::hw1f_params::resolve_hw1f_params;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Hull-White 1-factor tree pricer for European swaptions.
///
/// Prices European swaptions via backward induction on a calibrated
/// Hull-White trinomial tree. The tree is calibrated to the initial
/// discount curve and exercise is evaluated at the single expiry date.
#[derive(Default)]
pub(crate) struct SwaptionHullWhitePricer {
    tree_steps: Option<usize>,
}

impl Pricer for SwaptionHullWhitePricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Swaption, ModelKey::HullWhite1F)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let swaption = finstack_quant_valuations_core::pricer::expect_inst::<Swaption>(
            instrument,
            InstrumentType::Swaption,
        )?;

        self.price_internal(swaption, market, as_of)
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let swaption = finstack_quant_valuations_core::pricer::expect_inst::<Swaption>(
            instrument,
            InstrumentType::Swaption,
        )?;

        Ok((
            self.price_internal_raw(swaption, market, as_of)?,
            swaption.notional.currency(),
        ))
    }
}

impl SwaptionHullWhitePricer {
    /// Core pricing routine.
    fn price_internal(
        &self,
        swaption: &Swaption,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let pv = self.price_internal_raw(swaption, market, as_of)?;
        Ok(ValuationResult::stamped(
            swaption.id.as_str(),
            as_of,
            Money::from_model_value(pv, swaption.notional.currency()).map_err(|error| {
                finstack_quant_valuations_core::pricer::PricingError::from_core(
                    error,
                    finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(
                        swaption,
                    )
                    .model(ModelKey::HullWhite1F),
                )
            })?,
        ))
    }

    fn price_internal_raw(
        &self,
        swaption: &Swaption,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<f64, PricingError> {
        if let Some(pv) = swaption
            .terminal_value_raw(market, as_of)
            .map_err(|error| {
                PricingError::from_core(
                    error,
                    PricingErrorContext::from_instrument(swaption).model(ModelKey::HullWhite1F),
                )
            })?
        {
            return Ok(pv);
        }

        super::bermudan::require_single_curve(
            "Hull-White tree",
            swaption.get_forward_curve_id(),
            swaption.get_discount_curve_id(),
        )?;
        let disc = super::bermudan::require_discount_curve(
            market,
            swaption.get_discount_curve_id().as_str(),
        )?;

        let time_to_expiry =
            finstack_quant_models::rates::clock::model_time(as_of, swaption.expiry);
        let discount =
            finstack_quant_models::rates::clock::ModelDiscountCurve::new(disc.as_ref(), as_of)
                .map_err(|e| {
                    PricingError::from_core(e, PricingErrorContext::from_instrument(swaption))
                })?;
        let cashflows = super::hw_cashflows::HwSwaptionCashflows::new(
            &swaption.underlying_fixed_leg,
            &swaption.underlying_float_leg,
            swaption.expiry,
            as_of,
            swaption.settlement,
            swaption.cash_settlement_method,
            swaption.is_usd_overnight(),
        )
        .map_err(|e| PricingError::from_core(e, PricingErrorContext::from_instrument(swaption)))?;
        let swap_end_time = cashflows.horizon().max(time_to_expiry);

        // Resolve only complete explicit or pre-calibrated HW1F parameters.
        let hw_params = resolve_hw1f_params(
            swaption.get_discount_curve_id().as_str(),
            &swaption.instrument_pricing_overrides.model_config,
            None,
            &format!("Swaption {}", swaption.id),
            market,
        )?;

        // Build and calibrate HW tree with the expiry threaded as a
        // mandatory grid date so the exercise decision lands exactly on a
        // grid point.
        let tree_steps = swaption
            .instrument_pricing_overrides
            .model_config
            .tree_steps
            .or(self.tree_steps)
            .ok_or_else(|| {
                PricingError::model_failure_with_context(
                    format!(
                        "European swaption '{}' requires explicit model_config.tree_steps \
                         for HullWhite1F pricing; implicit 100-step default is retired",
                        swaption.id
                    ),
                    PricingErrorContext::from_instrument(swaption).model(ModelKey::HullWhite1F),
                )
            })?;
        let config =
            HullWhiteTreeConfig::new(hw_params.kappa(), hw_params.get_sigma(0.0)?, tree_steps);
        let tree = HullWhiteTree::calibrate(config, &discount, swap_end_time, &[time_to_expiry])?;

        let strike = swaption.strike_f64()?;

        let notional = swaption.notional.amount();

        // Map expiry to its exact tree step (guaranteed by the mandatory
        // date threaded into calibration above).
        let exercise_step = tree.step_at_time(time_to_expiry)?;

        let n = tree.num_steps();

        // Terminal values: zero (no exercise at terminal step for European)
        let terminal: Vec<f64> = vec![0.0; tree.num_nodes(n)?];

        // Backward induction with exercise at expiry step only
        let pv = tree.backward_induction(&terminal, |step, values, observed| {
            if step != exercise_step {
                return Ok(());
            }
            let exercise_values: Vec<f64> = (0..values.len())
                .map(|index| {
                    cashflows.value(
                        super::hw_cashflows::HwExerciseNode {
                            tree: &tree,
                            step,
                            index,
                            discount: &discount,
                        },
                        super::hw_cashflows::HwExerciseTerms {
                            strike,
                            notional,
                            option_type: swaption.option_type,
                        },
                    )
                })
                .collect::<finstack_quant_core::Result<_>>()?;
            super::hw_cashflows::record_exercise(observed, &exercise_values);
            smoothed_max(values, &exercise_values);
            Ok(())
        })?;

        finstack_quant_models::capture::update_tree(|data| {
            data.currency = Some(swaption.notional.currency().to_string());
            data.basis = Some("position".into());
        });
        Ok(pv)
    }
}

#[cfg(test)]
mod tests {
    use finstack_quant_valuations_test_support::date as date_support;
    use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;

    use super::*;
    use date_support::date;
    use discount_forward_curve_support::flat_discount_with_tenor;
    use finstack_quant_models::types::OptionType;

    #[test]
    fn b7_hw_price_is_invariant_to_equivalent_curve_date_clocks() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        let (as_of, mut swaption, _) = example_single_curve();
        swaption
            .instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.05);
        swaption
            .instrument_pricing_overrides
            .model_config
            .hw1f_sigma = Some(0.01);
        let mut prices = Vec::new();
        // Same dated log-DF curve, log D(t) = -0.02t - 0.003t², tabulated
        // on two day counts and rebased by 184 days (offline, 2026-12-16).
        for (base, day_count, knots) in [
            (
                as_of,
                DayCount::Act365F,
                vec![
                    (0., 1.),
                    (1., 0.9772624837732771),
                    (3., 0.9166770956331523),
                    (10., 0.6065306597126334),
                ],
            ),
            (
                as_of,
                DayCount::Act360,
                vec![
                    (0., 1.),
                    (1.0138888888888888, 0.9772624837732771),
                    (3.0416666666666665, 0.9166770956331523),
                    (10.13888888888889, 0.6065306597126334),
                ],
            ),
            (
                date(2024, 7, 1),
                DayCount::Act365F,
                vec![
                    (0., 1.),
                    (0.5041095890410959, 0.9907234824992206),
                    (1.5041095890410958, 0.9681968912396991),
                    (3.504109589041096, 0.9081735245129476),
                    (10.504109589041096, 0.6009041674330499),
                ],
            ),
            (
                date(2024, 7, 1),
                DayCount::Act360,
                vec![
                    (0., 1.),
                    (0.5111111111111111, 0.9907234824992206),
                    (1.525, 0.9681968912396991),
                    (3.5527777777777776, 0.9081735245129476),
                    (10.65, 0.6009041674330499),
                ],
            ),
        ] {
            let curve = DiscountCurve::builder(swaption.get_discount_curve_id().clone())
                .base_date(base)
                .day_count(day_count)
                .knots(knots)
                .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve");
            let market = MarketContext::new()
                .insert(curve)
                .expect("insert market curve");
            prices.push(
                SwaptionHullWhitePricer::default()
                    .price_internal(&swaption, &market, as_of)
                    .expect("price")
                    .value
                    .amount(),
            );
        }
        for price in &prices {
            assert!(
                (price - prices[0]).abs() < 1e-6,
                "equivalent curve PVs {prices:?}"
            );
        }
    }

    #[test]
    fn m2_hw_partial_coupon_and_spread_match_deterministic_cashflows() {
        use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};
        use rust_decimal::Decimal;
        let as_of = date(2025, 1, 1);
        let mut swaption = Swaption::example().expect("example");
        swaption.expiry = date(2026, 4, 1);
        swaption.option_type = OptionType::Call;
        let fixed = &mut swaption.underlying_fixed_leg;
        fixed.start = date(2026, 1, 1);
        fixed.end = date(2028, 1, 1);
        fixed.frequency = Tenor::annual();
        fixed.day_count = DayCount::Act365F;
        fixed.business_day_convention = BusinessDayConvention::Unadjusted;
        fixed.payment_lag_days = 0;
        fixed.rate = Decimal::new(2, 2);
        let float = &mut swaption.underlying_float_leg;
        float.start = fixed.start;
        float.end = fixed.end;
        float.frequency = fixed.frequency;
        float.day_count = fixed.day_count;
        float.business_day_convention = fixed.business_day_convention;
        float.payment_lag_days = 0;
        float.reset_lag_days = 0;
        float.forward_curve_id = fixed.discount_curve_id.clone();
        float.spread_bp = Decimal::from(100);
        swaption
            .instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.05);
        swaption
            .instrument_pricing_overrides
            .model_config
            .hw1f_sigma = Some(1e-7);
        swaption
            .instrument_pricing_overrides
            .model_config
            .tree_steps = Some(100);
        let market = MarketContext::new()
            .insert(flat_discount_with_tenor(
                swaption.get_discount_curve_id().as_str(),
                as_of,
                0.04,
                10.0,
            ))
            .expect("insert market curve");
        // USD deterministic DCF evaluated offline on 2026-12-16 for the
        // 275- and 365-day stubs at 4% continuous with 1% net fixed cost.
        let expected = 486_151.115_710_302_84;
        let actual = SwaptionHullWhitePricer::default()
            .price_internal(&swaption, &market, as_of)
            .expect("price")
            .value
            .amount();
        assert!(
            (actual - expected).abs() < 0.01,
            "actual={actual}, expected={expected}"
        );
    }

    /// Pricing a European swaption via the HW pricer with explicit fitted
    /// parameters must produce a finite PV.
    #[test]
    fn hw_swaption_produces_finite_pv() {
        let as_of = date(2025, 1, 1);
        let mut swaption = Swaption::example().expect("example");
        // example() uses an OIS discount curve; HW tree pricing is single-curve.
        swaption.underlying_float_leg.forward_curve_id =
            swaption.underlying_fixed_leg.discount_curve_id.clone();
        swaption
            .instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.05);
        swaption
            .instrument_pricing_overrides
            .model_config
            .hw1f_sigma = Some(0.01);
        let market = MarketContext::new()
            .insert(flat_discount_with_tenor(
                swaption.get_discount_curve_id().as_str(),
                as_of,
                0.03,
                10.0,
            ))
            .expect("insert market curve");

        let pricer = SwaptionHullWhitePricer::default();
        let missing_steps_err = pricer
            .price_internal(&swaption, &market, as_of)
            .expect_err("omitting tree_steps must fail cleanly");
        assert!(
            missing_steps_err.to_string().contains("tree_steps"),
            "unexpected error: {missing_steps_err}"
        );
        swaption
            .instrument_pricing_overrides
            .model_config
            .tree_steps = Some(100);
        let result = pricer
            .price_internal(&swaption, &market, as_of)
            .expect("HW swaption pricing should succeed");

        let pv = result.value.amount();
        assert!(pv.is_finite(), "HW swaption PV must be finite, got {pv}");
        assert!(pv >= 0.0, "swaption PV must be non-negative, got {pv}");
    }

    /// Builds a single-curve swaption priced over a flat discount curve.
    fn example_single_curve() -> (finstack_quant_core::dates::Date, Swaption, MarketContext) {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::context::SwaptionHullWhiteModel;

        let as_of = date(2025, 1, 1);
        let mut swaption = Swaption::example().expect("example");
        swaption.underlying_float_leg.forward_curve_id =
            swaption.underlying_fixed_leg.discount_curve_id.clone();
        swaption
            .instrument_pricing_overrides
            .model_config
            .tree_steps = Some(100);
        let market = MarketContext::new()
            .insert(flat_discount_with_tenor(
                swaption.get_discount_curve_id().as_str(),
                as_of,
                0.03,
                10.0,
            ))
            .expect("insert market curve")
            .insert_swaption_hw1f(SwaptionHullWhiteModel {
                curve_id: swaption.get_discount_curve_id().clone(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                kappa: 0.05,
                sigma: 0.01,
            })
            .expect("scoped hw1f");
        (as_of, swaption, market)
    }

    /// When the `MarketContext` carries a fitted `SwaptionHullWhiteModel`, the
    /// pricer must consume it: changing that block changes PV.
    #[test]
    fn hw_swaption_uses_calibrated_market_scalars() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::context::SwaptionHullWhiteModel;

        let (as_of, swaption, baseline_market) = example_single_curve();
        let baseline_pv = SwaptionHullWhitePricer::default()
            .price_internal(&swaption, &baseline_market, as_of)
            .expect("baseline market-parameter pricing should succeed")
            .value
            .amount();

        // Fitted sigma deliberately far from the baseline 0.01.
        let calibrated_market = baseline_market
            .insert_swaption_hw1f(SwaptionHullWhiteModel {
                curve_id: swaption.get_discount_curve_id().clone(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                kappa: 0.10,
                sigma: 0.025,
            })
            .expect("scoped hw1f");

        let calibrated_pv = SwaptionHullWhitePricer::default()
            .price_internal(&swaption, &calibrated_market, as_of)
            .expect("calibrated pricing should succeed")
            .value
            .amount();

        assert!(calibrated_pv.is_finite());
        assert!(
            (calibrated_pv - baseline_pv).abs() > 1e-9,
            "updated fitted PV ({calibrated_pv}) must differ from baseline PV ({baseline_pv})"
        );
    }

    #[test]
    fn hw_swaption_surface_shock_does_not_move_pv() {
        use finstack_quant_core::market_data::bumps::{
            BumpMode, BumpSpec, BumpType, BumpUnits, MarketDataTarget,
        };
        use finstack_quant_core::market_data::surfaces::VolSurface;
        use finstack_quant_core::types::CurveId;

        let (as_of, swaption, market) = example_single_curve();
        // The surface is deliberately plausible calibration input, but pricing
        // must consume only the pre-fitted scalar pair already in the market.
        let surface = VolSurface::builder(swaption.vol_surface_id.clone())
            .expiries(&[0.5, 1.0, 2.0])
            .secondary_values(&[1.0, 2.0, 5.0])
            .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Tenor)
            .quote_type(finstack_quant_core::market_data::surfaces::VolQuoteType::Normal)
            .interpolation_mode(
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
            )
            // Declining expiry vol keeps κ inside the calibration bounds.
            .row(&[0.028, 0.026, 0.024])
            .row(&[0.024, 0.022, 0.020])
            .row(&[0.020, 0.018, 0.016])
            .build()
            .expect("swaption surface");
        let market = market.insert_surface(surface);
        let shocked_market = market
            .bump([
                MarketDataTarget::VolSurface(CurveId::from(swaption.vol_surface_id.as_str()))
                    .into_bump(BumpSpec {
                        mode: BumpMode::Multiplicative,
                        units: BumpUnits::Factor,
                        value: 1.25,
                        bump_type: BumpType::Parallel,
                    }),
            ])
            .expect("surface shock");

        let base_pv = SwaptionHullWhitePricer::default()
            .price_internal(&swaption, &market, as_of)
            .expect("surface pricing should succeed")
            .value
            .amount();
        let shocked_pv = SwaptionHullWhitePricer::default()
            .price_internal(&swaption, &shocked_market, as_of)
            .expect("shocked pricing should succeed")
            .value
            .amount();

        assert!(base_pv.is_finite());
        assert!(shocked_pv.is_finite());
        assert_eq!(
            shocked_pv, base_pv,
            "HW swaption pricing must not sample the volatility surface"
        );
    }

    /// Explicit `instrument_pricing_overrides.model_config` κ/σ win over calibrated market scalars.
    #[test]
    fn hw_swaption_overrides_win_over_market_scalars() {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::context::SwaptionHullWhiteModel;

        let (as_of, mut swaption, market) = example_single_curve();
        let market = market
            .insert_swaption_hw1f(SwaptionHullWhiteModel {
                curve_id: swaption.get_discount_curve_id().clone(),
                base_date: as_of,
                day_count: DayCount::Act365F,
                kappa: 0.10,
                sigma: 0.025,
            })
            .expect("scoped hw1f");

        // PV with market scalars only.
        let market_pv = SwaptionHullWhitePricer::default()
            .price_internal(&swaption, &market, as_of)
            .expect("market-scalar pricing should succeed")
            .value
            .amount();

        // Add HW1F-specific overrides (dedicated short-rate-vol field, NOT
        // implied_volatility which is an option vol). PV must differ from the
        // market-scalar PV.
        swaption
            .instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.03);
        swaption
            .instrument_pricing_overrides
            .model_config
            .hw1f_sigma = Some(0.01);
        let override_pv = SwaptionHullWhitePricer::default()
            .price_internal(&swaption, &market, as_of)
            .expect("override pricing should succeed")
            .value
            .amount();

        assert!(
            (override_pv - market_pv).abs() > 1e-9,
            "override PV ({override_pv}) must differ from market-scalar PV ({market_pv})"
        );
    }

    /// Regression: `model_config.hw1f_sigma` (the dedicated short-rate σ field) must
    /// reach the HW tree and change the PV. A different short-rate σ must produce a
    /// different PV — confirming the dedicated channel is wired through.
    #[test]
    fn hw1f_sigma_override_field_reaches_tree() {
        let (as_of, mut swaption, market) = example_single_curve();

        // Pre-calibrated market-parameter PV.
        let default_pv = SwaptionHullWhitePricer::default()
            .price_internal(&swaption, &market, as_of)
            .expect("market-parameter pricing should succeed")
            .value
            .amount();

        // Override with a significantly different short-rate σ.
        swaption
            .instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.05);
        swaption
            .instrument_pricing_overrides
            .model_config
            .hw1f_sigma = Some(0.030);
        let overridden_pv = SwaptionHullWhitePricer::default()
            .price_internal(&swaption, &market, as_of)
            .expect("hw1f_sigma override pricing should succeed")
            .value
            .amount();

        assert!(
            overridden_pv.is_finite(),
            "PV must be finite: {overridden_pv}"
        );
        assert!(
            (overridden_pv - default_pv).abs() > 1e-9,
            "hw1f_sigma override must change PV vs market parameters: override={overridden_pv}, market={default_pv}"
        );
    }

    /// Regression (W26): `market_quotes.implied_volatility` must NOT be silently
    /// treated as the HW1F short-rate σ. When only `implied_volatility` is set
    /// (without the dedicated `hw1f_sigma`/`hw1f_mean_reversion` fields), the
    /// pricer must use the complete calibrated-scalar pair — NOT
    /// use the option vol as the short-rate vol.
    ///
    /// Specifically: setting `implied_volatility = 0.20` (a typical lognormal
    /// swaption vol) while leaving `hw1f_sigma = None` must yield the same PV
    /// as leaving `implied_volatility` unset, because the HW pricer does not
    /// consume `market_quotes.implied_volatility` for its short-rate σ.
    #[test]
    fn implied_volatility_is_not_used_as_hw1f_sigma() {
        let (as_of, mut swaption_with_iv, market) = example_single_curve();
        let (as_of2, swaption_no_iv, market2) = example_single_curve();
        let _ = (as_of2, market2); // same values, use as_of/market throughout

        // PV without implied_volatility set.
        let pv_no_iv = SwaptionHullWhitePricer::default()
            .price_internal(&swaption_no_iv, &market, as_of)
            .expect("no-iv pricing should succeed")
            .value
            .amount();

        // Set implied_volatility = 0.20 (a typical lognormal swaption vol) but
        // leave hw1f_sigma/hw1f_mean_reversion unset. If the bug is present,
        // 0.20 would be fed into the HW tree as σ, producing a wildly different PV.
        swaption_with_iv
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.20);
        let pv_with_iv = SwaptionHullWhitePricer::default()
            .price_internal(&swaption_with_iv, &market, as_of)
            .expect("iv-only pricing should succeed")
            .value
            .amount();

        assert!(
            (pv_with_iv - pv_no_iv).abs() < 1e-9,
            "implied_volatility must NOT alter the HW tree pricing: \
             pv_with_iv={pv_with_iv}, pv_no_iv={pv_no_iv} (diff={})",
            (pv_with_iv - pv_no_iv).abs()
        );
    }
    #[test]
    fn selected_hw_greeks_route_to_the_model_without_a_black_surface() {
        use finstack_quant_valuations_core::instruments::PricingOptions;
        use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
        use finstack_quant_valuations_core::pricer::PricingDispatch;
        use std::sync::Arc;
        let (as_of, swaption, market) = example_single_curve();
        let result = swaption
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Delta, MetricId::Gamma],
                PricingOptions::default().with_model(ModelKey::HullWhite1F),
            )
            .unwrap();
        // QuantLib 1.43 JamshidianSwaptionEngine, 2026-12-16.
        // Physical-equivalent collateralized cash annuity on the flat
        // ACT/365F curve. Allow 1% USD PV for lattice discretization.
        let reference = 216_851.259_419_918_3;
        assert!(
            (result.value.amount() / reference - 1.).abs() < 0.01,
            "tree={}, Jamshidian={reference}",
            result.value.amount()
        );
        // Routing contract. Compare the registry with a direct request
        // to the production Hull-White sensitivity calculator for this
        // instrument's discount curve. No Black surface is available.
        let mut context = MetricContext::new(
            Arc::new(swaption.clone()),
            Arc::new(market),
            as_of,
            result.value,
            MetricContext::default_config(),
        );
        context.set_pricer_dispatch(PricingDispatch::registered(
            ModelKey::HullWhite1F,
            crate::RATES.shared_pricers(),
        ));
        for (id, second, tolerance) in [("delta", false, 1e-6), ("gamma", true, 1e-3)] {
            let direct = crate::rate_recalibration::hw1f_rate_greek(
                &context,
                swaption.get_discount_curve_id(),
                second,
            )
            .expect("selected model")
            .expect("Hull-White Greek");
            assert!(
                (result.get_measures()[id] - direct).abs() < tolerance,
                "{id}"
            );
        }
    }
}
