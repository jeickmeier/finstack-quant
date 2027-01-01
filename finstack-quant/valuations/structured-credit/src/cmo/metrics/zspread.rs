//! CMO tranche static Z-spread calculation.
//!
//! Solves for the constant spread over the discount curve that reprices the
//! tranche's waterfall-generated cashflows to the quoted market price. The
//! cashflows are projected under a *single* deterministic prepayment path, so
//! this is a static Z-spread — **not** an option-adjusted spread (a true
//! MC-OAS over stochastic rate/prepayment paths is deferred). The spread is
//! semiannual, the quote basis of US agency securities.

use crate::cmo::AgencyCmo;
use crate::cmo::pricer::{resolve_collateral, tranche_cashflows_on};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_valuations_fixed_income::mbs_passthrough::pricer::quote_basis_pool;

/// Calculate the static Z-spread for a CMO tranche.
///
/// Uses checked Brent root-finding on waterfall-generated tranche cashflows.
/// The spread adds to each payment's zero rate on the discount curve's native
/// day-count convention (Decision #17 Option A) under the configured
/// `oas_quote_compounding` (defaulting to semiannual compounding for US agency
/// CMOs).
///
/// # Errors
///
/// Returns `Error::Validation` when the cashflow strip has non-positive spread
/// exposure, negative cashflows, or no spread in the explicit bracket reprices
/// the tranche within the native-currency residual gate.
pub(crate) fn calculate_tranche_zspread(
    cmo: &AgencyCmo,
    market_price_pct: f64,
    market: &MarketContext,
    as_of: Date,
) -> Result<f64> {
    if !market_price_pct.is_finite() || market_price_pct <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMO Z-spread requires a positive finite market_price_pct, got {market_price_pct}"
        )));
    }
    let tranche = cmo.reference_tranche()?;

    // The clean quote plus accrued buys the settlement-month accrual onward;
    // the collateral's prior-month in-flight P&I belongs to the seller.
    let raw_collateral = resolve_collateral(cmo, as_of)?;
    let collateral = quote_basis_pool(&raw_collateral, as_of)?;

    // Tranche interest accrues on the collateral's day count.
    let month_start = Date::from_calendar_date(as_of.year(), as_of.month(), 1)
        .map_err(|err| finstack_quant_core::Error::Validation(err.to_string()))?;
    let accrual_start = month_start.max(cmo.issue_date);
    let accrued = tranche.current_face.amount()
        * tranche.coupon
        * collateral.day_count.year_fraction(
            accrual_start.min(as_of),
            as_of,
            DayCountContext::default(),
        )?;
    let market_price = market_price_pct / 100.0 * tranche.current_face.amount() + accrued;

    // Cache `(years, base_df, total)` outside the solver loop — none of them
    // depends on the spread. Uses the discount curve's native day count
    // (Decision #17 Option A) with `oas_quote_compounding` defaulting to
    // semiannual compounding (2026-12-22).
    let compounding = cmo
        .instrument_pricing_overrides
        .model_config
        .oas_quote_compounding
        .unwrap_or(Compounding::SEMI_ANNUAL);
    let discount_curve = market.get_discount(&cmo.discount_curve_id)?;
    let day_count = discount_curve.day_count();
    let cached_flows = tranche_cashflows_on(cmo, &collateral, as_of, None)?
        .iter()
        .map(|cf| -> Result<(f64, f64, f64)> {
            if !cf.total.is_finite() || cf.total < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "CMO Z-spread requires nonnegative finite cashflows, got {} on {}",
                    cf.total, cf.payment_date
                )));
            }
            let years = if cf.payment_date == as_of {
                0.0
            } else {
                day_count.year_fraction(as_of, cf.payment_date, DayCountContext::default())?
            };
            let base_df = if cf.payment_date == as_of {
                1.0
            } else {
                discount_curve.df_between_dates(as_of, cf.payment_date)?
            };
            Ok((years, base_df, cf.total))
        })
        .collect::<Result<Vec<_>>>()?;

    let same_day_cash: f64 = cached_flows
        .iter()
        .filter(|(years, _, _)| *years == 0.0)
        .map(|(_, _, total)| *total)
        .sum();
    let positive_exposure = cached_flows
        .iter()
        .any(|(years, base_df, total)| *years > 0.0 && *base_df > 0.0 && *total > 0.0);
    if !positive_exposure {
        return Err(finstack_quant_core::Error::Validation(
            "CMO Z-spread requires at least one positive future discounted cashflow".into(),
        ));
    }
    if market_price <= same_day_cash {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMO dirty target ({market_price}) must exceed same-day cash ({same_day_cash})"
        )));
    }

    // Objective: model PV at `spread` minus the dirty market price.
    let objective = |spread: f64| -> Result<f64> {
        let mut pv = 0.0;
        for &(years, base_df, total) in &cached_flows {
            let df = if years == 0.0 {
                1.0
            } else {
                compounding.spread_discount_factor(base_df, years, spread)?
            };
            pv += total * df;
        }
        Ok(pv - market_price)
    };

    // Explicit finite bracket with no hidden widening (Record 18 item 7).
    const BRACKET_LOW: f64 = -0.95;
    const BRACKET_HIGH: f64 = 10.0;
    const MAX_ITERATIONS: usize = 100;
    let solver = BrentSolver::new(1e-10, MAX_ITERATIONS)?;

    let spread = solver
        .solve_in_bracket(objective, BRACKET_LOW, BRACKET_HIGH)
        .map_err(|e| {
            finstack_quant_core::Error::Validation(format!(
                "CMO tranche Z-spread solver failed to converge in [{BRACKET_LOW}, {BRACKET_HIGH}]: {e}. \
                 Check that market price {market_price_pct} pct is within the model's reachable PV range."
            ))
        })?;
    let residual = objective(spread)?;
    let residual_tol = (market_price.abs() * 1e-6).max(1e-6);
    if !residual.is_finite() || residual.abs() > residual_tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CMO tranche Z-spread residual {residual} exceeds tolerance {residual_tol}"
        )));
    }
    Ok(spread)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::interp::InterpStyle;
    use time::Month;

    fn create_test_market(as_of: Date) -> MarketContext {
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([
                (0.0, 1.0),
                (1.0, 0.96),
                (5.0, 0.80),
                (10.0, 0.60),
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

    /// Findings 13/14 regression: a spread solve that cannot bracket the
    /// target must surface an error — never a bracket boundary or a silent
    /// 0.0 disguised as a converged spread.
    ///
    /// Here we request an absurdly low price (1% of face) that no spread
    /// inside [-10%, +20%] can reach; the solve must fail loudly.
    #[test]
    fn unbracketable_target_errors() {
        let cmo = AgencyCmo::example().expect("AgencyCmo example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        // A price far below any value reachable within the spread bracket.
        let result = calculate_tranche_zspread(&cmo, 1.0, &market, as_of);

        assert!(
            result.is_err(),
            "an unbracketable Z-spread solve must return Err, got {result:?}"
        );
    }

    #[test]
    fn test_tranche_zspread() {
        let cmo = AgencyCmo::example().expect("AgencyCmo example is valid");
        let as_of = Date::from_calendar_date(2024, Month::January, 15).expect("valid");
        let market = create_test_market(as_of);

        // Offline sequential waterfall on 100 PSA, 4.5% WAC and a 3.5%
        // class A coupon, January 2024 as PSA month 1. Federal Reserve
        // following dates, dated Act/365F linear discounts, 14/360 accrued
        // removed from the quote (.plans/notebook-analyst-remediation/psa-references/t_cmo_prices.py).
        // Zero spread in decimal units, within the solver's tolerance.
        let clean_pct = 96.509_499_781_519_45;
        let spread = calculate_tranche_zspread(&cmo, clean_pct, &market, as_of).expect("zspread");
        assert!(spread.abs() < 1e-8, "spread {spread}");
        // The same cash at discounted clean prices, bisected on a spread that
        // compounds semiannually over the discount curve's ACT/365F clock
        // (Decision #17 Option A, 2026-12-22 semiannual compounding),
        // independently verified with 58-digit Python Decimal bisection.
        for (clean_pct, expected) in [(95.0, 0.004_579_702_726_465), (92.0, 0.013_998_557_479_335)]
        {
            let spread =
                calculate_tranche_zspread(&cmo, clean_pct, &market, as_of).expect("zspread");
            assert!((spread - expected).abs() < 1e-8, "{clean_pct}: {spread}");
        }
    }
}

#[cfg(test)]
mod production_mortgage_audit {
    use super::*;
    use crate::cmo::pricer::price_cmo;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use time::macros::date;

    #[test]
    fn cmo_clean_quote_has_zero_spread_at_clean_model_value() {
        let cmo = AgencyCmo::example().expect("cmo");
        let as_of = date!(2024 - 01 - 15);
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
        // Same independent monthly waterfall at zero rates
        // (.plans/notebook-analyst-remediation/psa-references/t_cmo_prices.py). USD dirty PV
        // and clean percentage per USD 100 current face exclude different
        // amounts of accrued interest. Check each convention separately.
        let dirty = price_cmo(&cmo, &market, as_of).expect("price").amount();
        assert!(
            (dirty - 45_368_015.130_747_28).abs() < 1e-6,
            "dirty {dirty}"
        );
        let clean = 113.283_926_715_757_09;
        let spread = calculate_tranche_zspread(&cmo, clean, &market, as_of).expect("spread");
        assert!(spread.abs() < 1e-9, "spread {spread}");
    }

    /// Same pool, same clean quote, before (Feb 10) and after (Feb 27) the
    /// Feb 26 payment of the January collateral accrual: the Z-spread must
    /// not jump. Over the 17 days the dirty target grows by the tranche
    /// accrual `c × 17/360` and the projected PV by `(r + s) × 17/365`. The
    /// flat curve rate is set to `c × 365/360` so the two carries match when
    /// the spread is near zero; the residual mismatch is then far below the
    /// 0.1 bp tolerance on a ~3-year-duration tranche. Before the fix the
    /// Feb 10 solve fed the seller's in-flight January collateral flow into
    /// tranche A: 4.60 bp on Feb 10 versus −5.05 bp on Feb 27.
    #[test]
    fn cmo_zspread_is_stable_across_the_in_flight_payment_date() {
        let mut cmo = AgencyCmo::example().expect("cmo");
        cmo.issue_date = date!(2023 - 01 - 01);
        cmo.collateral.issue_date = date!(2023 - 01 - 01);
        cmo.collateral.maturity = date!(2054 - 01 - 31);
        let quote = 99.6;
        let spread_at = |as_of: Date, last_paid: Date, wam_months: u32| {
            let mut snapshot = cmo.clone();
            snapshot.collateral.last_paid_accrual_end = Some(last_paid);
            snapshot.collateral.wam_months = wam_months;
            let market = MarketContext::new()
                .insert(
                    DiscountCurve::builder("USD-OIS")
                        .base_date(as_of)
                        // Continuous zero of 3.54861111% on Act/365F.
                        .knots([(0.0, 1.0), (40.0, 0.241_848_339_770_433_68)])
                        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
                        .day_count(finstack_quant_core::dates::DayCount::Act365F)
                        .extrapolation(
                            finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                        )
                        .build()
                        .expect("curve"),
                )
                .expect("insert market curve");
            calculate_tranche_zspread(&snapshot, quote, &market, as_of).expect("spread")
        };
        let before = spread_at(date!(2024 - 02 - 10), date!(2023 - 12 - 31), 360);
        let after = spread_at(date!(2024 - 02 - 27), date!(2024 - 01 - 31), 360);
        assert!(
            (before - after).abs() < 1e-5,
            "Z-spread must not jump across the payment date: before={before} after={after}"
        );
        // Offline bisection on the buyer's February accrual onward at
        // 100 PSA, February 2024 being PSA month 14 of the January 2023
        // issue (.plans/notebook-analyst-remediation/psa-references/t_cmo_prices.py). US bank following dates, 30/360
        // spreads compounded semiannually, 99.60 clean. The decimal spread tolerance is the Brent
        // stopping error.
        assert!(
            (before - 0.000_001_028_064_575_026_022).abs() < 1e-8,
            "{before}"
        );
        assert!(
            (after + 0.000_000_241_579_476_201_181_4).abs() < 1e-8,
            "{after}"
        );
    }
}
