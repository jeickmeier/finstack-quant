//! Time-basis helpers for bond pricing (model maturity vs discount-curve dates).
//!
//! Structural simulation uses ACT/365F independently of coupon accrual. Discount factors
//! use the discount curve's own base date and day count at actual payment dates.

use crate::bond::Bond;
use finstack_quant_core::Result;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{Date, DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::time_grid::TimeGrid;
use finstack_quant_models::rates::clock::{ModelDiscountCurve, model_time};

/// Payment dates and actual coupon boundaries for ACT/365L bond timing.
///
/// Ordinary bonds use the canonical period builder without projecting coupon
/// amounts. Custom schedules retain the accrual metadata owned by each coupon.
///
/// The tuples contain `(payment_date, accrual_start, accrual_end)`.
///
/// # Arguments
///
/// * `bond` - Bond supplying schedule conventions or coupon-owned accrual metadata.
pub(crate) fn bond_coupon_dates(bond: &Bond) -> Result<Vec<(Date, Date, Date)>> {
    if let Some(schedule) = bond.custom_schedule() {
        let mut periods = Vec::new();
        for flow in schedule.get_flows() {
            if !(flow.get_kind().is_coupon() || flow.get_kind() == CFKind::Pik) {
                continue;
            }
            let accrual = flow.get_accrual().as_ref().ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "ACT/365L bond timing requires contractual coupon accrual metadata".into(),
                )
            })?;
            let period = accrual.get_context().get_coupon_period().ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "ACT/365L custom bond timing requires explicit full coupon_period metadata"
                        .into(),
                )
            })?;
            if period.0 >= period.1
                || accrual.get_start() < period.0
                || accrual.get_end() > period.1
            {
                return Err(finstack_quant_core::Error::Validation(
                    "ACT/365L custom bond accrual metadata lies outside its full coupon period"
                        .into(),
                ));
            }
            periods.push((flow.get_date(), period.0, period.1));
        }
        periods.sort_unstable();
        periods.dedup();
        let mut boundaries: Vec<_> = periods
            .iter()
            .map(|&(_, start, end)| (start, end))
            .collect();
        boundaries.sort_unstable();
        boundaries.dedup();
        if boundaries.windows(2).any(|pair| pair[0].1 > pair[1].0) {
            return Err(finstack_quant_core::Error::Validation(
                "ACT/365L custom bond timing requires non-overlapping full coupon periods".into(),
            ));
        }
        return Ok(periods);
    }
    use finstack_quant_cashflows::builder::{BuildPeriodsParams, build_periods};
    let Some(schedule_params) = bond.cashflow_spec.try_schedule() else {
        return Ok(Vec::new());
    };
    Ok(build_periods(BuildPeriodsParams::from_schedule(
        schedule_params,
        bond.issue_date,
        bond.maturity,
        None,
        None,
        Some(true),
    ))?
    .into_iter()
    .map(|period| {
        (
            period.get_payment_date(),
            period.get_accrual_start(),
            period.get_accrual_end(),
        )
    })
    .collect())
}

/// Actual full coupon boundaries, independent of operational payment dates.
///
/// # Arguments
///
/// * `bond` - Bond supplying canonical periods or explicit custom coupon metadata.
pub(crate) fn bond_coupon_periods(bond: &Bond) -> Result<Vec<(Date, Date)>> {
    let mut periods: Vec<_> = bond_coupon_dates(bond)?
        .into_iter()
        .map(|(_, start, end)| (start, end))
        .collect();
    periods.sort_unstable();
    periods.dedup();
    Ok(periods)
}

/// Sum core ACT/365L fractions over the actual enclosing coupon of each slice.
///
/// Missing coverage, including a payment lag outside the final accrual period,
/// is an error rather than an inferred coupon denominator.
///
/// # Arguments
///
/// * `periods` - Actual full coupon accrual boundaries covering the requested interval.
/// * `start` - Inclusive origin of the bond clock interval.
/// * `end` - Exclusive endpoint of the interval; must not precede `start`.
pub(crate) fn act365l_year_fraction(
    periods: &[(Date, Date)],
    start: Date,
    end: Date,
) -> Result<f64> {
    if start > end {
        return Err(finstack_quant_core::InputError::InvalidDateRange.into());
    }
    let mut current = start;
    let mut total = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    while current < end {
        let &(coupon_start, coupon_end) = periods
            .iter()
            .find(|&&(coupon_start, coupon_end)| coupon_start <= current && current < coupon_end)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "ACT/365L bond timing has no enclosing contractual coupon for {current} through {end}"
                ))
            })?;
        let slice_end = end.min(coupon_end);
        total.add(DayCount::Act365L.year_fraction(
            current,
            slice_end,
            DayCountContext {
                coupon_period: Some((coupon_start, coupon_end)),
                ..DayCountContext::default()
            },
        )?)?;
        current = slice_end;
    }
    total.get_total()
}

/// Remaining contractual coupon grid of a bond on the bond model clock.
///
/// ACT/365F event times are independent of contractual day-count accruals.
#[derive(Debug, Clone)]
pub(crate) struct BondModelSchedule {
    /// Final redemption date: the later of maturity and the last coupon date.
    pub(crate) horizon: Date,
    /// Model time of `horizon` in years.
    pub(crate) maturity_years: f64,
    /// Remaining coupons as `(model time, accrual year fraction, payment date)`.
    /// Coupons inside an ex-coupon window at `as_of` are excluded.
    pub(crate) coupons: Vec<(f64, f64, Date)>,
    /// Annualized coupon rates as decimals corresponding element-wise to `coupons`.
    pub(crate) coupon_rates: Vec<f64>,
    /// Accrued interest at `as_of` in currency units (negative inside an
    /// ex-coupon window).
    pub(crate) accrued: f64,
}

/// Build the remaining coupon grid and horizon of a fixed-coupon bond.
///
/// Coupon dates and accrual fractions come from the bond's own cashflow
/// schedule (cash, stub and PIK coupons), so the full next coupon is kept and
/// a model driven by this grid produces a dirty value.
pub(crate) fn bond_model_schedule(bond: &Bond, as_of: Date) -> Result<BondModelSchedule> {
    let schedule = bond.full_cashflow_schedule(&MarketContext::new(), as_of)?;
    let ex_coupon = bond.ex_terms();
    let default_rate = bond.cashflow_spec.fixed_coupon_rate().unwrap_or(0.0);
    let mut coupon_flows: Vec<(Date, f64, f64)> = Vec::new();
    for cf in schedule.get_flows() {
        if cf.get_date() <= as_of || !(cf.get_kind().is_coupon() || cf.get_kind() == CFKind::Pik) {
            continue;
        }
        if cf.get_kind().is_coupon()
            && let Some(rule) = ex_coupon
            && rule.is_detached(cf.get_date(), as_of)?
        {
            continue;
        }
        // Split coupons emit a cash and a PIK flow on the same date for one
        // accrual period; keep one entry per payment date.
        if coupon_flows
            .last()
            .is_some_and(|&(d, _, _)| d == cf.get_date())
        {
            continue;
        }
        coupon_flows.push((
            cf.get_date(),
            cf.get_accrual_factor(),
            cf.get_rate().unwrap_or(default_rate),
        ));
    }

    let horizon = coupon_flows
        .last()
        .map_or(bond.maturity, |&(d, _, _)| d.max(bond.maturity));
    let maturity_years = model_time(as_of, horizon);
    let mut coupons = Vec::with_capacity(coupon_flows.len());
    let mut coupon_rates = Vec::with_capacity(coupon_flows.len());
    for (date, accrual, rate) in coupon_flows {
        coupons.push((model_time(as_of, date), accrual, date));
        coupon_rates.push(rate);
    }
    let accrued = crate::bond::pricing::settlement::settlement_accrual(
        &schedule,
        as_of,
        bond.notional.currency(),
        &bond.first_ex_dates(&schedule)?,
    )?
    .amount();
    Ok(BondModelSchedule {
        horizon,
        maturity_years,
        coupons,
        coupon_rates,
        accrued,
    })
}

/// Constant continuously-compounded rate implied by the curve DF from `as_of` to `maturity`.
///
/// Uses [`Discounting::df_between_dates`] and `mat_years` on the bond model clock:
/// `r = -ln(DF) / mat_years`.
pub(crate) fn implied_flat_discount_rate_from_curve(
    disc: &DiscountCurve,
    as_of: Date,
    maturity: Date,
    mat_years: f64,
) -> Result<f64> {
    if mat_years <= 0.0 {
        return Ok(0.0);
    }
    let df = disc.df_between_dates(as_of, maturity)?;
    if df > 0.0 {
        Ok(-df.ln() / mat_years)
    } else {
        Ok(0.0)
    }
}

/// Prepare the same event times for discounting and structural simulation.
/// Bound the union before allocating. In the discounting pass each event
/// can retain a knot, its width and a pair of time and factor.
pub(super) fn merton_grid(
    horizon: f64,
    steps_per_year: usize,
    coupons: impl ExactSizeIterator<Item = f64>,
) -> Result<TimeGrid> {
    let count = (horizon * steps_per_year as f64).ceil();
    let max_nodes = MAX_WORKSPACE_BYTES / (4 * size_of::<f64>());
    let max_steps = max_nodes.saturating_sub(coupons.len()).saturating_sub(1);
    if !(1.0..=max_steps as f64).contains(&count) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Merton requires a positive step count with an event grid within {MAX_WORKSPACE_BYTES} bytes"
        )));
    }
    let steps = count as usize;
    let events: Vec<_> = coupons.collect();
    if events.first().is_some_and(|&t| t <= 0.0) || events.windows(2).any(|w| w[0] > w[1]) {
        return Err(finstack_quant_core::Error::Validation(
            "Merton coupons require positive, ordered times".into(),
        ));
    }
    TimeGrid::uniform_with_required_times(horizon, steps, &events)
}

/// Sample the native discount clock on the simulation grid. Exact dated
/// knots retain their contractual dates, fractional days interpolate the
/// source clock between adjacent dates without rounding the payment time.
pub(crate) fn bond_cashflow_dfs_on_model_grid(
    disc: &DiscountCurve,
    as_of: Date,
    schedule: &BondModelSchedule,
    steps_per_year: usize,
) -> Result<Vec<(f64, f64)>> {
    let grid = merton_grid(
        schedule.maturity_years,
        steps_per_year,
        schedule.coupons.iter().map(|row| row.0),
    )?;
    let curve = ModelDiscountCurve::new(disc, as_of)?;
    let mut dfs = Vec::new();
    dfs.try_reserve_exact(grid.get_num_steps()).map_err(|err| {
        finstack_quant_core::Error::Validation(format!(
            "cannot allocate Merton discount knots: {err}"
        ))
    })?;
    for &t in &grid.get_times()[1..] {
        dfs.push((t, curve.get_df(t)?));
    }
    Ok(dfs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same accrual slice with another reference coupon period.
    fn with_coupon_period(
        accrual: &finstack_quant_core::cashflow::CashFlowAccrual,
        coupon_period: Option<(Date, Date)>,
    ) -> finstack_quant_core::Result<finstack_quant_core::cashflow::CashFlowAccrual> {
        let ctx = accrual.get_context();
        finstack_quant_core::cashflow::CashFlowAccrual::new(
            accrual.get_start(),
            accrual.get_end(),
            accrual.get_day_count(),
            accrual.get_projected_index_rate(),
            finstack_quant_core::dates::DayCountContextState::new(
                ctx.get_calendar_id().map(str::to_owned),
                ctx.get_frequency(),
                ctx.get_bus_basis(),
                coupon_period,
                ctx.get_end_is_termination_date(),
            )?,
        )
    }
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::money::Money;
    use time::macros::date;

    #[test]
    fn merton_discount_grid_preserves_exact_coupon_and_stub_horizon() {
        let as_of = date!(2024 - 01 - 01);
        // ACT/365F model clock, ACT/360 coupon clock, twenty-day coupon.
        let coupon = 0.0547945205479452;
        let schedule = BondModelSchedule {
            maturity_years: 0.10136986301369863,
            horizon: date!(2024 - 02 - 07),
            coupons: vec![(coupon, 0.05555555555555555, date!(2024 - 01 - 21))],
            coupon_rates: vec![0.04],
            accrued: 0.0,
        };
        let curve = DiscountCurve::builder("GRID")
            .base_date(as_of)
            .knots([(0.0, 1.0), (2.0, 0.9)])
            .day_count(DayCount::Act360)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
            .build()
            .unwrap();
        let dfs = bond_cashflow_dfs_on_model_grid(&curve, as_of, &schedule, 12).unwrap();
        let expected = [0.050684931506849315, coupon, 0.10136986301369863];
        assert_eq!(dfs.iter().map(|knot| knot.0).collect::<Vec<_>>(), expected);
        assert!((dfs[0].1 - curve.df(0.05138888888888889).unwrap()).abs() < 1e-14);
        assert_eq!(
            dfs[1].1,
            curve
                .df_between_dates(as_of, date!(2024 - 01 - 21))
                .unwrap()
        );
        for steps in [0, 400_000_000, usize::MAX] {
            assert!(bond_cashflow_dfs_on_model_grid(&curve, as_of, &schedule, steps).is_err());
        }
    }

    #[test]
    fn merton_event_union_preserves_adjacent_coupon_times() {
        let adjacent = 0.5_f64.next_up();
        let grid = merton_grid(1.0, 2, [0.5, adjacent, 1.0].into_iter()).unwrap();
        assert_eq!(grid.get_times(), &[0.0, 0.5, adjacent, 1.0]);
        assert!(merton_grid(1.0, 2, [adjacent, 0.5].into_iter()).is_err());
    }

    fn with_edited_rows(
        schedule: &finstack_quant_cashflows::builder::CashFlowSchedule,
        edit: impl Fn(&mut finstack_quant_core::cashflow::CashFlowParams),
    ) -> finstack_quant_cashflows::builder::CashFlowSchedule {
        let (flows, notional, meta) = schedule.clone().into_parts();
        let flows = flows
            .iter()
            .map(|flow| {
                let mut row = finstack_quant_core::cashflow::CashFlowParams::from(flow);
                edit(&mut row);
                row.build().expect("valid row")
            })
            .collect();
        finstack_quant_cashflows::builder::CashFlowSchedule::from_flows(flows, notional, meta)
            .expect("valid schedule")
    }

    #[test]
    fn act365l_bond_model_and_coupon_clocks_keep_independent_bases() {
        let mut spec = crate::bond::CashflowSpec::fixed(
            0.05,
            finstack_quant_core::dates::Tenor::semi_annual(),
            DayCount::Act365L,
        )
        .expect("spec");
        if let crate::bond::CashflowSpec::Fixed(spec) = &mut spec {
            spec.schedule
                .update(|input| {
                    input.business_day_convention =
                        finstack_quant_core::dates::BusinessDayConvention::Unadjusted
                })
                .expect("valid adjustment");
        }
        let bond = Bond::builder()
            .id("ACT365L-MODEL".into())
            .notional(Money::from((1000_i64, Currency::USD)))
            .issue_date(date!(2023 - 10 - 15))
            .maturity(date!(2025 - 04 - 15))
            .cashflow_spec(spec)
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .attributes(finstack_quant_core::types::Attributes::new())
            .build()
            .expect("bond");
        let as_of = date!(2023 - 12 - 15);
        let model = bond_model_schedule(&bond, as_of).expect("model schedule");
        // 305 days at 366 then 182 at 365 on the coupon clock. The
        // separate model clock uses 487 ACT/365F days throughout.
        let expected = 1.3319634703196348;
        assert!((model.maturity_years - 1.3342465753424657).abs() < 1e-14);
        assert_eq!(model.coupons.len(), 3);
        assert!((model.coupons[0].0 - 0.33424657534246577).abs() < 1e-14);
        assert!((model.coupons[0].1 - 0.5).abs() < 1e-14);
        // USD 50 annual coupon, 61 days elapsed in a 366-day coupon year.
        assert!((model.accrued - 8.333333333333334).abs() < 1e-12);
        let periods = bond_coupon_periods(&bond).expect("coupon periods");
        assert!(
            act365l_year_fraction(&periods, as_of, date!(2025 - 04 - 16),).is_err(),
            "payment lag beyond the final coupon requires explicit coverage"
        );
        // Deferring coupons to one payment date retains distinct contractual
        // periods: the last uses 365, while the earlier ones use 366.
        let source = bond
            .full_cashflow_schedule(&MarketContext::new(), as_of)
            .expect("custom source");
        let custom = with_edited_rows(&source, |flow| {
            if flow.kind.is_coupon() {
                flow.date = bond.maturity;
            }
        });
        let mut custom_bond = bond.clone();
        let fixed_schedule = match &bond.cashflow_spec {
            crate::bond::CashflowSpec::Fixed(fixed) => fixed.schedule.clone(),
            _ => unreachable!(),
        };
        custom_bond.cashflow_spec = crate::bond::CashflowSpec::custom_with_conventions(
            custom.clone(),
            fixed_schedule.clone(),
        );
        let custom_periods = bond_coupon_periods(&custom_bond).expect("explicit coupon periods");
        assert_eq!(custom_periods, periods);
        assert!(
            (act365l_year_fraction(&custom_periods, as_of, bond.maturity,).expect("custom clock")
                - expected)
                .abs()
                < 1e-14
        );
        let custom_flows = custom_bond
            .pricing_dated_cashflows(&MarketContext::new(), as_of)
            .expect("deferred coupon flows");
        assert!(
            crate::bond::pricing::quote_conversions::bond_flow_times(
                &custom_bond,
                &custom_flows,
                as_of,
            )
            .is_err(),
            "dated-flow aggregation cannot recover distinct coupon timings on one payment date"
        );
        let mut delayed = bond.clone();
        delayed.maturity = date!(2025 - 06 - 01);
        if let crate::bond::CashflowSpec::Fixed(spec) = &mut delayed.cashflow_spec {
            spec.schedule
                .update(|input| {
                    input.business_day_convention =
                        finstack_quant_core::dates::BusinessDayConvention::Following
                })
                .expect("valid adjustment");
            spec.schedule
                .update(|input| input.payment_lag_days = 3)
                .expect("valid schedule update");
        }
        let delayed_model = bond_model_schedule(&delayed, as_of).expect("delayed model schedule");
        assert_eq!(delayed_model.horizon, date!(2025 - 06 - 05));
        // The delayed payment is 538 ACT/365F days after valuation.
        assert!((delayed_model.maturity_years - 1.473972602739726).abs() < 1e-14);
        let curve = DiscountCurve::builder("MODEL-DATES")
            .base_date(as_of)
            .knots([(0.0, 1.0), (3.0, 0.88)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("model discount curve");
        let dfs = bond_cashflow_dfs_on_model_grid(&curve, as_of, &delayed_model, 12)
            .expect("actual payment discount knots");
        let final_df = dfs
            .iter()
            .find(|(time, _)| (*time - delayed_model.maturity_years).abs() < 1e-14)
            .expect("horizon discount factor")
            .1;
        assert!(
            (final_df
                - curve
                    .df_between_dates(as_of, date!(2025 - 06 - 05))
                    .expect("payment date discount"))
            .abs()
                < 1e-14
        );
        // A subinterval cannot identify its enclosing coupon without full
        // boundaries, and overlapping full coupons are ambiguous.
        {
            let flow_accrual = custom
                .get_flows()
                .iter()
                .find_map(|flow| {
                    flow.get_kind()
                        .is_coupon()
                        .then_some(flow.get_accrual().as_ref())
                        .flatten()
                })
                .expect("coupon accrual");
            assert!(with_coupon_period(flow_accrual, None).is_err());
        }
        let bare = with_edited_rows(&custom, |flow| {
            if flow.kind.is_coupon() {
                flow.accrual = None;
            }
        });
        let mut bare_bond = bond.clone();
        bare_bond.cashflow_spec =
            crate::bond::CashflowSpec::custom_with_conventions(bare, fixed_schedule.clone());
        assert!(bond_coupon_periods(&bare_bond).is_err());
        let overlap = with_edited_rows(&custom, |flow| {
            if let Some(accrual) = &mut flow.accrual
                && accrual.get_start() == bond.issue_date
            {
                *accrual = with_coupon_period(accrual, Some((bond.issue_date, bond.maturity)))
                    .expect("coupon period");
            }
        });
        let mut overlap_bond = bond;
        overlap_bond.cashflow_spec =
            crate::bond::CashflowSpec::custom_with_conventions(overlap, fixed_schedule);
        assert!(bond_coupon_periods(&overlap_bond).is_err());
    }

    #[test]
    fn merton_uses_one_model_clock_and_retains_coupon_day_counts() {
        let as_of = date!(2025 - 01 - 01);
        let maturity = date!(2030 - 01 - 01);
        let bond_365 = crate::bond::Bond::builder()
            .id("B365".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(as_of)
            .maturity(maturity)
            .cashflow_spec(
                crate::bond::CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::semi_annual(),
                    DayCount::Act365F,
                )
                .expect("spec"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .attributes(finstack_quant_core::types::Attributes::new())
            .build()
            .expect("bond");
        let model_365 = bond_model_schedule(&bond_365, as_of).expect("yf");

        let bond_360 = crate::bond::Bond::builder()
            .id("B360".into())
            .notional(Money::from((100_i64, Currency::USD)))
            .issue_date(as_of)
            .maturity(maturity)
            .cashflow_spec(
                crate::bond::CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::semi_annual(),
                    DayCount::Thirty360,
                )
                .expect("spec"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .attributes(finstack_quant_core::types::Attributes::new())
            .build()
            .expect("bond");
        let model_360 = bond_model_schedule(&bond_360, as_of).expect("yf");
        assert_eq!(model_365.maturity_years, 5.002739726027397);
        assert_eq!(model_365.maturity_years, model_360.maturity_years);
        assert_eq!(model_365.coupons[0].0, model_360.coupons[0].0);
        assert_ne!(model_365.coupons[0].1, model_360.coupons[0].1);
    }
}
