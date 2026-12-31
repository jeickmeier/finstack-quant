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

pub(crate) fn compute_pv(
    inst: &LeveredRealEstateEquity,
    market: &MarketContext,
    as_of: Date,
) -> finstack_quant_core::Result<Money> {
    validate_currency(inst)?;
    let asset_pv = inst.asset.value(market, as_of)?;
    Money::from_model_value(
        asset_pv.amount() - financing_pv(inst, market, as_of)?,
        inst.currency,
    )
}

/// Total PV of the financing instruments, in the equity currency.
pub(crate) fn financing_pv(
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
        total += pv.amount();
    }
    Ok(total)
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
            // Exit-date principal movements (notional, amortization, prepayments,
            // revolver draws/repayments) settle through `payoff_at(exit)`, which
            // reads the opening balance strictly before `exit`.
            if cf.get_date() == exit && cf.get_kind().is_principal_like() {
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

/// Total absolute outstanding of `schedules` just before `exit`.
fn payoff_at(
    schedules: &[finstack_quant_cashflows::builder::CashFlowSchedule],
    exit: Date,
    currency: Currency,
) -> finstack_quant_core::Result<f64> {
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
}
