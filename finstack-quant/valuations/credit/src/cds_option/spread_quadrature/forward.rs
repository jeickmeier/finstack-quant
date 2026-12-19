//! Exercise schedule and pre-exercise protection for CDS options.
pub(super) use crate::cds::IsdaCdsSchedule as Schedule;
use crate::cds::{
    CreditDefaultSwap,
    isda_schedule::{Delivered, discounted_default_mass},
};
use crate::cds_option::CdsOption;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{Error, Result};

pub(super) fn delivered(
    option: &CdsOption,
    cds: &CreditDefaultSwap,
    disc: &DiscountCurve,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<Delivered> {
    prepare(option, cds, disc, as_of)?.value(surv)
}

/// Survival and expected front-end payments per unit of current notional.
/// Express the default-time integral in settlement cash so the option's
/// single final discount restores its valuation-date PV.
pub(super) fn front_end(
    option: &CdsOption,
    disc: &DiscountCurve,
    surv: &HazardCurve,
    as_of: Date,
) -> Result<(f64, f64)> {
    let hazard = surv.integrated_hazard_between_dates(as_of, option.expiry)?;
    let survival = (-hazard).exp();
    if option.knockout || hazard == 0.0 {
        return Ok((survival, 0.0));
    }
    let lgd = 1.0 - option.recovery_rate;
    if !option.is_cdx_market() {
        return Ok((survival, lgd * -(-hazard).exp_m1()));
    }
    let settlement = option.exercise_settlement_date.unwrap_or(option.expiry);
    let mass = discounted_default_mass(disc, surv, as_of, option.expiry)?;
    Ok((
        survival,
        lgd * mass / disc.df_between_dates(as_of, settlement)?,
    ))
}

pub(in crate::cds_option) fn prepare(
    option: &CdsOption,
    cds: &CreditDefaultSwap,
    disc: &DiscountCurve,
    as_of: Date,
) -> Result<Schedule> {
    option.validate_spread_model()?;
    if as_of > option.expiry {
        return Err(Error::Validation(
            "Cannot prepare a CDS option after expiry".into(),
        ));
    }
    let settlement = option.exercise_settlement_date.unwrap_or(option.expiry);
    if option.is_cdx_market() {
        Schedule::new(cds, disc, option.expiry, settlement)
    } else {
        Schedule::dated(cds, disc, option.expiry, settlement)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cds_option::pricer::synthetic_underlying_cds;
    use crate::cds_option::spread_quadrature::ForwardCdsContext;
    use finstack_quant_core::dates::DayCount;
    use time::macros::date;

    #[test]
    fn index_half_day_only_changes_premium_due_on_default() -> Result<()> {
        let base = date!(2026 - 05 - 07);
        let mut option = CdsOption::example()?;
        option.underlying_start_date = Some(date!(2026 - 03 - 20));
        option.expiry = date!(2026 - 06 - 17);
        option.underlying_maturity = date!(2031 - 06 - 20);
        option.underlying_is_index = true;
        option.strike_index_factor = Some(1.0);
        option.coupon_bp = Some(rust_decimal::Decimal::from(100));
        option.knockout = false;
        let settlement = date!(2026 - 06 - 23);
        option.exercise_settlement_date = Some(settlement);
        let cds = synthetic_underlying_cds(&option, base)?;
        let disc = DiscountCurve::flat("USD-OIS", base, 0.04, DayCount::Act365F)?;
        let market = prepare(&option, &cds, &disc, base)?;
        let dated = Schedule::dated(&cds, &disc, option.expiry, settlement)?;
        assert_eq!(market.accrued(), dated.accrued());
        assert_eq!(market.no_default_annuity, dated.no_default_annuity);
        for hazard in [0.0, 0.02, 0.4] {
            let curve = HazardCurve::flat("CORP-HAZARD", base, hazard, 0.4, DayCount::Act365F)?;
            let (protection, premium) = market.legs(&curve)?;
            let (unbiased_protection, unbiased_premium) = dated.legs(&curve)?;
            assert_eq!(protection, unbiased_protection);
            if hazard == 0.0 {
                assert_eq!(premium, unbiased_premium);
            } else {
                assert!(premium > unbiased_premium);
            }
            let ctx = ForwardCdsContext::build(&option, &disc, &curve, &cds, base, 0.0)?;
            let (_, fitted) = market.at_spread(ctx.forward_par_spread)?;
            assert!((fitted - premium).abs() < 1e-11);
        }
        Ok(())
    }

    #[test]
    fn strike_annuity_recovers_the_par_conversion_on_dated_legs() -> Result<()> {
        let base = date!(2026 - 05 - 07);
        let mut option = CdsOption::example()?;
        option.underlying_start_date = Some(date!(2026 - 03 - 20));
        option.expiry = date!(2026 - 06 - 17);
        option.exercise_settlement_date = Some(date!(2026 - 06 - 23));
        option.underlying_maturity = date!(2031 - 06 - 20);
        let cds = synthetic_underlying_cds(&option, base)?;
        for rate in [0.0, 0.04] {
            let disc = DiscountCurve::flat("USD-OIS", base, rate, DayCount::Act365F)?;
            let schedule = prepare(&option, &cds, &disc, base)?;
            for hazard in [0.0001, 0.02, 0.4] {
                let curve = HazardCurve::flat("CORP-HAZARD", base, hazard, 0.4, DayCount::Act365F)?;
                let legs = delivered(&option, &cds, &disc, &curve, base)?;
                let ctx = ForwardCdsContext::build(&option, &disc, &curve, &cds, base, 0.0)?;
                let converted = schedule.fit(ctx.forward_par_spread)?.annuity;
                assert!((converted - legs.annuity).abs() < 1e-11);
            }
            for invalid in [-0.01, f64::NAN, f64::INFINITY] {
                assert!(schedule.fit(invalid).is_err());
            }
        }
        Ok(())
    }

    #[test]
    fn immediate_default_payments_integrate_intraday_discount_and_accrual() -> Result<()> {
        let base = date!(2026 - 05 - 07);
        let mut option = CdsOption::example()?;
        option.underlying_start_date = Some(date!(2026 - 03 - 20));
        option.expiry = date!(2026 - 06 - 17);
        option.underlying_maturity = date!(2027 - 06 - 20);
        let mut cds = synthetic_underlying_cds(&option, base)?;
        cds.protection_leg.settlement_delay = 0;
        let hazard = HazardCurve::flat("CORP-HAZARD", base, 0.02, 0.4, DayCount::Act365F)?;
        for rate in [-0.03, -0.02, 0.05] {
            let discount = DiscountCurve::flat("USD-OIS", base, rate, DayCount::Act365F)?;
            let schedule = prepare(&option, &cds, &discount, base)?;
            let reference = schedule.value(&hazard)?;
            let ctx = ForwardCdsContext::build(&option, &discount, &hazard, &cds, base, 0.0)?;
            let state = schedule.fit(ctx.forward_par_spread)?;
            assert!((state.annuity - reference.annuity).abs() < 1e-12);
            assert!((state.protection - reference.protection).abs() < 1e-13);
        }
        Ok(())
    }

    #[test]
    fn straddling_coupon_has_one_expiry_rebate_and_covers_maturity() -> Result<()> {
        let base = date!(2026 - 05 - 07);
        let mut option = CdsOption::example()?;
        option.underlying_start_date = Some(date!(2026 - 03 - 20));
        option.expiry = date!(2026 - 06 - 17);
        option.exercise_settlement_date = Some(date!(2026 - 06 - 18));
        option.underlying_maturity = date!(2026 - 06 - 20);
        let cds = synthetic_underlying_cds(&option, base)?;

        // June 20 is Saturday. The 93-day final coupon pays on June 22.
        // Exactly 90 days have accrued at expiry, rebated on June 18.
        let discount = DiscountCurve::flat("USD-OIS", base, 0.05, DayCount::Act365F)?;
        let safe = HazardCurve::flat("CORP-HAZARD", base, 0.0, 0.4, DayCount::Act365F)?;
        let legs = delivered(&option, &cds, &discount, &safe, base)?;
        let schedule = prepare(&option, &cds, &discount, base)?;
        assert_eq!(schedule.accrued(), 0.25);
        // ACT/360 full coupon discounted four ACT/365 days to exercise
        // settlement, net of the 90-day rebate.
        assert!((schedule.no_default_annuity - 0.008_191_819_596_345_407).abs() < 1e-14);
        assert!((legs.annuity - 0.008_191_819_596_345_407).abs() < 1e-14);
        assert_eq!(legs.protection, 0.0);

        // Even if historical survival rounds to zero, the delivered legs
        // depend only on the hazard over the three remaining days.
        let discount = DiscountCurve::flat("USD-OIS", base, 0.0, DayCount::Act365F)?;
        let lambda = 0.10;
        let hazard = HazardCurve::builder("CORP-HAZARD")
            .base_date(base)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.4)
            .knots([(0.05, 20_000.0), (1.0, lambda)])
            .build()?;
        let legs = delivered(&option, &cds, &discount, &hazard, base)?;
        let flat = HazardCurve::flat("CORP-HAZARD", base, lambda, 0.4, DayCount::Act365F)?;
        let flat_legs = delivered(&option, &cds, &discount, &flat, base)?;
        // Three-day exponential default mass at 10% hazard, 60% LGD
        // and the integral of remaining ACT/360 premium survival.
        for delivered in [legs, flat_legs] {
            assert!((delivered.protection - 0.000_492_948_075_779_625_1).abs() < 1e-14);
            assert!((delivered.annuity - 0.008_329_909_613_868_666).abs() < 1e-14);
        }
        Ok(())
    }

    #[test]
    fn completed_coupon_is_excluded_even_when_payment_follows_expiry() -> Result<()> {
        let base = date!(2026 - 05 - 07);
        let mut option = CdsOption::example()?;
        option.underlying_start_date = Some(date!(2026 - 03 - 20));
        option.expiry = date!(2026 - 06 - 21);
        option.underlying_maturity = date!(2026 - 09 - 20);
        let cds = synthetic_underlying_cds(&option, base)?;
        let discount = DiscountCurve::flat("USD-OIS", base, 0.0, DayCount::Act365F)?;
        let hazard = HazardCurve::flat("CORP-HAZARD", base, 0.0, 0.4, DayCount::Act365F)?;
        let legs = delivered(&option, &cds, &discount, &hazard, base)?;
        // The coupon paying June 22 is earned by June 21 close. Only
        // June 22 through September 20 inclusive remains in the contract.
        // ACT/360, 91 remaining days at zero hazard and rates.
        assert!((legs.annuity - 0.252_777_777_777_777_77).abs() < 1e-14);

        // On the opening date of the new coupon, one day has accrued
        // through the exercise close and must come out of the clean mark.
        option.expiry = date!(2026 - 06 - 22);
        let legs = delivered(&option, &cds, &discount, &hazard, base)?;
        assert!((legs.annuity - 0.25).abs() < 1e-14);
        Ok(())
    }
}
