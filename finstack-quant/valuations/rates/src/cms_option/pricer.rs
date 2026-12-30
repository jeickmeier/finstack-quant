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

            // Convexity adjustment using Hagan (2003) formula with the ATM vol.
            let raw_convexity_adj = if time_to_fixing > 0.0 {
                convexity_adjustment(
                    atm_vol,
                    time_to_fixing,
                    inst.cms_tenor.to_years_approx(),
                    forward_swap_rate,
                    reference_swap.payments_per_year()?,
                    crate::cms_common::signed_act365f_year_fraction(swap_start, payment_date)?,
                )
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
    fn pv_with_convexity_scale(
        &self,
        market: &MarketContext,
        as_of: Date,
        convexity_scale: f64,
    ) -> Result<Money> {
        CmsOptionPricer.price_internal_with_convexity(self, market, as_of, convexity_scale)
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

    fn price_raw_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
        let cms = finstack_quant_valuations_core::pricer::expect_inst::<CmsOption>(
            instrument,
            InstrumentType::CmsOption,
        )?;
        Ok(self.price_internal_with_convexity_raw(cms, market, as_of, 1.0)?)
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
    use crate::cms_option::replication_pricer::{CmsOptionletInputs, replicated_cms_optionlet};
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
    fn first_order_mean_converges_to_normalized_replication_at_variance_order() {
        let f = 0.04;
        // Offline first-order means for each delay. The approximation error
        // should decay faster than the retained variance term.
        for (delay, targets) in [
            (0.0, [0.04001235235372513, 0.04000308808843128]),
            (0.25, [0.04001172490274473, 0.040002931225686184]),
            (5.0, [0.03999980333411728, 0.03999995083352932]),
        ] {
            let errors: Vec<f64> = [0.04, 0.02]
                .into_iter()
                .zip(targets)
                .map(|(vol, approximate)| {
                    let surface = VolSurface::builder("CMS-CONVERGENCE")
                        .secondary_axis(VolSurfaceAxis::Strike)
                        .quote_type(VolQuoteType::BlackLognormal)
                        .interpolation_mode(VolInterpolationMode::Vol)
                        .expiries(&[1.0, 2.0])
                        .secondary_values(&[0.01, 0.08])
                        .row(&[vol, vol])
                        .row(&[vol, vol])
                        .build()
                        .expect("flat Black surface");
                    let inputs = CmsOptionletInputs {
                        forward_rate: f,
                        time_to_fixing: 1.0,
                        df_pay: 1.0,
                        vol_surface: &surface,
                        cms_tenor: 10.0,
                        payments_per_year: 2.0,
                        payment_delay: delay,
                    };
                    let mean = replicated_cms_optionlet(&inputs, 0.0, OptionType::Call)
                        .expect("positive-rate mean");
                    (mean - approximate).abs()
                })
                .collect();
            // Halving volatility quarters the retained variance term; the
            // omitted higher-order terms must decay materially faster.
            assert!(
                errors[1] < errors[0] * 0.15 + 1e-12,
                "delay={delay}: {errors:?}"
            );
        }
    }
    #[test]
    fn replication_matches_independent_lognormal_density_grid_and_tail_limits() {
        // Independent Simpson integrals of the normalized payment-measure
        // lognormal density, split at the strike. For each strike the three
        // unit PVs use (steps, standard deviations) = (256,8), (512,10),
        // (1024,12). Budget is 0.1 bp of coupon notional times accrual.
        let budget = 1e-5;
        for (vol, expiry, tenor, delay, rows) in [
            (
                0.2,
                1.0,
                2.0,
                0.25,
                [
                    (
                        0.01,
                        [
                            0.027357557111815846,
                            0.027357557111815894,
                            0.027357557111815933,
                        ],
                    ),
                    (
                        0.04,
                        [
                            0.002932830389426164,
                            0.002932830352638281,
                            0.002932830346811423,
                        ],
                    ),
                    (
                        0.08,
                        [7.187943963886e-7, 7.187945202741997e-7, 7.18794558977669e-7],
                    ),
                ],
            ),
            (
                0.2,
                1.0,
                30.0,
                5.0,
                [
                    (
                        0.01,
                        [
                            0.027723683446403944,
                            0.027723683446404034,
                            0.027723683446403986,
                        ],
                    ),
                    (
                        0.04,
                        [
                            0.003142858517001519,
                            0.003142858480513566,
                            0.003142858474734183,
                        ],
                    ),
                    (
                        0.08,
                        [
                            9.012522631003313e-7,
                            9.012524084442744e-7,
                            9.012524538449778e-7,
                        ],
                    ),
                ],
            ),
            (
                0.6,
                5.0,
                2.0,
                0.25,
                [
                    (
                        0.01,
                        [
                            0.035942433702134825,
                            0.03594243376237217,
                            0.03594243376521906,
                        ],
                    ),
                    (
                        0.04,
                        [
                            0.024622624208536215,
                            0.02462262413631828,
                            0.024622624117061936,
                        ],
                    ),
                    (
                        0.08,
                        [
                            0.017704510536728148,
                            0.017704510502175017,
                            0.017704510488355505,
                        ],
                    ),
                ],
            ),
            (
                0.6,
                5.0,
                30.0,
                5.0,
                [
                    (
                        0.01,
                        [
                            0.03805261907159938,
                            0.03805261911240544,
                            0.038052619118563294,
                        ],
                    ),
                    (
                        0.04,
                        [
                            0.02471385065283258,
                            0.02471385059177344,
                            0.024713850581415325,
                        ],
                    ),
                    (
                        0.08,
                        [
                            0.015564746512379074,
                            0.015564746362180547,
                            0.01556474633482917,
                        ],
                    ),
                ],
            ),
            (
                0.8,
                10.0,
                2.0,
                0.25,
                [
                    (
                        0.01,
                        [
                            0.20206135770044215,
                            0.20206421532180202,
                            0.20206421538082855,
                        ],
                    ),
                    (
                        0.04,
                        [0.19726857635107714, 0.197271433952705, 0.19727143400818278],
                    ),
                    (
                        0.08,
                        [
                            0.19343562547499918,
                            0.19343848309865733,
                            0.19343848315825335,
                        ],
                    ),
                ],
            ),
            (
                0.8,
                10.0,
                30.0,
                5.0,
                [
                    (
                        0.01,
                        [
                            0.023586281196292396,
                            0.023586281241512748,
                            0.023586281249234342,
                        ],
                    ),
                    (
                        0.04,
                        [
                            0.017811065558153427,
                            0.017811065721294227,
                            0.01781106575131446,
                        ],
                    ),
                    (
                        0.08,
                        [
                            0.013234710112673333,
                            0.013234710130197336,
                            0.013234710133374645,
                        ],
                    ),
                ],
            ),
        ] {
            let surface = VolSurface::builder("DENSITY-REFERENCE")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[expiry])
                .secondary_values(&[0.001, 1.0])
                .row(&[vol, vol])
                .build()
                .unwrap();
            let inputs = CmsOptionletInputs {
                forward_rate: 0.04,
                time_to_fixing: expiry,
                df_pay: 0.91,
                vol_surface: &surface,
                cms_tenor: tenor,
                payments_per_year: 2.0,
                payment_delay: delay,
            };
            for (strike, references) in rows {
                let actual = replicated_cms_optionlet(&inputs, strike, OptionType::Call).unwrap();
                for reference in references {
                    assert!(
                        (actual - reference).abs() < budget,
                        "vol={vol}, expiry={expiry}, tenor={tenor}, delay={delay}, strike={strike}: actual={actual}, reference={reference}"
                    );
                }
            }
        }
    }
}
