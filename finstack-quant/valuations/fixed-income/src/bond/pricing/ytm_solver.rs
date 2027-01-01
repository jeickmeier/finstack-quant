//! Enhanced YTM solver.
//!
//! Provides a robust yield-to-maturity solver using Brent's method with
//! intelligent initial guesses.

use finstack_quant_core::Result;
use finstack_quant_core::dates::Tenor;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::{growth, proportional_change};
use finstack_quant_core::money::Money;

use super::quote_conversions::{
    YieldCompounding, bond_flow_times, moosmuller_flow_times, price_from_ytm_timed_with_anchor,
};

/// Specification for yield-to-maturity calculations
#[derive(Debug, Clone, Copy)]
pub struct YtmPricingSpec {
    /// Day count convention for accrual calculations
    pub day_count: DayCount,
    /// Bond notional amount
    pub notional: Money,
    /// Annual coupon rate (as decimal, e.g., 0.05 for 5%)
    pub coupon_rate: f64,
    /// Yield compounding convention
    pub compounding: YieldCompounding,
    /// Coupon payment frequency
    pub frequency: Tenor,
}

/// YTM solver tolerance on the yield axis.
///
/// `1e-12` keeps the price residual near `D_mod × notional × 1e-12` (about
/// $0.00001 per $1M face at duration 7), tight enough for deterministic,
/// benchmark-grade yields.
const YTM_TOLERANCE: f64 = 1e-12;

/// Maximum Brent iterations before the YTM solve reports non-convergence.
///
/// Brent typically converges in 5-15 iterations; the cap stops pathological
/// inputs (negative flows, multiple IRRs) from looping.
const YTM_MAX_ITERATIONS: usize = 50;

/// Solve quoted yield from contractual times already measured by the instrument.
///
/// Seeds Brent with a current-yield plus pull-to-par guess; one-cashflow
/// conventions with a closed-form inverse skip the root solve. Brent runs with
/// `YTM_TOLERANCE` on the yield axis and at most `YTM_MAX_ITERATIONS`.
///
/// # Arguments
///
/// * `cashflows` - Actual payment dates, contractual year fractions, and currency amounts.
/// * `target_price` - Dirty currency price reproduced by discounting these flows.
/// * `spec` - Notional, coupon, frequency, and compounding conventions for the yield solve.
///
/// # Errors
///
/// Returns `Err` when the target price is non-positive, the cashflows are
/// empty, a pricing evaluation fails, or Brent does not converge.
pub(crate) fn solve_ytm_timed(
    cashflows: &[(Date, f64, Money)],
    target_price: Money,
    spec: YtmPricingSpec,
) -> Result<f64> {
    solve_ytm_timed_with_anchor(cashflows, target_price, spec, None)
}

/// Solve quoted yield with an optional explicit contractual Moosmüller anchor `w`.
pub(crate) fn solve_ytm_timed_with_anchor(
    cashflows: &[(Date, f64, Money)],
    target_price: Money,
    spec: YtmPricingSpec,
    moosmuller_w: Option<f64>,
) -> Result<f64> {
    let target = target_price.amount();
    if target <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "target price must be positive, got {target}"
        )));
    }
    if cashflows.is_empty() {
        return Err(finstack_quant_core::Error::from(
            finstack_quant_core::InputError::TooFewPoints,
        ));
    }

    // Single non-zero future bucket has a closed-form inverse (VALUATIONS-BONDS-10).
    // Zero-amount intermediate/past flows never force Brent fallback.
    let mut single_bucket: Option<(f64, f64)> = None;
    let mut has_multiple_buckets = false;
    let mut has_non_positive_future = false;
    for &(_, years, amount) in cashflows {
        let amt = amount.amount();
        if amt == 0.0 {
            continue;
        }
        if years <= 0.0 {
            has_multiple_buckets = true;
            break;
        }
        if amt < 0.0 {
            has_non_positive_future = true;
            break;
        }
        match &mut single_bucket {
            None => single_bucket = Some((years, amt)),
            Some((bucket_years, bucket_amt)) if (*bucket_years - years).abs() == 0.0 => {
                *bucket_amt += amt;
            }
            Some(_) => {
                has_multiple_buckets = true;
                break;
            }
        }
    }
    let mut closed_form_ytm = None;
    if !has_multiple_buckets
        && !has_non_positive_future
        && let Some((years, fv)) = single_bucket
        && years > 0.0
        && fv > 0.0
    {
        let m = spec.frequency.payments_per_year()?.max(1.0);
        closed_form_ytm = match spec.compounding {
            YieldCompounding::Rate(rate_comp) => Some(rate_comp.rate_from_df(target / fv, years)?),
            YieldCompounding::Moosmuller => {
                // VALUATIONS-BONDS-10 §5 & §8:
                // - When `k == 0`, simple inverse over `w`.
                // - When `w == 1/m` (on-grid regular periods), the factor
                //   collapses to `(1 + y/m)^(-(k+1))`, which has an exact
                //   full-precision periodic inverse.
                // - Otherwise (fractional `w < 1/m` and `k > 0`), fall through
                //   to Brent on the full Moosmüller factor.
                let (w, k_minus_1) = match moosmuller_w {
                    Some(w) => {
                        let k_minus_1 = if years <= w + 1e-12 {
                            0.0
                        } else {
                            ((years - w) * m).round().max(0.0)
                        };
                        (w, k_minus_1)
                    }
                    None => super::quote_conversions::moosmuller_anchor_and_k(years, years, m),
                };
                if k_minus_1 == 0.0 {
                    Some(proportional_change(target, fv)? / w)
                } else if (w - 1.0 / m).abs() <= 1e-12 {
                    Some(
                        m * growth::annualize_positive_ratio(
                            target,
                            fv,
                            k_minus_1 + 1.0,
                            "Moosmüller yield",
                        )?,
                    )
                } else {
                    None
                }
            }
            YieldCompounding::Street => {
                Some(m * growth::annualize_positive_ratio(target, fv, m * years, "Street yield")?)
            }
        };
    }

    let ytm = match closed_form_ytm {
        Some(ytm) => ytm,
        None => {
            // VALUATIONS-BONDS-10 §7–§8: when all strictly future cashflows are
            // non-negative and at least one is positive, P(y) is strictly
            // decreasing on its compounding domain (y > y_domain_lower). Verify
            // an explicit bounded sign-changing bracket inside the domain before
            // invoking Brent, rather than relying on blind unbounded expansion.
            let m = spec.frequency.payments_per_year()?.max(1.0);
            let mut max_t = 0.0_f64;
            let mut all_future_non_negative = true;
            let mut has_positive_future = false;
            let mut sum_positive_future = 0.0_f64;
            for &(_, years, amount) in cashflows {
                let amt = amount.amount();
                if amt == 0.0 {
                    continue;
                }
                if years > 0.0 {
                    max_t = max_t.max(years);
                    if amt < 0.0 {
                        all_future_non_negative = false;
                    } else {
                        has_positive_future = true;
                        sum_positive_future += amt;
                    }
                }
            }
            let domain_lower = match spec.compounding {
                YieldCompounding::Rate(finstack_quant_core::math::Compounding::Continuous) => -10.0,
                YieldCompounding::Rate(finstack_quant_core::math::Compounding::Simple) => {
                    if max_t > 0.0 {
                        (-1.0 / max_t) + 1e-9
                    } else {
                        -10.0
                    }
                }
                YieldCompounding::Rate(finstack_quant_core::math::Compounding::Periodic(
                    m_rate,
                )) => -f64::from(m_rate.get()) + 1e-9,
                YieldCompounding::Street => -m + 1e-9,
                YieldCompounding::Moosmuller => {
                    let w = moosmuller_w.unwrap_or(1.0 / m).max(1e-12);
                    (-m).max(-1.0 / w) + 1e-9
                }
            };
            // Cap the finite ordered search domain at -70% (intersected with the
            // exact compounding lower bound) so unreachable multi-thousand-x par
            // targets fail rather than solving near the compounding singularity.
            let domain_lower = domain_lower.max(-0.70);
            let eval_residual = |y: f64| -> Result<f64> {
                Ok(price_from_ytm_timed_with_anchor(
                    cashflows,
                    spec.frequency,
                    y,
                    spec.compounding,
                    moosmuller_w,
                )? - target)
            };
            let initial_guess =
                initial_guess(cashflows, target_price, &spec)?.max(domain_lower + 1e-6);
            if all_future_non_negative && has_positive_future {
                let f_guess = eval_residual(initial_guess)?;
                if f_guess.abs() <= 1e-14 * target.abs().max(1.0) {
                    initial_guess
                } else {
                    // Strictly monotone decreasing objective: expand toward the
                    // direction of the root within the exact compounding domain.
                    let (lo, hi) = if f_guess > 0.0 {
                        // Price at guess is too high -> root lies above initial_guess.
                        let mut lo = initial_guess;
                        let mut hi = (initial_guess + 0.05).max(0.05);
                        let mut step = 0.05;
                        let mut found = false;
                        for _ in 0..40 {
                            let f_hi = eval_residual(hi)?;
                            if f_hi <= 0.0 {
                                found = true;
                                break;
                            }
                            lo = hi;
                            step *= 2.0;
                            hi = (hi + step).min(100.0);
                            if hi >= 100.0 {
                                found = eval_residual(hi)? <= 0.0;
                                break;
                            }
                        }
                        if !found {
                            return Err(finstack_quant_core::Error::Validation(format!(
                                "YTM target price {target} is below the minimum achievable price \
                                 within the yield domain [y_min={domain_lower:.6}, 100.0] \
                                 (undiscounted cash sum={sum_positive_future})"
                            )));
                        }
                        (lo, hi)
                    } else {
                        // Price at guess is too low -> root lies in (domain_lower, initial_guess].
                        let mut hi = initial_guess;
                        let mut lo = (initial_guess - 0.05).max(domain_lower);
                        let mut step = 0.05;
                        let mut found = false;
                        for _ in 0..40 {
                            let f_lo = eval_residual(lo)?;
                            if f_lo >= 0.0 {
                                found = true;
                                break;
                            }
                            hi = lo;
                            if lo <= domain_lower {
                                break;
                            }
                            step *= 2.0;
                            lo = (lo - step).max(domain_lower);
                        }
                        if !found {
                            return Err(finstack_quant_core::Error::Validation(format!(
                                "YTM target price {target} exceeds the maximum achievable price \
                                 within the yield domain (y_min={domain_lower:.6})"
                            )));
                        }
                        (lo, hi)
                    };
                    BrentSolver::new(YTM_TOLERANCE, YTM_MAX_ITERATIONS)?.solve_in_bracket(
                        eval_residual,
                        lo,
                        hi,
                    )?
                }
            } else {
                // Signed cashflow strip (non-monotone): fall back to checked
                // bounded Brent with the explicit domain lower bound.
                BrentSolver::new(YTM_TOLERANCE, YTM_MAX_ITERATIONS)?.solve(
                    eval_residual,
                    initial_guess,
                    domain_lower.max(-10.0),
                    100.0,
                    0.05,
                    25,
                )?
            }
        }
    };
    // Post-solve dirty price residual gate for BOTH analytic and Brent paths
    // (VALUATIONS-BONDS-10 §8).
    let repriced = price_from_ytm_timed_with_anchor(
        cashflows,
        spec.frequency,
        ytm,
        spec.compounding,
        moosmuller_w,
    )?;
    let residual = (repriced - target).abs();
    let tol = 1e-8
        * target
            .abs()
            .max(spec.notional.amount().abs() * 1e-12)
            .max(1.0);
    if !ytm.is_finite() || !repriced.is_finite() || residual > tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "YTM solver failed dirty-price residual gate: repriced={repriced}, target={target}, residual={residual} > tol={tol}"
        )));
    }
    Ok(ytm)
}

/// Current yield plus half the annualised pull-to-par, clamped to
/// `[-1, 10]`; only Brent's starting point, not a bound.
fn initial_guess(
    cashflows: &[(Date, f64, Money)],
    target_price: Money,
    spec: &YtmPricingSpec,
) -> Result<f64> {
    let current_yield = spec.coupon_rate * spec.notional.amount() / target_price.amount();
    let years_to_maturity = cashflows
        .last()
        .map(|(_, years, _)| *years)
        .ok_or(finstack_quant_core::InputError::TooFewPoints)?;
    if years_to_maturity <= 0.0 {
        return Ok(current_yield);
    }
    let price_pct = target_price.amount() / spec.notional.amount();
    let pull_to_par = (1.0 / price_pct - 1.0) / years_to_maturity;
    let initial_guess = current_yield + 0.5 * pull_to_par;
    // Clamp to [-1.0, 10.0] to seed Brent for distressed debt with YTMs up to
    // ~1000% while still providing reasonable bounds. The clamp only affects
    // the initial guess; Brent will continue searching outside this band.
    Ok(initial_guess.clamp(-1.0, 10.0))
}

/// Solve bond yield with contractual coupon boundaries for ACT/365L timing.
///
/// # Arguments
///
/// * `bond` - Bond supplying actual coupon schedule conventions or custom metadata.
/// * `cashflows` - Dated signed payments to discount from `as_of`.
/// * `as_of` - Settlement date used as the yield clock origin.
/// * `target_price` - Dirty price in currency units that the yield must reproduce.
/// * `spec` - Coupon, notional, and compounding conventions used by the solver.
pub(crate) fn solve_bond_ytm(
    bond: &crate::bond::Bond,
    cashflows: &[(Date, Money)],
    as_of: Date,
    target_price: Money,
    spec: YtmPricingSpec,
) -> Result<f64> {
    let (timed, compounding, moosmuller_w) = match spec.compounding {
        YieldCompounding::Street => {
            let (t, c) = super::quote_conversions::street_flow_times(bond, cashflows, as_of)?;
            (t, c, None)
        }
        YieldCompounding::Moosmuller => {
            let (t, w) = moosmuller_flow_times(bond, cashflows, as_of)?;
            (t, YieldCompounding::Moosmuller, Some(w))
        }
        other @ YieldCompounding::Rate(_) => {
            (bond_flow_times(bond, cashflows, as_of)?, other, None)
        }
    };
    solve_ytm_timed_with_anchor(
        &timed,
        target_price,
        YtmPricingSpec {
            compounding,
            ..spec
        },
        moosmuller_w,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    #[test]
    fn act365l_fixed_and_floating_bond_yield_round_trip_uses_actual_coupons() {
        use crate::bond::{Bond, CashflowSpec};
        use finstack_quant_core::dates::BusinessDayConvention;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
        use finstack_quant_core::types::Attributes;
        use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
        use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
        use finstack_quant_valuations_core::metrics::MetricId;

        let issue = date!(2023 - 10 - 15);
        let as_of = date!(2023 - 12 - 15);
        let notional = Money::from((1000_i64, Currency::USD));
        let frequency = Tenor::semi_annual();
        let market = MarketContext::new()
            .insert(
                DiscountCurve::builder("ACT365L-DISC")
                    .base_date(issue)
                    .knots([(0.0, 1.0), (3.0, 0.88)])
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("discount curve"),
            )
            .expect("insert market curve")
            .insert(
                ForwardCurve::flat(
                    "ACT365L-FWD",
                    issue,
                    0.04,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("forward curve"),
            )
            .expect("insert market curve")
            .insert_series(crate::bond::tests::usd_fixings(
                "ACT365L-FWD",
                &[
                    (issue, 0.04),
                    (date!(2023 - 10 - 16), 0.04),
                    (date!(2023 - 12 - 01), 0.04),
                ],
            ));
        // Offline ACT/365L coupon worksheet. For each maturity, fixed then
        // projected coupons: actual-date PV, 4.7% yield price (USD),
        // Macaulay years and scaled convexity. Projection uses the 4%
        // fixing then the ACT/365F forward curve plus 100 bp.
        for (maturity, convention, lag, final_time, final_payment, references) in [
            (
                date!(2025 - 04 - 15),
                BusinessDayConvention::Unadjusted,
                0,
                1.3319634703196348,
                date!(2025 - 04 - 15),
                [
                    (
                        1017.0577837643026,
                        1012.099588110267,
                        1.2958262080182423,
                        2.2489914139989534,
                    ),
                    (
                        1017.4951964939066,
                        1012.5352826929243,
                        1.2957198873338085,
                        2.2487159128916363,
                    ),
                ],
            ),
            (
                date!(2025 - 06 - 01),
                BusinessDayConvention::Following,
                3,
                1.4603787708660827,
                date!(2025 - 06 - 05),
                [
                    (
                        1011.0174715853822,
                        1006.0796863798935,
                        1.4242415085646898,
                        2.643726820853276,
                    ),
                    (
                        1011.4522877482445,
                        1006.5127894798519,
                        1.4241351878802564,
                        2.643425252878849,
                    ),
                ],
            ),
        ] {
            for (
                mut cashflow_spec,
                (expected_curve_pv, expected_target, expected_duration, expected_convexity),
            ) in [
                CashflowSpec::fixed(0.05, frequency, DayCount::Act365L).expect("fixed spec"),
                CashflowSpec::floating("ACT365L-FWD", 100.0, frequency, DayCount::Act365L, Some(0))
                    .expect("floating spec"),
            ]
            .into_iter()
            .zip(references)
            {
                match &mut cashflow_spec {
                    CashflowSpec::Fixed(spec) => {
                        spec.schedule
                            .update(|input| input.business_day_convention = convention)
                            .expect("valid schedule update");
                        spec.schedule
                            .update(|input| input.payment_lag_days = lag)
                            .expect("valid schedule update");
                    }
                    CashflowSpec::Floating(spec) => {
                        spec.schedule
                            .update(|input| input.business_day_convention = convention)
                            .expect("valid schedule update");
                        spec.schedule
                            .update(|input| input.payment_lag_days = lag)
                            .expect("valid schedule update");
                    }
                    _ => unreachable!("fixture contains only fixed/floating coupons"),
                }
                let mut bond = Bond::builder()
                    .id("ACT365L-YTM".into())
                    .notional(notional)
                    .issue_date(issue)
                    .maturity(maturity)
                    .cashflow_spec(cashflow_spec)
                    .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
                    .discount_curve_id("ACT365L-DISC".into())
                    .attributes(Attributes::new())
                    .settlement_convention(crate::bond::BondSettlementConvention {
                        settlement_days: 0,
                        settlement_calendar_id: Some("weekends_only".into()),
                        ..Default::default()
                    })
                    .build()
                    .expect("bond");
                let flows = bond.pricing_dated_cashflows(&market, as_of).expect("flows");
                let timed = bond_flow_times(&bond, &flows, as_of).expect("coupon times");
                assert_eq!(timed.last().expect("final flow").0, final_payment);
                assert!((timed.last().expect("final flow").1 - final_time).abs() < 1e-14);
                let curve_pv =
                    crate::bond::pricing::discount::price_with_oas(&bond, &market, as_of, 0.0)
                        .expect("actual-date curve price");
                assert!(
                    (curve_pv - expected_curve_pv).abs() < 1e-10,
                    "{maturity}, {curve_pv}, {expected_curve_pv}, {timed:?}"
                );
                let yield_rate = 0.047;
                let target = super::super::quote_conversions::price_from_ytm(
                    &bond, &flows, as_of, yield_rate,
                )
                .expect("bond yield price");
                assert!(
                    (target - expected_target).abs() < 1e-10,
                    "{maturity}, {target}, {expected_target}, {timed:?}"
                );
                let solved = solve_bond_ytm(
                    &bond,
                    &flows,
                    as_of,
                    Money::new(expected_target, Currency::USD).expect("target"),
                    YtmPricingSpec {
                        day_count: DayCount::Act365L,
                        frequency,
                        notional,
                        coupon_rate: 0.05,
                        compounding: YieldCompounding::Street,
                    },
                )
                .expect("ACT365L yield");
                assert!((solved - yield_rate).abs() < 1e-10);
                bond.instrument_pricing_overrides = InstrumentPricingOverrides::default()
                    .with_quoted_dirty_price_currency(expected_target);
                let result = bond
                    .price_with_metrics(
                        &market,
                        as_of,
                        &[
                            MetricId::Ytm,
                            MetricId::DurationMac,
                            MetricId::Convexity,
                            MetricId::ZSpread,
                        ],
                        PricingOptions::default(),
                    )
                    .expect("schedule-aware bond metrics");
                assert!((result.get_measures()["ytm"] - yield_rate).abs() < 1e-10);
                assert!((result.get_measures()["duration_mac"] - expected_duration).abs() < 1e-12);
                assert!((result.get_measures()["convexity"] - expected_convexity).abs() < 1e-12);
                let repriced = super::super::quote_conversions::price_from_z_spread(
                    &bond,
                    &market,
                    as_of,
                    result.get_measures()["z_spread"],
                )
                .expect("z-spread round trip");
                assert!((repriced - expected_target).abs() < 1e-7);
            }
        }
        // The raw date conversion cannot select ACT/365L coupon denominators.
        assert!(
            super::super::quote_conversions::flow_times(
                DayCount::Act365L,
                &[(date!(2025 - 06 - 05), notional)],
                as_of,
            )
            .is_err()
        );
    }

    #[test]
    fn ytm_solves_for_an_act_act_icma_bond_settling_off_a_coupon_date() {
        use crate::bond::{Bond, CashflowSpec};
        use finstack_quant_core::market_data::context::MarketContext;

        let as_of = date!(2025 - 03 - 17);
        let notional = Money::from((1000_i64, Currency::USD));
        let frequency = Tenor::semi_annual();
        let bond = Bond::builder()
            .id("ICMA-STREET".into())
            .notional(notional)
            .issue_date(date!(2025 - 01 - 15))
            .maturity(date!(2027 - 07 - 15))
            .cashflow_spec(CashflowSpec::fixed(0.0425, frequency, DayCount::ActActIsma).unwrap())
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .attributes(Default::default())
            .settlement_convention(crate::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ..Default::default()
            })
            .build()
            .unwrap();
        let flows = bond
            .pricing_dated_cashflows(&MarketContext::new(), as_of)
            .unwrap();
        let ytm = solve_bond_ytm(
            &bond,
            &flows,
            as_of,
            notional,
            YtmPricingSpec {
                day_count: DayCount::ActActIsma,
                notional,
                coupon_rate: 0.0425,
                compounding: YieldCompounding::Street,
                frequency,
            },
        )
        .expect("mid-period ICMA settlement");
        // Offline bisection for USD 1,000 dirty, five 21.25 coupons and par
        // redemption, with 120 of 181 days remaining to the first coupon.
        assert!((ytm - 0.04574886702420877).abs() < 1e-12);
    }

    // ACT/365F from 2025-01-01, including the 2028 leap day.
    fn annual_flows() -> [(Date, f64, Money); 5] {
        let coupon = Money::from((50_i64, Currency::USD));
        [
            (date!(2026 - 01 - 01), 1.0, coupon),
            (date!(2027 - 01 - 01), 2.0, coupon),
            (date!(2028 - 01 - 01), 3.0, coupon),
            (date!(2029 - 01 - 01), 4.002739726027397, coupon),
            (
                date!(2030 - 01 - 01),
                5.002739726027397,
                Money::from((1050_i64, Currency::USD)),
            ),
        ]
    }

    #[test]
    fn test_ytm_solver_par_bond() {
        let notional = Money::from((1000_i64, Currency::USD));
        let ytm = solve_ytm_timed(
            &annual_flows(),
            notional,
            YtmPricingSpec {
                day_count: DayCount::Act365F,
                notional,
                coupon_rate: 0.05,
                compounding: YieldCompounding::Street,
                frequency: Tenor::annual(),
            },
        )
        .expect("should succeed");
        // Offline bisection of the annual 5% cashflows at par.
        assert!((ytm - 0.049973343466978126).abs() < 1e-12);
    }

    /// An invalid compounding base during bracketing must not create a fake root.
    #[test]
    fn ytm_unreachable_target_does_not_return_fake_yield() {
        let notional = Money::from((1000_i64, Currency::USD));
        let result = solve_ytm_timed(
            &annual_flows(),
            Money::from((5_000_000_i64, Currency::USD)),
            YtmPricingSpec {
                day_count: DayCount::Act365F,
                notional,
                coupon_rate: 0.05,
                compounding: YieldCompounding::Street,
                frequency: Tenor::annual(),
            },
        );

        assert!(
            result.is_err(),
            "an unreachable target price must surface as Err, not a fake yield \
             from a sign-flipped objective residual"
        );
    }

    #[test]
    fn test_zcb_ytm_honors_street_compounding() {
        let maturity = date!(2027 - 01 - 01);
        let cashflows = [(maturity, 2.0, Money::from((1000_i64, Currency::USD)))];
        let target_price = Money::from((900_i64, Currency::USD));

        let ytm = solve_ytm_timed(
            &cashflows,
            target_price,
            YtmPricingSpec {
                day_count: DayCount::Act365F,
                notional: Money::from((1000_i64, Currency::USD)),
                coupon_rate: 0.0,
                compounding: YieldCompounding::Street,
                frequency: Tenor::semi_annual(),
            },
        )
        .expect("should solve");

        let expected = 0.053380192160681794;
        assert!((ytm - expected).abs() < 1e-12);
    }

    #[test]
    fn street_zero_coupon_retains_tiny_premium_and_discount() {
        let face = Money::from((1_000_000_000_000_000_i64, Currency::USD));
        let flows = [(date!(2027 - 01 - 01), 2.0, face)];
        let spec = YtmPricingSpec {
            day_count: DayCount::Act365F,
            notional: face,
            coupon_rate: 0.0,
            compounding: YieldCompounding::Street,
            frequency: Tenor::semi_annual(),
        };
        // 120-digit Decimal fourth roots of the exact face/price ratios.
        for (price, expected) in [
            (999_999_999_999_999_i64, 5.000000000000003e-16),
            (1_000_000_000_000_001_i64, -4.999999999999996e-16),
        ] {
            let actual =
                solve_ytm_timed(&flows, Money::from((price, Currency::USD)), spec).unwrap();
            assert!((actual - expected).abs() < 4e-31);
        }
    }

    #[test]
    fn test_zcb_ytm_honors_moosmuller_simple_first_period() {
        let maturity = date!(2027 - 01 - 01);
        let cashflows = [(maturity, 2.0, Money::from((1000_i64, Currency::USD)))];
        let target_price = Money::from((900_i64, Currency::USD));

        let ytm = solve_ytm_timed(
            &cashflows,
            target_price,
            YtmPricingSpec {
                day_count: DayCount::Act365F,
                notional: Money::from((1000_i64, Currency::USD)),
                coupon_rate: 0.0,
                compounding: YieldCompounding::Moosmuller,
                frequency: Tenor::annual(),
            },
        )
        .expect("should solve");

        // VALUATIONS-BONDS-10 §5 & §8: at t=2.0, m=1 => w=1.0, k=1 so
        // 1000 / (1 + y)^2 = 900 => sqrt(1000/900) - 1 (50-digit Python Decimal).
        let expected = 0.054_092_553_389_459_78;
        assert!((ytm - expected).abs() < 1e-12, "ytm={ytm} vs {expected}");
    }

    #[test]
    fn single_nonzero_bucket_ignores_zero_intermediate_flows() {
        let notional = Money::from((1000_i64, Currency::USD));
        let target = Money::from((900_i64, Currency::USD));
        let flows = [
            (date!(2026 - 01 - 01), 1.0, Money::zero(Currency::USD)),
            (date!(2027 - 07 - 01), 2.5, notional),
        ];
        // Offline 50-digit Python Decimal formulas for 900 -> 1000 at t = 2.5, m = 2:
        // Moosmuller has w=0.5, k=4 => 1000 / (1 + y/2)^5 = 900.
        for (compounding, expected) in [
            (
                YieldCompounding::Rate(finstack_quant_core::math::Compounding::Continuous),
                0.042_144_206_263_130_52,
            ),
            (YieldCompounding::Street, 0.042_591_375_200_270_13),
            (YieldCompounding::Moosmuller, 0.042_591_375_200_270_13),
        ] {
            let ytm = solve_ytm_timed(
                &flows,
                target,
                YtmPricingSpec {
                    day_count: DayCount::Act365F,
                    notional,
                    coupon_rate: 0.0,
                    compounding,
                    frequency: Tenor::semi_annual(),
                },
            )
            .expect("single non-zero bucket");
            assert!(
                (ytm - expected).abs() < 1e-12,
                "{compounding:?}: {ytm} vs {expected}"
            );
        }
    }
}
