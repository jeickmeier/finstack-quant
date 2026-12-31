//! Real estate return-style metrics (IRR, MOIC, cash-on-cash).

use crate::real_estate::{RealEstateAsset, pricer};
use finstack_quant_core::Error;
use finstack_quant_valuations_core::metrics::returns::{YieldBasis, xirr_on_basis};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
use std::collections::BTreeMap;

fn build_unlevered_cashflow_map(
    asset: &RealEstateAsset,
    as_of: finstack_quant_core::dates::Date,
) -> finstack_quant_core::Result<BTreeMap<finstack_quant_core::dates::Date, f64>> {
    let purchase_price = pricer::required_purchase_price(asset)?;

    let mut flows: BTreeMap<finstack_quant_core::dates::Date, f64> = BTreeMap::new();

    // Initial acquisition outflow at as_of.
    let acq_cost = pricer::acquisition_cost_total(asset)?;
    *flows.entry(as_of).or_insert(0.0) += -(purchase_price + acq_cost);

    // Interim unlevered flows (NOI - CapEx).
    for (d, a) in pricer::unlevered_flows(asset, as_of)? {
        *flows.entry(d).or_insert(0.0) += a;
    }

    // Terminal sale proceeds at terminal date (if configured).
    if let Some((d, sale)) = pricer::terminal_sale_proceeds(asset, as_of)? {
        *flows.entry(d).or_insert(0.0) += sale;
    } else {
        return Err(Error::Validation(
            "terminal_cap_rate is required to compute terminal sale proceeds".into(),
        ));
    }

    Ok(flows)
}

/// Unlevered IRR (XIRR-style) computed from:
/// - initial purchase price + Σ acquisition_costs at `as_of` (negative)
/// - unlevered net cash flows `NOI - CapEx`
/// - terminal sale proceeds from exit cap rate (positive)
///
/// Flows are netted by date only. A CapEx dated where no NOI falls (a
/// negative flow between NOI receipts) adds sign changes; core XIRR then
/// returns the stream's unique root, or the root closest to zero when there
/// are several, and errors only when no rate solves.
#[derive(Debug, Default)]
pub(super) struct UnleveredIrr;

impl MetricCalculator for UnleveredIrr {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let asset: &RealEstateAsset = context.instrument_as()?;

        let flows = build_unlevered_cashflow_map(asset, context.as_of)?;
        let flows_vec: Vec<(finstack_quant_core::dates::Date, f64)> = flows.into_iter().collect();

        xirr_on_basis(&flows_vec, YieldBasis::try_from(asset.day_count)?)
    }
}

/// Unlevered multiple (MOIC-like): total inflows / total outflows (absolute).
#[derive(Debug, Default)]
pub(super) struct UnleveredMultiple;

impl MetricCalculator for UnleveredMultiple {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let asset: &RealEstateAsset = context.instrument_as()?;

        let flows = build_unlevered_cashflow_map(asset, context.as_of)?;
        super::moic(flows.into_values(), "UnleveredMultiple")
    }
}

/// Unlevered first-period cash-on-cash: first `NOI - CapEx` cash flow divided by
/// purchase price (+ acquisition cost).
#[derive(Debug, Default)]
pub(super) struct UnleveredCashOnCashFirst;

impl MetricCalculator for UnleveredCashOnCashFirst {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let asset: &RealEstateAsset = context.instrument_as()?;

        let purchase_price = pricer::required_purchase_price(asset)?;
        let acq_cost = pricer::acquisition_cost_total(asset)?;
        let denom = purchase_price + acq_cost;
        if denom <= 0.0 {
            return Err(Error::Validation(
                "UnleveredCashOnCashFirst: denominator must be positive".into(),
            ));
        }

        let flows = pricer::unlevered_flows(asset, context.as_of)?;
        let (first_date, first) = flows
            .first()
            .copied()
            .ok_or_else(|| Error::Validation("UnleveredCashOnCashFirst: missing flows".into()))?;
        let elapsed = pricer::year_fraction(asset, context.as_of, first_date)?;
        if first_date <= context.as_of || (elapsed - 1.0).abs() > 1.0 / 180.0 {
            return Err(Error::Validation(format!(
                "UnleveredCashOnCashFirst requires a complete annual initial period (elapsed={elapsed:.6}y)"
            )));
        }

        Ok(first / denom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::real_estate::{RealEstateAsset, RealEstateValuationMethod};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::metrics::MetricCalculator;
    use std::sync::Arc;
    use time::macros::date;

    fn run_coc(
        as_of: finstack_quant_core::dates::Date,
        first_noi_date: finstack_quant_core::dates::Date,
        day_count: DayCount,
    ) -> finstack_quant_core::Result<f64> {
        let asset = RealEstateAsset::builder()
            .id("RE-COC".into())
            .currency(Currency::USD)
            .valuation_method(RealEstateValuationMethod::Dcf)
            .purchase_price_opt(Some(Money::new(1_000_000.0, Currency::USD)?))
            .discount_rate_opt(Some(0.08))
            .noi_schedule(vec![(first_noi_date, 80_000.0)])
            .day_count(day_count)
            .build()?;
        let mut ctx = MetricContext::new(
            Arc::new(asset),
            Arc::new(MarketContext::new()),
            as_of,
            Money::new(0.0, Currency::USD)?,
            MetricContext::default_config(),
        );
        UnleveredCashOnCashFirst.calculate(&mut ctx)
    }

    #[test]
    fn cash_on_cash_first_enforces_two_sided_annual_period_and_leap_year() {
        let as_of = date!(2024 - 01 - 01);
        // Short stub (0.5y) rejected.
        assert!(run_coc(as_of, date!(2024 - 07 - 01), DayCount::Act365F).is_err());
        // Multi-year initial period (2.0y) rejected.
        assert!(run_coc(as_of, date!(2026 - 01 - 01), DayCount::Act365F).is_err());
        // 365-day period inside a 366-day leap year under ActAct (0.9973y) accepted.
        let coc = run_coc(as_of, date!(2024 - 12 - 31), DayCount::ActAct)
            .expect("365/366 leap-year ActAct period accepted");
        assert!((coc - 0.08).abs() < 1e-12);
    }
}
