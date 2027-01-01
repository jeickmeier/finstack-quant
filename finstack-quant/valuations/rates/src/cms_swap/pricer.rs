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
    fn pv_with_convexity_scale_raw(
        &self,
        market: &MarketContext,
        as_of: Date,
        convexity_scale: f64,
    ) -> Result<f64> {
        CmsSwapPricer.price_internal_with_convexity_raw(self, market, as_of, convexity_scale)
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

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let cms = finstack_quant_valuations_core::pricer::expect_inst::<CmsSwap>(
            instrument,
            InstrumentType::CmsSwap,
        )?;
        Ok((
            self.price_internal_with_convexity_raw(cms, market, as_of, 1.0)?,
            cms.notional.currency(),
        ))
    }
}

/// CMS swap pricer using finite-support piecewise-linear call-price chord
/// replication with normalized dated payment-measure weighting.
///
/// Prices each live CMS coupon directly under the normalized payment-measure
/// atom distribution shared with [`CmsOption`](crate::cms_option::CmsOption)
/// `StaticReplication`. Seasoned (published-fixing) coupons are valued off
/// recorded fixings without requiring volatility or support inputs.
pub struct CmsSwapReplicationPricer;

impl CmsSwapReplicationPricer {
    /// Core pricing with explicit authored finite support `[L, U]`.
    ///
    /// # Arguments
    ///
    /// * `inst` - CMS swap instrument.
    /// * `market` - Market context supplying curves, vol surface, and fixings.
    /// * `as_of` - Valuation date.
    /// * `support` - Authored finite support endpoints `0 < L < F < U`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if any live coupon fails chord-law validation
    /// or a required fixing is missing.
    pub fn price_with_support(
        &self,
        inst: &CmsSwap,
        market: &MarketContext,
        as_of: Date,
        support: crate::cms_option::replication_pricer::ReplicationSupport,
    ) -> Result<Money> {
        let npv = self.price_with_support_raw(inst, market, as_of, Some(support))?;
        Money::from_model_value(npv, inst.notional.currency())
    }

    /// Raw signed PV with optional explicit finite support (required if any
    /// CMS period remains live).
    pub(crate) fn price_with_support_raw(
        &self,
        inst: &CmsSwap,
        market: &MarketContext,
        as_of: Date,
        support: Option<crate::cms_option::replication_pricer::ReplicationSupport>,
    ) -> Result<f64> {
        inst.validate()?;
        let pv_cms = self.pv_cms_leg_replication(inst, market, as_of, support)?;
        let pv_funding = CmsSwapPricer.pv_funding_leg(inst, market, as_of)?;

        Ok(match inst.side {
            finstack_quant_valuations_core::instruments::PayReceive::Pay => pv_funding - pv_cms,
            finstack_quant_valuations_core::instruments::PayReceive::Receive => pv_cms - pv_funding,
        })
    }

    /// Core pricing without supplied support (succeeds when all remaining
    /// periods are seasoned/settled; errors on live coupons requiring authored
    /// finite support).
    #[cfg(test)]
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
        self.price_with_support_raw(inst, market, as_of, inst.replication_support)
    }

    /// Compute the replicated expected CMS coupon rate for one period using
    /// the finite-support chord law.
    pub(crate) fn replicated_coupon_rate(
        inst: &CmsSwap,
        market: &MarketContext,
        as_of: Date,
        fixing_date: Date,
        payment_date: Date,
        support: Option<crate::cms_option::replication_pricer::ReplicationSupport>,
    ) -> Result<f64> {
        use crate::cms_option::replication_pricer::{
            CmsOptionletInputs, evaluate_cms_optionlet_report,
        };
        let cms_spread = inst.cms_spread_rate()?;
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
            let mut coupon = observed + cms_spread;
            if let Some(cap) = inst.cms_cap {
                coupon = coupon.min(cap);
            }
            if let Some(floor) = inst.cms_floor {
                coupon = coupon.max(floor);
            }
            return Ok(coupon);
        }

        if let (Some(floor), Some(cap)) = (inst.cms_floor, inst.cms_cap)
            && floor >= cap
        {
            if floor > cap {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CMS coupon floor ({floor}) must not exceed cap ({cap})"
                )));
            }
            return Ok(floor);
        }

        let vol_surface = market.get_surface(inst.vol_surface_id.as_str())?;
        vol_surface.require_secondary_axis(
            finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
        )?;
        vol_surface.require_quote_type(
            finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
        )?;

        let authored_support = support.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "CMS swap static replication requires explicit finite support endpoints \
                 0 < L < F < U for live coupons"
                    .into(),
            )
        })?;

        let discount_curve = market.get_discount(inst.discount_curve_id.as_ref())?;
        let df_pay = discount_curve
            .as_ref()
            .df_between_dates(as_of, payment_date)?;

        let (forward_rate, time_to_fixing) = cms_forward_and_ttf(inst, market, as_of, fixing_date)?;
        if !forward_rate.is_finite() || forward_rate <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Forward swap rate {forward_rate:.6} is non-positive for fixing date \
                 {fixing_date}; CMS finite-support replication requires positive forwards"
            )));
        }
        if time_to_fixing <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Unpublished CMS fixing on {fixing_date} has non-positive time to fixing \
                 {time_to_fixing}; live replication requires a strictly positive remaining interval"
            )));
        }

        let reference_swap = inst.reference_swap();
        let tenor_months =
            crate::cms_common::cms_tenor_months(inst.cms_tenor, "CmsSwap cms_tenor")?;
        let (swap_start, fixed_schedule) =
            reference_swap.fixed_schedule_times(fixing_date, tenor_months)?;
        let payments_per_year = reference_swap.payments_per_year()?;
        let payment_delay =
            crate::cms_common::signed_act365f_year_fraction(swap_start, payment_date)?;

        let report = evaluate_cms_optionlet_report(&CmsOptionletInputs {
            forward_rate,
            time_to_fixing,
            df_pay,
            vol_surface: vol_surface.as_ref(),
            cms_tenor: inst.cms_tenor.to_years_approx(),
            payments_per_year,
            payment_delay,
            fixed_schedule: Some(&fixed_schedule),
            support: authored_support,
        })?;
        report.coupon_rate(cms_spread, inst.cms_cap, inst.cms_floor)
    }

    /// PV of the CMS leg with each coupon's expected rate from finite-support
    /// chord replication.
    fn pv_cms_leg_replication(
        &self,
        inst: &CmsSwap,
        market: &MarketContext,
        as_of: Date,
        support: Option<crate::cms_option::replication_pricer::ReplicationSupport>,
    ) -> Result<f64> {
        let discount_curve = market.get_discount(inst.discount_curve_id.as_ref())?;
        let mut total_pv = NeumaierAccumulator::new();
        for (i, &fixing_date) in inst.fixing_dates.iter().enumerate() {
            let payment_date = inst.payment_dates[i];
            let accrual_fraction = inst.accrual_fractions[i];
            if payment_date <= as_of {
                continue;
            }
            let df_pay = discount_curve
                .as_ref()
                .df_between_dates(as_of, payment_date)?;
            let coupon_rate = Self::replicated_coupon_rate(
                inst,
                market,
                as_of,
                fixing_date,
                payment_date,
                support,
            )?;
            total_pv.add(coupon_rate * accrual_fraction * df_pay * inst.notional.amount())?;
        }
        total_pv.get_total()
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

        let npv = self.price_internal_raw(cms, market, as_of)?;
        let pv = Money::from_model_value(npv, cms.notional.currency())?;

        Ok(ValuationResult::stamped(cms.id(), as_of, pv))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let cms = finstack_quant_valuations_core::pricer::expect_inst::<CmsSwap>(
            instrument,
            InstrumentType::CmsSwap,
        )?;
        Ok((
            self.price_internal_raw(cms, market, as_of)?,
            cms.notional.currency(),
        ))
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
        let reference_swap = inst.reference_swap();
        let tenor_months =
            crate::cms_common::cms_tenor_months(inst.cms_tenor, "CmsSwap cms_tenor")?;
        let (swap_start, fixed_schedule) =
            reference_swap.fixed_schedule_times(fixing_date, tenor_months)?;
        let delay = crate::cms_common::signed_act365f_year_fraction(swap_start, payment_date)?;
        let atm_vol = finstack_quant_models::volatility::get_surface_vol_clamped(
            &vol_surface,
            time_to_fixing.max(0.0),
            forward_swap_rate,
        )?;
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
            * convexity_scale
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

    if let (Some(fl), Some(c)) = (floor, cap) {
        if fl > c {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CMS coupon floor ({fl}) must not exceed cap ({c})"
            )));
        }
        if fl >= c {
            return Ok(fl);
        }
    }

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

    // Reject incoherent smile results that leave contractual collar bounds
    // instead of reporting or clipping the coupon (Rec 11 clause 7).
    let scale = 1.0_f64
        .max(adjusted_forward.abs())
        .max(cms_spread.abs())
        .max(coupon_rate.abs());
    let tol = 64.0 * f64::EPSILON * scale;
    if let Some(c) = cap
        && coupon_rate > c + tol
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS adjusted-forward coupon {coupon_rate} exceeds contractual cap {c}; \
             check smile coherence"
        )));
    }
    if let Some(fl) = floor
        && coupon_rate < fl - tol
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMS adjusted-forward coupon {coupon_rate} falls below contractual floor {fl}; \
             check smile coherence"
        )));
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
