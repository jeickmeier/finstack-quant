//! Convexity-adjusted Black pricer for CMS options.
//!
//! Implements the standard market model for CMS caps/floors:
//! 1. Calculate forward swap rate for each fixing.
//! 2. Apply convexity adjustment using Hagan (2003) methodology.
//! 3. Price the option on the adjusted rate using Black-76.
//!
//! # Convexity Adjustment
//!
//! The convexity adjustment accounts for the difference between the CMS rate
//! (which is a martingale under the payment measure) and the forward swap rate
//! (martingale under the annuity measure). Per Hagan (2003), the adjustment
//! depends on the payment-bond and annuity sensitivities to rate changes:
//!
//! ```text
//! CMS_Rate ≈ Forward_Swap_Rate + Convexity_Adjustment
//! Convexity_Adjustment = F² * σ² * T * d(log h(F))/dF
//! h(F) = (1 + F/m)^(-m*payment_delay) / A_par(F)
//! ```
//!
//! # Accuracy Limitations
//!
//! This pricer uses the simplified Hagan (2003) first-order convexity adjustment. It is
//! accurate for short-to-medium tenors (< 10Y) and moderate volatility. For long-dated
//! CMS (> 10Y) or high-volatility environments, a replication-based pricer is the
//! market-standard approach; this implementation does not provide that fallback and
//! should be treated as an approximation in those regimes.
//!
//! # Reference
//!
//! - Hagan, P. (2003). "Convexity Conundrums: Pricing CMS Swaps, Caps, and Floors."
//!   Wilmott Magazine, March, 38-44. `docs/REFERENCES.md#hagan-2003-cms-convexity`
//! - Hull, J. (2018). "Options, Futures, and Other Derivatives." `docs/REFERENCES.md#hull-options-futures`

use crate::cms_common::annuity_weight;
use crate::cms_option::types::CmsOption;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_models::closed_form::black76_price;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Convexity-adjusted Black pricer for CMS options.
pub struct CmsOptionPricer;

impl CmsOptionPricer {
    /// Internal pricing logic
    ///
    /// # Time Basis
    ///
    /// - Vol surface lookups use the instrument's day_count for time_to_fixing
    ///   (market convention for vol surfaces).
    /// - Discount factors use curve-consistent relative DFs via `DiscountCurve::df_between_dates`.
    ///
    /// # Errors
    ///
    /// Returns an error if:
    /// - Vol surface is not provided (required for CMS option pricing)
    /// - Forward swap rate is non-positive (would cause NaN in Black-76)
    pub(crate) fn price_internal_with_convexity(
        &self,
        inst: &CmsOption,
        curves: &MarketContext,
        as_of: Date,
        convexity_scale: f64,
    ) -> Result<Money> {
        let pv = self.price_internal_with_convexity_raw(inst, curves, as_of, convexity_scale)?;
        Money::from_model_value(pv, inst.notional.currency())
    }

    pub(crate) fn price_internal_with_convexity_raw(
        &self,
        inst: &CmsOption,
        curves: &MarketContext,
        as_of: Date,
        convexity_scale: f64,
    ) -> Result<f64> {
        inst.validate()?;
        let mut total_pv = 0.0;
        let strike = inst.strike_f64()?;
        let discount_curve = curves.get_discount(inst.discount_curve_id.as_ref())?;

        let vol_surface = curves.get_surface(inst.vol_surface_id.as_str())?;
        vol_surface.require_secondary_axis(
            finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
        )?;

        for (i, &fixing_date) in inst.fixing_dates.iter().enumerate() {
            let payment_date = inst.payment_dates[i];
            let accrual_fraction = inst.accrual_fractions[i];

            if payment_date <= as_of {
                continue; // Period expired
            }

            // Seasoned period: the CMS rate has been published, so the option
            // payoff is pure intrinsic on the *recorded* fixing (mirroring the
            // cap/floor pricer) — never on a rate re-projected from the live
            // curve, which books phantom P&L.
            if crate::cms_common::cms_fixing_published(
                curves,
                as_of,
                fixing_date,
                inst.cms_fixing_index_id.as_ref(),
            ) {
                let observed = crate::cms_common::historical_cms_fixing(
                    curves,
                    inst.cms_fixing_index_id.as_ref(),
                    &inst.forward_curve_id,
                    inst.index_id.as_ref(),
                    fixing_date,
                )?;
                let option_val = match inst.option_type {
                    finstack_quant_models::types::OptionType::Call => (observed - strike).max(0.0),
                    finstack_quant_models::types::OptionType::Put => (strike - observed).max(0.0),
                };
                let df_pay = discount_curve
                    .as_ref()
                    .df_between_dates(as_of, payment_date)?;
                total_pv += option_val * accrual_fraction * df_pay;
                continue;
            }

            // 1. Calculate Forward Swap Rate
            let reference_swap = inst.reference_swap();
            let swap_tenor_months =
                crate::cms_common::cms_tenor_months(inst.cms_tenor, "CmsOption cms_tenor")?;
            let (swap_start, forward_swap_rate) =
                reference_swap.forward_at_fixing(curves, as_of, fixing_date, swap_tenor_months)?;

            if forward_swap_rate <= 0.0 || strike <= 0.0 {
                return Err(finstack_quant_core::Error::Validation("Black CMS option requires positive forward and strike; no normal-volatility conversion is inferred".to_owned()));
            }
            vol_surface.require_quote_type(
                finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
            )?;

            // 2. Calculate Convexity Adjustment
            // Time to fixing is calendar time for the vol-surface axis: ACT/365F.
            let time_to_fixing =
                DayCount::Act365F.year_fraction(as_of, fixing_date, DayCountContext::default())?;

            // Get volatility from surface.
            //
            // ASSUMPTION: `vol_surface` must be the swaption volatility surface
            // for the CMS reference swap tenor (`inst.cms_tenor`), keyed by
            // (expiry, strike). The surface has no separate swap-tenor axis, so
            // the caller is responsible for supplying the surface that
            // corresponds to the CMS reference swap tenor.
            //
            // Two distinct volatilities are needed:
            //  - `strike_vol` σ(K) prices the Black-76 option payoff (captures
            //    the smile at the option strike).
            //  - `atm_vol` σ(F) drives the convexity adjustment. The CMS
            //    convexity adjustment is a property of the swap-rate
            //    *distribution* under the annuity measure (it is `g'(F)/g(F)`
            //    times the swap-rate variance `Var^A[S] ≈ F²σ(F)²T`), so it
            //    must be evaluated with the at-the-money vol, NOT the strike
            //    vol. Using σ(K) makes the same forward inconsistently
            //    convexity-adjusted across strikes — and disagrees with the
            //    static-replication pricer, which already uses σ(F). See
            //    Hagan (2003) and `replication_pricer.rs`.
            let strike_vol = finstack_quant_models::volatility::get_surface_vol_clamped(
                &vol_surface,
                time_to_fixing.max(0.0),
                strike,
            )?;
            let atm_vol = finstack_quant_models::volatility::get_surface_vol_clamped(
                &vol_surface,
                time_to_fixing.max(0.0),
                forward_swap_rate,
            )?;

            // Convexity adjustment using the dated flat-yield proxy with ATM vol.
            let raw_convexity_adj = if time_to_fixing > 0.0 {
                let (_, fixed_schedule) =
                    reference_swap.fixed_schedule_times(fixing_date, swap_tenor_months)?;
                let delay =
                    crate::cms_common::signed_act365f_year_fraction(swap_start, payment_date)?;
                let dated = crate::cms_common::dated_flat_annuity(
                    forward_swap_rate,
                    reference_swap.payments_per_year()?,
                    &fixed_schedule,
                    delay,
                )?;
                dated.log_deriv
                    * forward_swap_rate
                    * forward_swap_rate
                    * atm_vol
                    * atm_vol
                    * time_to_fixing
            } else {
                0.0
            };

            let convexity_adj = raw_convexity_adj * convexity_scale;
            let adjusted_rate = forward_swap_rate + convexity_adj;
            if !adjusted_rate.is_finite() || adjusted_rate <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Black CMS option requires positive convexity-adjusted rate, got {adjusted_rate}"
                )));
            }

            // 3. Black Price — the option payoff uses the strike vol σ(K) so
            //    the smile is captured at the option strike.
            let option_val = if time_to_fixing <= 0.0 {
                match inst.option_type {
                    finstack_quant_models::types::OptionType::Call => {
                        (forward_swap_rate - strike).max(0.0)
                    }
                    finstack_quant_models::types::OptionType::Put => {
                        (strike - forward_swap_rate).max(0.0)
                    }
                }
            } else {
                black76_price(
                    adjusted_rate,
                    strike,
                    strike_vol,
                    time_to_fixing,
                    inst.option_type,
                )?
            };

            // 4. Discount to present using curve-consistent relative DF
            let df_pay = discount_curve
                .as_ref()
                .df_between_dates(as_of, payment_date)?;

            let period_pv = option_val * accrual_fraction * df_pay;
            total_pv += period_pv;
        }

        Ok(total_pv * inst.notional.amount())
    }
}

impl crate::cms_common::CmsConvexityPricing for CmsOption {
    fn pv_with_convexity_scale_raw(
        &self,
        market: &MarketContext,
        as_of: Date,
        convexity_scale: f64,
    ) -> Result<f64> {
        CmsOptionPricer.price_internal_with_convexity_raw(self, market, as_of, convexity_scale)
    }
}

impl Pricer for CmsOptionPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::CmsOption, ModelKey::Black76)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let cms = finstack_quant_valuations_core::pricer::expect_inst::<CmsOption>(
            instrument,
            InstrumentType::CmsOption,
        )?;

        let pv = self.price_internal_with_convexity(cms, market, as_of, 1.0)?;

        Ok(ValuationResult::stamped(cms.id(), as_of, pv))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let cms = finstack_quant_valuations_core::pricer::expect_inst::<CmsOption>(
            instrument,
            InstrumentType::CmsOption,
        )?;
        Ok((
            self.price_internal_with_convexity_raw(cms, market, as_of, 1.0)?,
            cms.notional.currency(),
        ))
    }
}

/// First-order CMS convexity adjustment (Hagan 2003) using the actual
/// reference-swap fixed payment frequency and payment delay.
///
/// The adjustment accounts for the measure change from the annuity measure
/// (where the forward swap rate is a martingale) to the payment measure (where
/// the CMS rate is a martingale). The CMS-adjusted forward is
/// `E^{T_pay}[S] = F + CA`; to first order in the swap-rate variance:
///
/// ```text
/// CA ≈ (g'(F) / g(F)) · Var^A[S] ≈ (g'(F) / g(F)) · F² · σ² · T
/// ```
///
/// where `g(k) = (1+k/m)^(-m*delay) / A_par(k)` is the Radon-Nikodym derivative
/// between the payment measure and the annuity measure, so the adjustment
/// carries the payment-bond sensitivity `-m*delay/(m+F)` as well as
/// `-A_par'(F)/A_par(F)`. For higher-order effects use the static-replication
/// pricer (`replication_pricer`, `ModelKey::StaticReplication`), which captures
/// convexity to all orders.
///
/// This helper is **lognormal-only** (it scales with `F² · σ² · T`) and
/// returns `0.0` whenever `forward_rate <= 0.0`, `time_to_fixing <= 0.0`,
/// `swap_tenor <= 0.0`, or `payments_per_year` is non-finite or non-positive.
/// It does not compute a normal (Bachelier) convexity adjustment in zero- or
/// negative-rate regimes.
///
/// # References
///
/// - Hagan, P. S. (2003). "Convexity Conundrums: Pricing CMS Swaps, Caps, and Floors."
///   Wilmott Magazine, March, 38-44. `docs/REFERENCES.md#hagan-2003-cms-convexity`
/// - Andersen, L. B., & Piterbarg, V. V. (2010). *Interest Rate Modeling*, Vol. 3, §16.2. `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`
///
/// # Arguments
///
/// * `volatility` - Annualized swap-rate volatility as a decimal.
/// * `time_to_fixing` - Remaining time to CMS fixing in years.
/// * `swap_tenor` - Underlying reference-swap tenor in years.
/// * `forward_rate` - Forward par swap rate before convexity adjustment.
/// * `payments_per_year` - Fixed-leg payment frequency, such as `2.0` for
///   semiannual coupons, used by the annuity proxy.
/// * `payment_delay` - Signed ACT/365F years from reference-swap start to coupon payment.
pub fn convexity_adjustment(
    volatility: f64,
    time_to_fixing: f64,
    swap_tenor: f64,
    forward_rate: f64,
    payments_per_year: f64,
    payment_delay: f64,
) -> f64 {
    if forward_rate <= 0.0
        || time_to_fixing <= 0.0
        || swap_tenor <= 0.0
        || !payments_per_year.is_finite()
        || payments_per_year <= 0.0
    {
        return 0.0;
    }

    let (weight, derivative, _) =
        annuity_weight(forward_rate, swap_tenor, payments_per_year, payment_delay);
    let g_log_deriv = derivative / weight;

    g_log_deriv * forward_rate * forward_rate * volatility * volatility * time_to_fixing
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cms_option::replication_pricer::{
        CmsOptionletInputs, ReplicationSupport, evaluate_cms_optionlet_report,
        replicated_cms_optionlet,
    };
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_models::types::OptionType;

    #[test]
    fn payment_delay_coefficient_matches_measure_change() {
        let f = 0.04;
        let vol = 0.20;
        let t = 2.0;
        let m = 2.0;
        // Hagan's log-weight derivative for a 10Y semiannual annuity,
        // evaluated offline. Delays are in years and adjustments in rate units.
        for (delay, expected) in [
            (0.0, 0.0006176176862562894),
            (-0.005479452054794521, 0.0006183053037690479),
            (0.25, 0.0005862451372366815),
            (5.0, -0.00000983329413586762),
        ] {
            let adjusted = convexity_adjustment(vol, t, 10.0, f, m, delay);
            assert!((adjusted - expected).abs() < 1e-15);
            assert_eq!(convexity_adjustment(0.0, t, 10.0, f, m, delay), 0.0);
        }
    }

    #[test]
    fn chord_replication_matches_rec12_closed_form_references() {
        // Rec 12 independent review evidence: F=0.05, support [0.02, 0.08],
        // single ATM call quote 0.015 (Black sigma such that C(0.05)=0.015 at T=1).
        // Two-point atom law puts mass 0.5 at 0.02 and 0.5 at 0.08.
        // One reference payment (alpha=0.5, u=0.5), m=2, delay=1.0:
        //   Z = 42025/42016, M = 254/5125, C(0.05) = 303/20500, P(0.05) = 78/5125.
        let dist = crate::cms_option::replication_pricer::build_chord_distribution_from_calls(
            0.05,
            ReplicationSupport::new(0.02, 0.08).expect("support"),
            &[(0.05, 0.015)],
        )
        .expect("chord distribution");
        assert_eq!(dist.atoms.len(), 3);
        assert!((dist.atoms[0].mass - 0.5).abs() < 1e-15);
        assert!((dist.atoms[1].mass - 0.0).abs() < 1e-15);
        assert!((dist.atoms[2].mass - 0.5).abs() < 1e-15);

        let report = crate::cms_option::replication_pricer::normalize_payment_measure(
            &dist,
            &[(0.5, 0.5)],
            2.0,
            1.0,
            0.97,
        )
        .expect("normalized report");
        assert!((report.normalizer - 42_025.0 / 42_016.0).abs() < 1e-14);
        assert!((report.payment_mean - 254.0 / 5_125.0).abs() < 1e-15);
        let call = report
            .option_price_undiscounted(0.05, OptionType::Call)
            .expect("call");
        let put = report
            .option_price_undiscounted(0.05, OptionType::Put)
            .expect("put");
        assert!((call - 303.0 / 20_500.0).abs() < 1e-15);
        assert!((put - 78.0 / 5_125.0).abs() < 1e-15);
        assert!((call - put - (report.payment_mean - 0.05)).abs() < 1e-15);

        // On notional 1,000,000, accrual 0.5, df_pay 0.97:
        let pv = call * 0.97 * 0.5 * 1_000_000.0;
        assert!((pv - 7_168.536_585_365_854).abs() < 1e-8, "pv={pv}");
    }

    #[test]
    fn chord_replication_optionlet_honors_zero_vol_and_rejects_missing_support() {
        let surface = VolSurface::builder("CMS-ZERO-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[1.0, 2.0])
            .secondary_values(&[0.02, 0.06])
            .row(&[0.0, 0.0])
            .row(&[0.0, 0.0])
            .build()
            .expect("zero-vol Black surface");
        let inputs = CmsOptionletInputs {
            forward_rate: 0.04,
            time_to_fixing: 1.0,
            df_pay: 0.95,
            vol_surface: &surface,
            cms_tenor: 10.0,
            payments_per_year: 2.0,
            payment_delay: 0.25,
            fixed_schedule: None,
            support: ReplicationSupport::new(0.01, 0.10).expect("support"),
        };
        let report = evaluate_cms_optionlet_report(&inputs).expect("report");
        assert!(report.is_degenerate_zero_vol);
        assert_eq!(report.atom_count, 1);
        assert_eq!(report.payment_mean, 0.04);
        let call = replicated_cms_optionlet(&inputs, 0.03, OptionType::Call).expect("call");
        assert!((call - 0.95 * 0.01).abs() < 1e-15);
    }
}
