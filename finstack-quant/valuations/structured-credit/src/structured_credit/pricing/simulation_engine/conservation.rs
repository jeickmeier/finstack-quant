use super::period_helpers::collateral_asset_rate_for_period;
use super::pool_flows::PoolFlows;
use super::state::SimulationState;
use crate::structured_credit::types::WaterfallDistribution;
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

use super::*;
use crate::structured_credit::types::pool::require_reset_lag;
use crate::structured_credit::types::{AssetType, PoolAsset, ReinvestmentAssumptions};
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;

/// Per-period cash-conservation invariant, checked in every build.
///
/// Verifies two identities for one payment period:
///
/// 1. **Input identity** — the cash handed to the waterfall equals the pool
///    cash that is distributable this period, net of the side accounts:
///    `total_cash_for_waterfall = interest + released_recoveries
///    (+ scheduled_principal + prepayment unless principal is diverted into
///    reinvestment or accumulation) − side_net_capture`, where
///    `side_net_capture` is the net cash moved into the excess-spread,
///    reserve, funding and carried-cash accounts (negative when they supply
///    cash, as call premia, reserve interest and hedge receipts do).
///
/// 2. **Output identity** — the waterfall conserves cash:
///    `Σ distributions + remaining_cash = total_available`.
///
/// Cash has vanished through side-account sinks before, and a violated
/// identity corrupts every tranche cashflow downstream, so a violation is a
/// hard error naming the discrepancy. The tolerance scales with deal size
/// (`max(1e-9 · cash, 1.0)`) for penny rounding in pro-rata allocation.
///
/// # Errors
///
/// Returns `Error::Validation` when either identity fails by more than the
/// tolerance.
#[inline]
pub(super) fn assert_cash_conserved(
    total_cash_for_waterfall: Money,
    pool_flows: &PoolFlows,
    released_recoveries: Money,
    principal_diverted: bool,
    waterfall_result: &WaterfallDistribution,
    side_net_capture: f64,
) -> Result<()> {
    // Currency-aware tolerance: one smallest currency unit (e.g. 0.01 USD,
    // 1 JPY) or 1e-9 relative for large deals (replaces the old hardcoded 1.0).
    let currency_unit = 10_f64.powi(-i32::from(total_cash_for_waterfall.currency().decimals()));
    let tol = (total_cash_for_waterfall.amount().abs() * 1e-9).max(currency_unit);

    // Identity 1: input to the waterfall == distributable pool cash, net of any
    // cash diverted into (or supplied from) the side accounts (excess-spread and
    // controlled-accumulation funding). When pool principal is diverted (an
    // active revolving period recycles it, or controlled accumulation holds it)
    // it is not part of this period's distributable cash.
    let expected_input = if principal_diverted {
        pool_flows.interest.amount() + released_recoveries.amount()
    } else {
        pool_flows.interest.amount()
            + pool_flows.scheduled_principal.amount()
            + pool_flows.prepayment.amount()
            + released_recoveries.amount()
    } - side_net_capture;
    if (total_cash_for_waterfall.amount() - expected_input).abs() > tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "cash-conservation (input): waterfall received {} but distributable \
         pool cash is {} (interest={}, scheduled={}, prepay={}, recoveries={}, \
         principal_diverted={})",
            total_cash_for_waterfall.amount(),
            expected_input,
            pool_flows.interest.amount(),
            pool_flows.scheduled_principal.amount(),
            pool_flows.prepayment.amount(),
            released_recoveries.amount(),
            principal_diverted,
        )));
    }

    // Identity 2: the waterfall neither creates nor destroys cash.
    let distributed: f64 = waterfall_result
        .distributions()?
        .values()
        .map(|m| m.amount())
        .sum();
    let accounted = distributed + waterfall_result.remaining_cash.amount();
    if (accounted - waterfall_result.total_available.amount()).abs() > tol {
        return Err(finstack_quant_core::Error::Validation(format!(
            "cash-conservation (output): waterfall distributed {} + residual {} = \
         {} but had {} available",
            distributed,
            waterfall_result.remaining_cash.amount(),
            accounted,
            waterfall_result.total_available.amount(),
        )));
    }

    Ok(())
}

/// Recycle reinvestment-period principal back into the surviving pool.
///
/// During the reinvestment period, collected scheduled principal and
/// prepayments are reinvested by the manager into new collateral rather than
/// distributed to the tranches. This helper models that by crediting the
/// `recyclable` cash onto the still-performing assets (those that are not
/// defaulted and carry a positive balance), pro-rata to their current
/// balances. The net effect is that the pool balance stays flat net of
/// defaults, so the recycled principal continues to generate interest,
/// scheduled principal and defaults in subsequent periods instead of silently
/// vanishing at the reinvestment-end reconciliation.
///
/// If no performing assets remain (the whole pool has defaulted/amortized),
/// the returned cash-spent amount is zero and principal remains available to
/// the waterfall. Successful purchases return the cash actually spent.
///
/// `price_fraction` is the reinvestment price as a fraction of par (e.g. `0.97`
/// for a 97-price). Reinvesting `recyclable` cash at a discount buys
/// `recyclable / price_fraction` of par, so a sub-par price builds par (and the
/// extra interest-earning collateral that benefits the residual/equity);
/// `1.0` reproduces 1:1 par recycling.
pub(super) fn recycle_reinvestment_principal(
    state: &mut SimulationState,
    recyclable: Money,
    price_fraction: f64,
    payment_date: Date,
    market: &MarketContext,
) -> Result<Money> {
    if !price_fraction.is_finite() || price_fraction <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "reinvestment price must be finite and positive".into(),
        ));
    }
    let Some(period) = state.pool.reinvestment_period.as_ref() else {
        return Ok(Money::from((0_i64, state.currency)));
    };
    let criteria = &period.criteria;
    if !criteria.max_price_pct.is_finite()
        || criteria.max_price_pct <= 0.0
        || !criteria.min_yield.is_finite()
    {
        return Err(finstack_quant_core::Error::Validation(
            "invalid reinvestment price/yield criteria".into(),
        ));
    }
    if price_fraction * 100.0 > criteria.max_price_pct || recyclable.amount() <= 0.0 {
        return Ok(Money::from((0_i64, state.currency)));
    }
    let Some(assumptions) = period.assumptions.clone() else {
        return Err(finstack_quant_core::Error::Validation(
            "reinvestment requires explicit ReinvestmentAssumptions; implicit proportional scaling of surviving collateral is not permitted"
                .into(),
        ));
    };
    let min_yield = criteria.min_yield;
    purchase_replacement_collateral(
        state,
        recyclable,
        price_fraction,
        min_yield,
        payment_date,
        market,
        &assumptions,
    )
}

/// Book a reinvestment purchase under the deal's explicit
/// `ReinvestmentAssumptions`, maturing `maturity_months` after `payment_date`
/// (capped at the notes' legal final), accruing ACT/360 at the index plus
/// spread (floored at `all_in_floor_bp`) or at the spread as a fixed coupon,
/// and bought at `price_fraction` of par.
///
/// When surviving eligible assets carry `(obligor_id, industry)` group
/// identities, the purchase is distributed pro rata across those surviving
/// groups (keeping the explicit `ReinvestmentAssumptions` coupon, maturity,
/// and price) so synthetic `REINVEST-*` rows never escape concentration
/// limits (`VALUATIONS-STRUCTURED-CREDIT-19` §2). A purchase whose current
/// yield is below `min_yield` is ineligible and leaves the cash in the
/// principal account.
fn purchase_replacement_collateral(
    state: &mut SimulationState,
    recyclable: Money,
    price_fraction: f64,
    min_yield: f64,
    payment_date: Date,
    market: &MarketContext,
    assumptions: &ReinvestmentAssumptions,
) -> Result<Money> {
    use finstack_quant_core::dates::DateExt;
    let legal_final = state
        .tranches
        .tranches
        .iter()
        .map(|tranche| tranche.maturity)
        .max()
        .unwrap_or(payment_date);
    let months = i32::try_from(assumptions.maturity_months).map_err(|_| {
        finstack_quant_core::Error::Validation(format!(
            "reinvestment maturity of {} months is out of range",
            assumptions.maturity_months
        ))
    })?;
    let maturity = payment_date.add_months(months)?.min(legal_final);
    if maturity <= payment_date {
        return Ok(Money::from((0_i64, state.currency)));
    }
    let spread = assumptions.spread_bp / BASIS_POINTS_PER_UNIT;
    let floating = match &assumptions.forward_curve_id {
        Some(index) => Some((
            index,
            require_reset_lag("reinvestment assumptions", assumptions.reset_lag_days)?,
        )),
        None => None,
    };
    let coupon = match floating {
        Some((index, reset_lag_days)) => collateral_asset_rate_for_period(
            market.get_forward(index)?.as_ref(),
            market,
            payment_date,
            period_helpers::CollateralCoupon {
                fallback_all_in_rate: spread,
                spread_bp: Some(assumptions.spread_bp),
                day_count: DayCount::Act360,
                index_floor_rate: None,
                reset_lag_days,
            },
            state.floating_rate_shift,
            state.valuation_date,
        )?,
        None => spread,
    };
    let all_in_floor = assumptions
        .all_in_floor_bp
        .map(|bp| bp / BASIS_POINTS_PER_UNIT);
    let coupon = all_in_floor.map_or(coupon, |floor| coupon.max(floor));
    if coupon / price_fraction < min_yield {
        return Ok(Money::from((0_i64, state.currency)));
    }
    let total_par = par_acquired_at_price(recyclable.amount(), price_fraction);

    // Collect deterministic surviving `(obligor_id, industry)` weights so
    // replacement rows inherit the pool's concentration identities instead of
    // escaping obligor/industry limits as `None`.
    let mut group_weights: std::collections::BTreeMap<(Option<String>, Option<String>), f64> =
        std::collections::BTreeMap::new();
    let mut total_weight = 0.0_f64;
    let mut has_group_identity = false;
    {
        let pool_assets = &state.pool.assets;
        for (i, asset) in pool_assets.iter().enumerate() {
            if i >= state.pool_state.len() {
                break;
            }
            if state.pool_state.defaulted[i] || state.pool_state.maturities[i] <= payment_date {
                continue;
            }
            let bal = state.pool_state.balances[i];
            if bal <= 0.0 {
                continue;
            }
            if asset.obligor_id.is_some() || asset.industry.is_some() {
                has_group_identity = true;
            }
            let key = (asset.obligor_id.clone(), asset.industry.clone());
            *group_weights.entry(key).or_insert(0.0) += bal;
            total_weight += bal;
        }
    }

    let slices: Vec<(Option<String>, Option<String>, f64)> = if has_group_identity
        && total_weight > 0.0
    {
        group_weights
            .into_iter()
            .map(|((obligor_id, industry), weight)| (obligor_id, industry, weight / total_weight))
            .collect()
    } else {
        vec![(None, None, 1.0)]
    };

    let mut purchases = state
        .pool_state
        .ids
        .iter()
        .filter(|id| id.starts_with("REINVEST-"))
        .count();
    let mut par_remaining = total_par;
    let mut cash_remaining = recyclable.amount();
    let slice_count = slices.len();
    for (idx, (obligor_id, industry, share)) in slices.into_iter().enumerate() {
        let is_last = idx + 1 == slice_count;
        let slice_par = if is_last {
            par_remaining
        } else {
            let p = total_par * share;
            par_remaining -= p;
            p
        };
        let slice_cash = if is_last {
            cash_remaining
        } else {
            let c = recyclable.amount() * share;
            cash_remaining -= c;
            c
        };
        if slice_par <= 0.0 {
            continue;
        }
        let par = Money::from_model_value(slice_par, state.currency)?;
        let cost = Money::from_model_value(slice_cash, state.currency)?;
        purchases += 1;
        let id = format!("REINVEST-{purchases}");
        let mut asset = match floating {
            Some((index, reset_lag_days)) => PoolAsset::floating_rate_loan(
                id,
                par,
                index.clone(),
                assumptions.spread_bp,
                maturity,
                DayCount::Act360,
                reset_lag_days,
            ),
            None => PoolAsset::fixed_rate_bond(id, par, spread, maturity, DayCount::Act360),
        };
        asset.asset_type = AssetType::FirstLienLoan {};
        asset.obligor_id = obligor_id;
        asset.industry = industry;
        asset.purchase_price = Some(cost);
        asset.acquisition_date = Some(payment_date);
        state.pool_state.push_asset(&asset, all_in_floor);
        state.pool.to_mut().assets.push(asset);
    }
    Ok(recyclable)
}

/// Par acquired when reinvesting `cash` at `price_fraction` (a fraction of par).
///
/// Buying at a discount price `p < 1` acquires `cash / p` of par (par build);
/// at par (`p == 1`) it is `cash`. The caller validates a finite positive price.
#[inline]
pub(super) fn par_acquired_at_price(cash: f64, price_fraction: f64) -> f64 {
    cash / price_fraction
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structured_credit::types::TrancheStructure;
    use crate::structured_credit::types::borrowing_base::{
        AdvanceRate, BorrowingBaseRules, ConcentrationLimit, ConcentrationScope, EligibilityRule,
        LiveCollateral,
    };
    use crate::structured_credit::{AssetPool, DealType, StructuredCredit};
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    #[test]
    fn reinvested_collateral_preserves_obligor_and_respects_concentration_cap() {
        let mut deal = StructuredCredit::example().expect("deal");
        let close = date!(2024 - 01 - 01);
        let mat = date!(2030 - 01 - 01);
        let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
        for (id, amt, obl, ind) in [
            ("L0", 30_000_000.0, "OBL-0", "software"),
            ("L1", 20_000_000.0, "OBL-1", "software"),
            ("L2", 20_000_000.0, "OBL-2", "software"),
            ("L3", 15_000_000.0, "OBL-3", "services"),
            ("L4", 15_000_000.0, "OBL-4", "services"),
        ] {
            let mut a = PoolAsset::fixed_rate_bond(
                id,
                Money::new(amt, Currency::USD).expect("money"),
                0.08,
                mat,
                DayCount::Act360,
            );
            a.asset_type = AssetType::FirstLienLoan {};
            a.obligor_id = Some(obl.to_string());
            a.industry = Some(ind.to_string());
            pool.assets.push(a);
        }
        deal.pool = pool;
        let tranches: TrancheStructure = deal.tranches.clone();
        let mut state =
            super::super::state::SimulationState::new(&deal.pool, &tranches, close, close, 12)
                .expect("state");
        let market = MarketContext::new();
        let assumptions = ReinvestmentAssumptions {
            spread_bp: 800.0,
            price_pct: 100.0,
            maturity_months: 60,
            forward_curve_id: None,
            reset_lag_days: None,
            all_in_floor_bp: None,
        };
        let spent = purchase_replacement_collateral(
            &mut state,
            Money::new(12_000_000.0, Currency::USD).expect("money"),
            1.0,
            0.0,
            date!(2024 - 04 - 01),
            &market,
            &assumptions,
        )
        .expect("reinvest");
        assert!((spent.amount() - 12_000_000.0).abs() < 1e-6);

        // Five REINVEST-* slices inherit OBL-0..OBL-4 and software/services.
        let reinvest: Vec<&PoolAsset> = state
            .pool
            .assets
            .iter()
            .filter(|a| a.id.starts_with("REINVEST-"))
            .collect();
        assert_eq!(reinvest.len(), 5);
        assert!(
            reinvest
                .iter()
                .all(|a| a.obligor_id.is_some() && a.industry.is_some())
        );

        // Borrowing base with 20% obligor cap and 80% advance rate:
        // total 112M -> cap 22.4M -> OBL-0 (33.6M) trimmed by 11.2M -> eligible 100.8M -> base 80.64M.
        let rules = BorrowingBaseRules {
            advance_rates: vec![AdvanceRate {
                asset_class: "first_lien_loan".to_string(),
                rate: 0.8,
                eligibility: EligibilityRule::default(),
            }],
            concentration_limits: vec![ConcentrationLimit {
                scope: ConcentrationScope::Obligor,
                max_pct: 20.0,
            }],
        };
        let unresolved_npl = vec![false; state.pool_state.len()];
        let live = LiveCollateral {
            delinquent: &state.pool_state.delinquent,
            unresolved_npl: &unresolved_npl,
        };
        let report = rules
            .evaluate_live(&state.pool, Some(&state.pool_state.balances), Some(live))
            .expect("borrowing base");
        assert!(
            (report.borrowing_base.amount() - 80_640_000.0).abs() < 1e-6,
            "base={} expected 80_640_000.0",
            report.borrowing_base.amount()
        );
    }
}
