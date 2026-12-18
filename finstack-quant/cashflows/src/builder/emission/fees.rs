//! Fee cashflow emission (periodic and fixed fees on the builder pipeline).

use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

use crate::builder::compiler::PeriodicFee;
use crate::builder::specs::{FeeAccrualBasis, FeeBase};
use finstack_quant_core::decimal::f64_to_decimal;

/// Conversion factor from basis points to rate (1 bp = 0.0001).
const BP_TO_RATE: Decimal = Decimal::from_parts(1, 0, 0, false, 4);

fn checked_fee_amount(
    base: Decimal,
    bp: Decimal,
    year_fraction: Decimal,
) -> finstack_quant_core::Result<Decimal> {
    if base.is_zero() || bp.is_zero() || year_fraction.is_zero() {
        return Ok(Decimal::ZERO);
    }
    let mut factors = [base, bp, BP_TO_RATE, year_fraction];
    // Pair the largest and smallest magnitudes before each multiplication.
    // This avoids overflowing a large notional/quote product or rounding a
    // tiny rate/accrual factor to zero when the final fee is representable.
    for remaining in (2..=factors.len()).rev() {
        factors[..remaining].sort_by_key(|factor| factor.abs());
        factors[0] = factors[0]
            .checked_mul(factors[remaining - 1])
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "periodic fee amount exceeds Decimal range".into(),
                )
            })?;
    }
    Ok(factors[0])
}

impl PeriodicFee {
    /// Use the same contractual denominator for sizing, attribution and emitted fees.
    fn segment_accrual(
        &self,
        entry: &crate::builder::date_generation::CompiledPeriod,
        start: Date,
        end: Date,
    ) -> finstack_quant_core::Result<(f64, finstack_quant_core::dates::DayCountContext<'static>)>
    {
        use crate::builder::periods::{AccrualConventions, period_day_count_context};
        let period = &entry.period;
        let icma = self.schedule.day_count == DayCount::ActActIsma;
        let context = period_day_count_context(
            period,
            self.calendar,
            AccrualConventions {
                grid_anchor: icma.then_some(self.grid_anchor),
                is_known_regular: !entry.is_stub
                    && self.schedule.roll_rule == crate::builder::RollRule::None,
                ..AccrualConventions::from_schedule(&self.schedule)
            },
            self.terminal_accrual_end == Some(end),
        )?;
        // Sizing can populate the fraction on this exact fee period. A
        // skeletal period starts at zero. Recompute zero and partial slices
        // using the original reference dates and termination convention.
        let fraction = if start == period.accrual_start
            && end == period.accrual_end
            && period.accrual_year_fraction > 0.0
        {
            period.accrual_year_fraction
        } else if icma {
            crate::builder::date_generation::icma_sliced_year_fraction(
                start,
                end,
                context,
                Some(self.schedule.end_of_month),
                Some(self.grid_anchor),
            )?
        } else {
            crate::builder::contractual_accrual(
                self.schedule.day_count,
                (period.accrual_start, period.accrual_end),
                start,
                end,
                context,
            )?
        };
        Ok((fraction, context))
    }
}

/// Portion of the contractual fee grid earned during one coupon period.
pub(crate) struct ProjectedFeeSegment {
    pub(crate) start: Date,
    pub(crate) end: Date,
    pub(crate) coupon: usize,
    pub(crate) year_fraction: f64,
}

impl crate::builder::CompiledCashFlowPlan {
    /// Sculpting has one drawn fee leg. Intersect its independent calendar with
    /// coupon balance boundaries without moving any fee settlements.
    pub(crate) fn sculpting_fee_segments(
        &mut self,
        coupons: &[super::ProjectedPeriodRate],
    ) -> finstack_quant_core::Result<Vec<ProjectedFeeSegment>> {
        let Some(fee) = self.periodic_fees.first_mut() else {
            return Ok(Vec::new());
        };
        let mut segments = Vec::with_capacity(coupons.len());
        let mut coupon = 0;
        for i in 0..fee.periods.len() {
            let entry = fee.periods[i];
            let mut start = entry.period.accrual_start;
            let fee_end = entry.period.accrual_end;
            while start < fee_end {
                let Some(period) = coupons.get(coupon) else {
                    // The balance is zero after the final economic redemption.
                    return Ok(segments);
                };
                let end = period.accrual_end.min(fee_end);
                if start < end {
                    let (year_fraction, _) = fee.segment_accrual(&entry, start, end)?;
                    if start == entry.period.accrual_start && end == fee_end {
                        fee.periods[i].period.accrual_year_fraction = year_fraction;
                    }
                    segments.push(ProjectedFeeSegment {
                        start,
                        end,
                        coupon,
                        year_fraction,
                    });
                    start = end;
                }
                if period.accrual_end <= start {
                    coupon += 1;
                }
            }
        }
        Ok(segments)
    }
}

/// Emit fee cashflows on a specific date.
///
/// Processes periodic fees (based on drawn/undrawn balances) that accrue on
/// the given date. Fixed fees are emitted by the caller, not here.
///
/// For periodic fees, computes the fee amount as `base * bp * year_fraction`
/// where base is either the drawn balance or the undrawn balance (commitment - outstanding).
///
/// When a fee's `accrual_basis` is `PointInTime`, the outstanding balance is
/// sampled at the period's accrual start from `outstanding_history` (falling
/// back to the live `outstanding` only when no history exists). With
/// `TimeWeightedAverage`, each constant-balance interval uses the contractual
/// day count and emits its own accrual metadata. This preserves leap-year,
/// intraperiod balance changes, and undrawn-limit clipping semantics.
///
/// Any non-zero fee amount is emitted; negative fees (rebates) are preserved
/// as negative cashflows.
pub(in crate::builder) fn emit_fees_on(
    d: Date,
    periodic_fees: &[PeriodicFee],
    cursors: &mut [usize],
    outstanding: Decimal,
    outstanding_history: &[(Date, Decimal)],
    ccy: Currency,
    new_flows: &mut Vec<CashFlow>,
) -> finstack_quant_core::Result<()> {
    if periodic_fees.is_empty() {
        return Ok(());
    }
    for (pf, cursor) in periodic_fees.iter().zip(cursors.iter_mut()) {
        while *cursor < pf.periods.len() && pf.periods[*cursor].period.accrual_end < d {
            *cursor += 1;
        }
        if pf
            .periods
            .get(*cursor)
            .is_none_or(|entry| entry.period.accrual_end != d)
        {
            continue;
        }
        let rate = pf.bp.as_f64() * 1e-4;
        while let Some(entry) = pf.periods.get(*cursor) {
            if entry.period.accrual_end != d {
                break;
            }
            *cursor += 1;
            let period = &entry.period;
            let segments = if pf.accrual_basis == FeeAccrualBasis::PointInTime {
                if period.accrual_start >= period.accrual_end {
                    continue;
                }
                let bal = super::balances::balance_at(
                    outstanding_history,
                    period.accrual_start,
                    outstanding,
                );
                smallvec::smallvec![(period.accrual_start, period.accrual_end, bal)]
            } else {
                super::balances::balance_segments(
                    outstanding_history,
                    period.accrual_start,
                    period.accrual_end,
                    outstanding,
                )
            };
            for &(accrual_start, accrual_end, effective_outstanding) in &segments {
                let (yf, day_count_ctx) = pf.segment_accrual(entry, accrual_start, accrual_end)?;
                let is_termination_date = pf.terminal_accrual_end == Some(accrual_end);
                let base_amt = match &pf.base {
                    FeeBase::Drawn => effective_outstanding,
                    FeeBase::Undrawn { commitment } => {
                        if commitment.currency() != ccy {
                            return Err(finstack_quant_core::Error::Validation(
                                "undrawn fee commitment currency must match the cashflow currency"
                                    .to_string(),
                            ));
                        }
                        let commitment_dec = commitment.amount_decimal();
                        (commitment_dec - effective_outstanding).max(Decimal::ZERO)
                    }
                };

                let fee_amt_dec = checked_fee_amount(base_amt, pf.bp, f64_to_decimal(yf)?)?;

                if !fee_amt_dec.is_zero() {
                    let accrual = crate::builder::schedule_cashflow_accrual(
                        accrual_start,
                        accrual_end,
                        pf.schedule.day_count,
                        None,
                        super::accrual_context_state(
                            &pf.schedule,
                            day_count_ctx.coupon_period,
                            is_termination_date,
                        )?,
                        pf.grid_anchor,
                        pf.schedule.end_of_month,
                    )?;
                    new_flows.push(
                        CashFlowParams::new(
                            period.payment_date,
                            None,
                            Money::from_decimal(fee_amt_dec, ccy),
                            CFKind::Fee,
                            yf,
                            Some(rate),
                        )
                        .with_accrual(accrual)
                        .build()?,
                    );
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::compiler::PeriodicFee;
    use crate::builder::compiler::build_fee_schedules;
    use crate::builder::{FeeAccrualBasis, FeeBase, FeeSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};
    use rust_decimal_macros::dec;
    use time::Month;

    fn make_periodic_fee(
        start: Date,
        end: Date,
        day_count: DayCount,
        bp: Decimal,
        accrual_basis: FeeAccrualBasis,
        base: FeeBase,
    ) -> PeriodicFee {
        let spec = FeeSpec::PeriodicBp {
            base,
            bp,
            accrual_basis,
            day_count,
            frequency: Tenor::quarterly(),
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: "weekends_only".into(),
            stub: finstack_quant_core::dates::StubKind::ShortBack,
        };
        let schedules = build_fee_schedules(start, end, &[spec]).expect("quarterly fee schedule");
        assert_eq!(schedules.periodic_fees.len(), 1);
        schedules
            .periodic_fees
            .into_iter()
            .next()
            .expect("compiled fee")
    }

    #[test]
    fn b14_fee_uses_contract_daycount_on_each_balance_segment() {
        let start = time::macros::date!(2023 - 12 - 01);
        let event = time::macros::date!(2023 - 12 - 31);
        let end = time::macros::date!(2024 - 03 - 01);
        let fee = make_periodic_fee(
            start,
            end,
            DayCount::ActAct,
            dec!(50),
            FeeAccrualBasis::TimeWeightedAverage,
            FeeBase::Drawn,
        );
        let mut flows = Vec::new();
        emit_fees_on(
            end,
            &[fee],
            &mut [0],
            Decimal::ZERO,
            &[(start, dec!(1000000)), (event, Decimal::ZERO)],
            Currency::USD,
            &mut flows,
        )
        .expect("valid fee accrual");
        // Decimal ACT/ACT reference, 30 days in 2023. Zero balance
        // after the event carries no charge. Allow sub-cent binary rounding.
        assert_eq!(flows.len(), 1);
        assert_eq!(flows[0].get_date(), end);
        let accrual = flows[0].get_accrual().as_ref().expect("fee accrual");
        assert_eq!((accrual.get_start(), accrual.get_end()), (start, event));
        assert!((flows[0].get_amount().amount() - 410.958904109589).abs() < 1e-8);
    }

    #[test]
    fn point_in_time_matches_original_behavior() {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;

        let pf = make_periodic_fee(
            start,
            end,
            DayCount::Act360,
            dec!(50),
            FeeAccrualBasis::PointInTime,
            FeeBase::Drawn,
        );

        let outstanding = dec!(1000000);
        let history: Vec<(Date, Decimal)> = Vec::new();
        let mut flows = Vec::new();

        emit_fees_on(
            payment,
            &[pf],
            &mut [0],
            outstanding,
            &history,
            Currency::USD,
            &mut flows,
        )
        .expect("valid date");

        assert_eq!(flows.len(), 1);
        let fee = flows[0].get_amount().amount();
        assert!((fee - 1250.0).abs() < 0.01, "Expected ~1250.0, got {}", fee);
        let accrual = flows[0]
            .get_accrual()
            .as_ref()
            .expect("periodic fee should own its accrual metadata");
        assert_eq!((accrual.get_start(), accrual.get_end()), (start, end));
        assert_eq!(accrual.get_day_count(), DayCount::Act360);
    }

    #[test]
    fn twa_with_constant_outstanding_matches_point_in_time() {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;
        let outstanding = dec!(1000000);

        let history: Vec<(Date, Decimal)> = vec![(start, outstanding)];

        let pf_pit = make_periodic_fee(
            start,
            end,
            DayCount::Act360,
            dec!(50),
            FeeAccrualBasis::PointInTime,
            FeeBase::Drawn,
        );
        let mut flows_pit = Vec::new();
        emit_fees_on(
            payment,
            &[pf_pit],
            &mut [0],
            outstanding,
            &history,
            Currency::USD,
            &mut flows_pit,
        )
        .expect("valid date");

        let pf_twa = make_periodic_fee(
            start,
            end,
            DayCount::Act360,
            dec!(50),
            FeeAccrualBasis::TimeWeightedAverage,
            FeeBase::Drawn,
        );
        let mut flows_twa = Vec::new();
        emit_fees_on(
            payment,
            &[pf_twa],
            &mut [0],
            outstanding,
            &history,
            Currency::USD,
            &mut flows_twa,
        )
        .expect("valid date");

        assert_eq!(flows_pit.len(), 1);
        assert_eq!(flows_twa.len(), 1);
        // Independent ACT/360 charge at 50 bp on one million for 90 days.
        for flow in [&flows_twa[0], &flows_pit[0]] {
            assert_eq!(flow.get_date(), payment);
            assert!((flow.get_amount().amount() - 1250.0).abs() < 1e-10);
        }
        assert!(
            (flows_pit[0].get_amount().amount() - flows_twa[0].get_amount().amount()).abs() < 1e-10,
            "PIT={} vs TWA={}",
            flows_pit[0].get_amount().amount(),
            flows_twa[0].get_amount().amount()
        );
    }

    #[test]
    fn twa_with_varying_outstanding_computes_weighted_average() {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let mid = Date::from_calendar_date(2025, Month::February, 14).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;

        let history: Vec<(Date, Decimal)> = vec![(start, dec!(1000000)), (mid, dec!(500000))];

        let pf = make_periodic_fee(
            start,
            end,
            DayCount::Act360,
            dec!(50),
            FeeAccrualBasis::TimeWeightedAverage,
            FeeBase::Drawn,
        );

        let mut flows = Vec::new();
        emit_fees_on(
            payment,
            &[pf],
            &mut [0],
            dec!(500000),
            &history,
            Currency::USD,
            &mut flows,
        )
        .expect("valid date");

        assert_eq!(flows.len(), 2);
        // Offline Decimal ACT/360 charges for 30 and 60 days respectively.
        // Check each segment to binary conversion precision.
        for (flow, (from, to, amount)) in flows.iter().zip([
            (start, mid, 416.6666666666667),
            (mid, end, 416.6666666666667),
        ]) {
            assert_eq!(flow.get_date(), payment);
            let accrual = flow.get_accrual().as_ref().expect("fee accrual");
            assert_eq!((accrual.get_start(), accrual.get_end()), (from, to));
            assert!((flow.get_amount().amount() - amount).abs() < 1e-10);
        }
    }

    #[test]
    fn twa_undrawn_base_uses_weighted_average() {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let mid = Date::from_calendar_date(2025, Month::February, 14).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;
        let commitment = 2_000_000.0;

        let history: Vec<(Date, Decimal)> = vec![(start, dec!(1000000)), (mid, dec!(500000))];

        let pf = make_periodic_fee(
            start,
            end,
            DayCount::Act360,
            dec!(50),
            FeeAccrualBasis::TimeWeightedAverage,
            FeeBase::Undrawn {
                commitment: Money::new(commitment, Currency::USD).expect("valid money fixture"),
            },
        );

        let mut flows = Vec::new();
        emit_fees_on(
            payment,
            &[pf],
            &mut [0],
            dec!(500000),
            &history,
            Currency::USD,
            &mut flows,
        )
        .expect("valid date");

        assert_eq!(flows.len(), 2);
        // Offline Decimal ACT/360 charges for 30 and 60 days respectively.
        // Check each segment to binary conversion precision.
        for (flow, (from, to, amount)) in flows
            .iter()
            .zip([(start, mid, 416.6666666666667), (mid, end, 1250.0)])
        {
            assert_eq!(flow.get_date(), payment);
            let accrual = flow.get_accrual().as_ref().expect("fee accrual");
            assert_eq!((accrual.get_start(), accrual.get_end()), (from, to));
            assert!((flow.get_amount().amount() - amount).abs() < 1e-10);
        }
    }

    #[test]
    fn point_in_time_uses_period_start_balance_on_amortizing_schedule() {
        // The balance amortizes from 1,000,000 (period start) to 800,000 (live
        // balance on the payment date). PointInTime must price off the
        // period-start balance, not the post-amortization payment-date balance.
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;

        let history: Vec<(Date, Decimal)> = vec![(start, dec!(1000000))];

        let pf = make_periodic_fee(
            start,
            end,
            DayCount::Act360,
            dec!(50),
            FeeAccrualBasis::PointInTime,
            FeeBase::Drawn,
        );

        let mut flows = Vec::new();
        emit_fees_on(
            payment,
            &[pf],
            &mut [0],
            dec!(800000), // live balance after same-date amortization
            &history,
            Currency::USD,
            &mut flows,
        )
        .expect("valid fee inputs");

        assert_eq!(flows.len(), 1);
        let fee = flows[0].get_amount().amount();
        // 1,000,000 * 50bp * 90/360 = 1250.0 (golden, period-start base)
        assert!(
            (fee - 1250.0).abs() < 0.01,
            "PointInTime fee must use period-start balance: expected 1250.0, got {fee}"
        );
    }

    #[test]
    fn negative_periodic_fee_emitted_as_rebate() {
        let start = Date::from_calendar_date(2025, Month::January, 15).expect("valid date");
        let end = Date::from_calendar_date(2025, Month::April, 15).expect("valid date");
        let payment = end;

        let history: Vec<(Date, Decimal)> = vec![(start, dec!(1000000))];

        let pf = make_periodic_fee(
            start,
            end,
            DayCount::Act360,
            dec!(-50), // negative bp: rebate
            FeeAccrualBasis::PointInTime,
            FeeBase::Drawn,
        );

        let mut flows = Vec::new();
        emit_fees_on(
            payment,
            &[pf],
            &mut [0],
            dec!(1000000),
            &history,
            Currency::USD,
            &mut flows,
        )
        .expect("valid fee inputs");

        assert_eq!(flows.len(), 1, "negative fee must not be dropped");
        let fee = flows[0].get_amount().amount();
        assert!(
            (fee + 1250.0).abs() < 0.01,
            "Expected -1250.0 rebate, got {fee}"
        );
    }
}
