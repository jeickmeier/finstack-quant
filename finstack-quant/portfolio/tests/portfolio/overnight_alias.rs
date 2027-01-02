//! Routing through linked overnight projection aliases (S16, audit S-1).
//!
//! A discount curve `OIS` registered with an overnight projection `PROJ`
//! rebuilds the `PROJ` forward curve whenever `OIS` is bumped. A position
//! projecting off `PROJ` and discounting on another curve (`XCCY`) therefore
//! moves with `OIS` even though it declares no dependency on it.

use crate::common::base_date;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, OvernightProjection};
use finstack_quant_core::types::CurveId;
use finstack_quant_factor::{FactorDefinition, FactorId, FactorType, MarketMapping};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_scenarios::{CurveKind, OperationSpec, ScenarioSpec};
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use std::sync::Arc;
/// One SOFR quarter Jan 2 to Apr 2, 2024. Its 91 daily overnight
/// factors telescope, with a 90/360 fixed leg at 4%. Discount at
/// 3% for 92 days. USD references independently discounted ACT/365F.
pub(super) fn swap(projection: &str) -> InterestRateSwap {
    let mut s = InterestRateSwap::example().unwrap();
    s.fixed_leg.end = time::macros::date!(2024 - 04 - 02);
    s.float_leg.end = s.fixed_leg.end;
    s.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    s.float_leg.index_id = "USD-SOFR-OIS".into();
    s.float_leg.forward_curve_id = projection.into();
    s.float_leg.reset_lag_days = 0;
    s.float_leg.fixing_calendar_id = Some("sofr".into());
    s.fixed_leg.discount_curve_id = "XCCY".into();
    s.float_leg.discount_curve_id = "XCCY".into();
    s
}
fn market() -> MarketContext {
    let as_of = base_date();
    let mut market = MarketContext::new()
        .insert(DiscountCurve::flat("XCCY", as_of, 0.03, DayCount::Act365F).expect("XCCY"))
        .expect("insert XCCY");
    market
        .insert_discount_with_projection(
            Arc::new(DiscountCurve::flat("OIS", as_of, 0.05, DayCount::Act365F).expect("OIS")),
            Some(OvernightProjection {
                index_id: "USD-SOFR-OIS".into(),
                projection_curve_id: "PROJ".into(),
            }),
        )
        .expect("link PROJ to OIS");
    market
}

fn portfolio() -> Portfolio {
    Portfolio::builder("ALIAS")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("E"))
        .position(
            Position::new(
                "LEG",
                "E",
                "IRS-5Y-USD-STD",
                Arc::new(swap("PROJ")),
                1.0,
                PositionUnit::Units,
            )
            .expect("position"),
        )
        .build()
        .expect("portfolio")
}

/// A rates factor on `OIS` moves the `PROJ` projection: the sensitivity is
/// the full-revaluation central difference (non-zero), not a routed zero.
#[test]
fn factor_on_the_discount_source_reaches_the_projection_alias() {
    let market = market();
    let expected = 250.540739894097;

    let factor = FactorDefinition {
        id: FactorId::new("usd-ois"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    };
    let delta = finstack_quant_portfolio::sensitivity::compute_factor_sensitivities(
        &portfolio(),
        &[factor],
        &market,
        base_date(),
        Some(crate::common::one_unit_bumps()),
    )
    .expect("sensitivities")
    .delta(0, 0)
    .expect("in range");

    assert!(
        (delta - expected).abs() < 1e-8 * expected.abs(),
        "sensitivity {delta}, full revaluation {expected}"
    );
}

/// A scenario shifting `OIS` by 10bp reprices the position projecting off
/// `PROJ`: P&L equals the full revaluation, not the reused base value.
#[test]
fn scenario_on_the_discount_source_reprices_the_projection_alias() {
    let market = market();
    let expected = 2505.7197425467457;

    let scenario = ScenarioSpec {
        id: "ois+10".to_string(),
        name: None,
        description: None,
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "OIS".into(),
            discount_curve_id: None,
            bp: 10.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };
    let item = finstack_quant_portfolio::scenarios::scenario_pnl(
        &portfolio(),
        std::slice::from_ref(&scenario),
        &market,
        &FinstackConfig::default(),
    )
    .expect("scenario")
    .remove(0);

    let pnl = item.pnl.total.amount();
    assert!(
        (pnl - expected).abs() < 1e-6 * expected.abs(),
        "scenario P&L {pnl}, full revaluation {expected}"
    );
}

#[test]
fn removing_a_projection_source_or_replacing_its_alias_matches_fresh_pricing() {
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_portfolio::dependencies::MarketFactorKey;
    use finstack_quant_portfolio::valuation::{
        PortfolioValuationOptions, RequestedMetrics, revalue_affected, value_portfolio,
    };
    use finstack_quant_valuations::instruments::RatesCurveKind;
    let book = portfolio();
    let cfg = FinstackConfig::default();
    let opts = PortfolioValuationOptions {
        metrics: RequestedMetrics::Only(vec![]),
        strict_risk: true,
    };
    let opening = market();
    let prior = value_portfolio(&book, &opening, &cfg, &opts).expect("opening");
    let removed = MarketContext::new()
        .insert(DiscountCurve::flat("XCCY", base_date(), 0.03, DayCount::Act365F).expect("XCCY"))
        .expect("standalone discount");
    let replacement = removed
        .clone()
        .insert(ForwardCurve::flat("PROJ", base_date(), 0.07, DayCount::Act365F).expect("forward"))
        .expect("standalone forward");
    let source = MarketFactorKey::curve("OIS".into(), RatesCurveKind::Discount);
    let fresh = value_portfolio(&book, &replacement, &cfg, &opts).expect("standalone");
    assert!(
        (prior.total_base_currency.amount() - 25246.122128251).abs() < 1e-6,
        "{:?}",
        prior.total_base_currency
    );
    assert!((fresh.total_base_currency.amount() - 75479.405165913).abs() < 1e-6);
    for keys in [vec![source], vec![]] {
        let selective =
            revalue_affected(&book, &replacement, &cfg, &opts, &prior, &keys).expect("selective");
        assert_eq!(selective.total_base_currency, fresh.total_base_currency);
        let restored =
            revalue_affected(&book, &opening, &cfg, &opts, &selective, &keys).expect("relinked");
        assert_eq!(restored.total_base_currency, prior.total_base_currency);
        let actual = revalue_affected(&book, &removed, &cfg, &opts, &prior, &keys)
            .expect_err("missing alias");
        let expected = value_portfolio(&book, &removed, &cfg, &opts).expect_err("missing alias");
        assert_eq!(actual.to_string(), expected.to_string());
    }
}

/// A projection registered under the source's own id: the position projects
/// off `OIS` (a forward dependency) and discounts on `XCCY`. Bumping `OIS`
/// moves its projection, so the routed sensitivity matches full revaluation.
#[test]
fn same_id_projection_is_routed_to_forward_dependents() {
    let as_of = base_date();
    let mut market = MarketContext::new()
        .insert(DiscountCurve::flat("XCCY", as_of, 0.03, DayCount::Act365F).expect("XCCY"))
        .expect("insert XCCY");
    market
        .insert_discount_with_projection(
            Arc::new(DiscountCurve::flat("OIS", as_of, 0.05, DayCount::Act365F).expect("OIS")),
            Some(OvernightProjection {
                index_id: "USD-SOFR-OIS".into(),
                projection_curve_id: "OIS".into(),
            }),
        )
        .expect("link OIS to itself");
    let expected = 250.540739894097;

    let portfolio = Portfolio::builder("SAME-ID")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(
            Position::new(
                "LEG",
                "E",
                "IRS-5Y-USD-STD",
                Arc::new(swap("OIS")),
                1.0,
                PositionUnit::Units,
            )
            .expect("position"),
        )
        .build()
        .expect("portfolio");
    let factor = FactorDefinition {
        id: FactorId::new("usd-ois"),
        factor_type: FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    };
    // An unrelated discount curve with the right spelling cannot
    // be used as a forward unless the projection role was published.
    let unlinked = MarketContext::new()
        .insert(DiscountCurve::flat("XCCY", as_of, 0.03, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(DiscountCurve::flat("OIS", as_of, 0.05, DayCount::Act365F).unwrap())
        .unwrap();
    use finstack_quant_cashflows::CashflowProvider;
    let error = swap("OIS").cashflow_schedule(&unlinked, as_of).unwrap_err();
    assert!(matches!(
        error,
        finstack_quant_core::Error::Input(finstack_quant_core::InputError::WrongCurveType { .. })
    ));
    let delta = finstack_quant_portfolio::sensitivity::compute_factor_sensitivities(
        &portfolio,
        &[factor],
        &market,
        as_of,
        Some(crate::common::one_unit_bumps()),
    )
    .expect("sensitivities")
    .delta(0, 0)
    .expect("in range");
    assert!(
        (delta - expected).abs() < 1e-8 * expected.abs(),
        "sensitivity {delta}, full revaluation {expected}"
    );
}
