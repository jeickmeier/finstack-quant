//! Routing through linked overnight projection aliases (S16, audit S-1).
//!
//! A discount curve `OIS` registered with an overnight projection `PROJ`
//! rebuilds the `PROJ` forward curve whenever `OIS` is bumped. A position
//! projecting off `PROJ` and discounting on another curve (`XCCY`) therefore
//! moves with `OIS` even though it declares no dependency on it.

use crate::common::base_date;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::bumps::{BumpSpec, BumpUnits, MarketBump};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, OvernightProjection};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId};
use finstack_quant_factor::{FactorDefinition, FactorId, FactorType, MarketMapping};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_scenarios::{CurveKind, OperationSpec, ScenarioSpec};
use finstack_quant_valuations::instruments::{Instrument, MarketDependencies, PricingOptions};
use finstack_quant_valuations::metrics::MetricId;
use finstack_quant_valuations::pricer::InstrumentType;
use finstack_quant_valuations::results::ValuationResult;
use std::any::Any;
use std::sync::Arc;

/// A two-year floating leg: projects off `PROJ`, discounts on `XCCY`.
/// PV = 1mm · DF_XCCY(2) · (1 / DF_PROJ(2) − 1).
#[derive(Clone)]
struct AliasLeg {
    attributes: Attributes,
}

finstack_quant_valuations::impl_empty_cashflow_provider!(
    AliasLeg,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl AliasLeg {
    fn pv(market: &MarketContext) -> finstack_quant_core::Result<f64> {
        let projection = market.get_forward("PROJ")?.df(2.0)?;
        let discount = market.get_discount("XCCY")?.df(2.0)?;
        Ok(1_000_000.0 * discount * (1.0 / projection - 1.0))
    }
}

impl Instrument for AliasLeg {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
        let mut dependencies = MarketDependencies::new();
        dependencies.curves.forward_curves.push("PROJ".into());
        dependencies.curves.discount_curves.push("XCCY".into());
        Ok(dependencies)
    }
    fn id(&self) -> &str {
        "ALIAS-LEG"
    }
    fn key(&self) -> InstrumentType {
        InstrumentType::Basket
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
    fn attributes(&self) -> &Attributes {
        &self.attributes
    }
    fn attributes_mut(&mut self) -> &mut Attributes {
        &mut self.attributes
    }
    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
    fn base_value(
        &self,
        market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Money::new(Self::pv(market)?, Currency::USD)
    }
    fn price_with_metrics(
        &self,
        market: &MarketContext,
        as_of: Date,
        _metrics: &[MetricId],
        _options: PricingOptions,
    ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError> {
        Ok(ValuationResult::stamped(
            self.id(),
            as_of,
            Money::new(Self::pv(market)?, Currency::USD)?,
        ))
    }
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
                index_id: "SOFR".into(),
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
                "ALIAS-LEG",
                Arc::new(AliasLeg {
                    attributes: Attributes::new(),
                }),
                1.0,
                PositionUnit::Units,
            )
            .expect("position"),
        )
        .build()
        .expect("portfolio")
}

fn bumped(market: &MarketContext, bp: f64) -> MarketContext {
    market
        .bump(vec![MarketBump::DiscountCurve {
            id: CurveId::new("OIS"),
            spec: BumpSpec::parallel_bp(bp),
        }])
        .expect("bump OIS")
}

/// A rates factor on `OIS` moves the `PROJ` projection: the sensitivity is
/// the full-revaluation central difference (non-zero), not a routed zero.
#[test]
fn factor_on_the_discount_source_reaches_the_projection_alias() {
    let market = market();
    let expected = (AliasLeg::pv(&bumped(&market, 1.0)).unwrap()
        - AliasLeg::pv(&bumped(&market, -1.0)).unwrap())
        / 2.0;
    assert!(expected.abs() > 1.0, "PROJ follows OIS: {expected}");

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
        None,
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
    let expected = AliasLeg::pv(&bumped(&market, 10.0)).unwrap() - AliasLeg::pv(&market).unwrap();
    assert!(expected.abs() > 1.0, "PROJ follows OIS: {expected}");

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
    assert_ne!(fresh.total_base_currency, prior.total_base_currency);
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
    #[derive(Clone)]
    struct SameIdLeg {
        attributes: Attributes,
    }
    finstack_quant_valuations::impl_empty_cashflow_provider!(
        SameIdLeg,
        finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
    );
    impl SameIdLeg {
        fn pv(market: &MarketContext) -> finstack_quant_core::Result<f64> {
            // A same-id link projects off the source curve itself.
            let projection = market.get_discount("OIS")?.df(2.0)?;
            let discount = market.get_discount("XCCY")?.df(2.0)?;
            Ok(1_000_000.0 * discount * (1.0 / projection - 1.0))
        }
    }
    impl Instrument for SameIdLeg {
        fn includes_valuation_date_cashflows(&self) -> bool {
            true
        }
        fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
            let mut dependencies = MarketDependencies::new();
            dependencies.curves.forward_curves.push("OIS".into());
            dependencies.curves.discount_curves.push("XCCY".into());
            Ok(dependencies)
        }
        fn id(&self) -> &str {
            "SAME-ID-LEG"
        }
        fn key(&self) -> InstrumentType {
            InstrumentType::Basket
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn Any {
            self
        }
        fn attributes(&self) -> &Attributes {
            &self.attributes
        }
        fn attributes_mut(&mut self) -> &mut Attributes {
            &mut self.attributes
        }
        fn clone_box(&self) -> Box<dyn Instrument> {
            Box::new(self.clone())
        }
        fn base_value(
            &self,
            market: &MarketContext,
            _as_of: Date,
        ) -> finstack_quant_core::Result<Money> {
            Money::new(Self::pv(market)?, Currency::USD)
        }
        fn price_with_metrics(
            &self,
            market: &MarketContext,
            as_of: Date,
            _metrics: &[MetricId],
            _options: PricingOptions,
        ) -> std::result::Result<ValuationResult, finstack_quant_valuations::pricer::PricingError>
        {
            Ok(ValuationResult::stamped(
                self.id(),
                as_of,
                Money::new(Self::pv(market)?, Currency::USD)?,
            ))
        }
    }

    let as_of = base_date();
    let mut market = MarketContext::new()
        .insert(DiscountCurve::flat("XCCY", as_of, 0.03, DayCount::Act365F).expect("XCCY"))
        .expect("insert XCCY");
    market
        .insert_discount_with_projection(
            Arc::new(DiscountCurve::flat("OIS", as_of, 0.05, DayCount::Act365F).expect("OIS")),
            Some(OvernightProjection {
                index_id: "SOFR".into(),
                projection_curve_id: "OIS".into(),
            }),
        )
        .expect("link OIS to itself");
    let expected = (SameIdLeg::pv(&bumped(&market, 1.0)).unwrap()
        - SameIdLeg::pv(&bumped(&market, -1.0)).unwrap())
        / 2.0;
    assert!(
        expected.abs() > 1.0,
        "OIS projection follows OIS: {expected}"
    );

    let portfolio = Portfolio::builder("SAME-ID")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("E"))
        .position(
            Position::new(
                "LEG",
                "E",
                "SAME-ID-LEG",
                Arc::new(SameIdLeg {
                    attributes: Attributes::new(),
                }),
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
    let delta = finstack_quant_portfolio::sensitivity::compute_factor_sensitivities(
        &portfolio,
        &[factor],
        &market,
        as_of,
        None,
    )
    .expect("sensitivities")
    .delta(0, 0)
    .expect("in range");
    assert!(
        (delta - expected).abs() < 1e-8 * expected.abs(),
        "sensitivity {delta}, full revaluation {expected}"
    );
}
