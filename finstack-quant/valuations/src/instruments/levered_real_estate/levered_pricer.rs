//! Levered real estate equity pricer implementation.

use super::levered::LeveredRealEstateEquity;
use crate::instruments::Instrument;
use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_equity::real_estate::pricer as asset_pricer;
use std::collections::BTreeMap;

pub(crate) fn compute_pv_raw(
    inst: &LeveredRealEstateEquity,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    validate_currency(inst)?;
    let (asset_pv, asset_currency) = inst.asset.base_value_raw_with_currency(market, as_of)?;
    if asset_currency != inst.currency {
        return Err(Error::CurrencyMismatch {
            expected: inst.currency,
            actual: asset_currency,
        });
    }
    Ok(asset_pv - financing_pv_raw(inst, market, as_of)?)
}

pub(crate) fn compute_pv(
    inst: &LeveredRealEstateEquity,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Money> {
    Money::from_model_value(compute_pv_raw(inst, market, as_of)?, inst.currency)
}

/// Unrounded total PV of the financing instruments, in the equity currency.
pub(crate) fn financing_pv_raw(
    inst: &LeveredRealEstateEquity,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    let mut total = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    for financing in &inst.financing {
        let (amount, currency) = financing
            .as_instrument()
            .base_value_raw_with_currency(market, as_of)?;
        if currency != inst.currency {
            return Err(Error::CurrencyMismatch {
                expected: inst.currency,
                actual: currency,
            });
        }
        total.add(amount)?;
    }
    total.get_total()
}

/// Total PV of the financing instruments, in the equity currency.
pub(crate) fn financing_pv(
    inst: &LeveredRealEstateEquity,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    financing_pv_raw(inst, market, as_of)
}

/// Gross liability PV of the financing instruments (summing only positive
/// liability positions without netting offsetting assets/hedges).
pub(crate) fn gross_liability_pv(
    inst: &LeveredRealEstateEquity,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<f64> {
    let mut total = 0.0;
    for financing in &inst.financing {
        let pv = financing.as_instrument().value(market, as_of)?;
        if pv.currency() != inst.currency {
            return Err(Error::CurrencyMismatch {
                expected: inst.currency,
                actual: pv.currency(),
            });
        }
        if pv.amount() > 0.0 {
            total += pv.amount();
        }
    }
    Ok(total)
}

pub(crate) fn validate_currency(inst: &LeveredRealEstateEquity) -> finstack_quant_core::Result<()> {
    if inst.asset.currency != inst.currency {
        return Err(Error::CurrencyMismatch {
            expected: inst.asset.currency,
            actual: inst.currency,
        });
    }
    for financing in &inst.financing {
        let financing_currency = financing.currency();
        if financing_currency != inst.currency {
            return Err(Error::CurrencyMismatch {
                expected: inst.currency,
                actual: financing_currency,
            });
        }
    }
    Ok(())
}

pub(crate) fn asset_sale_proceeds_at(
    inst: &LeveredRealEstateEquity,
    as_of: Date,
    exit: Date,
) -> finstack_quant_core::Result<f64> {
    let Some((_d, proceeds)) = asset_pricer::sale_proceeds_at(&inst.asset, as_of, exit)? else {
        return Err(Error::Validation(
            "sale_price or terminal_cap_rate is required to compute sale proceeds".into(),
        ));
    };
    Ok(proceeds)
}

pub(crate) fn financing_schedules_supported(
    inst: &LeveredRealEstateEquity,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Vec<finstack_quant_cashflows::builder::CashFlowSchedule>> {
    let mut schedules = Vec::with_capacity(inst.financing.len());
    for financing in &inst.financing {
        let sched = financing.as_instrument().cashflow_schedule(market, as_of)?;
        let initial_currency = sched
            .get_opening()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("tracked principal required".into())
            })?
            .balance
            .currency();
        if initial_currency != inst.currency {
            return Err(Error::CurrencyMismatch {
                expected: inst.currency,
                actual: initial_currency,
            });
        }
        for cf in sched.get_flows() {
            let flow_currency = cf.get_amount().currency();
            if flow_currency != inst.currency {
                return Err(Error::CurrencyMismatch {
                    expected: inst.currency,
                    actual: flow_currency,
                });
            }
        }
        schedules.push(sched);
    }
    Ok(schedules)
}

pub(crate) fn outstanding_before(
    out_path: &[(Date, Money)],
    target: Date,
    initial: Money,
) -> Money {
    let mut last = initial;
    for (d, amt) in out_path {
        if *d < target {
            last = *amt;
        } else {
            break;
        }
    }
    last
}

pub(crate) fn equity_cashflows(
    inst: &LeveredRealEstateEquity,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Vec<(Date, f64)>> {
    validate_currency(inst)?;
    // The exit is the asset's valuation horizon, so PV, the equity cashflow
    // schedule and levered metrics share one holding period.
    let exit = asset_pricer::horizon_date(&inst.asset, as_of)?;

    let purchase = asset_pricer::required_purchase_price(&inst.asset)?;

    let mut flows: BTreeMap<Date, f64> = BTreeMap::new();
    let acq_cost = asset_pricer::acquisition_cost_total(&inst.asset)?;
    *flows.entry(as_of).or_insert(0.0) += -(purchase + acq_cost);

    // Unlevered flows already stop at the horizon, which is the exit.
    for (d, a) in asset_pricer::unlevered_flows(&inst.asset, as_of)? {
        *flows.entry(d).or_insert(0.0) += a;
    }

    let financing_schedules = financing_schedules_supported(inst, market, as_of)?;
    for sched in &financing_schedules {
        for cf in sched.get_flows() {
            if cf.get_date() < as_of || cf.get_date() > exit {
                continue;
            }
            // Noncash balance events (PIK, write-downs) are not financing cash.
            if !cf.get_kind().is_cash_settlement() {
                continue;
            }
            // Exit-date cashflows (principal balance, accrued interest, fees,
            // breakage) settle through `payoff_at(exit)` to avoid double counting.
            if cf.get_date() == exit {
                continue;
            }
            *flows.entry(cf.get_date()).or_insert(0.0) += -cf.get_amount().amount();
        }
    }

    let sale = asset_sale_proceeds_at(inst, as_of, exit)?;
    *flows.entry(exit).or_insert(0.0) += sale;

    *flows.entry(exit).or_insert(0.0) += -payoff_at(&financing_schedules, exit, inst.currency)?;

    Ok(flows.into_iter().collect())
}

/// Financing payoff at the asset horizon (absolute amount); the caller has
/// validated the instrument, currencies included.
pub(crate) fn financing_payoff_at_exit(
    inst: &LeveredRealEstateEquity,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Money> {
    let exit = asset_pricer::horizon_date(&inst.asset, as_of)?;
    let schedules = financing_schedules_supported(inst, market, as_of)?;
    Money::new(payoff_at(&schedules, exit, inst.currency)?, inst.currency)
}

/// Total contractual exit payoff across `schedules`: opening principal just
/// before `exit` plus exit-date accrued interest, prepayment premiums, breakage
/// and fees (excluding principal movements already accounted for by
/// `outstanding_before`).
fn payoff_at(
    schedules: &[finstack_quant_cashflows::builder::CashFlowSchedule],
    exit: Date,
    currency: Currency,
) -> finstack_quant_core::Result<f64> {
    use finstack_quant_core::cashflow::CFKind;
    let mut payoff_amt = 0.0;
    for sched in schedules {
        let out_path = sched.outstanding_by_date()?;
        let payoff = outstanding_before(
            &out_path,
            exit,
            sched
                .get_opening()
                .ok_or_else(|| {
                    finstack_quant_core::Error::Validation("tracked principal required".into())
                })?
                .balance,
        );
        if payoff.currency() != currency {
            return Err(Error::CurrencyMismatch {
                expected: currency,
                actual: payoff.currency(),
            });
        }
        payoff_amt += payoff.amount().abs();
        for cf in sched.get_flows() {
            if cf.get_date() != exit || !cf.get_kind().is_cash_settlement() {
                continue;
            }
            if matches!(
                cf.get_kind(),
                CFKind::Notional
                    | CFKind::Amortization
                    | CFKind::PrePayment
                    | CFKind::RevolvingDraw
                    | CFKind::RevolvingRepayment
            ) {
                continue;
            }
            if cf.get_amount().currency() != currency {
                return Err(Error::CurrencyMismatch {
                    expected: currency,
                    actual: cf.get_amount().currency(),
                });
            }
            if cf.get_amount().amount() > 0.0 {
                payoff_amt += cf.get_amount().amount();
            }
        }
    }
    Ok(payoff_amt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_currency_returns_currency_mismatch_on_asset_equity_divergence() {
        let mut equity = LeveredRealEstateEquity::example().expect("valid example");
        validate_currency(&equity).expect("matching currencies pass");

        equity.currency = Currency::EUR;
        let err = validate_currency(&equity).expect_err("mismatched currency must error");
        assert!(
            matches!(
                err,
                Error::CurrencyMismatch {
                    expected: Currency::USD,
                    actual: Currency::EUR,
                }
            ),
            "expected CurrencyMismatch(USD vs EUR), got {err:?}"
        );
    }

    #[test]
    fn gross_liability_pv_does_not_net_negative_asset_against_debt() {
        use crate::instruments::levered_real_estate::RealEstateFinancing;
        use crate::instruments::rates::repo::{CollateralSpec, Repo};
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::scalars::MarketScalar;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use time::macros::date;

        let as_of = date!(2025 - 01 - 02);
        let maturity = date!(2026 - 01 - 02);
        let market = MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", as_of, 0.05, DayCount::Act365F).expect("curve"))
            .expect("market")
            .insert_price("COL", MarketScalar::unitless(1_200.0).expect("col"));
        let debt = {
    let __issue = as_of;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::ZERO;
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::None,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        crate::instruments::fixed_income::bond::Bond::builder()
            .id("DEBT".into())
            .notional(Money::from((1_000_i64, Currency::USD)))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(crate::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(crate::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("debt bond");
        let neg_repo = Repo::term(crate::instruments::rates::repo::TermRepoParams {
            id: "REV-REPO".into(),
            cash_amount: Money::from((1_000_i64, Currency::USD)),
            collateral: CollateralSpec::new("COL", 1.0, "COL"),
            repo_rate: 0.0,
            start_date: as_of.next_day().expect("next day"),
            maturity,
            haircut: 0.02,
            day_count: finstack_quant_core::dates::DayCount::Act360,
            business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
            calendar_id: "usny".into(),
            discount_curve_id: "USD-OIS".into(),
        })
        .expect("repo");
        let mut equity = LeveredRealEstateEquity::example().expect("example");
        equity.financing = vec![
            RealEstateFinancing::Bond(debt),
            RealEstateFinancing::Repo(neg_repo),
        ];
        // At 5% continuous ACT/365F over 1 year (forward-starting repo from Jan 2 per Rec 15 Cl. 4):
        // zero-coupon debt PV = 1000 * exp(-0.05) = 951.229424500714 > 0
        // zero-rate repo PV   = 1000 * (exp(-0.05) - exp(-0.05/365)) = -48.633598580111 < 0
        // Net financing PV is 902.595825920603, while gross liability PV must stay 951.229424500714.
        let net = financing_pv(&equity, &market, as_of).expect("net");
        let gross = gross_liability_pv(&equity, &market, as_of).expect("gross");
        assert!((net - 902.595_825_920_603).abs() < 1e-6, "got net={net}");
        assert!(
            (gross - 951.229_424_500_714).abs() < 1e-6,
            "got gross={gross}"
        );
    }
}
