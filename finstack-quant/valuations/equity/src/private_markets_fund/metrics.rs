//! Private markets fund metrics: IRR, DPI, TVPI, carry calculations, and theta.

use crate::private_markets_fund::waterfall::{PeFundWaterfallSpec, PeFundWaterfallTranche};
use crate::private_markets_fund::{AllocationLedger, CatchUpMode, PrivateMarketsFund};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};
use std::sync::Arc;

/// Run the allocation once for the current instrument view of this request.
fn allocation_ledger(context: &mut MetricContext) -> Result<Arc<AllocationLedger>> {
    if let Some(ledger) = context.ext::<Arc<AllocationLedger>>() {
        return Ok(Arc::clone(ledger));
    }
    let pe: &PrivateMarketsFund = context.instrument_as()?;
    let ledger = Arc::new(pe.run_waterfall()?);
    context.set_ext(Arc::clone(&ledger));
    Ok(ledger)
}

/// Total LP contributions (paid-in capital) on or before `as_of`, in
/// currency units.
fn paid_in_to_date(pe: &PrivateMarketsFund, as_of: Date) -> f64 {
    pe.events
        .iter()
        .filter(|e| {
            e.kind == crate::private_markets_fund::FundEventKind::Contribution && e.date <= as_of
        })
        .map(|e| e.amount.amount())
        .sum()
}

/// LP Internal Rate of Return calculator.
///
/// Mark-to-market IRR over realized LP cashflows up to the valuation date
/// plus the residual position value (`base_value`) as a terminal inflow,
/// aligning the IRR with TVPI.
///
/// # Errors
///
/// Propagates the XIRR solver's errors: fewer than two dated flows (an IRR
/// is undefined for a fund with no cashflow history), no sign change in the
/// flow stream, day-count failures, or no valid root. A stream with several
/// sign changes (calls after distributions) returns its unique root, or the
/// root closest to zero when there are several.
struct LpIrrCalculator;

impl MetricCalculator for LpIrrCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ledger = allocation_ledger(context)?;
        let pe: &PrivateMarketsFund = context.instrument_as()?;

        let mut flows: Vec<(Date, Money)> = ledger
            .lp_cashflows()?
            .into_iter()
            .filter(|(d, _)| *d <= context.as_of)
            .collect();

        // Add Residual NAV as a terminal positive flow at as_of date
        // This aligns IRR with TVPI (mark-to-market performance)
        let nav = context.base_value;
        if nav.amount() != 0.0 {
            flows.push((context.as_of, nav));
        }

        calculate_irr(&flows, pe.waterfall_spec.day_count)
    }
}

/// Total GP carry paid through the waterfall, in currency units.
///
/// A GP IRR is not well-defined here (the GP has no initial investment in
/// the carry stream), so this metric reports the total carry dollars instead
/// and is registered as `gp_carry_total` .
struct GpCarryTotalCalculator;

impl MetricCalculator for GpCarryTotalCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ledger = allocation_ledger(context)?;

        Ok(ledger.realized_gp_to_date(context.as_of))
    }
}

/// Distributions to Paid-In Capital (DPI) calculator.
///
/// Realized-only multiple: ledger `to_lp` distributions over contributions,
/// both up to the valuation date. Gross fund events would overstate the LP
/// multiple by the GP carry.
struct DpiLpCalculator;

impl MetricCalculator for DpiLpCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ledger = allocation_ledger(context)?;
        let pe: &PrivateMarketsFund = context.instrument_as()?;

        let total_contributions = paid_in_to_date(pe, context.as_of);
        let total_lp_distributions = ledger.realized_lp_to_date(context.as_of);

        if total_contributions <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "DpiLp requires positive paid-in capital to date".into(),
            ));
        }

        Ok(total_lp_distributions / total_contributions)
    }
}

/// Total Value to Paid-In Capital (TVPI) calculator.
///
/// `TVPI = (realized LP distributions + residual value) / paid-in capital`,
/// i.e. `DPI + RVPI`. The residual value is the pricing `base_value`.
struct TvpiLpCalculator;

impl MetricCalculator for TvpiLpCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ledger = allocation_ledger(context)?;
        let pe: &PrivateMarketsFund = context.instrument_as()?;

        let total_contributions = paid_in_to_date(pe, context.as_of);
        let realized_lp_distributions = ledger.realized_lp_to_date(context.as_of);

        // Use the base_value (pricing result) as the NAV / Residual Value.
        // This correctly captures the NPV of future flows or the explicit valuation.
        let residual_nav = context.base_value.amount();

        if total_contributions <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "TvpiLp requires positive paid-in capital to date".into(),
            ));
        }

        Ok((realized_lp_distributions + residual_nav) / total_contributions)
    }
}

/// GP carry accrued calculator.
///
/// Cumulative gross GP carry (`gp_carry_cum`, pre-holdback) as of the
/// valuation date: the last ledger row dated on or before `as_of`. Events
/// after the valuation date do not contribute.
struct CarryAccruedCalculator;

impl MetricCalculator for CarryAccruedCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let ledger = allocation_ledger(context)?;

        let mut latest_fund: Option<(usize, f64)> = None;
        let mut latest_deal_idx: Option<usize> = None;
        let mut per_deal: indexmap::IndexMap<&str, f64> = indexmap::IndexMap::new();

        for (idx, row) in ledger.rows.iter().enumerate() {
            if row.date > context.as_of {
                continue;
            }
            if let Some(deal_id) = row.deal_id.as_deref() {
                latest_deal_idx = Some(idx);
                per_deal.insert(deal_id, row.gp_carry_cum.amount());
            } else {
                latest_fund = Some((idx, row.gp_carry_cum.amount()));
            }
        }

        if let Some((fund_idx, fund_carry)) = latest_fund
            && latest_deal_idx.is_none_or(|deal_idx| fund_idx > deal_idx)
        {
            return Ok(fund_carry);
        }

        // Fold from +0.0: an empty f64 `sum` is -0.0.
        Ok(per_deal.values().fold(0.0, |total, carry| total + carry))
    }
}

/// Calculate the LP/fund IRR for dated currency cashflows.
///
/// Thin adapter over the canonical
/// [`xirr`](finstack_quant_core::cashflow::xirr)
/// solver. It drops currency from the `Money` amounts — the IRR is a pure scalar
/// root of NPV — and measures cashflow times with `day_count` from the earliest
/// flow. Both the discount form `(1 + r)^{-t}` and multi-root handling
/// (deterministic selection of the root closest to `r = 0`) come from the core
/// solver, so PE-fund metrics inherit its compensated summation, scale
/// invariance, and unbounded high-rate handling. The waterfall's LP
/// IRR-to-date uses this routine too, so both stay consistent.
///
/// # Arguments
///
/// * `flows` - Dated LP or fund cashflows. Negative amounts represent capital
///   contributions and positive amounts distributions; all amounts must share
///   one currency because currency is deliberately removed before solving.
/// * `day_count` - Convention used to convert each date from the earliest
///   cashflow into a fractional year for the XIRR discount equation.
///
/// # Errors
///
/// Propagates errors from
/// [`xirr`](finstack_quant_core::cashflow::xirr):
/// fewer than two cashflows, no sign change in the cashflow stream, a day-count
/// failure on any flow date, or no valid root.
pub(crate) fn calculate_irr(
    flows: &[(Date, Money)],
    day_count: DayCount,
) -> finstack_quant_core::Result<f64> {
    let dated: Vec<(Date, f64)> = flows.iter().map(|(d, m)| (*d, m.amount())).collect();
    finstack_quant_valuations_core::metrics::returns::xirr_on_basis(
        &dated,
        finstack_quant_valuations_core::metrics::returns::YieldBasis::try_from(day_count)?,
    )
}

/// Register all private markets fund metrics.
pub(crate) fn register_private_markets_fund_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::PrivateMarketsFund,
        metrics: [
            (LpIrr, LpIrrCalculator),
            (GpCarryTotal, GpCarryTotalCalculator),
            (DpiLp, DpiLpCalculator),
            (TvpiLp, TvpiLpCalculator),
            (CarryAccrued, CarryAccruedCalculator),
            // Private markets fund-specific risk metrics (custom metrics)
            (Nav01, Nav01Calculator),
            (Carry01, Carry01Calculator),
            (Hurdle01, Hurdle01Calculator),
        ]
    }
    Ok(())
}

// Carry01 calculator for PrivateMarketsFund.
//
// Computes Carry01 (GP carry sensitivity) using finite differences:
// the LP position's PV change for a 1bp move in the GP share.
//
// # Formula
// ```text
// Carry01 = (PV(GP_share + h) - PV(GP_share - h)) / 2
// ```
// Where the FD bump h is 1bp (0.0001). The central difference is divided
// by 2 (not 2h), so the result is the PV change *per 1bp move*, in
// currency units, consistent with the workspace `Dv01` convention. When a
// GP share sits at a boundary (0 or 1) so one direction cannot be bumped,
// a one-sided difference against the unbumped base value is used instead
// of silently halving the sensitivity with a clamped no-op bump.
//
// # Note
// GP carry is determined by the waterfall allocation (promote tiers, catch-up).
// This metric bumps the GP share in all promote tiers and catch-up tranches
// and measures the impact on LP valuation (lower carry = higher LP value).

/// Standard carry bump: 1bp (0.0001 = 0.01%)
const CARRY_BUMP: f64 = 0.0001;

/// Return a copy of the spec with GP shares in partial catch-up and promote
/// tranches shifted by `delta` (promote LP shares renormalized to sum to 1.0).
/// Under [`CatchUpMode::Full`], catch-up stays fixed at 100%.
fn carry_bumped_spec(spec: &PeFundWaterfallSpec, delta: f64) -> PeFundWaterfallSpec {
    let mut bumped = spec.clone();
    let full_catch_up = spec.catch_up_mode == CatchUpMode::Full;
    for tranche in &mut bumped.tranches {
        match tranche {
            PeFundWaterfallTranche::CatchUp { gp_share } => {
                if !full_catch_up {
                    *gp_share += delta;
                }
            }
            PeFundWaterfallTranche::PromoteTier {
                lp_share, gp_share, ..
            } => {
                *gp_share += delta;
                *lp_share = 1.0 - *gp_share;
            }
            _ => {
                // ReturnOfCapital, PreferredIrr don't affect carry directly
            }
        }
    }
    bumped
}

/// Whether every bumpable carry-bearing GP share in the spec can absorb `delta`
/// without leaving `[0, 1]`. Full catch-up is held fixed at 100%.
fn can_bump(spec: &PeFundWaterfallSpec, delta: f64) -> bool {
    let full_catch_up = spec.catch_up_mode == CatchUpMode::Full;
    spec.tranches.iter().all(|t| match t {
        PeFundWaterfallTranche::CatchUp { gp_share } => {
            full_catch_up || (0.0..=1.0).contains(&(gp_share + delta))
        }
        PeFundWaterfallTranche::PromoteTier { gp_share, .. } => {
            (0.0..=1.0).contains(&(gp_share + delta))
        }
        _ => true,
    })
}

/// Carry01 calculator for PrivateMarketsFund.
pub(crate) struct Carry01Calculator;

impl MetricCalculator for Carry01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let fund: &PrivateMarketsFund = context.instrument_as()?;
        let as_of = context.as_of;

        let base_ledger =
            super::waterfall::EquityWaterfallEngine::new(&fund.waterfall_spec).run(&fund.events)?;
        let pv_for = |spec: PeFundWaterfallSpec| -> Result<f64> {
            let bumped_ledger = super::waterfall::EquityWaterfallEngine::new(&spec)
                .run_from_frozen_prefix(&fund.events, &base_ledger, as_of)?;
            let future_flows: Vec<(
                finstack_quant_core::dates::Date,
                finstack_quant_core::money::Money,
            )> = bumped_ledger
                .lp_cashflows()?
                .into_iter()
                .filter(|(d, _)| *d > as_of)
                .collect();
            let nav = fund
                .unrealized_nav
                .unwrap_or_else(|| finstack_quant_core::money::Money::from((0_i64, fund.currency)));
            let future_pv = if let Some(ref discount_curve_id) = fund.discount_curve_id {
                let disc = context.curves.get_discount(discount_curve_id.as_str())?;
                if future_flows.is_empty() {
                    return Ok(nav.amount());
                }
                finstack_quant_core::cashflow::npv(disc.as_ref(), as_of, &future_flows, false)?
            } else {
                let total: f64 = future_flows.iter().map(|(_, m)| m.amount()).sum();
                finstack_quant_core::money::Money::new(total, fund.currency)?
            };
            Ok(future_pv.checked_add(nav)?.amount())
        };

        let can_up = can_bump(&fund.waterfall_spec, CARRY_BUMP);
        let can_down = can_bump(&fund.waterfall_spec, -CARRY_BUMP);

        // Higher GP carry means less for LPs, so PV_up < PV_down typically.
        // Return the PV change for a +1bp GP share move.
        let carry01 = match (can_up, can_down) {
            (true, true) => {
                let pv_up = pv_for(carry_bumped_spec(&fund.waterfall_spec, CARRY_BUMP))?;
                let pv_down = pv_for(carry_bumped_spec(&fund.waterfall_spec, -CARRY_BUMP))?;
                (pv_up - pv_down) / 2.0
            }
            (true, false) => {
                let pv_up = pv_for(carry_bumped_spec(&fund.waterfall_spec, CARRY_BUMP))?;
                pv_up - context.base_value.amount()
            }
            (false, true) => {
                let pv_down = pv_for(carry_bumped_spec(&fund.waterfall_spec, -CARRY_BUMP))?;
                context.base_value.amount() - pv_down
            }
            // Shares pinned at opposite boundaries across tranches: no
            // consistent bump direction exists.
            (false, false) => {
                return Err(finstack_quant_core::Error::Validation(
                    "Carry01 cannot bump GP share consistently across tranches pinned at opposite boundaries".into(),
                ));
            }
        };

        Ok(carry01)
    }
}

// Hurdle01 calculator for PrivateMarketsFund.
//
// Computes Hurdle01 (hurdle rate sensitivity) using finite differences:
// the LP position's PV change for a 1bp move in the hurdle IRR rates.
//
// # Formula
// ```text
// Hurdle01 = (PV(hurdle_rate + h) - PV(hurdle_rate - h)) / 2
// ```
// Where the FD bump h is 1bp (0.0001). The central difference is divided
// by 2 (not 2h), so the result is the PV change *per 1bp move*, in
// currency units, consistent with the workspace `Dv01` convention. Bumps
// are not clamped at zero: the IRR solve accepts slightly negative hurdle
// targets, so a 0% hurdle still gets a genuine central difference.
//
// # Note
//
// Hurdle rates appear in:
// - `PeFundWaterfallTranche::PreferredIrr { hurdle_irr }` - preferred return hurdle
// - `PeFundWaterfallTranche::PromoteTier { hurdle_irr, ... }` - promote tier hurdle
//
// Higher hurdle rates increase the LP preferred return, potentially reducing GP carry
// and affecting LP valuation.

/// Standard hurdle bump: 1bp (0.0001)
const HURDLE_BUMP: f64 = 0.0001;

/// Return a copy of the spec with all hurdle IRR rates shifted by `delta`.
fn hurdle_bumped_spec(spec: &PeFundWaterfallSpec, delta: f64) -> PeFundWaterfallSpec {
    let mut bumped = spec.clone();
    for tranche in &mut bumped.tranches {
        match tranche {
            PeFundWaterfallTranche::PreferredIrr { hurdle_irr }
            | PeFundWaterfallTranche::PromoteTier { hurdle_irr, .. } => *hurdle_irr += delta,
            _ => {}
        }
    }
    bumped
}

/// Hurdle01 calculator for PrivateMarketsFund.
pub(crate) struct Hurdle01Calculator;

impl MetricCalculator for Hurdle01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let fund: &PrivateMarketsFund = context.instrument_as()?;
        let as_of = context.as_of;

        let base_ledger =
            super::waterfall::EquityWaterfallEngine::new(&fund.waterfall_spec).run(&fund.events)?;
        let pv_for = |spec: PeFundWaterfallSpec| -> Result<f64> {
            let bumped_ledger = super::waterfall::EquityWaterfallEngine::new(&spec)
                .run_from_frozen_prefix(&fund.events, &base_ledger, as_of)?;
            let future_flows: Vec<(
                finstack_quant_core::dates::Date,
                finstack_quant_core::money::Money,
            )> = bumped_ledger
                .lp_cashflows()?
                .into_iter()
                .filter(|(d, _)| *d > as_of)
                .collect();
            let nav = fund
                .unrealized_nav
                .unwrap_or_else(|| finstack_quant_core::money::Money::from((0_i64, fund.currency)));
            let future_pv = if let Some(ref discount_curve_id) = fund.discount_curve_id {
                let disc = context.curves.get_discount(discount_curve_id.as_str())?;
                if future_flows.is_empty() {
                    return Ok(nav.amount());
                }
                finstack_quant_core::cashflow::npv(disc.as_ref(), as_of, &future_flows, false)?
            } else {
                let total: f64 = future_flows.iter().map(|(_, m)| m.amount()).sum();
                finstack_quant_core::money::Money::new(total, fund.currency)?
            };
            Ok(future_pv.checked_add(nav)?.amount())
        };

        let pv_up = pv_for(hurdle_bumped_spec(&fund.waterfall_spec, HURDLE_BUMP))?;
        let pv_down = pv_for(hurdle_bumped_spec(&fund.waterfall_spec, -HURDLE_BUMP))?;

        // Scenarios are ±1bp; return the PV change for one basis point.
        // Higher hurdle typically benefits LPs (more preferred return before GP carry)
        Ok((pv_up - pv_down) / 2.0)
    }
}

// NAV01 calculator for PrivateMarketsFund.
//
// Computes NAV01 (residual NAV sensitivity) using finite differences:
// the LP position's PV change for a 1% proportional move in the qualified
// current LP `unrealized_nav`, holding ledger cash fixed.
//
// # Formula
// ```text
// NAV01 = (PV(unrealized_nav * (1 + h)) - PV(unrealized_nav * (1 - h))) / 2
// ```
// Where the FD bump h is 1% (0.01). The central difference is divided by 2
// (not 2h), so the result is the PV change *per 1% move*, in currency
// units, consistent with the per-1bp `Dv01` convention.
//
// When `unrealized_nav` is `None`, the NAV sensitivity axis is unavailable
// and an explicit validation error is returned (no fallback to scaling
// projected future distributions).

/// Standard NAV bump: 1% (0.01)
const NAV_BUMP_FRACTION: f64 = 0.01;

/// Return a copy of the fund with the qualified `unrealized_nav` scaled by
/// `1 + bump`, holding all ledger events fixed.
fn scaled_nav_fund(
    fund: &PrivateMarketsFund,
    bump: f64,
) -> finstack_quant_core::Result<PrivateMarketsFund> {
    let nav = fund.unrealized_nav.ok_or_else(|| {
        finstack_quant_core::Error::Validation(format!(
            "PrivateMarketsFund '{}' Nav01 requires an explicit unrealized_nav mark; missing NAV axis is unavailable",
            fund.id
        ))
    })?;
    let mut scaled = fund.clone();
    scaled.unrealized_nav = Some(Money::from_model_value(
        nav.amount() * (1.0 + bump),
        nav.currency(),
    )?);
    Ok(scaled)
}

/// NAV01 calculator for PrivateMarketsFund.
pub(crate) struct Nav01Calculator;

impl MetricCalculator for Nav01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let fund: &PrivateMarketsFund = context.instrument_as()?;
        let as_of = context.as_of;

        let pv_up = scaled_nav_fund(fund, NAV_BUMP_FRACTION)?
            .value(context.curves.as_ref(), as_of)?
            .amount();
        let pv_down = scaled_nav_fund(fund, -NAV_BUMP_FRACTION)?
            .value(context.curves.as_ref(), as_of)?
            .amount();

        // Scenarios are ±1%; return the PV change for a 1% NAV move.
        Ok((pv_up - pv_down) / 2.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::private_markets_fund::{FundEvent, PeFundWaterfallSpec};
    use finstack_quant_core::market_data::{
        context::MarketContext, term_structures::DiscountCurve,
    };
    use time::Month;

    fn test_currency() -> finstack_quant_core::currency::Currency {
        finstack_quant_core::currency::Currency::USD
    }

    fn test_date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).expect("valid date"), day)
            .expect("should succeed")
    }

    #[test]
    fn test_irr_calculation() {
        // Simple 2x return over 5 years should be ~15% IRR
        let flows = vec![
            (
                test_date(2020, 1, 1),
                Money::from((-1000000_i64, test_currency())),
            ), // Contribution
            (
                test_date(2025, 1, 1),
                Money::from((2000000_i64, test_currency())),
            ), // Distribution
        ];

        let irr = calculate_irr(&flows, DayCount::Act365F).expect("should succeed");

        // Closed-form compound return, USD 1m to 2m, 1,827 ACT/365F days.
        assert!((irr - 0.14852404594095692).abs() < 1e-8, "IRR {irr}");
    }

    /// `calculate_irr` must discount cashflows with the exact closed form
    /// `(1 + r)^{-t}` — no linearized `1 − r·t` near zero. This reconciles the
    /// standalone routine with the waterfall's LP IRR-to-date, which calls it.
    ///
    /// With a near-zero IRR (a marginal gain over a multi-year horizon) the old
    /// `1 − r·t` linearization is a different discount function from
    /// `(1 + r)^{-t}`, so the recovered IRR drifts off the analytically exact
    /// `(D/C)^{1/t} − 1`. The exact closed form recovers it tightly.
    #[test]
    fn irr_uses_exact_closed_form_discounting_near_zero_rate() {
        // 0.05% total gain over (almost) 6 years => IRR ≈ 0.0083%/yr, deep in
        // the near-zero region where the linearization and the closed form
        // diverge.
        let start = test_date(2020, 1, 1);
        let end = test_date(2026, 1, 1);
        let flows = vec![
            (start, Money::from((-1_000_000_i64, test_currency()))),
            (end, Money::from((1_000_500_i64, test_currency()))),
        ];

        let irr = calculate_irr(&flows, DayCount::Act365F).expect("IRR should solve");

        // Closed-form compound return, 1.0005x over 2,192 ACT/365F days.
        assert!((irr - 0.00008323995613368496).abs() < 1e-8, "IRR {irr}");
    }

    /// Fully realized TVPI equals DPI. Residual NAV adds to the LP multiple.
    #[test]
    fn fully_realized_fund_tvpi_equals_dpi_and_lp_irr_is_realized() {
        let spec = PeFundWaterfallSpec {
            tranches: smallvec::smallvec![
                crate::private_markets_fund::waterfall::PeFundWaterfallTranche::ReturnOfCapital,
                crate::private_markets_fund::waterfall::PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.0,
                    lp_share: 1.0,
                    gp_share: 0.0,
                },
            ],
            ..Default::default()
        };
        spec.validate().expect("should succeed");

        let events = vec![
            FundEvent::contribution(
                test_date(2020, 1, 1),
                Money::from((1000000_i64, test_currency())),
            ),
            FundEvent::distribution(
                test_date(2025, 1, 1),
                Money::from((2000000_i64, test_currency())),
            ),
        ];

        let pe =
            PrivateMarketsFund::new("TEST", test_currency(), spec, events).expect("valid fund");

        let as_of = test_date(2025, 1, 1);
        let curves = Arc::new(MarketContext::new());
        let base_value = pe.value(&curves, as_of).expect("fully realized PV");
        let mut context = MetricContext::new(
            Arc::new(pe.clone()),
            Arc::clone(&curves),
            as_of,
            base_value,
            MetricContext::default_config(),
        );

        let tvpi = TvpiLpCalculator
            .calculate(&mut context)
            .expect("should succeed");
        assert!(
            (tvpi - 2.0).abs() < 1e-6,
            "Expected a 2x LP multiple, got {tvpi}"
        );
        let dpi = DpiLpCalculator
            .calculate(&mut context)
            .expect("should succeed");
        assert!((dpi - 2.0).abs() < 1e-9, "DPI {dpi}");

        let lp_irr = LpIrrCalculator.calculate(&mut context).expect("LP IRR");
        assert!(
            (lp_irr - 0.14852404594095692).abs() < 1e-8,
            "LP IRR {lp_irr}"
        );

        let marked = pe.with_unrealized_nav(Money::from((500_000_i64, test_currency())));
        let nav = marked.value(&curves, as_of).expect("marked PV");
        let mut context = MetricContext::new(
            Arc::new(marked),
            curves,
            as_of,
            nav,
            MetricContext::default_config(),
        );
        let tvpi_with_residual = TvpiLpCalculator
            .calculate(&mut context)
            .expect("TVPI with residual NAV");
        assert!(
            (tvpi_with_residual - 2.5).abs() < 1e-6,
            "Expected a 2.5x LP multiple with residual NAV, got {tvpi_with_residual}"
        );
    }

    #[test]
    fn allocation_is_shared_per_request_without_changing_metric_outputs() {
        use crate::private_markets_fund::types::WATERFALL_CALLS;
        let as_of = test_date(2025, 1, 1);
        let curves = Arc::new(MarketContext::new());
        let spec = PeFundWaterfallSpec {
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.0,
                    lp_share: 0.8,
                    gp_share: 0.2,
                },
            ],
            ..Default::default()
        };
        let fixture = |distribution: i64, nav: i64| {
            PrivateMarketsFund::new(
                "FUND",
                test_currency(),
                spec.clone(),
                vec![
                    FundEvent::contribution(
                        test_date(2020, 1, 1),
                        Money::from((1_000_000_i64, test_currency())),
                    ),
                    FundEvent::distribution(as_of, Money::from((distribution, test_currency()))),
                ],
            )
            .expect("fund")
            .with_unrealized_nav(Money::from((nav, test_currency())))
        };
        let changed = fixture(3_000_000, 0);
        let calculators: [&dyn MetricCalculator; 5] = [
            &LpIrrCalculator,
            &GpCarryTotalCalculator,
            &DpiLpCalculator,
            &TvpiLpCalculator,
            &CarryAccruedCalculator,
        ];
        // Hand-allocated statements: USD 1m returned first, then 80/20.
        // Both LP totals are 2x over 1,827 ACT/365F days, including NAV.
        for (fund, expected, revised_tvpi) in [
            (
                fixture(500_000, 1_500_000),
                [0.14852404594095692, 0.0, 0.5, 2.0, 0.0],
                3.5,
            ),
            (
                fixture(2_000_000, 200_000),
                [0.14852404594095692, 200_000.0, 1.8, 2.0, 200_000.0],
                4.8,
            ),
        ] {
            let nav = fund.value(&curves, as_of).expect("fund PV");
            let revised = fund
                .clone()
                .with_unrealized_nav(Money::from((3_000_000_i64, test_currency())))
                .value(&curves, as_of)
                .expect("revised PV");
            for order in [[0, 1, 2, 3, 4], [4, 3, 2, 1, 0], [2, 0, 4, 1, 3]] {
                let mut context = MetricContext::new(
                    Arc::new(fund.clone()),
                    Arc::clone(&curves),
                    as_of,
                    nav,
                    MetricContext::default_config(),
                );
                WATERFALL_CALLS.with(|count| count.set(0));
                for index in order {
                    let actual = calculators[index].calculate(&mut context).expect("metric");
                    assert!(
                        (actual - expected[index]).abs() < 1e-8,
                        "metric {index}: {actual}"
                    );
                }
                WATERFALL_CALLS.with(|count| assert_eq!(count.get(), 1));

                // NAV is read from the request, not frozen in the allocation cache.
                context.set_base_value(revised);
                assert_eq!(
                    TvpiLpCalculator
                        .calculate(&mut context)
                        .expect("updated NAV"),
                    revised_tvpi
                );
                WATERFALL_CALLS.with(|count| assert_eq!(count.get(), 1));

                // Replacing the instrument view must discard the ledger.
                context.set_instrument(Arc::new(changed.clone()));
                assert!(context.ext::<Arc<AllocationLedger>>().is_none());
                let changed_carry = GpCarryTotalCalculator
                    .calculate(&mut context)
                    .expect("changed fund");
                WATERFALL_CALLS.with(|count| assert_eq!(count.get(), 2));
                assert_eq!(changed_carry, 400_000.0);
            }
        }
    }

    #[test]
    fn allocation_errors_are_not_cached_or_hidden_by_paid_in_guard() {
        use crate::private_markets_fund::types::WATERFALL_CALLS;
        let mut fund = PrivateMarketsFund::example().expect("fund");
        fund.events[0].amount = Money::from((1_i64, finstack_quant_core::currency::Currency::EUR));
        let mut context = MetricContext::new(
            Arc::new(fund),
            Arc::new(finstack_quant_core::market_data::context::MarketContext::new()),
            test_date(2020, 1, 1),
            Money::from((0_i64, test_currency())),
            MetricContext::default_config(),
        );
        WATERFALL_CALLS.with(|count| count.set(0));
        for calculator in [&DpiLpCalculator as &dyn MetricCalculator, &TvpiLpCalculator] {
            assert!(matches!(
                calculator.calculate(&mut context),
                Err(finstack_quant_core::Error::CurrencyMismatch { .. })
            ));
            assert!(context.ext::<Arc<AllocationLedger>>().is_none());
        }
        WATERFALL_CALLS.with(|count| assert_eq!(count.get(), 2));
    }

    /// Before the first distribution there is no realized LP or GP cash, so
    /// the realized metrics are exactly `+0.0`, not the `-0.0` an empty
    /// `f64` sum produces.
    #[test]
    fn realized_metrics_are_positive_zero_before_any_distribution() {
        let spec = PeFundWaterfallSpec {
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.0,
                    lp_share: 0.8,
                    gp_share: 0.2,
                },
            ],
            ..Default::default()
        };
        let fund = PrivateMarketsFund::new(
            "FUND",
            test_currency(),
            spec,
            vec![
                FundEvent::contribution(
                    test_date(2020, 1, 1),
                    Money::from((1_000_000_i64, test_currency())),
                ),
                FundEvent::distribution(
                    test_date(2025, 1, 1),
                    Money::from((2_000_000_i64, test_currency())),
                ),
            ],
        )
        .expect("fund");
        let as_of = test_date(2022, 1, 1);
        let curves = Arc::new(MarketContext::new());
        let mut context = MetricContext::new(
            Arc::new(fund),
            curves,
            as_of,
            Money::from((0_i64, test_currency())),
            MetricContext::default_config(),
        );
        for calculator in [
            &DpiLpCalculator as &dyn MetricCalculator,
            &GpCarryTotalCalculator,
            &CarryAccruedCalculator,
        ] {
            let value = calculator.calculate(&mut context).expect("metric");
            assert_eq!(value.to_bits(), 0.0_f64.to_bits(), "got {value:?}");
        }
    }

    #[test]
    fn carry_accrued_sums_latest_deal_carries_in_american_waterfall() {
        use crate::private_markets_fund::waterfall::{
            FundEvent, PeFundWaterfallSpec, PeFundWaterfallTranche, WaterfallStyle,
        };
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::types::{Attributes, InstrumentId};

        let spec = PeFundWaterfallSpec {
            style: WaterfallStyle::American,
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.0,
                    lp_share: 0.8,
                    gp_share: 0.2,
                },
            ],
            ..Default::default()
        };
        spec.validate().expect("valid american spec");
        let events = vec![
            FundEvent::contribution(
                test_date(2020, 1, 1),
                Money::from((100_i64, test_currency())),
            )
            .with_deal_id("DEAL-A"),
            FundEvent::proceeds(
                test_date(2021, 1, 1),
                Money::from((150_i64, test_currency())),
                "DEAL-A",
            ),
            FundEvent::contribution(
                test_date(2020, 6, 1),
                Money::from((100_i64, test_currency())),
            )
            .with_deal_id("DEAL-B"),
            FundEvent::proceeds(
                test_date(2022, 1, 1),
                Money::from((200_i64, test_currency())),
                "DEAL-B",
            ),
        ];
        let fund = PrivateMarketsFund::builder()
            .id(InstrumentId::new("AM-FUND-CARRY"))
            .currency(Currency::USD)
            .waterfall_spec(spec)
            .events(events)
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .attributes(Attributes::default())
            .build()
            .expect("fund builds");

        for (as_of, expected) in [(test_date(2021, 6, 1), 10.0), (test_date(2022, 6, 1), 30.0)] {
            let curves = MarketContext::new()
                .insert(
                    DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F).expect("curve"),
                )
                .expect("market");
            let value = fund.value(&curves, as_of).expect("fund PV");
            let mut context = MetricContext::new(
                Arc::new(fund.clone()),
                Arc::new(curves),
                as_of,
                value,
                MetricContext::default_config(),
            );
            let carry = CarryAccruedCalculator
                .calculate(&mut context)
                .expect("carry");
            assert!((carry - expected).abs() < 1e-9, "got {carry}");
        }
    }

    #[test]
    fn nav01_requires_unrealized_nav_and_shocks_only_nav_while_dpi_tvpi_reject_zero_paid_in() {
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::types::{Attributes, InstrumentId};

        let as_of = test_date(2023, 1, 1);
        let curves = MarketContext::new()
            .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("curve"))
            .expect("market");
        let spec = PeFundWaterfallSpec {
            style: crate::private_markets_fund::WaterfallStyle::European,
            tranches: smallvec::smallvec![
                PeFundWaterfallTranche::ReturnOfCapital,
                PeFundWaterfallTranche::PromoteTier {
                    hurdle_irr: 0.0,
                    lp_share: 1.0,
                    gp_share: 0.0,
                },
            ],
            ..Default::default()
        };
        // Projected-cashflow mode (unrealized_nav = None): Nav01 must return an explicit error,
        // never silently fall back to scaling future distributions.
        let projected_fund = PrivateMarketsFund::builder()
            .id(InstrumentId::new("NAV01-NO-MARK"))
            .currency(Currency::USD)
            .waterfall_spec(spec.clone())
            .events(vec![
                FundEvent::contribution(
                    test_date(2021, 1, 1),
                    Money::from((100_i64, Currency::USD)),
                ),
                FundEvent::distribution(
                    test_date(2022, 1, 1),
                    Money::from((50_i64, Currency::USD)),
                ),
                FundEvent::distribution(
                    test_date(2024, 1, 1),
                    Money::from((200_i64, Currency::USD)),
                ),
            ])
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .attributes(Attributes::default())
            .build()
            .expect("projected fund");
        let proj_value = projected_fund.value(&curves, as_of).expect("value");
        let mut proj_ctx = MetricContext::new(
            Arc::new(projected_fund),
            Arc::new(curves.clone()),
            as_of,
            proj_value,
            MetricContext::default_config(),
        );
        let nav01_err = Nav01Calculator
            .calculate(&mut proj_ctx)
            .expect_err("Nav01 must fail when unrealized_nav is None");
        assert!(
            nav01_err.to_string().contains("unrealized_nav"),
            "unexpected error: {nav01_err}"
        );

        // NAV-mark mode: shocks only unrealized_nav by ±1% (+1.10 on 110.0), holding historical
        // distributions and separately owed future capital calls fixed (record 19 check #1).
        let marked_fund = PrivateMarketsFund::builder()
            .id(InstrumentId::new("NAV01-MARKED"))
            .currency(Currency::USD)
            .waterfall_spec(spec.clone())
            .events(vec![
                FundEvent::contribution(
                    test_date(2021, 1, 1),
                    Money::from((100_i64, Currency::USD)),
                ),
                FundEvent::distribution(
                    test_date(2022, 1, 1),
                    Money::from((20_i64, Currency::USD)),
                ),
                FundEvent::contribution(
                    test_date(2024, 1, 1),
                    Money::from((30_i64, Currency::USD)),
                ),
            ])
            .unrealized_nav(Money::from((110_i64, Currency::USD)))
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .attributes(Attributes::default())
            .build()
            .expect("marked fund");
        let marked_value = marked_fund.value(&curves, as_of).expect("marked pv");
        let mut marked_ctx = MetricContext::new(
            Arc::new(marked_fund),
            Arc::new(curves.clone()),
            as_of,
            marked_value,
            MetricContext::default_config(),
        );
        let nav01 = Nav01Calculator.calculate(&mut marked_ctx).expect("nav01");
        assert!((nav01 - 1.1).abs() < 1e-12, "expected 1.1, got {nav01}");

        // Zero paid-in capital to date rejects DPI and TVPI instead of returning 0.0.
        let future_only = PrivateMarketsFund::builder()
            .id(InstrumentId::new("ZERO-PAID-IN"))
            .currency(Currency::USD)
            .waterfall_spec(spec)
            .events(vec![FundEvent::contribution(
                test_date(2024, 1, 1),
                Money::from((100_i64, Currency::USD)),
            )])
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .attributes(Attributes::default())
            .build()
            .expect("future-only fund");
        let zero = future_only.value(&curves, as_of).expect("pv");
        let mut empty_ctx = MetricContext::new(
            Arc::new(future_only),
            Arc::new(curves),
            as_of,
            zero,
            MetricContext::default_config(),
        );
        assert!(DpiLpCalculator.calculate(&mut empty_ctx).is_err());
        assert!(TvpiLpCalculator.calculate(&mut empty_ctx).is_err());
    }
}
