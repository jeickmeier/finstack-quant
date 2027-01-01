//! Agency TBA pricing.
//!
//! TBA pricing uses assumed pool characteristics to project cashflows
//! and discount them to present value, then compares to the trade price.

use super::AgencyTba;
use crate::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyProgram, PoolType, pricer::quote_basis_pool,
};
use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::dates::{Date, DateExt, DayCount};
use finstack_quant_core::embedded_registry::EmbeddedJsonRegistry;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{Error, Result};
use serde::Deserialize;

/// Schema tag the embedded TBA assumptions file must carry.
const TBA_ASSUMPTIONS_SCHEMA: &str = "finstack_quant.tba_assumptions/1";

static TBA_DEFAULTS: EmbeddedJsonRegistry<TbaAssumptions> = EmbeddedJsonRegistry::new(
    include_str!("../../data/assumptions/tba_assumptions.v1.json"),
    "TBA assumptions",
    |defaults: TbaAssumptions| {
        if defaults.schema != TBA_ASSUMPTIONS_SCHEMA || defaults.version != 1 {
            return Err(Error::Validation(format!(
                "TBA assumptions must be {TBA_ASSUMPTIONS_SCHEMA} version 1, got {} version {}",
                defaults.schema, defaults.version
            )));
        }
        let assumed = defaults.assumed_pool;
        for (label, value) in [
            ("default_pool_factor", assumed.default_pool_factor),
            ("servicing_fee_bp", assumed.servicing_fee_bp),
            ("agency_guarantee_fee_bp", assumed.agency_guarantee_fee_bp),
            ("gnma_guarantee_fee_bp", assumed.gnma_guarantee_fee_bp),
            ("speed_multiplier", assumed.speed_multiplier),
        ] {
            if !(value.is_finite() && value > 0.0) {
                return Err(Error::Validation(format!(
                    "tba.assumed_pool.{label} must be positive"
                )));
            }
        }
        Ok(defaults)
    },
);

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct TbaAssumptions {
    schema: String,
    version: u32,
    assumed_pool: AssumedPoolAssumptions,
}

/// Generic-pool assumptions used when a TBA carries no explicit delivered pool.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AssumedPoolAssumptions {
    pub(crate) default_pool_factor: f64,
    pub(crate) servicing_fee_bp: f64,
    pub(crate) agency_guarantee_fee_bp: f64,
    pub(crate) gnma_guarantee_fee_bp: f64,
    pub(crate) speed_multiplier: f64,
}

/// Load and validate the embedded generic-pool assumptions.
pub(crate) fn assumed_pool_assumptions() -> Result<AssumedPoolAssumptions> {
    TBA_DEFAULTS.load().map(|defaults| defaults.assumed_pool)
}

/// Whether a pool issued under `pool` is good delivery into a TBA on `tba`.
///
/// Fannie Mae and Freddie Mac pools are both UMBS since the Single Security
/// Initiative (June 2019) and deliver interchangeably; GNMA I and GNMA II
/// trade as separate TBA programs.
fn delivers_into(pool: AgencyProgram, tba: AgencyProgram) -> bool {
    let umbs = |agency| matches!(agency, AgencyProgram::Fnma | AgencyProgram::Fhlmc);
    pool == tba || (umbs(pool) && umbs(tba))
}

/// Create the generic assumed pool for TBA valuation.
///
/// Uses standard assumptions for generic pool characteristics based on
/// the TBA's agency, coupon, and term, and the TBA's `prepayment_spec`
/// when set (embedded generic PSA otherwise).
pub(crate) fn create_assumed_pool(tba: &AgencyTba) -> Result<AgencyMbsPassthrough> {
    let settlement_date = tba.effective_settlement_date()?;
    let term_months = tba.term.months();
    let defaults = assumed_pool_assumptions()?;

    // Use provided pool factor or default to 1.0 (newly issued)
    let factor = tba.pool_factor.unwrap_or(defaults.default_pool_factor);
    if !factor.is_finite() || !(0.0..=1.0).contains(&factor) || factor == 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "AgencyTba '{}' pool_factor must be finite and within (0, 1], got {}",
            tba.id, factor
        )));
    }
    let issue_date = settlement_date
        .replace_day(1)
        .map_err(|err| finstack_quant_core::Error::Validation(err.to_string()))?;
    let maturity = issue_date.add_months(term_months as i32)?;

    // Standard servicing and g-fee assumptions
    let servicing_fee = defaults.servicing_fee_bp;
    let guarantee_fee = if tba.agency.is_gnma() {
        defaults.gnma_guarantee_fee_bp
    } else {
        defaults.agency_guarantee_fee_bp
    };

    // WAC = pass-through + fees (fees are annual bp).
    let wac = tba.coupon + servicing_fee / 10_000.0 + guarantee_fee / 10_000.0;

    AgencyMbsPassthrough::builder()
        .id(InstrumentId::new(format!("{}-ASSUMED", tba.id.as_str())))
        .pool_id(format!("{}-POOL", tba.id.as_str()).into())
        .agency(tba.agency)
        .pool_type(PoolType::Generic)
        // TBA notional is the current trade face being purchased. Recover the
        // pool's original face from factor; do not scale down purchased face.
        .original_face(Money::new(
            tba.notional.amount() / factor,
            tba.notional.currency(),
        )?)
        .current_face(tba.notional)
        .wac(wac)
        .coupon(tba.coupon)
        .servicing_fee_bp(servicing_fee)
        .guarantee_fee_bp(guarantee_fee)
        .wam_months(term_months)
        .issue_date(issue_date)
        // The generic pool is a new issue: its remaining term is the full TBA term.
        .issue_loan_age_months(0)
        .maturity(maturity)
        .prepayment_spec(match &tba.prepayment_spec {
            Some(spec) => spec.clone(),
            None => PrepaymentModelSpec::psa(defaults.speed_multiplier)?,
        })
        .discount_curve_id(tba.discount_curve_id.clone())
        .day_count(DayCount::Thirty360)
        .build()
}

/// Resolve the assumed pool used as the canonical projected-collateral source.
pub(crate) fn resolve_assumed_pool(tba: &AgencyTba) -> Result<AgencyMbsPassthrough> {
    if let Some(ref pool) = tba.assumed_pool {
        finstack_quant_valuations_core::instruments::Instrument::validate_invariants(
            pool.as_ref(),
        )?;
        if tba
            .pool_factor
            .is_some_and(|factor| (factor - pool.factor()).abs() > 1e-12)
        {
            return Err(finstack_quant_core::Error::Validation(
                "TBA pool_factor must agree with the explicitly supplied pool".into(),
            ));
        }
        if (pool.coupon - tba.coupon).abs() > 1e-12 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TBA delivered pool pass-through coupon {} must equal the TBA coupon {}",
                pool.coupon, tba.coupon
            )));
        }
        if !delivers_into(pool.agency, tba.agency) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TBA delivered pool agency {:?} is not good delivery into a {:?} TBA",
                pool.agency, tba.agency
            )));
        }
        let settlement = tba.effective_settlement_date()?;
        if pool.issue_date > settlement {
            return Err(finstack_quant_core::Error::Validation(
                "TBA delivered pool must be issued on or before settlement".into(),
            ));
        }
        // Delivery transfers the settlement-month accrual onward. Prior-month
        // P&I belongs to the seller even when its agency payment is still due.
        let mut resolved = quote_basis_pool(pool, settlement)?;
        let scale = tba.notional.amount() / resolved.current_face.amount();
        if !scale.is_finite()
            || scale <= 0.0
            || resolved.current_face.currency() != tba.notional.currency()
        {
            return Err(finstack_quant_core::Error::Validation(
                "TBA assumed pool must have positive current face in the trade currency".into(),
            ));
        }
        resolved.original_face = Money::new(
            resolved.original_face.amount() * scale,
            tba.notional.currency(),
        )?;
        resolved.current_face = tba.notional;
        Ok(resolved)
    } else {
        create_assumed_pool(tba)
    }
}

/// Price a TBA forward.
///
/// Calculates the value as the difference between the forward price
/// of the assumed pool and the trade price, discounted to valuation date.
///
/// # Arguments
///
/// * `tba` - TBA forward instrument
/// * `market` - Market context with discount curves
/// * `as_of` - Valuation date
pub(crate) fn price_tba(tba: &AgencyTba, market: &MarketContext, as_of: Date) -> Result<Money> {
    let value = price_tba_raw(tba, market, as_of)?;
    Money::from_model_value(value, tba.notional.currency())
}

pub(crate) fn price_tba_raw(tba: &AgencyTba, market: &MarketContext, as_of: Date) -> Result<f64> {
    let settlement_date = tba.effective_settlement_date()?;
    if as_of > settlement_date {
        return Err(Error::Validation(format!(
            "AgencyTba '{}': valuation date ({as_of}) is after settlement date ({settlement_date}); \
             represent the delivered pool separately or supply a qualified post-DVP state",
            tba.id
        )));
    }
    let assumed_pool = resolve_assumed_pool(tba)?;

    // Price from valuation origin J(V) − D(V, S) * K_S (Rec 15 §4).
    let pool_pv = crate::mbs_passthrough::pricer::price_mbs_raw(&assumed_pool, market, as_of)?;
    let discount_curve = market.get_discount(&tba.discount_curve_id)?;
    let df_to_settle = if as_of == settlement_date {
        1.0
    } else {
        discount_curve.df_between_dates(as_of, settlement_date)?
    };
    let trade_value_at_settle = tba.notional.amount() * tba.trade_price / 100.0
        + crate::mbs_passthrough::pricer::settlement_accrued_interest(
            &assumed_pool,
            settlement_date,
        )?;
    Ok(pool_pv - trade_value_at_settle * df_to_settle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations_core::instruments::{
        BreakevenConfig, BreakevenMode, BreakevenTarget, Instrument, PricingOptions,
    };
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::Month;
    use time::macros::date;

    fn create_test_market(as_of: Date) -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (0.25, 0.99),
                (1.0, 0.96),
                (5.0, 0.80),
                (30.0, 0.30),
            ])
            .interp(InterpStyle::Linear)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("valid curve");

        MarketContext::new()
            .insert(disc)
            .expect("insert market curve")
    }

    #[test]
    fn test_create_assumed_pool() {
        let tba = AgencyTba::example().expect("AgencyTba example is valid");

        let pool = create_assumed_pool(&tba).expect("should create pool");

        assert_eq!(pool.agency, tba.agency);
        assert!((pool.coupon - tba.coupon).abs() < 1e-10);
        assert!((pool.factor() - 1.0).abs() < 1e-10);
    }

    #[test]
    fn assumed_pool_guarantee_fee_follows_agency_family() {
        // Published defaults in tba_assumptions.v1.json, fees in bp
        // and gross coupons in decimal including the 25 bp servicing fee.
        let cases = [
            (AgencyProgram::Fnma, 25.0, 0.045),
            (AgencyProgram::Fhlmc, 25.0, 0.045),
            (AgencyProgram::GnmaI, 6.0, 0.0431),
            (AgencyProgram::GnmaII, 6.0, 0.0431),
        ];
        for (agency, expected_fee, wac) in cases {
            let mut tba = AgencyTba::example().expect("AgencyTba example is valid");
            tba.agency = agency;

            let pool = create_assumed_pool(&tba).expect("should create pool");
            assert_eq!(pool.guarantee_fee_bp, expected_fee);
            assert_eq!(pool.servicing_fee_bp, 25.0);
            assert!((pool.wac - wac).abs() < 1e-15);
        }
    }

    #[test]
    fn tba_cashflow_provider_rejects_physical_delivery_projection() {
        let tba = AgencyTba::example().expect("AgencyTba example is valid");
        let as_of = Date::from_calendar_date(2027, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);
        let err =
            finstack_quant_cashflows::CashflowProvider::cashflow_schedule(&tba, &market, as_of)
                .expect_err("physical TBA delivery is not a standalone cashflow schedule");
        assert!(err.to_string().contains("physically settled forward"));
    }

    #[test]
    fn pre_delivery_tba_roll_reprices_the_forward_and_drives_breakeven() {
        let mut tba = AgencyTba::example().expect("TBA");
        let as_of = date!(2027 - 01 - 15);
        let market = create_test_market(as_of);
        tba.metric_pricing_overrides.theta_period = Some(Tenor::parse("1W").expect("tenor"));
        tba.metric_pricing_overrides.breakeven_config = Some(BreakevenConfig {
            target: BreakevenTarget::Ytm,
            mode: BreakevenMode::Linear,
        });
        // Offline annuity-ratio projection for the SIFMA March 2027
        // settlement, linear DF curve and a seven-day forward roll; the
        // generic pool's settlement month is PSA month 1. USD changes use
        // the same rounding allowance.
        let change = 285.048_886_118_456_7;
        for (metric, expected) in [
            (MetricId::Theta, change),
            (MetricId::ThetaCarry, 0.0),
            (MetricId::ThetaRollDown, change),
            (MetricId::ThetaPeriodDays, 7.0),
            (MetricId::CarryTotal, change),
            (MetricId::CouponIncome, 0.0),
            (MetricId::PullToPar, 0.0),
            (MetricId::RollDown, change),
            (MetricId::FundingCost, 0.0),
        ] {
            let result = tba
                .price_with_metrics(
                    &market,
                    as_of,
                    std::slice::from_ref(&metric),
                    PricingOptions::default(),
                )
                .expect("standalone TBA roll component");
            assert!(
                (result.get_measures()[&metric] - expected).abs() < 1e-8,
                "{metric}"
            );
        }
        let result = tba
            .price_with_metrics(
                &market,
                as_of,
                &[
                    MetricId::Breakeven,
                    MetricId::CarryTotal,
                    MetricId::Dv01,
                    MetricId::Theta,
                ],
                PricingOptions::default(),
            )
            .expect("TBA breakeven");
        assert_eq!(result.get_measures()["theta_period_days"], 7.0);
        // Offline ±1 bp SMM-space PSA-sensitive risk (matching mc_oas::rate_adjusted_smm)
        // and linear break-even in bp.
        assert!((result.get_measures()["dv01"] - (-7_507.373_919_462_843)).abs() < 1e-7);
        assert!((result.get_measures()["breakeven"] - 0.037_969_187_251_945_5).abs() < 1e-12);
    }

    #[test]
    fn pre_delivery_tba_respects_explicit_settlement_and_extinguishment() {
        let mut tba = AgencyTba::example().expect("TBA");
        let as_of = date!(2027 - 01 - 14);
        let settlement = date!(2027 - 01 - 15);
        tba.settlement_date = Some(settlement);
        let market = create_test_market(as_of);
        for metric in [MetricId::Theta, MetricId::CarryTotal] {
            let error = tba
                .price_with_metrics(&market, as_of, &[metric], PricingOptions::default())
                .expect_err("physical settlement requires delivery state");
            assert!(
                error
                    .to_string()
                    .contains("physical settlement on 2027-01-15")
            );
        }
        // On settlement day itself, the forward still prices J(V) - K_S (no date-only zero).
        // Independent Python reference for FNMA 30Y 4% 100 PSA (issue 2027-01-01,
        // USNY Following 25th payment date, linear DF curve based at 2027-01-14,
        // trade price 98.5, 14/360 accrued = 15,555.555556): J - K_S = 370,165.18540563434.
        let on_settle = price_tba(&tba, &market, settlement).expect("same-day pre-DVP prices");
        assert!(
            (on_settle.amount() - 370_165.185_405_634_34).abs() < 1e-6,
            "expected same-day TBA PV 370165.18540563434, got {}",
            on_settle.amount()
        );
        // After settlement day without a post-DVP state, pricing rejects (Rec 15 §4).
        let err = price_tba(&tba, &market, date!(2027 - 01 - 16))
            .expect_err("post-settlement TBA requires explicit post-DVP state");
        assert!(err.to_string().contains("after settlement date"), "{err}");
    }

    #[test]
    fn test_price_tba() {
        let tba = AgencyTba::example().expect("AgencyTba example is valid");
        let as_of = Date::from_calendar_date(2027, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let pv = price_tba(&tba, &market, as_of).expect("should price");

        // PV should be reasonable
        assert!(pv.amount().abs() < tba.notional.amount());
    }

    #[test]
    fn assumed_pool_json_roundtrip_preserves_pricing_behavior() {
        let mut tba = AgencyTba::example().expect("AgencyTba example is valid");
        tba.assumed_pool = Some(Box::new(
            AgencyMbsPassthrough::example().expect("assumed pool"),
        ));
        let roundtripped: AgencyTba =
            serde_json::from_str(&serde_json::to_string(&tba).expect("serialize TBA"))
                .expect("deserialize TBA");
        let as_of = Date::from_calendar_date(2027, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let original = price_tba(&tba, &market, as_of).expect("original price");
        let restored = price_tba(&roundtripped, &market, as_of).expect("restored price");
        assert_eq!(restored, original);
    }

    #[test]
    fn test_tba_expired() {
        let mut tba = AgencyTba::example().expect("AgencyTba example is valid");
        tba.settlement_year = 2026;
        tba.settlement_month = 1;

        let as_of = Date::from_calendar_date(2027, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        let err = price_tba(&tba, &market, as_of)
            .expect_err("post-settlement TBA without post-DVP state must error");
        assert!(err.to_string().contains("after settlement date"), "{err}");
    }
}

#[cfg(test)]
mod production_mortgage_audit {
    use super::*;
    use crate::mbs_passthrough::pricer::generate_cashflows;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use time::macros::date;

    #[test]
    fn tba_owns_settlement_month_and_pays_settlement_accrued() {
        let mut tba = AgencyTba::example().expect("tba");
        let as_of = date!(2026 - 03 - 01);
        let settle = date!(2026 - 03 - 11);
        tba.settlement_date = Some(settle);
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("USD-OIS")
                    .base_date(as_of)
                    .knots([(0.0, 1.0), (40.0, 1.0)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("curve"),
            )
            .expect("insert market curve");
        let pool = create_assumed_pool(&tba).expect("pool");
        assert_eq!(
            pool.issue_date, as_of,
            "assumed pool starts on issue-month boundary"
        );
        let flows = generate_cashflows(&pool, as_of, None).expect("flows");
        assert_eq!(flows[0].period_start, as_of);
        // Undiscounted annuity-ratio projection on $10m, 4.5% WAC,
        // 4% coupon and 100 PSA (March 2026 is PSA month 1), net of the
        // 98.5 invoice plus 10 days of 30/360 accrued. Tolerance covers USD
        // summation roundoff.
        let expected = 4_516_867.136_391_47;
        let pv = price_tba(&tba, &market, as_of).expect("pv").amount();
        assert!((pv - expected).abs() < 1e-7, "pv={pv}, expected={expected}");
    }

    #[test]
    fn delivered_pool_excludes_sellers_prior_month_receivable() {
        let mut tba = AgencyTba::example().expect("tba");
        let settle = date!(2026 - 03 - 11);
        tba.settlement_date = Some(settle);
        let mut pool = create_assumed_pool(&tba).expect("pool");
        pool.issue_date = date!(2025 - 01 - 01);
        tba.assumed_pool = Some(Box::new(pool));
        let resolved = resolve_assumed_pool(&tba).expect("pool");
        let flows = generate_cashflows(&resolved, settle, Some(1)).expect("flows");
        assert_eq!(flows[0].period_start, date!(2026 - 03 - 01));
    }

    #[test]
    fn delivered_pool_must_carry_the_tba_coupon() {
        let mut tba = AgencyTba::example().expect("tba");
        let mut pool = create_assumed_pool(&tba).expect("pool");
        // A 4.5% pool is not good delivery into a 4.0% TBA. The pool itself
        // stays internally consistent (WAC = coupon + servicing + g-fee).
        pool.coupon = 0.045;
        pool.wac = 0.05;
        finstack_quant_valuations_core::instruments::Instrument::validate_invariants(&pool)
            .expect("pool is valid");
        tba.assumed_pool = Some(Box::new(pool));
        let err = resolve_assumed_pool(&tba).expect_err("coupon mismatch must be rejected");
        assert!(err.to_string().contains("coupon"), "{err}");
    }

    #[test]
    fn delivered_pool_must_match_the_tba_agency_family() {
        let mut tba = AgencyTba::example().expect("tba");
        assert_eq!(tba.agency, AgencyProgram::Fnma);
        let base = create_assumed_pool(&tba).expect("pool");

        // GNMA II pool into a UMBS (FNMA) TBA: rejected.
        let mut gnma = base.clone();
        gnma.agency = AgencyProgram::GnmaII;
        tba.assumed_pool = Some(Box::new(gnma));
        let err = resolve_assumed_pool(&tba).expect_err("agency mismatch must be rejected");
        assert!(err.to_string().contains("agency"), "{err}");

        // GNMA I pool into a GNMA II TBA: separate TBA programs, rejected.
        tba.agency = AgencyProgram::GnmaII;
        let mut gnma_i = base.clone();
        gnma_i.agency = AgencyProgram::GnmaI;
        tba.assumed_pool = Some(Box::new(gnma_i));
        assert!(resolve_assumed_pool(&tba).is_err());

        // FHLMC UMBS pool into a FNMA UMBS TBA: fungible since the Single
        // Security Initiative, accepted.
        tba.agency = AgencyProgram::Fnma;
        let mut fhlmc = base;
        fhlmc.agency = AgencyProgram::Fhlmc;
        tba.assumed_pool = Some(Box::new(fhlmc));
        resolve_assumed_pool(&tba).expect("UMBS pools are interchangeable");
    }

    #[test]
    fn tba_assumed_pool_is_scaled_to_purchased_current_face() {
        let mut tba = AgencyTba::example().expect("tba");
        let mut pool = create_assumed_pool(&tba).expect("pool");
        // The $20m pool has a 60% factor. A $10m order takes half its face.
        pool.original_face =
            Money::new(33_333_333.333_333_336, tba.notional.currency()).expect("money");
        pool.current_face = Money::from((20_000_000_i64, tba.notional.currency()));
        tba.assumed_pool = Some(Box::new(pool));
        let resolved = resolve_assumed_pool(&tba).expect("resolve");
        assert_eq!(resolved.current_face, tba.notional);
        assert!((resolved.original_face.amount() - 16_666_666.666_666_668).abs() < 1e-8);
    }
}
