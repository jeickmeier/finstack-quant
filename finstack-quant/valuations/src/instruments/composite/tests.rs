//! Composite instrument unit tests.

use super::spec_support::normalized_scores;
use super::*;
use crate::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use crate::instruments::{Instrument, PricingOptions};
use crate::metrics::MetricId;
use crate::pricer::{InstrumentType, ModelKey, Pricer, PricerKey, PricingError, STANDARD};
use crate::results::ValuationResult;
use crate::results::composite::CompositeValuationDetails;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Tenor;
use finstack_quant_core::expr::Expr;
use finstack_quant_core::expr::UnaryOp;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{Error, Result};
use indexmap::IndexMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use time::macros::date;

fn equity_leg(id: &str, shares: f64, price: f64, score: f64) -> CompositeLegSpec {
    CompositeLegSpec::new(
        id,
        InstrumentJson::Equity(
            crate::instruments::equity::spot::Equity::new(id, id, Currency::USD, 1.0, "USD")
                .with_quantity(shares)
                .with_quoted_spot(price),
        ),
        score,
    )
}

fn chain_spec(depth: usize) -> Result<CompositeSpec> {
    let mut child = equity_leg("LEAF", 1.0, 99.0, 1.0);
    for level in 1..depth {
        let name = format!("NODE-{level}");
        let spec = CompositeSpec::new(
            name.clone(),
            Currency::USD,
            Money::from((100_i64, Currency::USD)),
            vec![equity_leg(&format!("SIDE-{level}"), 1.0, 1.0, 1.0), child],
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        );
        let inner = spec.initialize_fixed(date!(2025 - 01 - 01))?.instrument;
        child = CompositeLegSpec::new(name, InstrumentJson::Composite(Box::new(inner)), 1.0);
    }
    Ok(CompositeSpec::new(
        "ROOT",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![equity_leg("SIDE-0", 1.0, 1.0, 1.0), child],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    ))
}

struct CountingEquity(Arc<AtomicUsize>);

impl Pricer for CountingEquity {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Equity, ModelKey::Discounting)
    }

    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: finstack_quant_core::dates::Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        STANDARD
            .pricers()
            .get_pricer(self.key())
            .expect("registered equity pricer")
            .price_dyn(instrument, market, as_of)
    }
}

#[test]
fn replacement_composite_model_owns_the_headline_only() -> Result<()> {
    struct Replacement;
    impl Pricer for Replacement {
        fn key(&self) -> PricerKey {
            PricerKey::new(InstrumentType::Composite, ModelKey::Discounting)
        }
        fn price_dyn(
            &self,
            instrument: &dyn Instrument,
            _market: &MarketContext,
            as_of: finstack_quant_core::dates::Date,
        ) -> std::result::Result<ValuationResult, PricingError> {
            Ok(ValuationResult::stamped(
                instrument.id(),
                as_of,
                Money::from((80_i64, Currency::USD)),
            ))
        }
    }
    let mut registry = STANDARD.pricers().clone();
    registry.replace(Replacement);
    let mut book = CompositeInstrument::example()?;
    book.scenario_pricing_overrides.scenario_price_shock_decimal = Some(-0.25);
    let result = book.price_with_metrics(
        &MarketContext::new(),
        date!(2025 - 01 - 01),
        &[MetricId::Delta],
        PricingOptions::default().with_registry(Arc::new(registry)),
    )?;
    assert_eq!(result.value.amount(), 60.0);
    assert_eq!(
        result
            .get_measures()
            .get(&MetricId::composite(&MetricId::Delta, &["SHORT"])),
        Some(&0.0)
    );
    let Some(crate::results::ValuationDetails::Composite(details)) = result.details else {
        return Err(Error::Internal("replacement lost leg details".into()));
    };
    assert_eq!(details.leg_results[0].reporting_value.amount(), 100.0);
    assert_eq!(details.leg_results[1].reporting_value.amount(), -90.0);
    Ok(())
}

#[test]
fn composite_capture_observes_unit_pricing_and_excludes_leg_risk() -> Result<()> {
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow};

    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/production_convertible.json"
    ))
    .expect("convertible fixture");
    let market: MarketContext = serde_json::from_value(fixture["market"].clone()).expect("market");
    let convertible = |id: &str| {
        let mut spec = fixture["instrument"]["instrument"]["spec"].clone();
        spec["id"] = id.into();
        let bond = serde_json::from_value(spec).expect("convertible");
        CompositeLegSpec::new(id, InstrumentJson::ConvertibleBond(bond), 2.0)
    };
    let as_of = date!(2025 - 04 - 01);
    let price = |other| {
        CompositeSpec::new(
            "ROOT",
            Currency::USD,
            Money::from((100_i64, Currency::USD)),
            vec![convertible("A"), other],
            WeightingMethod::FixedQuantity,
            RebalanceRule::Manual,
        )
        .initialize_fixed(as_of)?
        .instrument
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Delta],
            // Convertible delta reprices the tree but is non-additive. Retain
            // the admitted base valuation when aggregation withholds it.
            PricingOptions {
                retain_base_on_metric_failure: true,
                ..Default::default()
            }
            .with_capture(CaptureRequest {
                tree: Some(TreeWindow::default()),
                ..Default::default()
            }),
        )
    };
    let result = price(equity_leg("SIDE", 1.0, 5.0, 1.0))?;
    assert!(
        result
            .metric_failure
            .as_ref()
            .is_some_and(|error| error.message.contains("non-additive"))
    );
    let capture = result.capture.expect("capture");
    assert_eq!(capture.source.as_deref(), Some("A"));
    let tree = capture.tree.expect("single pricing tree");
    let unit = tree.root_value.expect("unit value");
    // Immediate par call plus 90 ACT/365F days of interest on USD 1,000.
    // Two units with a USD 5 side holding, then four units.
    assert!((unit - 1_012.328_767_123_287_7).abs() < 1e-9);
    assert!((result.value.amount() - 2_029.657_534_246_575_3).abs() < 1e-9);
    let ambiguous = price(convertible("B"))?;
    assert!((ambiguous.value.amount() - 4_049.315_068_493_150_6).abs() < 1e-9);
    let diagnostic = ambiguous.capture.expect("capture diagnostic");
    assert!(diagnostic.error.is_some() && diagnostic.tree.is_none());
    Ok(())
}

#[test]
fn composite_capture_preserves_the_tree_when_a_sibling_expires_today() -> Result<()> {
    use crate::instruments::rates::swaption::BermudanSwaption;
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow};

    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/production_convertible.json"
    ))
    .expect("convertible fixture");
    let market: MarketContext = serde_json::from_value(fixture["market"].clone()).expect("market");
    let bond: InstrumentJson =
        serde_json::from_value(fixture["instrument"]["instrument"].clone()).expect("convertible");
    let id = bond.as_dyn_instrument().id();
    let as_of = date!(2025 - 04 - 01);
    let mut swaption = BermudanSwaption::example()?;
    swaption.exercise_schedule.exercise_dates = vec![as_of];
    swaption.underlying_fixed_leg.start = as_of;
    swaption.underlying_float_leg.start = as_of;
    swaption.underlying_fixed_leg.end = date!(2027 - 04 - 01);
    swaption.underlying_float_leg.end = date!(2027 - 04 - 01);
    let first = CompositeLegSpec::new(id, bond.clone(), 1.);
    let last = CompositeLegSpec::new(
        swaption.id(),
        InstrumentJson::BermudanSwaption(swaption.clone()),
        1.,
    );
    for start_step in [0, 1] {
        let options = PricingOptions::default().with_capture(CaptureRequest {
            tree: Some(TreeWindow {
                start_step,
                ..TreeWindow::default()
            }),
            paths: None,
        });
        let alone =
            bond.as_dyn_instrument()
                .price_with_metrics(&market, as_of, &[], options.clone())?;
        let native = alone.capture.expect("standalone capture");
        assert!(native.source.is_none() && native.tree.is_some());
        let today = swaption.price_with_metrics(&market, as_of, &[], options.clone())?;
        let decision = today.capture.expect("decision on final exercise date");
        assert!(decision.error.is_none() && decision.tree.is_none());
        assert_eq!(decision.events.len(), 1);
        assert_eq!(decision.events[0].value, Some(today.value.amount()));
        for legs in [
            vec![first.clone(), last.clone()],
            vec![last.clone(), first.clone()],
        ] {
            let root = CompositeSpec::new(
                "ROOT",
                Currency::USD,
                Money::from((100_i64, Currency::USD)),
                legs,
                WeightingMethod::FixedQuantity,
                RebalanceRule::Manual,
            )
            .initialize_fixed(as_of)?
            .instrument;
            let result = root.price_with_metrics(&market, as_of, &[], options.clone())?;
            // At zero rates the expiring payer is worthless. Only
            // the immediately callable convertible contributes value.
            assert_eq!(today.value.amount(), 0.0);
            assert_eq!(result.value, alone.value);
            assert!((result.value.amount() - 1_012.328_767_123_287_7).abs() < 1e-9);
            let capture = result.capture.expect("composite capture");
            assert_eq!(capture.source.as_deref(), Some(id));
            assert_eq!(capture.tree, native.tree);
            assert!(capture.events.is_empty());
            assert!(capture.error.is_none());
        }
    }
    Ok(())
}

#[test]
fn composite_capture_stops_export_on_a_failed_first_leg() -> Result<()> {
    use crate::instruments::equity::autocallable::Autocallable;
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_path_chunks};
    use std::{cell::Cell, rc::Rc};

    let as_of = date!(2023 - 12 - 28);
    let market: MarketContext = serde_json::from_str(include_str!(
        "../../../tests/instruments/pricing-market.json"
    ))
    .expect("market");
    let autocallable = |id: &str| -> Result<_> {
        let mut note = Autocallable::example()?;
        note.id = id.into();
        note.instrument_pricing_overrides.model_config.mc_paths = Some(10_000);
        note.instrument_pricing_overrides
            .model_config
            .mc_seed_scenario = Some("base".into());
        Ok(CompositeLegSpec::new(
            id,
            InstrumentJson::Autocallable(note),
            1.,
        ))
    };
    let root = CompositeSpec::new(
        "TWO-NOTES",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![autocallable("A")?, autocallable("B")?],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(as_of)?
    .instrument;
    let plain = root.price_with_metrics(&market, as_of, &[], PricingOptions::default())?;
    let options = PricingOptions::default().with_capture(CaptureRequest {
        paths: Some(PathRequest::all()),
        tree: None,
    });
    let calls = Rc::new(Cell::new(0));
    let attempts = Rc::clone(&calls);
    let actual = with_path_chunks(
        move |_| {
            attempts.set(attempts.get() + 1);
            Err(Error::Validation("export stopped".into()))
        },
        || root.price_with_metrics(&market, as_of, &[], options),
    )?;
    assert_eq!(actual.value, plain.value);
    assert_eq!(calls.get(), 1);
    let capture = actual.capture.expect("failed export");
    assert!(capture.error.unwrap().contains("export stopped"));
    assert_eq!(capture.streamed_paths, 0);
    Ok(())
}

#[test]
fn registered_child_valuation_counts_by_depth() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let calls = Arc::new(AtomicUsize::new(0));
    let mut registry = STANDARD.pricers().clone();
    registry.replace(CountingEquity(Arc::clone(&calls)));
    let options = PricingOptions {
        registry: Some(Arc::new(registry)),
        ..Default::default()
    };
    // Each level adds one USD 1 side position to the USD 99 leaf.
    for (depth, expected) in [(1, 100.0), (2, 101.0), (4, 103.0), (8, 107.0)] {
        let composite = chain_spec(depth)?.initialize_fixed(as_of)?.instrument;
        for menu in [&[][..], &[MetricId::Delta][..]] {
            calls.store(0, Ordering::Relaxed);
            let result = composite.price_with_metrics(
                &MarketContext::new(),
                as_of,
                menu,
                options.clone(),
            )?;
            let Some(crate::results::ValuationDetails::Composite(details)) = &result.details else {
                return Err(Error::Internal("missing composite details".into()));
            };
            assert_eq!(calls.load(Ordering::Relaxed), depth + 1);
            assert_eq!(result.value.amount(), expected);
            assert_eq!(details.exposures.paths.len(), depth + 1);
            for path in &details.exposures.paths {
                let quote = if path.instrument_id.as_str() == "LEAF" {
                    99.0
                } else {
                    1.0
                };
                assert_eq!(path.value.amount(), quote);
                assert_eq!(path.quantity, 1.0);
                if !menu.is_empty() {
                    let delta =
                        MetricId::composite(&MetricId::Delta, &[path.instrument_id.as_str()]);
                    assert_eq!(result.get_measures().get(&delta), Some(&0.0));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn flat_books_validate_and_price_one_time_per_leg() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let calls = Arc::new(AtomicUsize::new(0));
    let mut registry = STANDARD.pricers().clone();
    registry.replace(CountingEquity(Arc::clone(&calls)));
    let options = PricingOptions::default().with_registry(Arc::new(registry));
    // Each long/short pair is short one USD 123 share.
    for (width, expected) in [(2, -123.0), (8, -492.0), (32, -1_968.0), (64, -3_936.0)] {
        let mut spec = chain_spec(1)?;
        spec.legs = (0..width)
            .map(|i| {
                equity_leg(
                    &format!("SHARE-{i}"),
                    1.0,
                    123.0,
                    if i % 2 == 0 { 1.0 } else { -2.0 },
                )
            })
            .collect();
        let book = spec.initialize_fixed(as_of)?.instrument;
        calls.store(0, Ordering::Relaxed);
        super::spec::LEG_VISITS.with(|count| count.set(0));
        super::spec::DEFINITION_HASHES.with(|count| count.set(0));
        let result = book.price_with_metrics(
            &MarketContext::new(),
            as_of,
            &[MetricId::Delta],
            options.clone(),
        )?;
        assert_eq!(calls.load(Ordering::Relaxed), width);
        assert_eq!(super::spec::LEG_VISITS.with(|n| n.get()), width);
        assert_eq!(super::spec::DEFINITION_HASHES.with(|n| n.get()), 0);
        assert_eq!(result.value.amount(), expected);
        assert_eq!(result.get_measures().len(), width);
    }
    Ok(())
}

#[test]
fn identical_leaf_quotes_share_only_with_matching_inherited_settings() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let calls = Arc::new(AtomicUsize::new(0));
    let mut registry = STANDARD.pricers().clone();
    registry.replace(CountingEquity(Arc::clone(&calls)));
    let options = PricingOptions::default().with_registry(Arc::new(registry));
    let mut spec = chain_spec(2)?;
    spec.legs[0] = equity_leg("LEAF", 1.0, 99.0, -2.0);
    let mut book = spec.initialize_fixed(as_of)?.instrument;
    for (period, expected) in [(None, 2), (Some(Tenor::weekly()), 3)] {
        let InstrumentJson::Composite(inner) = book.spec.legs[1].instrument.as_mut() else {
            return Err(Error::Internal("missing inner holding".into()));
        };
        inner.metric_pricing_overrides.theta_period = period;
        calls.store(0, Ordering::Relaxed);
        let result = book.price_with_metrics(
            &MarketContext::new(),
            as_of,
            &[MetricId::Delta],
            options.clone(),
        )?;
        assert_eq!(calls.load(Ordering::Relaxed), expected);
        assert_eq!(result.value.amount(), -98.0);
        let delta = MetricId::composite(&MetricId::Delta, &["LEAF"]);
        assert_eq!(result.get_measures().get(&delta), Some(&0.0));
        let Some(crate::results::ValuationDetails::Composite(details)) = result.details else {
            return Err(Error::Internal("missing details".into()));
        };
        assert_eq!(details.leg_results[0].native_value.amount(), -198.0);
        assert_eq!(details.leg_results[1].native_value.amount(), 100.0);
        assert_eq!(details.exposures.paths[2].path, ["ROOT", "NODE-1", "LEAF"]);
    }
    Ok(())
}

#[test]
fn layered_shocks_apply_once_to_each_admitted_value() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let mut spec = chain_spec(2)?;
    spec.legs[1].score = -2.0;
    let InstrumentJson::Composite(inner) = spec.legs[1].instrument.as_mut() else {
        return Err(Error::Internal("missing inner holding".into()));
    };
    inner
        .scenario_pricing_overrides
        .scenario_price_shock_decimal = Some(-0.25);
    let InstrumentJson::Equity(leaf) = inner.spec.legs[1].instrument.as_mut() else {
        return Err(Error::Internal("missing equity".into()));
    };
    leaf.scenario_pricing_overrides.scenario_price_shock_decimal = Some(0.5);
    let mut book = spec.initialize_fixed(as_of)?.instrument;
    book.scenario_pricing_overrides.scenario_price_shock_decimal = Some(0.1);
    let market = MarketContext::new();
    let result = book.price_with_metrics(&market, as_of, &[], PricingOptions::default())?;
    // Offline marks after the leaf, child and parent shocks, in USD.
    let expected_inner = 112.125;
    let expected = -245.575;
    assert!((result.value.amount() - expected).abs() < 1e-10);
    assert!((book.value_raw(&market, as_of)? - expected).abs() < 1e-10);
    let Some(crate::results::ValuationDetails::Composite(details)) = result.details else {
        return Err(Error::Internal("missing details".into()));
    };
    assert_eq!(
        details.leg_results[1].valuation.value.amount(),
        expected_inner
    );
    assert_eq!(details.leg_results[1].reporting_value.amount(), -224.25);
    assert_eq!(details.exposures.paths[2].quantity, -2.0);
    Ok(())
}

#[test]
fn cross_currency_nested_translation_retains_provenance_and_layered_fx01() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let mut spec = chain_spec(2)?;
    let InstrumentJson::Composite(inner) = spec.legs[1].instrument.as_mut() else {
        return Err(Error::Internal("missing inner holding".into()));
    };
    inner.spec.reporting_currency = Currency::JPY;
    inner.spec.capital = Money::from((10_000_i64, Currency::JPY));
    inner
        .scenario_pricing_overrides
        .scenario_price_shock_decimal = Some(-0.25);
    for leg in &mut inner.spec.legs {
        let InstrumentJson::Equity(share) = leg.instrument.as_mut() else {
            return Err(Error::Internal("missing equity".into()));
        };
        share.currency = Currency::JPY;
    }
    spec.fx01_pair = Some(crate::instruments::FxPair {
        base: Currency::JPY,
        quote: Currency::USD,
    });
    let mut book = spec.initialize_fixed(as_of)?.instrument;
    book.scenario_pricing_overrides.scenario_price_shock_decimal = Some(0.1);
    let fx = Arc::new(SimpleFxProvider::new());
    fx.set_quotes(&[(Currency::JPY, Currency::USD, 0.01)])?;
    let market = MarketContext::new().insert_fx(FxMatrix::new(fx, None));
    let result =
        book.price_with_metrics(&market, as_of, &[MetricId::Fx01], PricingOptions::default())?;
    assert!((result.value.amount() - 1.925).abs() < 1e-10);
    assert!((result.get_measures()[&MetricId::Fx01] - 0.00825).abs() < 1e-10);
    let pair = book.spec.fx01_pair.expect("ordered pair");
    let deps = result
        .provenance
        .expect("pricing provenance")
        .market_dependencies;
    assert!(deps.fx_pairs.contains(&pair));
    let Some(crate::results::ValuationDetails::Composite(details)) = result.details else {
        return Err(Error::Internal("missing nested holdings".into()));
    };
    assert_eq!(
        details.leg_results[1].valuation.value,
        Money::from((75_i64, Currency::JPY))
    );
    assert!((details.leg_results[1].reporting_value.amount() - 0.75).abs() < 1e-10);
    Ok(())
}

#[test]
fn retained_fx_failure_uses_the_same_child_prices_and_withholds_delta() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let calls = Arc::new(AtomicUsize::new(0));
    let mut registry = STANDARD.pricers().clone();
    registry.replace(CountingEquity(Arc::clone(&calls)));
    let options = PricingOptions {
        retain_base_on_metric_failure: true,
        ..PricingOptions::default().with_registry(Arc::new(registry))
    };
    let book = chain_spec(2)?.initialize_fixed(as_of)?.instrument;
    let result = book.price_with_metrics(
        &MarketContext::new(),
        as_of,
        &[MetricId::Delta, MetricId::Fx01],
        options,
    )?;
    // Requesting FX01 directly requires a declared pair on the parent.
    assert_eq!(calls.load(Ordering::Relaxed), 3);
    assert_eq!(result.value.amount(), 101.0);
    let failure = result.metric_failure.as_ref().expect("missing FX01 pair");
    assert_eq!(failure.metric_id, Some(MetricId::Fx01));
    assert_eq!(failure.withheld_metrics, [MetricId::Delta]);
    assert!(result.get_measures().is_empty());
    let Some(crate::results::ValuationDetails::Composite(details)) = result.details else {
        return Err(Error::Internal("missing retained leg details".into()));
    };
    assert_eq!(details.leg_results.len(), 2);
    assert_eq!(details.exposures.paths.len(), 3);
    assert!(details.metric_bases.is_empty());
    assert!(
        details
            .exposures
            .paths
            .iter()
            .all(|path| path.measures.is_empty())
    );
    assert!(
        details
            .leg_results
            .iter()
            .all(|leg| leg.valuation.get_measures().is_empty())
    );
    Ok(())
}

#[test]
fn primitive_reductions_preserve_cancellation_and_reject_overflow() -> Result<()> {
    use crate::results::composite::PrimitiveAggregate;
    let rows = [1.0e16, 1.0, -1.0e16].map(|v| IndexMap::from([(MetricId::Dv01, v)]));
    let reduce = |quantities: [f64; 3], currency| {
        PrimitiveAggregate::from_paths(
            "SHARE".into(),
            "equity".into(),
            Currency::USD,
            quantities
                .into_iter()
                .zip(&rows)
                .map(|(qty, measures)| (qty, Money::from((1_i64, currency)), measures)),
        )
    };
    let total = reduce([1.0e16, 1.0, -1.0e16], Currency::USD)?;
    assert_eq!(total.net_quantity, 1.0);
    assert_eq!(total.net_measures[&MetricId::Dv01], 1.0);
    assert_eq!(total.gross_measures[&MetricId::Dv01], 2e16);
    assert!(reduce([f64::MAX, f64::MAX, 1.0], Currency::USD).is_err());
    assert!(reduce([1.0; 3], Currency::JPY).is_err());
    Ok(())
}

#[test]
fn direct_pricing_validates_each_leg_once_at_the_depth_limit() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let book = chain_spec(MAX_COMPOSITE_DEPTH)?
        .initialize_fixed(as_of)?
        .instrument;
    super::spec::LEG_VISITS.with(|n| n.set(0));
    super::spec::DEFINITION_HASHES.with(|n| n.set(0));
    // The leaf contributes 99 and each of the eight levels adds one.
    assert_eq!(book.value_raw(&MarketContext::new(), as_of)?, 107.0);
    assert_eq!(super::spec::LEG_VISITS.with(|n| n.get()), 16);
    assert_eq!(super::spec::DEFINITION_HASHES.with(|n| n.get()), 0);
    Ok(())
}

#[test]
fn definitions_are_compared_only_for_repeated_ids() -> Result<()> {
    let mut spec = chain_spec(2)?;
    spec.legs[0] = equity_leg("LEAF", 1.0, 99.0, -2.0);
    super::spec::DEFINITION_HASHES.with(|n| n.set(0));
    spec.validate()?;
    assert_eq!(super::spec::DEFINITION_HASHES.with(|n| n.get()), 2);
    spec.legs[0] = equity_leg("LEAF", 1.0, 98.0, -2.0);
    let error = spec
        .validate()
        .expect_err("different price with the same ID");
    assert!(error.to_string().contains("conflicting definitions"));
    Ok(())
}

#[test]
fn validation_rejects_the_first_extra_level_or_leg() -> Result<()> {
    let over_depth = chain_spec(MAX_COMPOSITE_DEPTH + 1)?;
    let error = over_depth.validate().expect_err("depth bound");
    assert!(error.to_string().contains("maximum nesting depth"));
    let mut spec = chain_spec(2)?;
    // There are four leg entries including the nested composite itself.
    for i in 4..MAX_COMPOSITE_LEGS {
        spec.legs
            .push(equity_leg(&format!("FILL-{i}"), 1.0, 1.0, 1.0));
    }
    spec.validate()?;
    spec.legs.push(equity_leg("EXTRA", 1.0, 1.0, 1.0));
    let error = spec.validate().expect_err("leg bound");
    assert!(error.to_string().contains("maximum total leg count"));
    Ok(())
}

#[test]
fn fixed_composite_values_and_decomposes() -> Result<()> {
    let composite = CompositeInstrument::example()?;
    let value = composite.value(&MarketContext::new(), date!(2025 - 01 - 02))?;
    assert_eq!(value.currency(), Currency::USD);
    assert!((value.amount() - 10.0).abs() < 1.0e-9);

    let primitives = composite.flatten_primitives()?;
    assert_eq!(primitives.len(), 2);
    assert_eq!(primitives[0].quantity, 1.0);
    assert_eq!(primitives[1].quantity, -1.0);
    Ok(())
}

#[test]
fn cross_currency_values_and_dependencies_use_reporting_fx() -> Result<()> {
    let mut spec = CompositeSpec::new(
        "USD-EUR",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            equity_leg("USD-LEG", 1.0, 100.0, 1.0),
            CompositeLegSpec::new(
                "EUR-LEG",
                InstrumentJson::Equity(
                    crate::instruments::equity::spot::Equity::new(
                        "EUR-LEG",
                        "EUR-LEG",
                        Currency::EUR,
                        1.0,
                        "EUR",
                    )
                    .with_quantity(1.0)
                    .with_quoted_spot(100.0),
                ),
                1.0,
            ),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    );
    spec.fx01_pair = Some(crate::instruments::FxPair {
        base: Currency::EUR,
        quote: Currency::USD,
    });
    let composite = spec.initialize_fixed(date!(2025 - 01 - 01))?.instrument;
    let provider = Arc::new(SimpleFxProvider::new());
    provider.set_quotes(&[(Currency::EUR, Currency::USD, 1.2)])?;
    let market = MarketContext::new().insert_fx(FxMatrix::new(provider, None));

    let dependencies = composite.market_dependencies_at(&market, date!(2025 - 01 - 02))?;
    assert!(
        dependencies
            .fx_pairs
            .iter()
            .any(|pair| { pair.base == Currency::EUR && pair.quote == Currency::USD })
    );
    let result = composite.price_with_metrics(
        &market,
        date!(2025 - 01 - 02),
        &[MetricId::Fx01, MetricId::Delta],
        PricingOptions::default(),
    )?;
    assert_eq!(result.value.amount(), 220.0);
    let fx01 = result
        .get_measures()
        .get(&MetricId::Fx01)
        .copied()
        .expect("whole-value FX01");
    assert!(
        (fx01 - 1.2).abs() < 1e-9,
        "reporting translation contributes to FX01"
    );
    let eur_delta = MetricId::composite(&MetricId::Delta, &["EUR-LEG"]);
    assert_eq!(result.get_measures().get(&eur_delta), Some(&0.0));
    let registry = composite.family().metrics();
    assert_eq!(
        registry
            .metric_basis_in_market(&eur_delta, &composite, &market)
            .map(|basis| basis.aggregation),
        Some(crate::metrics::MetricAggregation::FactorQuantity),
    );
    assert_eq!(
        registry
            .metric_basis(&MetricId::Fx01, &composite)
            .map(|basis| basis.aggregation),
        Some(crate::metrics::MetricAggregation::NativeMoney),
    );
    let Some(crate::results::ValuationDetails::Composite(details)) = result.details else {
        return Err(Error::Internal(
            "cross-currency composite details are missing".to_string(),
        ));
    };
    assert_eq!(
        details.metric_bases.get(&eur_delta).copied(),
        registry.metric_basis_in_market(&eur_delta, &composite, &market),
    );
    assert_eq!(
        details.metric_bases.get(&MetricId::Fx01).copied(),
        registry.metric_basis(&MetricId::Fx01, &composite),
    );
    assert_eq!(details.leg_results[1].native_value.amount(), 100.0);
    assert_eq!(
        details.leg_results[1].native_value.currency(),
        Currency::EUR
    );
    assert_eq!(details.leg_results[1].reporting_value.amount(), 120.0);
    Ok(())
}

#[test]
fn neutral_scores_split_butterfly_wings() -> Result<()> {
    let legs = vec![
        CompositeLegSpec::new(
            "A",
            InstrumentJson::Equity(
                crate::instruments::equity::spot::Equity::new("A", "A", Currency::USD, 1.0, "USD")
                    .with_quantity(1.0)
                    .with_quoted_spot(1.0),
            ),
            -1.0,
        ),
        CompositeLegSpec::new(
            "B",
            InstrumentJson::Equity(
                crate::instruments::equity::spot::Equity::new("B", "B", Currency::USD, 1.0, "USD")
                    .with_quantity(1.0)
                    .with_quoted_spot(1.0),
            ),
            1.0,
        ),
        CompositeLegSpec::new(
            "C",
            InstrumentJson::Equity(
                crate::instruments::equity::spot::Equity::new("C", "C", Currency::USD, 1.0, "USD")
                    .with_quantity(1.0)
                    .with_quoted_spot(1.0),
            ),
            -3.0,
        ),
    ];
    assert_eq!(normalized_scores(&legs, true)?, vec![-0.25, 1.0, -0.75]);
    Ok(())
}

#[test]
fn notional_weighting_normalizes_requested_gross() -> Result<()> {
    let spec = CompositeSpec::new(
        "NOTIONAL",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            equity_leg("A", 1.0, 100.0, 1.0),
            equity_leg("B", 2.0, 50.0, -3.0),
        ],
        WeightingMethod::NotionalWeighted {
            gross_notional: Money::from((300_i64, Currency::USD)),
        },
        RebalanceRule::Manual,
    );
    let resolved = spec.initialize(
        &MarketContext::new(),
        date!(2025 - 01 - 01),
        &[],
        PricingOptions::default(),
    )?;
    assert_eq!(resolved.instrument.state.resolved_legs[0].quantity, 0.75);
    assert_eq!(resolved.instrument.state.resolved_legs[1].quantity, -2.25);
    assert_eq!(
        resolved.instrument.state.weighting_inputs["leg.A.notional"],
        100.0
    );
    assert_eq!(
        resolved.instrument.state.weighting_inputs["leg.B.notional"],
        100.0
    );
    Ok(())
}

#[test]
fn delta_neutral_weighting_uses_unit_metrics_and_anchor_scale() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = MarketContext::new()
        .insert_price("A-SPOT", MarketScalar::unitless(100.0)?)
        .insert_price("B-SPOT", MarketScalar::unitless(100.0)?);
    let spec = CompositeSpec::new(
        "DELTA",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new(
                "A",
                InstrumentJson::Equity(
                    crate::instruments::equity::spot::Equity::new(
                        "A",
                        "A",
                        Currency::USD,
                        1.0,
                        "USD",
                    )
                    .with_quantity(2.0)
                    .with_spot_id("A-SPOT"),
                ),
                1.0,
            ),
            CompositeLegSpec::new(
                "B",
                InstrumentJson::Equity(
                    crate::instruments::equity::spot::Equity::new(
                        "B",
                        "B",
                        Currency::USD,
                        1.0,
                        "USD",
                    )
                    .with_quantity(4.0)
                    .with_spot_id("B-SPOT"),
                ),
                -1.0,
            ),
        ],
        WeightingMethod::delta_neutral("A", 1.0),
        RebalanceRule::Manual,
    );
    let resolved = spec.initialize(&market, as_of, &[], PricingOptions::default())?;
    assert_eq!(resolved.instrument.state.resolved_legs[0].quantity, 1.0);
    assert_eq!(resolved.instrument.state.resolved_legs[1].quantity, -0.5);
    assert_eq!(
        resolved.instrument.state.weighting_inputs["leg.A.metric.delta"],
        2.0
    );
    assert_eq!(
        resolved.instrument.state.weighting_inputs["leg.B.metric.delta"],
        4.0
    );
    Ok(())
}

#[test]
fn volatility_weighting_uses_one_unit_total_pnl() -> Result<()> {
    let legs = vec![
        CompositeLegSpec::new(
            "A",
            InstrumentJson::Equity(
                crate::instruments::equity::spot::Equity::new("A", "A", Currency::USD, 1.0, "USD")
                    .with_spot_id("A"),
            ),
            1.0,
        ),
        CompositeLegSpec::new(
            "B",
            InstrumentJson::Equity(
                crate::instruments::equity::spot::Equity::new("B", "B", Currency::USD, 1.0, "USD")
                    .with_spot_id("B"),
            ),
            -1.0,
        ),
    ];
    let spec = CompositeSpec::new(
        "VOL",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        legs,
        WeightingMethod::volatility_weighted("A", 1.0, 3, 3, 252.0),
        RebalanceRule::Manual,
    );
    let observations = [(100.0, 100.0), (102.0, 104.0), (99.0, 98.0), (103.0, 106.0)]
        .into_iter()
        .enumerate()
        .map(|(offset, (a, b))| {
            let date = date!(2025 - 01 - 01) + time::Duration::days(offset as i64);
            let market = MarketContext::new()
                .insert_price("A", MarketScalar::unitless(a).expect("valid scalar"))
                .insert_price("B", MarketScalar::unitless(b).expect("valid scalar"));
            Ok(CompositeMarketObservation::new(date, &market)?
                .with_confirmed_zero_cashflows_for(["A", "B"]))
        })
        .collect::<Result<Vec<_>>>()?;
    let market = observations
        .last()
        .ok_or_else(|| Error::Internal("test history is empty".to_string()))?
        .restore()?;
    let resolved = spec.initialize(
        &market,
        date!(2025 - 01 - 04),
        &observations,
        PricingOptions::default(),
    )?;
    assert!((resolved.instrument.state.resolved_legs[0].quantity - 1.0).abs() < 1.0e-12);
    assert!((resolved.instrument.state.resolved_legs[1].quantity + 0.5).abs() < 1.0e-12);
    // P&L observations [2, -3, 4] and [4, -6, 8] have unbiased variances
    // 13 and 52. Offline 100-digit decimal roots of 3276 and 13104.
    let inputs = &resolved.instrument.state.weighting_inputs;
    assert_eq!(
        inputs["leg.A.volatility"].to_bits(),
        57.23635208501674_f64.to_bits()
    );
    assert_eq!(
        inputs["leg.B.volatility"].to_bits(),
        114.47270417003348_f64.to_bits()
    );
    Ok(())
}

#[test]
fn user_defined_expressions_resolve_quantities() -> Result<()> {
    let expressions = IndexMap::from([
        ("A".to_string(), Expr::literal(2.0)),
        (
            "B".to_string(),
            Expr::unary_op(UnaryOp::Neg, Expr::literal(3.0)),
        ),
    ]);
    let spec = CompositeSpec::new(
        "EXPR",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            equity_leg("A", 1.0, 100.0, 1.0),
            equity_leg("B", 1.0, 100.0, -1.0),
        ],
        WeightingMethod::UserDefined {
            required_metrics: Vec::new(),
            quantity_expressions: expressions,
            annualization_factor: 252.0,
        },
        RebalanceRule::Manual,
    );
    let resolved = spec.initialize(
        &MarketContext::new(),
        date!(2025 - 01 - 01),
        &[],
        PricingOptions::default(),
    )?;
    assert_eq!(resolved.instrument.state.resolved_legs[0].quantity, 2.0);
    assert_eq!(resolved.instrument.state.resolved_legs[1].quantity, -3.0);
    Ok(())
}

#[test]
fn fixed_state_rejects_mismatched_identifier() -> Result<()> {
    let mut composite = CompositeInstrument::example()?;
    composite.state.resolved_legs[0].instrument_id = InstrumentId::new("WRONG");
    assert!(composite.validate_invariants().is_err());
    Ok(())
}

#[test]
fn rebalance_result_wire_carries_the_canonical_instrument_envelope() -> Result<()> {
    let composite = CompositeInstrument::example()?;
    let result = composite.spec.initialize_fixed(date!(2025 - 01 - 01))?;
    let json = serde_json::to_value(&result).map_err(|error| Error::Internal(error.to_string()))?;
    assert_eq!(json["instrument"]["schema"], "finstack_quant.instrument/1");
    assert_eq!(json["instrument"]["instrument"]["type"], "composite");
    // The envelope is accepted by the typed instrument loader as-is.
    let envelope = serde_json::to_string(&json["instrument"])
        .map_err(|error| Error::Internal(error.to_string()))?;
    crate::pricer::parse_typed_instrument_json::<CompositeInstrument>(&envelope)?;
    let back: CompositeRebalanceResult =
        serde_json::from_value(json.clone()).map_err(|error| Error::Internal(error.to_string()))?;
    assert_eq!(
        serde_json::to_value(&back).map_err(|error| Error::Internal(error.to_string()))?,
        json
    );

    let mut wrong = json;
    wrong["instrument"] =
        serde_json::to_value(crate::instruments::json_loader::InstrumentEnvelope::new(
            crate::instruments::equity::spot::Equity::example()?.into(),
        ))
        .map_err(|error| Error::Internal(error.to_string()))?;
    let error = serde_json::from_value::<CompositeRebalanceResult>(wrong)
        .expect_err("a non-composite envelope must be rejected");
    assert!(
        error
            .to_string()
            .contains("expected instrument type `composite`, got `equity`")
    );
    Ok(())
}

#[test]
fn execution_rejects_conflicting_primitive_definitions_between_states() -> Result<()> {
    let previous = CompositeInstrument::example()?;
    let mut changed_spec = previous.spec.clone();
    let InstrumentJson::Equity(equity) = changed_spec.legs[0].instrument.as_mut() else {
        return Err(Error::Internal("expected equity example leg".to_string()));
    };
    equity.quoted_spot = Some(101.0);
    let current = changed_spec
        .initialize_fixed(date!(2025 - 01 - 02))?
        .instrument;
    let error = current
        .execution_trades(Some(&previous))
        .expect_err("same primitive ID with changed economics must be rejected");
    assert!(error.to_string().contains("conflicting definitions"));
    Ok(())
}

#[test]
fn nested_pricing_applies_each_shock_once_and_revalidates_edits() -> Result<()> {
    let as_of = date!(2025 - 01 - 02);
    let mut outer = chain_spec(2)?.initialize_fixed(as_of)?.instrument;
    let InstrumentJson::Composite(child) = outer.spec.legs[1].instrument.as_mut() else {
        return Err(Error::Internal("expected nested composite".into()));
    };
    child
        .scenario_pricing_overrides
        .scenario_price_shock_decimal = Some(0.5);
    outer
        .scenario_pricing_overrides
        .scenario_price_shock_decimal = Some(-0.25);
    let market = MarketContext::new();
    // (1 + (1 + 99) * 1.5) * 0.75
    assert_eq!(outer.value(&market, as_of)?.amount(), 113.25);

    let InstrumentJson::Composite(child) = outer.spec.legs[1].instrument.as_mut() else {
        return Err(Error::Internal("expected nested composite".into()));
    };
    child.metric_pricing_overrides.bump_config.rate_bump_bp = Some(-1.0);
    assert!(outer.value(&market, as_of).is_err());
    Ok(())
}

#[test]
fn nested_composites_report_net_and_gross_repeated_primitives() -> Result<()> {
    let a = equity_leg("A", 1.0, 100.0, 1.0);
    let inner = CompositeSpec::new(
        "INNER",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![a.clone(), equity_leg("B", 1.0, 90.0, -1.0)],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(date!(2025 - 01 - 01))?
    .instrument;
    let mut outer = CompositeSpec::new(
        "OUTER",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new("INNER", InstrumentJson::Composite(Box::new(inner)), 2.0),
            CompositeLegSpec::new("A", (*a.instrument).clone(), -1.0),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(date!(2025 - 01 - 01))?
    .instrument;

    let report = outer.primitive_exposures(
        &MarketContext::new(),
        date!(2025 - 01 - 02),
        &[],
        PricingOptions::default(),
    )?;
    assert_eq!(report.paths.len(), 3);
    let a = report
        .aggregates
        .iter()
        .find(|aggregate| aggregate.instrument_id.as_str() == "A")
        .ok_or_else(|| Error::Internal("missing repeated primitive A".to_string()))?;
    assert_eq!(a.net_quantity, 1.0);
    assert_eq!(a.gross_quantity, 3.0);
    assert_eq!(a.net_value.amount(), 100.0);
    assert_eq!(a.gross_value.amount(), 300.0);
    outer.spec.legs[1] = equity_leg("A", 1.0, 101.0, -1.0);
    let error = outer
        .value_raw(&MarketContext::new(), date!(2025 - 01 - 01))
        .expect_err("changed economics for repeated A");
    assert!(error.to_string().contains("conflicting definitions"));
    Ok(())
}

#[test]
fn metric_pricing_never_changes_resolved_quantities() -> Result<()> {
    let composite = CompositeInstrument::example()?;
    let before = serde_json::to_value(&composite.state).map_err(|error| {
        Error::Internal(format!("failed to serialize composite state: {error}"))
    })?;
    let result = composite.price_with_metrics(
        &MarketContext::new(),
        date!(2025 - 01 - 02),
        &[],
        PricingOptions::default(),
    )?;
    let Some(crate::results::ValuationDetails::Composite(details)) = result.details else {
        return Err(Error::Internal(
            "composite valuation did not retain structured details".to_string(),
        ));
    };
    assert_eq!(details.resolved_legs.len(), 2);
    assert_eq!(details.leg_results.len(), 2);
    assert_eq!(details.leg_results[0].native_value.amount(), 100.0);
    assert_eq!(details.leg_results[0].reporting_value.amount(), 100.0);
    assert_eq!(details.leg_results[1].native_value.amount(), -90.0);
    assert_eq!(
        details.leg_results[1].valuation.instrument_id,
        "COMPOSITE-SHORT"
    );
    let after = serde_json::to_value(&composite.state).map_err(|error| {
        Error::Internal(format!("failed to serialize composite state: {error}"))
    })?;
    assert_eq!(before, after);
    Ok(())
}

#[test]
fn non_additive_metrics_are_rejected_at_composite_level() -> Result<()> {
    let composite = CompositeInstrument::example()?;
    let error = composite
        .primitive_exposures(
            &MarketContext::new(),
            date!(2025 - 01 - 02),
            &[MetricId::DurationMod],
            PricingOptions::default(),
        )
        .expect_err("modified duration is non-additive");
    assert!(error.to_string().contains("non-additive"));
    Ok(())
}

#[test]
fn inapplicable_menu_does_not_exempt_invalid_nested_holdings() -> Result<()> {
    let mut composite = chain_spec(2)?
        .initialize_fixed(date!(2025 - 01 - 01))?
        .instrument;
    let InstrumentJson::Composite(inner) = composite.spec.legs[1].instrument.as_mut() else {
        return Err(Error::Internal("expected nested composite".into()));
    };
    inner.state.resolved_legs[0].quantity = 0.0;
    let registry = composite.family().metrics();
    let menu = composite.applicable_metrics(&[MetricId::DurationMod], registry);
    assert!(menu.is_empty());
    let err = composite
        .price_with_metrics(
            &MarketContext::new(),
            date!(2025 - 01 - 01),
            &menu,
            PricingOptions::default(),
        )
        .expect_err("invalid quantities must fail before pricing");
    assert!(err.to_string().contains("SIDE-1"), "{err}");
    Ok(())
}

#[test]
fn composite_envelope_round_trips_through_strict_loader() -> Result<()> {
    let composite = CompositeInstrument::example()?;
    let envelope = InstrumentEnvelope::new(InstrumentJson::Composite(Box::new(composite)));
    let json = serde_json::to_vec(&envelope).map_err(|error| {
        Error::Internal(format!("failed to serialize composite envelope: {error}"))
    })?;
    let (loaded, report) = InstrumentEnvelope::from_slice_strict(
        &json,
        &finstack_quant_core::contract::LoadLimits::default(),
    )
    .map_err(|error| Error::Validation(error.to_string()))?;
    assert!(!report.has_errors());
    assert_eq!(loaded.id(), "COMPOSITE-EXAMPLE");
    assert_eq!(loaded.key(), crate::pricer::InstrumentType::Composite);
    Ok(())
}

fn deposit_pair_composite(
    own_theta: &str,
) -> Result<(
    CompositeInstrument,
    crate::instruments::rates::deposit::Deposit,
    MarketContext,
)> {
    let as_of = date!(2024 - 01 - 02);
    let curve =
        finstack_quant_core::market_data::term_structures::DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (1.0, 0.960_789_439_152_323_2)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?;
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let mut own = crate::instruments::rates::deposit::Deposit::example()?;
    own.id = InstrumentId::new("DEP-OWN");
    own.metric_pricing_overrides.theta_period = Some(Tenor::parse(own_theta)?);
    let mut inherit = crate::instruments::rates::deposit::Deposit::example()?;
    inherit.id = InstrumentId::new("DEP-INHERIT");
    let spec = CompositeSpec::new(
        "DEP-PAIR",
        Currency::USD,
        Money::from((100_000_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new("DEP-OWN", InstrumentJson::Deposit(own), 1.0),
            CompositeLegSpec::new("DEP-INHERIT", InstrumentJson::Deposit(inherit.clone()), 1.0),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    );
    Ok((spec.initialize_fixed(as_of)?.instrument, inherit, market))
}

fn theta_of(instrument: &dyn Instrument, market: &MarketContext) -> Result<f64> {
    let result = instrument.price_with_metrics(
        market,
        date!(2024 - 01 - 02),
        &[MetricId::Theta],
        PricingOptions::default(),
    )?;
    result
        .get_measures()
        .get(&MetricId::Theta)
        .copied()
        .ok_or_else(|| Error::Internal("theta missing".to_string()))
}

#[test]
fn period_measures_convert_signed_holdings_but_never_scale_the_horizon() -> Result<()> {
    let day = date!(2024 - 01 - 02);
    let (pair, _, market) = deposit_pair_composite("1W")?;
    let rates = Arc::new(SimpleFxProvider::new());
    rates.set_quotes(&[(Currency::USD, Currency::EUR, 0.8)])?;
    let market = market.insert_fx(FxMatrix::new(rates, None));
    let mut spec = pair.spec;
    spec.reporting_currency = Currency::EUR;
    spec.capital = Money::from((100_000_i64, Currency::EUR));
    spec.legs[0].score = 3.0;
    spec.legs[1].score = -0.5;
    let mut book = spec.initialize_fixed(day)?.instrument;
    book.metric_pricing_overrides.theta_period = Some(Tenor::weekly());
    let menu = [
        MetricId::Theta,
        MetricId::ThetaCarry,
        MetricId::ThetaRollDown,
        MetricId::ThetaPeriodDays,
        MetricId::CarryTotal,
        MetricId::CouponIncome,
        MetricId::FundingCost,
    ];
    assert_eq!(
        book.applicable_metrics(&menu, book.family().metrics()),
        menu
    );
    let combined = book.price_with_metrics(&market, day, &menu, PricingOptions::default())?;
    // Offline flat-4% ACT/365F marks on the USD 100,000 Jan 3 advance and
    // USD 102,250 Jul 1 repayment. Net 2.5 deposits, USD/EUR 0.8.
    // Amounts in EUR, apart from the seven-day horizon. Carry is explicitly
    // unpartitioned (Record 13 §7) so pull_to_par and roll_down stay absent.
    for (id, expected) in menu.iter().zip([
        131.938_022_594_637,
        -200_000.0,
        200_131.938_022_594_64,
        7.0,
        131.938_022_594_637,
        0.0,
        0.0,
    ]) {
        let single = book.price_with_metrics(
            &market,
            day,
            std::slice::from_ref(id),
            PricingOptions::default(),
        )?;
        for result in [&combined, &single] {
            assert!(
                (result.get_measures()[id] - expected).abs() < 1e-8,
                "{id}: {:?}",
                result.get_measures()
            );
            if matches!(
                id.as_str(),
                "theta" | "theta_carry" | "theta_roll_down" | "theta_period_days"
            ) {
                assert_eq!(result.get_measures()[&MetricId::ThetaPeriodDays], 7.0);
            }
        }
    }
    let Some(crate::results::ValuationDetails::Composite(details)) = combined.details else {
        return Err(Error::Internal("missing composite details".into()));
    };
    assert!(
        details
            .exposures
            .paths
            .iter()
            .all(|p| !p.measures.contains_key(&MetricId::ThetaPeriodDays))
    );
    assert_eq!(
        details.metric_bases[&MetricId::CarryTotal].aggregation,
        crate::metrics::MetricAggregation::ThetaPeriodMoney
    );
    book.metric_pricing_overrides.theta_period = Some(Tenor::daily());
    for id in [
        MetricId::ThetaPeriodDays,
        MetricId::CarryTotal,
        MetricId::ThetaRollDown,
    ] {
        let error = book
            .price_with_metrics(&market, day, &[id], PricingOptions::default())
            .expect_err("different realized horizons");
        assert!(
            error.to_string().contains("incompatible aggregation bases"),
            "{error}"
        );
    }
    Ok(())
}

#[test]
fn linear_breakeven_uses_net_carry_and_net_rate_exposure() -> Result<()> {
    use crate::instruments::{BreakevenConfig, BreakevenMode, BreakevenTarget};
    let day = date!(2024 - 01 - 02);
    let (pair, _, market) = deposit_pair_composite("1D")?;
    let mut spec = pair.spec;
    spec.legs[0].score = 2.0;
    spec.legs[1].score = -1.0;
    let mut book = spec.initialize_fixed(day)?.instrument;
    book.metric_pricing_overrides.breakeven_config = Some(BreakevenConfig {
        target: BreakevenTarget::Ytm,
        mode: BreakevenMode::Linear,
    });
    let totals = book.price_with_metrics(
        &market,
        day,
        &[MetricId::CarryTotal, MetricId::Dv01],
        PricingOptions::default(),
    )?;
    // One net deposit. Flat-4% ACT/365F one-day carry and centered OIS
    // DV01 prepared independently from the two dated USD amounts above.
    assert!((totals.get_measures()[&MetricId::CarryTotal] - 0.027_700_081_907).abs() < 1e-9);
    assert!((totals.get_measures()[&MetricId::Dv01] - (-4.943_500_042_122)).abs() < 1e-9);
    let expected = 0.005_603_334_008_517;
    for menu in [
        &[MetricId::Breakeven][..],
        &[MetricId::Breakeven, MetricId::Dv01, MetricId::CarryTotal][..],
    ] {
        let result = book.price_with_metrics(&market, day, menu, PricingOptions::default())?;
        assert!((result.get_measures()[&MetricId::Breakeven] - expected).abs() < 1e-10);
        assert_eq!(
            result.get_measures().contains_key(&MetricId::Dv01),
            menu.contains(&MetricId::Dv01)
        );
    }
    book.state.resolved_legs[0].quantity = 1.0;
    let error = book
        .price_with_metrics(
            &market,
            day,
            &[MetricId::Breakeven],
            PricingOptions::default(),
        )
        .expect_err("fully hedged denominator");
    assert!(error.to_string().contains("undefined"), "{error}");
    Ok(())
}

#[test]
fn joint_history_reprices_the_hedge_before_measuring_tail_losses() -> Result<()> {
    use crate::metrics::risk::{MarketHistory, MarketScenario, RiskFactorShift, RiskFactorType};
    let day = date!(2025 - 01 - 08);
    let legs = [("A", 2.0), ("B", -1.0)]
        .into_iter()
        .map(|(id, weight)| {
            CompositeLegSpec::new(
                id,
                InstrumentJson::Equity(
                    crate::instruments::equity::spot::Equity::new(
                        id,
                        id,
                        Currency::USD,
                        1.0,
                        "USD",
                    )
                    .with_spot_id(id),
                ),
                weight,
            )
        })
        .collect();
    let book = CompositeSpec::new(
        "PAIR",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        legs,
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(day)?
    .instrument;
    let market = MarketContext::new()
        .insert_price("A", MarketScalar::unitless(100.0)?)
        .insert_price("B", MarketScalar::unitless(100.0)?);
    let scenarios = [(-0.10, -0.19), (0.10, 0.18), (-0.05, -0.07)]
        .into_iter()
        .enumerate()
        .map(|(i, (a, b))| {
            MarketScenario::new(
                day - time::Duration::days(i as i64 + 1),
                [("A", a), ("B", b)]
                    .into_iter()
                    .map(|(ticker, shift)| RiskFactorShift {
                        factor: RiskFactorType::EquitySpot {
                            ticker: ticker.into(),
                        },
                        shift,
                    })
                    .collect(),
            )
        })
        .collect();
    let history = Arc::new(MarketHistory::new(day, scenarios));
    let var_config = crate::metrics::risk::VarConfig::new(
        0.95,
        crate::metrics::risk::VarMethod::FullRevaluation,
    );
    let mut book = book;
    book.metric_pricing_overrides.var_config = Some(var_config.clone());
    let reference =
        crate::pricer::calculate_var(&[&book], &market, &history, day, &var_config, None, None)?;
    // P&L is 2 × change in A minus change in B for each observation.
    for (actual, expected) in reference.pnl_distribution.iter().zip([-3.0, -1.0, 2.0]) {
        assert!((actual - expected).abs() < 1e-10);
    }
    let options = PricingOptions::default().with_market_history(history);
    for menu in [
        &[MetricId::HVar][..],
        &[MetricId::ExpectedShortfall][..],
        &[MetricId::ExpectedShortfall, MetricId::HVar, MetricId::Delta][..],
    ] {
        let result = book.price_with_metrics(&market, day, menu, options.clone())?;
        for (id, expected) in [
            (MetricId::HVar, reference.var),
            (MetricId::ExpectedShortfall, reference.expected_shortfall),
        ] {
            if menu.contains(&id) {
                let expected = expected.expect("nonempty VaR/ES");
                assert!((result.get_measures()[&id] - expected).abs() < 1e-10);
            }
        }
        let Some(crate::results::ValuationDetails::Composite(details)) = result.details else {
            return Err(Error::Internal("missing composite details".into()));
        };
        assert!(
            details
                .exposures
                .paths
                .iter()
                .all(|p| !p.measures.contains_key(&MetricId::HVar)
                    && !p.measures.contains_key(&MetricId::ExpectedShortfall))
        );
    }
    let retained = book.price_with_metrics(
        &market,
        day,
        &[MetricId::Delta, MetricId::HVar],
        PricingOptions {
            retain_base_on_metric_failure: true,
            ..Default::default()
        },
    )?;
    assert!(retained.get_measures().is_empty());
    assert_eq!(retained.value.amount(), 100.0);
    assert_eq!(
        retained.metric_failure.expect("missing history").metric_id,
        Some(MetricId::HVar)
    );
    Ok(())
}

#[test]
fn composite_metric_overrides_are_leg_defaults_and_leg_settings_win() -> Result<()> {
    let (mut composite, inherit, market) = deposit_pair_composite("1D")?;
    composite.metric_pricing_overrides.theta_period = Some(Tenor::monthly());

    let error = composite
        .price_with_metrics(
            &market,
            date!(2024 - 01 - 02),
            &[MetricId::Theta],
            PricingOptions::default(),
        )
        .expect_err("effective 1D and 1M theta horizons differ");
    assert!(error.to_string().contains("incompatible aggregation bases"));
    composite.metric_pricing_overrides.theta_period = Some(Tenor::daily());
    let result = composite.price_with_metrics(
        &market,
        date!(2024 - 01 - 02),
        &[MetricId::Theta],
        PricingOptions::default(),
    )?;
    let Some(crate::results::ValuationDetails::Composite(details)) = &result.details else {
        return Err(Error::Internal("composite details missing".to_string()));
    };
    let leg_theta = |index: usize| -> Result<f64> {
        details.leg_results[index]
            .valuation
            .get_measures()
            .get(&MetricId::Theta)
            .copied()
            .ok_or_else(|| Error::Internal("leg theta missing".to_string()))
    };

    // Reference: each leg priced standalone with the overrides it should see.
    // Same code path and inputs, so the values must agree exactly.
    let own = match composite.spec.legs[0].instrument.as_ref() {
        InstrumentJson::Deposit(deposit) => deposit.clone(),
        _ => return Err(Error::Internal("expected deposit leg".to_string())),
    };
    let own_expected = theta_of(&own, &market)?;
    let inherit_expected = theta_of(&inherit, &market)?;
    assert_eq!(
        leg_theta(0)?,
        own_expected,
        "leg's own 1D theta period wins"
    );
    assert_eq!(
        leg_theta(1)?,
        inherit_expected,
        "leg inherits the 1D default"
    );

    let total = result
        .get_measures()
        .get(&MetricId::Theta)
        .copied()
        .ok_or_else(|| Error::Internal("composite theta missing".to_string()))?;
    assert_eq!(
        result.get_measures().get(&MetricId::ThetaPeriodDays),
        details.leg_results[0]
            .valuation
            .get_measures()
            .get(&MetricId::ThetaPeriodDays),
    );
    assert!(
        result
            .get_measures()
            .contains_key(&MetricId::ThetaPeriodDays)
    );
    // Two deposits under the same one-day horizon. The independent
    // flat-4% reference is in USD, allowing for discount roundoff.
    assert!((total - 0.055_400_163_814_25).abs() <= 1e-9, "{total}");
    Ok(())
}

#[test]
fn composite_rejects_instrument_pricing_overrides() -> Result<()> {
    let mut composite = CompositeInstrument::example()?;
    composite
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(99.0);
    let error = composite
        .validate_invariants()
        .expect_err("composite instrument overrides must be empty");
    assert!(
        error
            .to_string()
            .contains("instrument.spec.instrument_pricing_overrides"),
        "{error}"
    );
    Ok(())
}

#[test]
fn composite_overrides_live_at_payload_root_and_survive_rebalance() -> Result<()> {
    let mut composite = CompositeInstrument::example()?;
    composite.metric_pricing_overrides.theta_period = Some(Tenor::weekly());
    composite
        .scenario_pricing_overrides
        .scenario_price_shock_decimal = Some(-0.1);
    let value =
        serde_json::to_value(&composite).map_err(|error| Error::Internal(error.to_string()))?;
    assert_eq!(
        value["metric_pricing_overrides"]["theta_period"],
        serde_json::json!({"count": 1, "unit": "weeks"})
    );
    assert!(value["spec"].get("metric_pricing_overrides").is_none());

    let rebalanced = composite.rebalance(
        &MarketContext::new(),
        date!(2025 - 01 - 03),
        &[],
        PricingOptions::default(),
    )?;
    assert_eq!(
        rebalanced.instrument.metric_pricing_overrides,
        composite.metric_pricing_overrides
    );
    assert_eq!(
        rebalanced.instrument.scenario_pricing_overrides,
        composite.scenario_pricing_overrides
    );
    Ok(())
}

#[test]
fn composite_spec_rejects_retired_override_keys() -> Result<()> {
    // The three override containers moved from `spec.spec.*` to the payload root.
    for (key, retired) in [
        // schema-rejection-test
        ("instrument_pricing_overrides", serde_json::json!({})),
        // schema-rejection-test
        (
            "metric_pricing_overrides",
            serde_json::json!({"theta_period": {"count": 1, "unit": "weeks"}}),
        ),
        // schema-rejection-test
        ("scenario_pricing_overrides", serde_json::json!({})),
    ] {
        let mut value = serde_json::to_value(CompositeInstrument::example()?)
            .map_err(|error| Error::Internal(error.to_string()))?;
        value["spec"][key] = retired;
        let error = serde_json::from_value::<CompositeInstrument>(value)
            .expect_err("retired spec.spec override key must be rejected");
        assert!(
            error
                .to_string()
                .contains(&format!("unknown field `{key}`")),
            "spec.{key}: {error}"
        );
    }
    Ok(())
}

fn price_history(prices: &[f64]) -> Vec<CompositeMarketObservation> {
    prices
        .iter()
        .enumerate()
        .map(|(offset, price)| {
            let date = date!(2025 - 01 - 01) + time::Duration::days(offset as i64);
            let market = MarketContext::new()
                .insert_price("A", MarketScalar::unitless(*price).expect("valid scalar"))
                .insert_price("B", MarketScalar::unitless(*price).expect("valid scalar"));
            CompositeMarketObservation::new(date, &market)
                .expect("coherent market snapshot")
                .with_confirmed_zero_cashflows_for(["A", "B"])
        })
        .collect()
}

#[test]
fn user_defined_volatility_column_uses_annualization_factor() -> Result<()> {
    // Unit P&L increments of 100, 102, 99, 103 are 2, -3, 4: mean 1, sum of
    // squared deviations 26, sample variance 13. With 52 periods per year the
    // annualized volatility is sqrt(13 * 52) = 26 exactly (hand-computed).
    let legs = vec![
        CompositeLegSpec::new(
            "A",
            InstrumentJson::Equity(
                crate::instruments::equity::spot::Equity::new("A", "A", Currency::USD, 1.0, "USD")
                    .with_spot_id("A"),
            ),
            1.0,
        ),
        CompositeLegSpec::new(
            "B",
            InstrumentJson::Equity(
                crate::instruments::equity::spot::Equity::new("B", "B", Currency::USD, 1.0, "USD")
                    .with_spot_id("B"),
            ),
            -1.0,
        ),
    ];
    let expressions = IndexMap::from([
        ("A".to_string(), Expr::column("leg.A.volatility")),
        ("B".to_string(), Expr::literal(-1.0)),
    ]);
    let spec = CompositeSpec::new(
        "EXPR-VOL",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        legs,
        WeightingMethod::UserDefined {
            required_metrics: Vec::new(),
            quantity_expressions: expressions,
            annualization_factor: 52.0,
        },
        RebalanceRule::Manual,
    );
    let history = price_history(&[100.0, 102.0, 99.0, 103.0]);
    let market = history
        .last()
        .ok_or_else(|| Error::Internal("test history is empty".to_string()))?
        .restore()?;
    let resolved = spec.initialize(
        &market,
        date!(2025 - 01 - 04),
        &history,
        PricingOptions::default(),
    )?;
    assert_eq!(
        resolved.instrument.state.resolved_legs[0]
            .quantity
            .to_bits(),
        26.0_f64.to_bits()
    );
    assert_eq!(
        resolved.instrument.state.weighting_inputs["leg.A.volatility"].to_bits(),
        26.0_f64.to_bits()
    );
    Ok(())
}

#[test]
fn user_defined_rejects_non_positive_annualization_factor() {
    let spec = CompositeSpec::new(
        "EXPR-BAD",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            equity_leg("A", 1.0, 100.0, 1.0),
            equity_leg("B", 1.0, 100.0, -1.0),
        ],
        WeightingMethod::UserDefined {
            required_metrics: Vec::new(),
            quantity_expressions: IndexMap::from([
                ("A".to_string(), Expr::literal(1.0)),
                ("B".to_string(), Expr::literal(-1.0)),
            ]),
            annualization_factor: 0.0,
        },
        RebalanceRule::Manual,
    );
    assert!(spec.validate().is_err());
}

#[test]
fn notional_weighting_records_signed_notional() -> Result<()> {
    // Leg A is short two shares at 100: signed notional -200. The recorded
    // input keeps the sign; only the quantity formula uses |notional|.
    let spec = CompositeSpec::new(
        "SIGNED-NOTIONAL",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            equity_leg("A", -2.0, 100.0, 1.0),
            equity_leg("B", 1.0, 50.0, -1.0),
        ],
        WeightingMethod::NotionalWeighted {
            gross_notional: Money::from((1_000_i64, Currency::USD)),
        },
        RebalanceRule::Manual,
    );
    let resolved = spec.initialize(
        &MarketContext::new(),
        date!(2025 - 01 - 01),
        &[],
        PricingOptions::default(),
    )?;
    let state = &resolved.instrument.state;
    assert_eq!(state.weighting_inputs["leg.A.notional"], -200.0);
    assert_eq!(state.weighting_inputs["leg.B.notional"], 50.0);
    // q_A = +1 * 1000 * 0.5 / 200, q_B = -1 * 1000 * 0.5 / 50.
    assert_eq!(state.resolved_legs[0].quantity, 2.5);
    assert_eq!(state.resolved_legs[1].quantity, -10.0);
    Ok(())
}

#[test]
fn calendar_rebalance_accepts_any_tenor_cadence() -> Result<()> {
    let rule = RebalanceRule::Calendar {
        start: date!(2025 - 01 - 01),
        end: Some(date!(2026 - 01 - 01)),
        frequency: Tenor::parse("6M")?,
        calendar_id: "weekends_only".to_string(),
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
    };
    rule.validate()?;
    let dates = rule.dates_through(date!(2026 - 01 - 01))?;
    assert_eq!(
        dates,
        vec![
            date!(2025 - 01 - 01),
            date!(2025 - 07 - 01),
            date!(2026 - 01 - 01)
        ]
    );
    Ok(())
}

fn monthly_calendar_rule(end: Option<finstack_quant_core::dates::Date>) -> Result<RebalanceRule> {
    Ok(RebalanceRule::Calendar {
        start: date!(2024 - 01 - 02),
        end,
        frequency: Tenor::parse("1M")?,
        calendar_id: "weekends_only".to_string(),
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
    })
}

#[test]
fn open_ended_calendar_rebalance_validates_and_runs_through_any_horizon() -> Result<()> {
    let rule = monthly_calendar_rule(None)?;
    rule.validate()?;
    // Horizon off the cadence: the horizon itself is not a rebalance date.
    let dates = rule.dates_through(date!(2024 - 04 - 15))?;
    assert_eq!(
        dates,
        vec![
            date!(2024 - 01 - 02),
            date!(2024 - 02 - 02),
            date!(2024 - 03 - 04), // 2024-03-02 is a Saturday
            date!(2024 - 04 - 02),
        ]
    );
    assert_eq!(
        rule.dates_through(date!(2024 - 01 - 02))?,
        vec![date!(2024 - 01 - 02)]
    );
    assert!(rule.dates_through(date!(2024 - 01 - 01))?.is_empty());
    Ok(())
}

#[test]
fn calendar_rebalance_accepts_end_equal_to_start_and_partial_final_period() -> Result<()> {
    let single = monthly_calendar_rule(Some(date!(2024 - 01 - 02)))?;
    single.validate()?;
    assert_eq!(
        single.dates_through(date!(2025 - 01 - 01))?,
        vec![date!(2024 - 01 - 02)]
    );

    let partial = monthly_calendar_rule(Some(date!(2024 - 12 - 15)))?;
    partial.validate()?;
    let dates = partial.dates_through(date!(2025 - 06 - 01))?;
    assert_eq!(dates.len(), 12);
    assert_eq!(dates.last(), Some(&date!(2024 - 12 - 02)));

    let backwards = monthly_calendar_rule(Some(date!(2023 - 12 - 01)))?;
    assert!(backwards.validate().is_err());
    let unknown = RebalanceRule::Calendar {
        start: date!(2024 - 01 - 02),
        end: None,
        frequency: Tenor::parse("1M")?,
        calendar_id: "no_such_calendar".to_string(),
        business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
    };
    assert!(unknown.validate().is_err());
    Ok(())
}

#[test]
fn retired_composite_wire_keys_are_rejected() -> Result<()> {
    let composite = CompositeInstrument::example()?;
    let mut leg = serde_json::to_value(&composite.spec.legs[0])
        .map_err(|error| Error::Internal(error.to_string()))?;
    let object = leg
        .as_object_mut()
        .ok_or_else(|| Error::Internal("leg is not an object".to_string()))?;
    let score = object
        .remove("score")
        .ok_or_else(|| Error::Internal("leg has no score".to_string()))?;
    // schema-rejection-test: the retired `weight` spelling of `score`.
    object.insert("weight".to_string(), score);
    assert!(serde_json::from_value::<CompositeLegSpec>(leg).is_err());

    let calendar = serde_json::json!({
        "kind": "calendar",
        "start": "2025-01-01",
        // schema-rejection-test: the retired `RebalanceFrequency` string cadence.
        "frequency": "monthly",
        "calendar_id": "weekends_only",
        "business_day_convention": "following"
    });
    assert!(serde_json::from_value::<RebalanceRule>(calendar).is_err());

    let user_defined = serde_json::json!({
        "kind": "user_defined",
        "required_metrics": [],
        "quantity_expressions": {}
    });
    assert!(serde_json::from_value::<WeightingMethod>(user_defined).is_err());

    let result = composite.price_with_metrics(
        &MarketContext::new(),
        date!(2025 - 01 - 02),
        &[],
        PricingOptions::default(),
    )?;
    let Some(crate::results::ValuationDetails::Composite(details)) = result.details else {
        return Err(Error::Internal("composite details are missing".to_string()));
    };
    let mut details =
        serde_json::to_value(&details).map_err(|error| Error::Internal(error.to_string()))?;
    let object = details
        .as_object_mut()
        .ok_or_else(|| Error::Internal("details is not an object".to_string()))?;
    let exposures = object
        .remove("exposures")
        .ok_or_else(|| Error::Internal("details has no exposures".to_string()))?;
    // schema-rejection-test: the retired `exposure_report` spelling of `exposures`.
    object.insert("exposure_report".to_string(), exposures);
    assert!(serde_json::from_value::<CompositeValuationDetails>(details).is_err());
    Ok(())
}
