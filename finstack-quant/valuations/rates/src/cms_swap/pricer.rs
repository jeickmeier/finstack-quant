//! CMS swap pricer with convexity adjustment.
//!
//! Prices a CMS swap by:
//! 1. **CMS leg**: For each period, compute the forward CMS rate (par swap rate
//!    for the reference tenor), apply the Hagan (2003) convexity adjustment, add
//!    spread. A cap/floor is priced as the **embedded CMS caplet/floorlet**
//!    (Black-76 on the convexity-adjusted forward) — `min(R, cap) = R − caplet`,
//!    `max(R, floor) = R + floorlet` — not as a clamp on the mean rate, which
//!    would understate the optionality by Jensen's inequality.
//! 2. **Funding leg**: Fixed leg uses standard discounted cashflow; floating leg
//!    projects forward rates and discounts.
//!
//! The convexity adjustment is reused from the CMS option module.
//!
//! # Reference
//!
//! Hagan, P. S. (2003). "Convexity Conundrums: Pricing CMS Swaps, Caps, and Floors."
//! *Wilmott Magazine*, March, 38-44. `docs/REFERENCES.md#hagan-2003-cms-convexity`

use crate::cms_swap::types::CmsSwap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError,
};
use finstack_quant_valuations_core::results::ValuationResult;

/// Convexity-adjusted pricer for CMS swaps.
pub struct CmsSwapPricer;

impl CmsSwapPricer {
    /// Price the CMS swap with an adjustable convexity scale.
    ///
    /// `convexity_scale = 1.0` for full convexity, `0.0` for linear (no convexity).
    pub(crate) fn price_internal_with_convexity(
        &self,
        inst: &CmsSwap,
        market: &MarketContext,
        as_of: Date,
        convexity_scale: f64,
    ) -> Result<Money> {
        let npv = self.price_internal_with_convexity_raw(inst, market, as_of, convexity_scale)?;
        Money::from_model_value(npv, inst.notional.currency())
    }

    pub(crate) fn price_internal_with_convexity_raw(
        &self,
        inst: &CmsSwap,
        market: &MarketContext,
        as_of: Date,
        convexity_scale: f64,
    ) -> Result<f64> {
        inst.validate()?;
        let pv_cms = self.pv_cms_leg(inst, market, as_of, convexity_scale)?;
        let pv_funding = self.pv_funding_leg(inst, market, as_of)?;

        Ok(match inst.side {
            finstack_quant_valuations_core::instruments::PayReceive::Pay => {
                // Pay CMS, receive funding
                pv_funding - pv_cms
            }
            finstack_quant_valuations_core::instruments::PayReceive::Receive => {
                // Receive CMS, pay funding
                pv_cms - pv_funding
            }
        })
    }

    /// Compute PV of the CMS leg.
    fn pv_cms_leg(
        &self,
        inst: &CmsSwap,
        market: &MarketContext,
        as_of: Date,
        convexity_scale: f64,
    ) -> Result<f64> {
        let discount_curve = market.get_discount(inst.discount_curve_id.as_ref())?;

        let mut total_pv = 0.0;

        for (i, &fixing_date) in inst.fixing_dates.iter().enumerate() {
            let payment_date = inst.payment_dates[i];
            let accrual_fraction = inst.accrual_fractions[i];

            if payment_date <= as_of {
                continue;
            }

            let coupon_rate = cms_coupon_rate(
                inst,
                market,
                as_of,
                fixing_date,
                payment_date,
                convexity_scale,
            )?;
            let df_pay = discount_curve
                .as_ref()
                .df_between_dates(as_of, payment_date)?;

            total_pv += coupon_rate * accrual_fraction * df_pay * inst.notional.amount();
        }

        Ok(total_pv)
    }

    /// Compute PV of the funding leg (fixed or floating).
    fn pv_funding_leg(&self, inst: &CmsSwap, market: &MarketContext, as_of: Date) -> Result<f64> {
        let discount_curve = market.get_discount(inst.discount_curve_id.as_ref())?;

        let direction = match inst.side {
            finstack_quant_valuations_core::instruments::PayReceive::Pay => 1.0,
            finstack_quant_valuations_core::instruments::PayReceive::Receive => -1.0,
        };
        let mut pv = NeumaierAccumulator::new();
        for flow in inst
            .funding_leg_flows(market, as_of, false)?
            .iter()
            .filter(|flow| flow.get_date() > as_of)
        {
            let df = discount_curve
                .as_ref()
                .df_between_dates(as_of, flow.get_date())?;
            pv.add(direction * flow.get_amount().amount() * df)?;
        }
        pv.get_total()
    }
}

impl crate::cms_common::CmsConvexityPricing for CmsSwap {
    fn pv_with_convexity_scale(
        &self,
        market: &MarketContext,
        as_of: Date,
        convexity_scale: f64,
    ) -> Result<Money> {
        CmsSwapPricer.price_internal_with_convexity(self, market, as_of, convexity_scale)
    }
}

impl Pricer for CmsSwapPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::CmsSwap, ModelKey::Black76)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let cms = finstack_quant_valuations_core::pricer::expect_inst::<CmsSwap>(
            instrument,
            InstrumentType::CmsSwap,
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
        let cms = finstack_quant_valuations_core::pricer::expect_inst::<CmsSwap>(
            instrument,
            InstrumentType::CmsSwap,
        )?;
        Ok(self.price_internal_with_convexity_raw(cms, market, as_of, 1.0)?)
    }
}

/// CMS swap pricer using exact static replication (Andersen-Piterbarg §16.2).
///
/// Prices each CMS coupon's payment-measure expectation from the same
/// replication engine the [`CmsOption`] `StaticReplication` model uses, via
/// the model-free cap-floor parity at the forward:
///
/// ```text
/// E^{T_pay}[S] = F + (Caplet(F) − Floorlet(F)) / DF(T_pay)
/// ```
///
/// where `Caplet`/`Floorlet` use the shared normalized payment-to-annuity
/// mapping and smile-aware replication. Embedded
/// caps and floors on the coupon are priced with the same replicated
/// optionlets (smile-consistent), instead of the Hagan path's Black-76 on the
/// adjusted forward:
///
/// ```text
/// E[min(max(S + spread, floor), cap)]
/// = E[S] + spread − Caplet(cap − spread)/DF + Floorlet(floor − spread)/DF
/// ```
///
/// Seasoned (fixed-but-unpaid) coupons are valued off recorded fixings,
/// identically to the Hagan pricer. Registered under
/// `ModelKey::StaticReplication`; the first-order Hagan pricer remains the
/// `Black76` default. Prefer this model for CMS tenors > 10Y or high-vol
/// regimes, where first-order Hagan understates the coupon by 5–10 bp (see
/// the module-level "Accuracy Limitation" note in
/// [`cms_swap`](crate::cms_swap)).
///
/// # Errors
///
/// Like the [`CmsOption`] replication pricer, a non-positive forward swap
/// rate is a hard error (the lognormal replication integrand is undefined);
/// use the Hagan/Bachelier path for negative-rate regimes.
///
/// [`CmsOption`]: crate::cms_option::CmsOption
pub struct CmsSwapReplicationPricer;

impl CmsSwapReplicationPricer {
    /// Core pricing: replicated CMS leg minus/plus funding leg by side.
    pub(crate) fn price_internal(
        &self,
        inst: &CmsSwap,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        let npv = self.price_internal_raw(inst, market, as_of)?;
        Money::from_model_value(npv, inst.notional.currency())
    }

    pub(crate) fn price_internal_raw(
        &self,
        inst: &CmsSwap,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        inst.validate()?;
        let pv_cms = self.pv_cms_leg_replication(inst, market, as_of)?;
        let pv_funding = CmsSwapPricer.pv_funding_leg(inst, market, as_of)?;

        Ok(match inst.side {
            finstack_quant_valuations_core::instruments::PayReceive::Pay => pv_funding - pv_cms,
            finstack_quant_valuations_core::instruments::PayReceive::Receive => pv_cms - pv_funding,
        })
    }

    /// PV of the CMS leg with each coupon's expected rate from static
    /// replication (cap-floor parity at the forward; embedded cap/floor via
    /// replicated optionlets at their contractual strikes).
    fn pv_cms_leg_replication(
        &self,
        inst: &CmsSwap,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        use crate::cms_option::replication_pricer::{CmsOptionletInputs, replicated_cms_optionlet};
        use finstack_quant_models::types::OptionType;

        let discount_curve = market.get_discount(inst.discount_curve_id.as_ref())?;
        let vol_surface = market.get_surface(inst.vol_surface_id.as_str())?;
        vol_surface.require_secondary_axis(
            finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
        )?;
        // Fixed-leg payments per year of the reference swap, matching the
        // Hagan path's frequency argument.
        let payments_per_year = inst.reference_swap().payments_per_year()?;

        let mut total_pv = 0.0;
        for (i, &fixing_date) in inst.fixing_dates.iter().enumerate() {
            let payment_date = inst.payment_dates[i];
            let accrual_fraction = inst.accrual_fractions[i];

            if payment_date <= as_of {
                continue;
            }
            let df_pay = discount_curve
                .as_ref()
                .df_between_dates(as_of, payment_date)?;

            // Seasoned coupon: known rate off the recorded fixing — identical
            // to the Hagan pricer's seasoned branch (convexity scale is
            // irrelevant on a known rate).
            if crate::cms_common::cms_fixing_published(
                market,
                as_of,
                fixing_date,
                inst.cms_fixing_index_id.as_ref(),
            ) {
                let coupon_rate =
                    cms_coupon_rate(inst, market, as_of, fixing_date, payment_date, 0.0)?;
                total_pv += coupon_rate * accrual_fraction * df_pay * inst.notional.amount();
                continue;
            }

            let (forward_rate, time_to_fixing) =
                cms_forward_and_ttf(inst, market, as_of, fixing_date)?;
            if forward_rate <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Forward swap rate {forward_rate:.6} is non-positive for fixing date \
                     {fixing_date}; static replication requires positive forwards — use the \
                     Black76 (Hagan/Bachelier) model for negative-rate regimes"
                )));
            }

            let inputs = CmsOptionletInputs {
                forward_rate,
                time_to_fixing,
                df_pay,
                vol_surface: vol_surface.as_ref(),
                cms_tenor: inst.cms_tenor.to_years_approx(),
                payments_per_year,
                payment_delay: crate::cms_common::signed_act365f_year_fraction(
                    inst.reference_swap().reference_swap_start(fixing_date)?,
                    payment_date,
                )?,
            };
            let caplet = |k: f64| replicated_cms_optionlet(&inputs, k, OptionType::Call);
            let floorlet = |k: f64| replicated_cms_optionlet(&inputs, k, OptionType::Put);

            // Payment-measure expected CMS rate via parity at K = F.
            let expected_cms =
                forward_rate + (caplet(forward_rate)? - floorlet(forward_rate)?) / df_pay;

            // Coupon rate with spread and smile-consistent embedded cap/floor.
            let cms_spread = inst.cms_spread_rate()?;
            let mut coupon_rate = expected_cms + cms_spread;
            if let Some(cap) = inst.cms_cap {
                coupon_rate -= caplet(cap - cms_spread)? / df_pay;
            }
            if let Some(floor) = inst.cms_floor {
                coupon_rate += floorlet(floor - cms_spread)? / df_pay;
            }

            total_pv += coupon_rate * accrual_fraction * df_pay * inst.notional.amount();
        }

        Ok(total_pv)
    }
}

impl Pricer for CmsSwapReplicationPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::CmsSwap, ModelKey::StaticReplication)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let cms = finstack_quant_valuations_core::pricer::expect_inst::<CmsSwap>(
            instrument,
            InstrumentType::CmsSwap,
        )?;

        let pv = self.price_internal(cms, market, as_of)?;

        Ok(ValuationResult::stamped(cms.id(), as_of, pv))
    }

    fn price_raw_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
        let cms = finstack_quant_valuations_core::pricer::expect_inst::<CmsSwap>(
            instrument,
            InstrumentType::CmsSwap,
        )?;
        Ok(self.price_internal_raw(cms, market, as_of)?)
    }
}

/// Expected CMS coupon rate for one CMS leg period.
///
/// This is shared by `CmsSwapPricer::pv_cms_leg` and `CmsSwap::cms_leg_flows`
/// so seasoned fixings, negative-rate behavior, convexity adjustment, and
/// embedded cap/floor optionality cannot drift across valuation and cashflow
/// export.
pub(super) fn cms_coupon_rate(
    inst: &CmsSwap,
    market: &MarketContext,
    as_of: Date,
    fixing_date: Date,
    payment_date: Date,
    convexity_scale: f64,
) -> Result<f64> {
    let vol_surface = market.get_surface(inst.vol_surface_id.as_str())?;
    vol_surface.require_secondary_axis(
        finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
    )?;

    // Seasoned coupon: the CMS rate has been published. Value it off the
    // recorded fixing — never re-project from the live curve, which books
    // phantom P&L. The rate is known, so there is no convexity adjustment and
    // embedded cap/floor optionality collapses to intrinsic (time_to_fixing=0).
    if crate::cms_common::cms_fixing_published(
        market,
        as_of,
        fixing_date,
        inst.cms_fixing_index_id.as_ref(),
    ) {
        let observed = crate::cms_common::historical_cms_fixing(
            market,
            inst.cms_fixing_index_id.as_ref(),
            &inst.forward_curve_id,
            inst.index_id.as_ref(),
            fixing_date,
        )?;
        return apply_cms_cap_floor(
            observed,
            inst.cms_spread_rate()?,
            inst.cms_cap,
            inst.cms_floor,
            &vol_surface,
            0.0,
        );
    }

    let (forward_swap_rate, time_to_fixing) =
        cms_forward_and_ttf(inst, market, as_of, fixing_date)?;

    if time_to_fixing > 0.0 {
        vol_surface.require_quote_type(
            finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
        )?;
        if forward_swap_rate <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "lognormal CMS convexity adjustment requires positive forward".to_owned(),
            ));
        }
    }
    let adj = if time_to_fixing > 0.0 {
        crate::cms_option::pricer::convexity_adjustment(
            finstack_quant_models::volatility::get_surface_vol_clamped(
                &vol_surface,
                time_to_fixing.max(0.0),
                forward_swap_rate,
            )?,
            time_to_fixing,
            inst.cms_tenor.to_years_approx(),
            forward_swap_rate,
            inst.reference_swap().payments_per_year()?,
            crate::cms_common::signed_act365f_year_fraction(
                inst.reference_swap().reference_swap_start(fixing_date)?,
                payment_date,
            )?,
        ) * convexity_scale
    } else {
        0.0
    };

    apply_cms_cap_floor(
        forward_swap_rate + adj,
        inst.cms_spread_rate()?,
        inst.cms_cap,
        inst.cms_floor,
        &vol_surface,
        time_to_fixing,
    )
}

/// Forward swap rate of the CMS reference swap and calendar time to fixing
/// (ACT/365F vol axis) for one CMS fixing date.
///
/// The single convention-resolution and curve path shared by the Hagan
/// convexity pricer ([`cms_coupon_rate`]) and the static-replication pricer
/// ([`CmsSwapReplicationPricer`]), so the two models can never disagree on
/// the underlying forward.
pub(super) fn cms_forward_and_ttf(
    inst: &CmsSwap,
    market: &MarketContext,
    as_of: Date,
    fixing_date: Date,
) -> Result<(f64, f64)> {
    let swap_tenor_months =
        crate::cms_common::cms_tenor_months(inst.cms_tenor, "CmsSwap cms_tenor")?;
    let (_, forward_swap_rate) =
        inst.reference_swap()
            .forward_at_fixing(market, as_of, fixing_date, swap_tenor_months)?;

    // Calendar time for the vol axis: ACT/365F, not the accrual day count.
    let time_to_fixing =
        DayCount::Act365F.year_fraction(as_of, fixing_date, DayCountContext::default())?;

    Ok((forward_swap_rate, time_to_fixing))
}

/// Compute the option-adjusted expected coupon rate for a capped/floored CMS
/// coupon.
///
/// Given the convexity-adjusted CMS forward and an optional spread, applies
/// the embedded cap and/or floor as Black-76 options on the CMS rate
/// (Hagan 2003):
///
/// ```text
///   min(R, cap)   = R − caplet    ⇒ coupon_rate -= caplet
///   max(R, floor) = R + floorlet  ⇒ coupon_rate += floorlet
/// ```
///
/// where `R = adjusted_forward + cms_spread`. Returns the option-adjusted
/// coupon rate.
///
/// This is the single authoritative implementation shared by both
/// [`CmsSwapPricer::pv_cms_leg`] and `CmsSwap::cms_leg_flows` so that the
/// two paths cannot drift apart.
pub(super) fn apply_cms_cap_floor(
    adjusted_forward: f64,
    cms_spread: f64,
    cap: Option<f64>,
    floor: Option<f64>,
    vol_surface: &finstack_quant_core::market_data::surfaces::VolSurface,
    time_to_fixing: f64,
) -> Result<f64> {
    let mut coupon_rate = adjusted_forward + cms_spread;

    if let Some(cap) = cap {
        // E[min(R, cap)] = E[R] − E[(R − cap)⁺]; the CMS caplet pays
        // (cms_rate − (cap − spread))⁺.
        let cap_strike = cap - cms_spread;
        let caplet = cms_embedded_option_value(
            adjusted_forward,
            cap_strike,
            vol_surface,
            time_to_fixing,
            finstack_quant_models::types::OptionType::Call,
        )?;
        coupon_rate -= caplet;
    }
    if let Some(floor) = floor {
        // E[max(R, floor)] = E[R] + E[(floor − R)⁺]; the CMS floorlet pays
        // ((floor − spread) − cms_rate)⁺.
        let floor_strike = floor - cms_spread;
        let floorlet = cms_embedded_option_value(
            adjusted_forward,
            floor_strike,
            vol_surface,
            time_to_fixing,
            finstack_quant_models::types::OptionType::Put,
        )?;
        coupon_rate += floorlet;
    }

    Ok(coupon_rate)
}

/// Undiscounted value of an embedded CMS caplet / floorlet on the
/// convexity-adjusted CMS forward (Hagan 2003 first-order, Black-76).
///
/// Used to price the optionality of a capped / floored CMS coupon — see the
/// Jensen note in [`CmsSwapPricer::pv_cms_leg`]. The forward passed in is the
/// **convexity-adjusted** CMS forward (the payment-measure martingale forward);
/// the smile vol is taken at `strike`.
///
/// Returns intrinsic after fixing. Before fixing, quote metadata and the Black
/// model domain are checked; incompatible inputs are returned as errors.
pub(super) fn cms_embedded_option_value(
    adjusted_forward: f64,
    strike: f64,
    vol_surface: &finstack_quant_core::market_data::surfaces::VolSurface,
    time_to_fixing: f64,
    option_type: finstack_quant_models::types::OptionType,
) -> Result<f64> {
    use crate::vol_resolution::ResolvedVolatility;
    use finstack_quant_models::closed_form::black76_price;
    use finstack_quant_models::types::OptionType;
    use finstack_quant_models::volatility::VolatilityConvention;
    use finstack_quant_valuations_core::instruments::pricing::volatility::validate_sigma;
    if time_to_fixing <= 0.0 {
        return Ok(match option_type {
            OptionType::Call => (adjusted_forward - strike).max(0.0),
            OptionType::Put => (strike - adjusted_forward).max(0.0),
        });
    }
    if strike <= 0.0 {
        if !adjusted_forward.is_finite() || adjusted_forward <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Black CMS embedded option requires positive forward, got {adjusted_forward}"
            )));
        }
        return Ok(match option_type {
            OptionType::Call => adjusted_forward - strike,
            OptionType::Put => 0.0,
        });
    }
    vol_surface.require_quote_type(
        finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
    )?;
    let sigma = validate_sigma(finstack_quant_models::volatility::get_surface_vol_clamped(
        vol_surface,
        time_to_fixing,
        strike,
    )?)?;
    let quote = ResolvedVolatility {
        sigma,
        convention: VolatilityConvention::Lognormal,
    };
    let (forward, strike) = quote.model_rates(adjusted_forward, strike)?;
    black76_price(forward, strike, sigma, time_to_fixing, option_type)
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
