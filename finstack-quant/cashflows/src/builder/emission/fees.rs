//! Fee cashflow emission (periodic and fixed fees on the builder pipeline).

use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

use crate::builder::legs::PeriodicFee;
use crate::builder::specs::{FeeAccrualBasis, FeeBase};
use finstack_quant_core::decimal::f64_to_decimal;

use crate::builder::coupon_amount::{exact, restore};
use finstack_quant_core::math::stats::exact::rational_to_f64;
use finstack_quant_core::{Error, Result};
use num_rational::BigRational;

/// Exact difference of two cumulative accrual prefixes within one fee parent.
fn weight(previous: &BigRational, prefix: f64) -> Result<BigRational> {
    let current = exact(f64_to_decimal(prefix)?);
    if &current < previous {
        return Err(Error::Validation(
            "fee parent accrual prefixes must be nondecreasing".into(),
        ));
    }
    Ok(current - previous)
}

/// Portion of the contractual fee grid earned during one coupon period.
pub(crate) struct ProjectedFeeSegment {
    pub(crate) end: Date,
    pub(crate) coupon: usize,
    pub(crate) year_fraction: f64,
    pub(crate) accrual_weight: BigRational,
}

impl crate::builder::CompiledCashFlowPlan {
    /// Sculpting has one drawn fee leg. Intersect its independent calendar with
    /// coupon balance boundaries without moving any fee settlements.
    pub(crate) fn sculpting_fee_segments(
        &self,
        coupons: &[super::ProjectedPeriodRate],
    ) -> finstack_quant_core::Result<Vec<ProjectedFeeSegment>> {
        let Some(fee) = self.periodic_fees.first() else {
            return Ok(Vec::new());
        };
        let mut segments: Vec<ProjectedFeeSegment> = Vec::with_capacity(coupons.len());
        let mut coupon = 0;
        for entry in &fee.grid.periods {
            let mut start = entry.period.accrual_start;
            let fee_end = entry.period.accrual_end;
            let mut previous = exact(Decimal::ZERO);
            while start < fee_end {
                let Some(period) = coupons.get(coupon) else {
                    // The balance is zero after economic redemption. Keep
                    // the actual fee parent end for settlement attribution.
                    if let Some(last) = segments
                        .last_mut()
                        .filter(|s| s.end > entry.period.accrual_start)
                    {
                        last.end = fee_end;
                    }
                    return Ok(segments);
                };
                let end = period.accrual_end.min(fee_end);
                if start < end {
                    let prefix =
                        fee.grid
                            .year_fraction(&entry.period, entry.period.accrual_start, end)?;
                    let delta = weight(&previous, prefix)?;
                    let year_fraction = rational_to_f64(&delta)?;
                    previous += &delta;
                    segments.push(ProjectedFeeSegment {
                        end,
                        coupon,
                        year_fraction,
                        accrual_weight: delta,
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

/// Emit one cash fee per original parent ending today, after all balances
/// before today have been posted. The closing movement today is excluded.
pub(in crate::builder) fn emit_fees_on(
    d: Date,
    periodic_fees: &[PeriodicFee],
    cursors: &mut [usize],
    outstanding_history: &[(Date, Decimal)],
    ccy: Currency,
    new_flows: &mut Vec<CashFlow>,
) -> Result<()> {
    for (fee, cursor) in periodic_fees.iter().zip(cursors.iter_mut()) {
        while let Some(entry) = fee.grid.periods.get(*cursor) {
            let period = &entry.period;
            let start = period.accrual_start;
            let end = period.accrual_end;
            if end > d {
                break;
            }
            if end < d || start >= end {
                return Err(Error::Validation(
                    "periodic fee requires a complete nonempty parent".into(),
                ));
            }
            let segments = match fee.accrual_basis {
                FeeAccrualBasis::Opening => smallvec::smallvec![(
                    start,
                    end,
                    super::balances::balance_at(outstanding_history, start)?
                )],
                FeeAccrualBasis::Integrated => {
                    super::balances::balance_segments(outstanding_history, start, end)?
                }
            };
            let mut previous = exact(Decimal::ZERO);
            let mut weighted = exact(Decimal::ZERO);
            let mut yf = 0.0;
            for (_, until, stock) in segments {
                if stock < Decimal::ZERO {
                    return Err(Error::Validation("negative fee balance".into()));
                }
                let base = match &fee.base {
                    FeeBase::Drawn => exact(stock),
                    FeeBase::Undrawn { commitment } => {
                        if commitment.currency() != ccy {
                            return Err(Error::Validation(
                                "undrawn fee commitment currency must match the cashflow currency"
                                    .into(),
                            ));
                        }
                        (exact(commitment.amount_decimal()) - exact(stock))
                            .max(exact(Decimal::ZERO))
                    }
                };
                yf = fee.grid.year_fraction(period, start, until)?;
                let delta = weight(&previous, yf)?;
                weighted += base * &delta;
                previous += delta;
            }
            let annual = exact(fee.bp) / exact(Decimal::from(10_000));
            let rate = rational_to_f64(&annual)?;
            let amount = restore(&(weighted * annual))?;
            let accrual = fee.grid.accrual(period, start, end, None)?;
            new_flows.push(
                CashFlowParams::new(
                    period.payment_date,
                    None,
                    Money::from_decimal(amount, ccy),
                    CFKind::Fee,
                    yf,
                    Some(rate),
                )
                .with_accrual(accrual)
                .build()?,
            );
            *cursor += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::FeeSpec;
    use crate::builder::compiler::build_fee_schedules;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn emit(
        day_count: DayCount,
        basis: FeeAccrualBasis,
        base: FeeBase,
        bp: Decimal,
        history: &[(Date, Decimal)],
    ) -> Result<Vec<CashFlow>> {
        let spec = FeeSpec::PeriodicBp {
            base,
            bp,
            day_count,
            accrual_basis: basis,
            frequency: Tenor::annual(),
            business_day_convention: BusinessDayConvention::Unadjusted,
            calendar_id: "weekends_only".into(),
            stub: StubKind::None,
        };
        let end = date!(2026 - 01 - 01);
        let schedule = build_fee_schedules(date!(2025 - 01 - 01), end, &[spec])?;
        let mut flows = Vec::new();
        emit_fees_on(
            end,
            &schedule.periodic_fees,
            &mut [0],
            history,
            Currency::USD,
            &mut flows,
        )?;
        Ok(flows)
    }

    #[test]
    fn literal_fees_survive_outside_the_principal_horizon() {
        use crate::builder::{AmortizationSpec, CashFlowSchedule, PrincipalExchange};

        let issue = date!(2025 - 01 - 01);
        let maturity = date!(2026 - 01 - 01);
        let before = date!(2024 - 12 - 07);
        let after = date!(2026 - 01 - 03);
        let zero = Money::from_decimal(Decimal::ZERO, Currency::GBP);
        let rebate = Money::from_decimal(dec!(-1.1234), Currency::EUR);
        let mut builder = CashFlowSchedule::builder();
        builder
            .principal(
                Money::from_decimal(dec!(100), Currency::USD),
                issue,
                issue,
                maturity,
            )
            .unwrap()
            .principal_exchange(PrincipalExchange::InitialAndFinal)
            .unwrap()
            .amortization(AmortizationSpec::None)
            .unwrap()
            .fee(FeeSpec::Fixed {
                date: before,
                amount: zero,
            })
            .unwrap()
            .fee(FeeSpec::Fixed {
                date: after,
                amount: rebate,
            })
            .unwrap()
            .fee(FeeSpec::Fixed {
                date: after,
                amount: rebate,
            })
            .unwrap();
        let schedule = builder.build(None, None).unwrap();
        let fees: Vec<_> = schedule
            .get_flows()
            .iter()
            .filter(|row| row.get_kind() == CFKind::Fee)
            .map(|row| (row.get_date(), row.get_amount(), row.get_principal_delta()))
            .collect();
        assert_eq!(
            fees,
            [
                (before, zero, None),
                (after, rebate, None),
                (after, rebate, None)
            ]
        );
    }

    #[test]
    fn one_fee_per_parent_clips_each_undrawn_base_before_weighting() {
        // CASHFLOWS-009 exact references. Two equal 30/360 half-years, with
        // the latter fully drawn. The end-date repayment affects neither.
        let history = [
            (date!(2025 - 01 - 01), dec!(50)),
            (date!(2025 - 07 - 01), dec!(150)),
            (date!(2026 - 01 - 01), dec!(0)),
        ];
        for (basis, amount) in [
            (FeeAccrualBasis::Opening, dec!(0.50)),
            (FeeAccrualBasis::Integrated, dec!(0.25)),
        ] {
            let fees = emit(
                DayCount::Thirty360,
                basis,
                FeeBase::Undrawn {
                    commitment: Money::from_decimal(dec!(100), Currency::USD),
                },
                dec!(100),
                &history,
            )
            .unwrap();
            assert_eq!(fees.len(), 1);
            assert_eq!(fees[0].get_amount().amount_decimal(), amount);
            assert_eq!(fees[0].get_date(), date!(2026 - 01 - 01));
            let accrual = fees[0].get_accrual().as_ref().unwrap();
            assert_eq!(
                (accrual.get_start(), accrual.get_end()),
                (date!(2025 - 01 - 01), date!(2026 - 01 - 01))
            );
        }
        // OneOne assigns all weight to the first nonempty interval.
        let fees = emit(
            DayCount::OneOne,
            FeeAccrualBasis::Integrated,
            FeeBase::Drawn,
            dec!(-100),
            &history,
        )
        .unwrap();
        assert_eq!(fees[0].get_amount().amount_decimal(), dec!(-0.5));
    }

    #[test]
    fn exact_parent_restoration_and_history_admission() {
        let start = date!(2025 - 01 - 01);
        let tiny = dec!(0.0000000000000000000000000001);
        let drawn = |bp, history: &[(Date, Decimal)]| {
            emit(
                DayCount::Thirty360,
                FeeAccrualBasis::Integrated,
                FeeBase::Drawn,
                bp,
                history,
            )
        };
        // CASHFLOWS-009. The annual rate alone is below Decimal range.
        let fees = drawn(tiny, &[(start, dec!(10000000000000000000000000000))]).unwrap();
        assert_eq!(fees[0].get_amount().amount_decimal(), dec!(0.0001));
        assert!(drawn(dec!(1), &[(start, tiny)]).is_err());
        // 0.2 and 0.4 times the smallest Decimal step restore once to one step.
        let fees = drawn(
            dec!(4000),
            &[
                (start, tiny),
                (date!(2025 - 07 - 01), dec!(0.0000000000000000000000000002)),
            ],
        )
        .unwrap();
        assert_eq!(fees[0].get_amount().amount_decimal(), tiny);
        assert!(drawn(Decimal::ZERO, &[]).is_err());
        assert!(drawn(Decimal::ZERO, &[(date!(2025 - 07 - 01), dec!(10))]).is_err());
        let zero = drawn(Decimal::ZERO, &[(start, dec!(10))]).unwrap();
        assert_eq!(zero.len(), 1);
        assert_eq!(zero[0].get_amount().amount_decimal(), Decimal::ZERO);
    }
}
