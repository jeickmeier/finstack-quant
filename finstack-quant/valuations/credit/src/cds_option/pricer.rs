//! Dated CDS option valuation, volatility resolution and inversion.

use super::spread_quadrature;
use crate::cds::CreditDefaultSwap;
use crate::cds_option::CdsOption;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;

/// Price the CDS option at `as_of` under its resolved spread convention.
#[tracing::instrument(skip(option, curves), fields(instrument_id = %option.id, as_of = %as_of))]
pub(crate) fn npv(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> Result<Money> {
    Money::from_model_value(npv_raw(option, curves, as_of)?, option.notional.currency())
}

pub(crate) fn npv_raw(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> Result<f64> {
    let value = unrounded_value(option, curves, as_of)?;
    if !value.is_finite() {
        return Err(Error::Validation(
            "nonfinite CDS option holder value".into(),
        ));
    }
    Ok(value)
}

fn unrounded_value(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> Result<f64> {
    if let Some(outcome) = &option.outcome {
        return outcome.value_raw(option, curves, as_of);
    }
    ensure_valuation_not_after_expiry(option, as_of)?;
    if option.expiry == as_of {
        return Err(Error::Validation(
            "CDS option at expiry requires confirmed exercise and settlement state".into(),
        ));
    }
    if option.depleted() {
        let cds = synthetic_underlying_cds(option, as_of)?;
        let exercise = spread_quadrature::Exercise::for_risk(option, &cds, curves, as_of)?;
        return Ok(exercise.reprice(option, &cds, curves, as_of)?.value);
    }
    let sigma = resolve_sigma(option, curves, as_of)?;
    let cds = synthetic_underlying_cds(option, as_of)?;
    spread_quadrature::npv_raw(option, &cds, curves, sigma, as_of)
}

/// Resolve the exercise terms once for valuation-only risk. No credit
/// recalibration recipe is needed to differentiate the cash target.
pub(super) fn live_context(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> Result<Option<spread_quadrature::ForwardCdsContext>> {
    if option.outcome.is_some() {
        return Ok(None);
    }
    ensure_valuation_not_after_expiry(option, as_of)?;
    if option.expiry == as_of || option.depleted() {
        return Ok(None);
    }
    let sigma = resolve_sigma(option, curves, as_of)?;
    let cds = synthetic_underlying_cds(option, as_of)?;
    let disc = curves.get_discount(&option.discount_curve_id)?;
    let hazard = curves.get_hazard(&option.credit_curve_id)?;
    spread_quadrature::ForwardCdsContext::build(option, &disc, &hazard, &cds, as_of, sigma)
        .map(Some)
}

/// Forward spread in basis points. The market convention includes front-end
/// losses, while the dated model quotes the clean delivered CDS.
pub(crate) fn forward_spread_bp(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> Result<f64> {
    ensure_valuation_not_after_expiry(option, as_of)?;
    let cds = synthetic_underlying_cds(option, as_of)?;
    if option.depleted() {
        return Err(Error::Validation(
            "No forward par quote for a depleted CDS index".into(),
        ));
    }
    spread_quadrature::forward_par_at_expiry_bp(option, &cds, curves, as_of)
}

/// Shorten the model diffusion clock by one day and recalibrate
/// the lognormal mean to the original settlement cash target.
#[tracing::instrument(skip(option, curves), fields(instrument_id = %option.id, as_of = %as_of))]
pub(super) fn theta(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> Result<super::estimate::Estimate> {
    if option.outcome.is_some() {
        return Ok(Default::default());
    }
    ensure_valuation_not_after_expiry(option, as_of)?;
    if as_of == option.expiry || option.depleted() {
        return Ok(Default::default());
    }
    let sigma = resolve_sigma(option, curves, as_of)?;
    let cds = synthetic_underlying_cds(option, as_of)?;
    spread_quadrature::theta(option, &cds, curves, sigma, as_of)
}

pub(super) fn ensure_valuation_not_after_expiry(
    option: &CdsOption,
    as_of: finstack_quant_core::dates::Date,
) -> Result<()> {
    if option.outcome.is_some() {
        return Err(Error::Validation(
            "Resolved CDS option has no live exercise model".into(),
        ));
    }
    if as_of > option.expiry {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CdsOption '{}' expired on {}; post-expiry valuation requires explicit exercise and settlement state",
            option.id, option.expiry
        )));
    }
    // The physical exercise boundary requires an explicit delivery record.
    if option.settlement == finstack_quant_valuations_core::instruments::SettlementType::Physical
        && as_of >= option.expiry
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CdsOption '{}' is physically settled and its expiry {} is at or \
             before valuation, requiring confirmed delivery",
            option.id, option.expiry
        )));
    }
    Ok(())
}

/// Solve for the implied lognormal volatility `σ` that reproduces
/// `target_price` under the spread quadrature pricer. Brent root finding uses the supported
/// interval of annual volatilities, including zero.
#[tracing::instrument(skip(option, curves), fields(instrument_id = %option.id, as_of = %as_of, target_price))]
pub(crate) fn implied_vol(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
    target_price: f64,
    premium_tolerance: f64,
    initial_guess: Option<f64>,
) -> Result<f64> {
    if !target_price.is_finite() || target_price < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "implied vol target price must be finite and non-negative, got {target_price}"
        )));
    }
    ensure_valuation_not_after_expiry(option, as_of)?;
    if !premium_tolerance.is_finite() || premium_tolerance <= 0.0 {
        return Err(Error::Validation(
            "CDS option premium tolerance must be finite and positive".into(),
        ));
    }
    if initial_guess.is_some_and(|v| !(0.0..=super::types::MAX_IMPLIED_VOL).contains(&v)) {
        return Err(Error::Validation(
            "CDS option initial volatility must be in [0, 5]".into(),
        ));
    }
    if option.depleted() {
        let price = npv_raw(option, curves, as_of)?;
        return Err(Error::Validation(
            if (price - target_price).abs() <= premium_tolerance {
                "CDS option volatility is not identifiable for a depleted index".into()
            } else {
                "implied vol target outside model bounds for depleted index".into()
            },
        ));
    }
    if option.expiry <= as_of {
        return Err(Error::Validation(
            "CDS option volatility is not identifiable at exercise".into(),
        ));
    }

    let cds = synthetic_underlying_cds(option, as_of)?;
    // The cash legs and the strike conversion are invariant to the model
    // volatility. Only the state calibration is repeated by the solver.
    let disc = curves.get_discount(&option.discount_curve_id)?;
    let hazard = curves.get_hazard(&option.credit_curve_id)?;
    let mut context =
        spread_quadrature::ForwardCdsContext::build(option, &disc, &hazard, &cds, as_of, 0.0)?;
    // Search outward in units of total log-spread deviation. Very large
    // spread states can have no par conversion when discounting makes
    // first-day default accrual exceed the clean rebate. A local bracket
    // avoids requiring such states for ordinary implied volatilities.
    let step = context
        .t_expiry
        .sqrt()
        .recip()
        .min(super::types::MAX_IMPLIED_VOL);
    let sensitive = context.volatility_sensitive()?;
    let mut sample = |sigma: f64| -> Result<(f64, f64)> {
        context.sigma = sigma;
        let estimate = context.estimate()?.scale(option.notional.amount())?;
        let premium = estimate.value;
        let allowance = estimate.allowance;
        if !premium.is_finite() || !allowance.is_finite() {
            return Err(Error::Validation(
                "Non-finite CDS option premium or allowance".into(),
            ));
        }
        Ok((premium - target_price, allowance))
    };
    let outside = || {
        Error::Validation(format!(
            "implied vol target outside model bounds: target={target_price}"
        ))
    };
    let (low, low_err) = sample(0.0)?;
    if low > low_err || (!sensitive && low.abs() > low_err) {
        return Err(outside());
    }
    if !sensitive {
        return Err(Error::Validation(
            "CDS option volatility is not identifiable for a flat premium".into(),
        ));
    }

    let mut lo = 0.0;
    let mut hi = initial_guess
        .filter(|g| *g > 0.0 && *g < step)
        .unwrap_or(step);
    let candidate = loop {
        let (high, high_err) = sample(hi)?;
        if high > high_err {
            if low.abs() <= low_err {
                break 0.0;
            }
            // Brent must never update a sign bracket from a residual
            // whose sign is unresolved. Stop that search at the sampled
            // coordinate and subject it to the same independent cash gate.
            let mut overlap = None;
            let root = BrentSolver::new(1e-10, 100)?.solve_in_bracket(
                |sigma| {
                    let (residual, allowance) = sample(sigma)?;
                    if residual.abs() <= allowance {
                        if residual.abs() + allowance <= premium_tolerance {
                            overlap = Some(sigma);
                        }
                        return Err(Error::Validation(format!(
                            "CDS option residual sign unresolved at {sigma}: {residual} ± {allowance}"
                        )));
                    }
                    Ok(residual)
                },
                lo,
                hi,
            );
            break match overlap {
                Some(sigma) => sigma,
                None => root?,
            };
        }
        if high < -high_err {
            if low.abs() <= low_err {
                return Err(Error::Validation(
                    "CDS option premium decreased below its zero-volatility value".into(),
                ));
            }
            lo = hi;
        } else if low < -low_err {
            break hi;
        }
        if hi >= super::types::MAX_IMPLIED_VOL {
            if high < -high_err {
                return Err(outside());
            }
            return Err(Error::Validation(
                "CDS option volatility bracket is unresolved".into(),
            ));
        }
        hi = (hi + step).min(super::types::MAX_IMPLIED_VOL);
    };
    // Independently reprice the actual returned coordinate, including endpoints.
    let (residual, allowance) = sample(candidate)?;
    if residual.abs() + allowance > premium_tolerance {
        return Err(Error::Validation(format!(
            "CDS option implied volatility does not resolve the premium tolerance {premium_tolerance} (residual {residual}, allowance {allowance})"
        )));
    }
    Ok(candidate)
}

/// Resolve the lognormal forward-spread model vol `σ` for the option under
/// the strict CDS-option volatility contract:
///
/// 1. The instrument-level
///    `instrument_pricing_overrides.market_quotes.implied_volatility` override has
///    highest precedence and needs no surface.
/// 2. Otherwise the `VolSurface` under `vol_surface_id` is evaluated with
///    `models::volatility::get_surface_vol(t_expiry, native_strike_coordinate)` — the decimal
///    spread for spread strikes, the percentage clean price (e.g. `107.0`)
///    for clean-price strikes. No clamped fallback: expiry or strike
///    extrapolation is an error.
/// 3. The surface must carry `VolSurfaceAxis::Strike` and
///    `VolQuoteType::BlackLognormal`. Stored values are lognormal
///    forward-spread model vols even when the strike axis is a clean price;
///    a price-point volatility is never interchangeable with a spread
///    volatility, and provider premiums must be inverted to model vol
///    before materializing a surface.
///
/// Enforces the `MAX_IMPLIED_VOL` ceiling on both paths.
pub(super) fn resolve_sigma(
    option: &CdsOption,
    curves: &MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> Result<f64> {
    use finstack_quant_core::market_data::surfaces::{VolQuoteType, VolSurfaceAxis};

    let sigma = if let Some(iv) = option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility
    {
        iv
    } else {
        let t = option.time_to_expiry(as_of)?;
        let strike = option.strike.native_surface_coordinate();
        let surface = curves.get_surface(option.vol_surface_id.as_str())?;
        if surface.secondary_axis() != VolSurfaceAxis::Strike {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CDS option '{}' volatility surface '{}' must use a strike \
                 secondary axis, got {:?}",
                option.id,
                option.vol_surface_id,
                surface.secondary_axis()
            )));
        }
        surface.require_quote_type(VolQuoteType::BlackLognormal)?;
        finstack_quant_models::volatility::get_surface_vol(&surface, t, strike)?
    };
    if !(0.0..=super::types::MAX_IMPLIED_VOL).contains(&sigma) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "implied_volatility {} must be finite, nonnegative and not exceed maximum {}",
            sigma,
            super::types::MAX_IMPLIED_VOL
        )));
    }
    Ok(sigma)
}

/// Build the synthetic underlying CDS that backs the option's forward
/// premium-leg risky annuity and protection-PV calculations. The synthetic
/// CDS uses Bloomberg CDSW conventions for the underlying (BloombergCdswClean
/// valuation convention, adjusted intermediate accrual dates, and unadjusted
/// maturity inclusive in the final ACT/360 period).
#[doc(hidden)]
pub fn synthetic_underlying_cds(
    option: &CdsOption,
    as_of: finstack_quant_core::dates::Date,
) -> Result<CreditDefaultSwap> {
    // The contractual coupon `c` of the underlying CDS — for CDX it is
    // 100 bp; for single-name SNAC it is the strike spread. Clean-price
    // strikes require an explicit coupon.
    let coupon_bp = option.effective_coupon_bp()?;

    // On depletion only the inception strike remains. Its dated conversion
    // is per unit of strike notional and requires no surviving hazard.
    let notional_scale = if option.depleted() {
        option
            .strike_index_factor
            .ok_or_else(|| Error::Validation("Missing CDS option strike factor".into()))?
    } else if option.underlying_is_index {
        option.index_factor
    } else {
        1.0
    };

    let mut cds = CreditDefaultSwap::from_convention(
        option.underlying_convention,
        coupon_bp,
        crate::cds::CdsTradeParams {
            id: option.id.to_owned(),
            notional: Money::new(
                option.notional.amount() * notional_scale,
                option.notional.currency(),
            )?,
            side: PayReceive::Pay,
            include_valuation_date_cashflows: false,
            start: option.effective_underlying_effective_date(as_of)?,
            end: option.underlying_maturity,
            recovery_rate: option.recovery_rate,
            discount_curve_id: option.discount_curve_id.to_owned(),
            credit_curve_id: option.credit_curve_id.to_owned(),
        },
    )?;

    // The option uses the same contractual coupon dates for the clean
    // delivered CDS and for quote replay on the original credit curve.
    cds.instrument_pricing_overrides.model_config =
        option.instrument_pricing_overrides.model_config.clone();
    cds.valuation_convention = CdsValuationConvention::BloombergCdswClean;
    // The fully dated option settles protection and accrued premium on
    // the convention's delayed payment date. The CDX market model pays
    // at default, as does a freshly constructed spot CDS.
    if !option.is_cdx_market() {
        cds.protection_leg.settlement_delay = CreditDefaultSwap::market_conventions(
            option.underlying_convention,
            option.notional.currency(),
        )?
        .settlement_days;
    }
    Ok(cds)
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use finstack_quant_valuations_core::instruments::SettlementType;
    use time::Duration;

    #[test]
    fn post_expiry_valuation_requires_explicit_settlement_state() {
        let option = CdsOption::example().expect("CDS option example");
        let as_of = option.expiry + Duration::days(1);
        let err = ensure_valuation_not_after_expiry(&option, as_of)
            .expect_err("post-expiry valuation must fail closed");
        assert!(err.to_string().contains("exercise and settlement state"));
    }

    #[test]
    fn physical_settlement_fails_at_and_after_exercise_boundary() {
        let mut option = CdsOption::example().expect("CDS option example");
        option.settlement = SettlementType::Physical;

        // Strictly before expiry: allowed.
        ensure_valuation_not_after_expiry(&option, option.expiry - Duration::days(1))
            .expect("pre-expiry physical valuation is supported");

        // At the exercise boundary: rejected (delivery is not modelled).
        let err = ensure_valuation_not_after_expiry(&option, option.expiry)
            .expect_err("physical valuation at expiry must fail closed");
        assert!(err.to_string().contains("physically settled"));

        let mut cash = CdsOption::example().expect("CDS option example");
        cash.settlement = SettlementType::Cash;
        let empty = MarketContext::new();
        assert!(npv(&cash, &empty, cash.expiry).is_err());
        cash.exercise_settlement_date = Some(cash.expiry + Duration::days(2));
        cash.outcome = Some(crate::cds_option::CdsOptionOutcome::Cash {
            amount: Money::from((5_000_i64, cash.notional.currency())),
        });
        let due = cash.expiry + Duration::days(2);
        assert_eq!(
            npv(&cash, &empty, due).expect("same-day exercise").amount(),
            5_000.0
        );
        assert!(npv(&cash, &empty, due + Duration::days(1)).is_err());
        cash.outcome = Some(crate::cds_option::CdsOptionOutcome::Settled);
        assert_eq!(npv(&cash, &empty, due).expect("settled cash").amount(), 0.0);
        option.outcome = Some(crate::cds_option::CdsOptionOutcome::Transferred);
        assert_eq!(
            npv(&option, &empty, option.expiry)
                .expect("transferred")
                .amount(),
            0.0
        );
    }
}

#[cfg(test)]
mod settlement_and_sigma_tests {
    use super::*;
    use crate::cds_option::CdsOptionStrike;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, DateExt, DayCount};
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::types::OptionType;
    use finstack_quant_valuations_core::instruments::SettlementType;
    use rust_decimal::Decimal;
    use time::macros::date;

    fn market(as_of: Date) -> MarketContext {
        let discount = DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F)
            .expect("flat discount curve");
        let hazard = HazardCurve::flat("HZ-SN", as_of, 0.02, 0.4, DayCount::Act365F)
            .expect("flat hazard curve");
        MarketContext::new()
            .insert(discount)
            .expect("insert discount curve")
            .insert(hazard)
            .expect("insert hazard curve")
    }

    fn spread_option(as_of: Date, settlement: SettlementType, vol: Option<f64>) -> CdsOption {
        let mut option = CdsOption::builder()
            .id(InstrumentId::new("CDSO-SETTLE"))
            .strike(CdsOptionStrike::Spread(Decimal::new(1, 2)))
            .option_type(OptionType::Call)
            .expiry(as_of.add_months(12).expect("valid date shift"))
            .underlying_maturity(as_of.add_months(60).expect("valid date shift"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .settlement(settlement)
            .recovery_rate(0.40)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .credit_curve_id(CurveId::new("HZ-SN"))
            .vol_surface_id(CurveId::new("CDSO-VOL"))
            .build()
            .expect("valid option");
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = vol;
        option
    }

    fn price_strike_option(as_of: Date) -> CdsOption {
        CdsOption::builder()
            .id(InstrumentId::new("CDSO-HY-SIGMA"))
            .strike(CdsOptionStrike::CleanPricePct(Decimal::new(1070, 1)))
            .option_type(OptionType::Call)
            .expiry(as_of.add_months(12).expect("valid date shift"))
            .underlying_maturity(as_of.add_months(60).expect("valid date shift"))
            .notional(Money::from((10_000_000_i64, Currency::USD)))
            .settlement(SettlementType::Cash)
            .recovery_rate(0.40)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .credit_curve_id(CurveId::new("HZ-SN"))
            .vol_surface_id(CurveId::new("CDSO-VOL"))
            .underlying_is_index(true)
            .index_factor(1.0)
            .strike_index_factor(1.0)
            .coupon_bp(Decimal::new(500, 0))
            .build()
            .expect("valid option")
    }

    fn price_surface() -> VolSurface {
        // Clean-price strike axis in percentage points; stored values are
        // lognormal forward-spread model vols.
        VolSurface::builder("CDSO-VOL")
            .expiries(&[0.25, 2.0])
            .secondary_values(&[100.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.30, 0.40])
            .row(&[0.30, 0.40])
            .build()
            .expect("price-coordinate surface")
    }

    fn spread_surface() -> VolSurface {
        VolSurface::builder("CDSO-VOL")
            .expiries(&[0.25, 2.0])
            .secondary_values(&[0.005, 0.015])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.32, 0.36])
            .row(&[0.32, 0.36])
            .build()
            .expect("spread-coordinate surface")
    }

    #[test]
    fn calendar_theta_rolls_to_cash_expiry_without_extrapolating_volatility() {
        use finstack_quant_core::dates::Tenor;
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;

        let as_of = date!(2025 - 01 - 01);
        let mkt = market(as_of).insert_surface(spread_surface());
        let mut option = spread_option(as_of, SettlementType::Cash, None);
        option.option_type = OptionType::Put;
        option.expiry = date!(2025 - 06 - 20);
        option.metric_pricing_overrides.theta_period = Some(Tenor::semi_annual());

        // A live option still needs an in-grid quote, even on its last day.
        let last_day = option.expiry - time::Duration::days(1);
        let err = npv(&option, &mkt, last_day).expect_err("surface starts at three months");
        assert!(err.to_string().contains("out of bounds"), "{err}");

        // A calendar roll cannot invent the exercise fixing.
        option
            .price_with_metrics(&mkt, as_of, &[MetricId::Theta], PricingOptions::default())
            .expect_err("calendar roll to unresolved exercise");
    }

    #[test]
    fn clean_price_exercise_applies_each_index_factor_and_loss_once() {
        let as_of = date!(2025 - 01 - 01);
        let mut option = price_strike_option(as_of);
        option.index_factor = 0.92;
        option.strike_index_factor = Some(0.98);
        option.realized_loss = 0.0234;
        option.coupon_bp = Some(Decimal::new(100, 0));
        // Equivalent live strikes must share a volatility input.
        option
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.35);
        let mkt = market(as_of);
        let exercised = npv(&option, &mkt, as_of).expect("index exercise");
        assert!(exercised.amount() > 0.0);

        // Equivalent contractual terms with the loss included in the clean strike.
        let mut adjusted = option.clone();
        adjusted.strike = CdsOptionStrike::CleanPricePct(Decimal::from(110));
        adjusted.strike_index_factor = Some(0.92);
        adjusted.realized_loss = 0.0;
        let adjusted_value = npv(&adjusted, &mkt, as_of).expect("adjusted exercise");
        assert!((exercised.amount() - adjusted_value.amount()).abs() < 1e-8);

        option.realized_loss = 0.0;
        let no_loss = npv(&option, &mkt, as_of).expect("unadjusted exercise");
        assert!(no_loss.amount() < exercised.amount());
    }

    #[test]
    fn cash_and_physical_pre_expiry_npvs_match() {
        let as_of = date!(2025 - 01 - 01);
        let mkt = market(as_of);
        let cash = spread_option(as_of, SettlementType::Cash, Some(0.35));
        let physical = spread_option(as_of, SettlementType::Physical, Some(0.35));

        let cash_npv = npv(&cash, &mkt, as_of).expect("cash npv");
        let physical_npv = npv(&physical, &mkt, as_of).expect("physical npv");
        assert_eq!(
            cash_npv.amount(),
            physical_npv.amount(),
            "pre-expiry cash and physical settlement must share the same \
             cash-equivalent model NPV"
        );
        assert!(cash_npv.amount() > 0.0);
    }

    #[test]
    fn price_strike_lookup_uses_percent_coordinate_not_fraction_or_spread() {
        let as_of = date!(2025 - 01 - 01);
        let mkt = market(as_of).insert_surface(price_surface());
        let option = price_strike_option(as_of);

        // 107.0 interpolates between the 100 → 0.30 and 110 → 0.40 columns.
        let sigma = resolve_sigma(&option, &mkt, as_of).expect("sigma at 107.0");
        assert!(
            (sigma - 0.37).abs() < 1e-12,
            "expected interpolation at the native 107.0 coordinate, got {sigma}"
        );

        // A spread-struck option against the SAME price-coordinate surface
        // queries 0.01 — far outside [100, 110] — and must fail rather than
        // clamp, proving the native coordinate is used.
        let spread = spread_option(as_of, SettlementType::Cash, None);
        let err = resolve_sigma(&spread, &mkt, as_of)
            .expect_err("decimal spread coordinate must be out of bounds");
        let msg = err.to_string();
        assert!(
            msg.contains("0.01") || msg.to_lowercase().contains("out of"),
            "error should reflect the out-of-bounds strike lookup: {msg}"
        );
    }

    #[test]
    fn spread_strike_lookup_uses_decimal_spread_coordinate() {
        let as_of = date!(2025 - 01 - 01);
        let mkt = market(as_of).insert_surface(spread_surface());
        let option = spread_option(as_of, SettlementType::Cash, None);
        let sigma = resolve_sigma(&option, &mkt, as_of).expect("sigma at 0.01");
        assert!(
            (sigma - 0.34).abs() < 1e-12,
            "expected interpolation at the 0.01 spread coordinate, got {sigma}"
        );
    }

    #[test]
    fn strict_surface_contract_rejects_wrong_axis_quote_type_and_missing_surface() {
        let as_of = date!(2025 - 01 - 01);
        let option = price_strike_option(as_of);

        // Missing surface.
        let err =
            resolve_sigma(&option, &market(as_of), as_of).expect_err("missing surface must fail");
        assert!(!err.to_string().is_empty());

        // Wrong secondary axis.
        let tenor_surface = VolSurface::builder("CDSO-VOL")
            .expiries(&[0.25, 2.0])
            .secondary_values(&[100.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Tenor)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.30, 0.40])
            .row(&[0.30, 0.40])
            .build()
            .expect("tenor surface");
        let err = resolve_sigma(&option, &market(as_of).insert_surface(tenor_surface), as_of)
            .expect_err("tenor axis must fail");
        assert!(err.to_string().contains("strike"), "{err}");

        // Wrong quote type.
        let normal_surface = VolSurface::builder("CDSO-VOL")
            .expiries(&[0.25, 2.0])
            .secondary_values(&[100.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::Normal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.30, 0.40])
            .row(&[0.30, 0.40])
            .build()
            .expect("normal surface");
        let err = resolve_sigma(
            &option,
            &market(as_of).insert_surface(normal_surface),
            as_of,
        )
        .expect_err("normal quote type must fail");
        assert!(
            err.to_string().to_lowercase().contains("lognormal"),
            "{err}"
        );

        // Out-of-bounds expiry (surface stops before the option expiry).
        let short_surface = VolSurface::builder("CDSO-VOL")
            .expiries(&[0.05, 0.10])
            .secondary_values(&[100.0, 110.0])
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .row(&[0.30, 0.40])
            .row(&[0.30, 0.40])
            .build()
            .expect("short surface");
        resolve_sigma(&option, &market(as_of).insert_surface(short_surface), as_of)
            .expect_err("expiry extrapolation must fail");
    }

    #[test]
    fn explicit_implied_vol_bypasses_surface_lookup() {
        let as_of = date!(2025 - 01 - 01);
        // No surface registered at all: the override must be sufficient.
        let option = spread_option(as_of, SettlementType::Cash, Some(0.31));
        let sigma =
            resolve_sigma(&option, &market(as_of), as_of).expect("override needs no surface");
        assert_eq!(sigma, 0.31);
    }

    #[test]
    fn post_expiry_metrics_fail_closed_and_cash_at_expiry_is_zero() {
        use crate::cds_option::metrics::{
            delta::delta_with_provider, gamma::spread_gamma_with_provider, register::vega,
        };

        let as_of = date!(2025 - 01 - 01);
        let mkt = market(as_of);
        let cash = spread_option(as_of, SettlementType::Cash, Some(0.35));
        let physical = spread_option(as_of, SettlementType::Physical, Some(0.35));
        let after = cash.expiry + time::Duration::days(1);

        // Cash-settled at expiry: no diffusion remains, so volatility cannot be identified.
        assert_eq!(
            vega(&cash, &mkt, cash.expiry, 0.01)
                .expect("cash vega at expiry")
                .value,
            0.0
        );
        assert!(implied_vol(&cash, &mkt, cash.expiry, 0.0, 0.01, None).is_err());
        assert_eq!(
            delta_with_provider(&cash, &mkt, cash.expiry, None, 1.0)
                .expect("cash delta at expiry")
                .value,
            0.0
        );
        assert_eq!(
            spread_gamma_with_provider(&cash, &mkt, cash.expiry, None, 1.0)
                .expect("cash gamma at expiry")
                .value,
            0.0
        );

        // Post-expiry fails closed across all paths; physical at expiry also fails closed.
        assert!(vega(&cash, &mkt, after, 0.01).is_err());
        assert!(implied_vol(&cash, &mkt, after, 0.01, 0.01, None).is_err());
        assert!(delta_with_provider(&cash, &mkt, after, None, 1.0).is_err());
        assert!(spread_gamma_with_provider(&cash, &mkt, after, None, 1.0).is_err());
        assert!(vega(&physical, &mkt, physical.expiry, 0.01).is_err());
        assert!(implied_vol(&physical, &mkt, physical.expiry, 0.01, 0.01, None).is_err());
    }
}
