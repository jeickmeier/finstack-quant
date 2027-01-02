//! Markets, bonds and scenarios of the scaling benches.

use crate::fixtures::{AS_OF, Inputs, USD_SOFR, calibrate_hazard, sample_bond, spec};
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::bumps::MarketDataTarget;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::hierarchy::{HierarchyTarget, MarketDataHierarchy};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::CurveId;
use finstack_quant_scenarios::{CurveKind, OperationSpec, ScenarioSpec, TimeRollMode};
use finstack_quant_valuations::pricer::InstrumentType;

fn discount_curve(id: &str) -> DiscountCurve {
    DiscountCurve::builder(id)
        .base_date(AS_OF)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.25, 0.99),
            (0.5, 0.98),
            (1.0, 0.96),
            (2.0, 0.92),
            (5.0, 0.82),
            (10.0, 0.65),
            (30.0, 0.35),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

pub fn lean_market() -> MarketContext {
    MarketContext::new()
        .insert(discount_curve(USD_SOFR))
        .expect("insert market curve")
}

/// Hierarchy `{root}/USD/{id}` with one `target(id)` per leaf, loaded through serde.
fn single_branch_hierarchy(
    root: &str,
    ids: &[String],
    target: fn(CurveId) -> MarketDataTarget,
) -> MarketDataHierarchy {
    let leaves: Vec<serde_json::Value> = ids
        .iter()
        .map(|id| {
            serde_json::json!({
                "name": id,
                "node": { "targets": [target(CurveId::from(id.as_str()))] },
            })
        })
        .collect();
    serde_json::from_value(serde_json::json!({
        "roots": [{
            "name": root,
            "node": { "children": [{ "name": "USD", "node": { "children": leaves } }] },
        }]
    }))
    .expect("valid bench hierarchy")
}

/// `n` discount curves under `Rates/USD/*`, plus the same ids in the market.
pub fn hierarchy_market(n_curves: usize) -> MarketContext {
    let ids: Vec<String> = (0..n_curves).map(|i| format!("USD_DISC_{i}")).collect();
    let mut market = MarketContext::new();
    for id in &ids {
        market
            .insert_mut(discount_curve(id))
            .expect("insert market curve");
    }
    market.set_hierarchy(single_branch_hierarchy(
        "Rates",
        &ids,
        MarketDataTarget::DiscountCurve,
    ));
    market
}

/// `n` hazard curves under `Credit/USD/*`, plus one shared discount curve. Each hazard
/// curve has ten pillars, with spreads that rise from about 60 bp to 150 bp.
pub fn hierarchy_hazard_market(n_curves: usize) -> MarketContext {
    let ids: Vec<String> = (0..n_curves).map(|i| format!("USD_HAZARD_{i}")).collect();
    let discount = discount_curve(USD_SOFR);
    let mut market = lean_market();
    for (i, id) in ids.iter().enumerate() {
        let mut level = 50.0 + i as f64;
        let spreads = [
            "6M", "1Y", "2Y", "3Y", "4Y", "5Y", "7Y", "10Y", "15Y", "20Y",
        ]
        .map(|tenor| {
            level += 10.0;
            (tenor, level)
        });
        market
            .insert_mut(calibrate_hazard(AS_OF, &discount, id, 0.40, &spreads))
            .expect("insert market curve");
    }
    market.set_hierarchy(single_branch_hierarchy(
        "Credit",
        &ids,
        MarketDataTarget::HazardCurve,
    ));
    market
}

/// `n` bonds that mature in one to ten years, and the discount curve they need.
pub fn bond_inputs(n: usize, quoted_z_spread: Option<f64>) -> Inputs {
    let bonds = (0..n)
        .map(|i| {
            sample_bond(
                &format!("BENCH-BOND-{i}"),
                1 + (i % 10) as i32,
                quoted_z_spread,
            )
        })
        .collect();
    Inputs {
        bonds: Some(bonds),
        ..Inputs::market(lean_market())
    }
}

fn usd_branch(root: &str) -> HierarchyTarget {
    HierarchyTarget {
        path: vec![root.into(), "USD".into()],
        tag_filter: None,
    }
}

/// 10 bp on each discount curve of [`hierarchy_market`].
pub fn rates_shock() -> ScenarioSpec {
    spec(
        "hier_all",
        vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::Discount,
            target: usd_branch("Rates"),
            bp: 10.0,
            discount_curve_id: None,
        }],
    )
}

/// 10 bp on the par quotes of each hazard curve of [`hierarchy_hazard_market`].
pub fn par_cds_shock() -> ScenarioSpec {
    spec(
        "hier_par_cds",
        vec![OperationSpec::HierarchyCurveParallelBp {
            curve_kind: CurveKind::ParCDS,
            target: usd_branch("Credit"),
            bp: 10.0,
            discount_curve_id: Some(USD_SOFR.into()),
        }],
    )
}

/// 25 bp on the spread of each bond.
pub fn bond_spread_shock() -> ScenarioSpec {
    spec(
        "spread",
        vec![OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::Bond],
            bp: 25.0,
        }],
    )
}

/// A roll of one month without shocks.
pub fn month_roll() -> ScenarioSpec {
    spec(
        "roll",
        vec![OperationSpec::TimeRollForward {
            period: "1M".into(),
            apply_shocks: false,
            roll_mode: TimeRollMode::CalendarDays,
            policy: finstack_quant_scenarios::TimeRollPolicy {
                fixings: finstack_quant_scenarios::RollFixings::Project,
                volatility: finstack_quant_scenarios::RollVolatility::Preserve,
                carry: true,
                hazard_rolls: vec![],
            },
        }],
    )
}
