//! Compare collateral hazard sensitivities against full lender repricing.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, StubKind};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Rate;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::Bond;
use finstack_quant_valuations_structured_credit::asset_backed_facility::AssetBackedFacility;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AssetPool, DealType, InstrumentCollateral,
};
use time::macros::date;

const CURVES: [&str; 2] = ["A-HZ", "B-HZ"];
const INTENSITIES: [[f64; 2]; 2] = [[0.10, 0.15], [0.12, 0.17]];
const MENU: [MetricId; 4] = [
    MetricId::Hazard01,
    MetricId::BucketedHazard01,
    MetricId::Cs01,
    MetricId::BucketedCs01,
];

fn facility() -> AssetBackedFacility {
    let mut facility = AssetBackedFacility::example().expect("facility");
    let bond = |id: &str, face: i64, curve_id: &str| {
        let mut bond = Bond::fixed(
            id,
            Money::from((face, Currency::USD)),
            Rate::from_percent(7.0).expect("coupon"),
            facility.closing_date,
            date!(2029 - 01 - 15),
            StubKind::None,
            "USD-OIS",
        )
        .expect("bond");
        bond.credit_curve_id = Some(curve_id.into());
        bond
    };
    let instruments = InstrumentCollateral {
        bonds: vec![
            bond("A1", 25_000_000, CURVES[0]),
            bond("A2", 25_000_000, CURVES[0]),
            bond("B", 50_000_000, CURVES[1]),
        ],
        ..Default::default()
    };
    facility.collateral =
        AssetPool::new("POOL", DealType::Clo, Currency::USD).with_instruments(instruments);
    facility
}

fn market(as_of: Date, intensities: [[f64; 2]; 2]) -> MarketContext {
    let discount =
        DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("discount");
    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert discount");
    for (id, [first, last]) in CURVES.into_iter().zip(intensities) {
        let hazard = HazardCurve::builder(id)
            .base_date(as_of)
            .recovery_rate(0.4)
            .day_count(DayCount::Act365F)
            .knots([(1.0, first), (5.0, last)])
            .build()
            .expect("hazard");
        market.insert_mut(hazard).expect("insert hazard");
    }
    market
}

#[test]
fn shared_and_distinct_collateral_curves_reprice_lender_flows_independently() {
    let facility = facility();
    let as_of = facility.closing_date;
    let deps = facility.market_dependencies().expect("dependencies").curves;
    assert_eq!(deps.credit_curves.len(), 2);
    let deal = facility.synthesized_deal().expect("deal");
    assert_eq!(
        deal.market_dependencies()
            .expect("deal dependencies")
            .curves
            .credit_curves,
        deps.credit_curves
    );

    assert_eq!(
        facility.applicable_metrics(&MENU, facility.family().metrics()),
        MENU
    );
    let result = facility
        .price_with_metrics(
            &market(as_of, INTENSITIES),
            as_of,
            &MENU,
            PricingOptions::default(),
        )
        .expect("direct hazard and lender z-spread risk");
    let assert_measure = |key: &str, expected: f64| {
        let actual = result.measures[key];
        assert!(
            (actual - expected).abs() < 1e-6,
            "{key}: {actual} != {expected}"
        );
    };
    let mut parallel_total = 0.0;
    let mut bucket_total = 0.0;
    for (i, id) in CURVES.iter().enumerate() {
        let pv = |first: f64, last: f64| {
            let mut rates = INTENSITIES;
            rates[i][0] += first;
            rates[i][1] += last;
            facility
                .value(&market(as_of, rates), as_of)
                .expect("full reprice")
                .amount()
        };
        let parallel = (pv(1e-4, 1e-4) - pv(-1e-4, -1e-4)) / 2.0;
        let first = (pv(1e-4, 0.0) - pv(-1e-4, 0.0)) / 2.0;
        let last = (pv(0.0, 1e-4) - pv(0.0, -1e-4)) / 2.0;
        assert!(parallel.abs() > 1e-4);
        assert_measure(&format!("hazard01::{id}"), parallel);
        assert_measure(&format!("bucketed_hazard01::{id}::1y"), first);
        assert_measure(&format!("bucketed_hazard01::{id}::5y"), last);
        parallel_total += parallel;
        bucket_total += first + last;
    }
    assert_measure("hazard01", parallel_total);
    assert_measure("bucketed_hazard01", bucket_total);
    assert_measure(&format!("cs01::{}", facility.id), result.measures["cs01"]);
    assert!(result.measures["cs01"] < 0.0);
    assert!(result.measures.keys().any(|key| {
        key.as_str()
            .starts_with(&format!("bucketed_cs01::{}::", facility.id))
    }));
}

#[test]
fn assumed_default_rates_do_not_gain_hazard_exposure_from_unrelated_market_curves() {
    let facility = AssetBackedFacility::example().expect("facility");
    let as_of = facility.closing_date;
    let market = market(as_of, INTENSITIES);
    assert_eq!(
        facility.applicable_metrics(&MENU, facility.family().metrics()),
        [MetricId::Cs01, MetricId::BucketedCs01]
    );
    for id in [MetricId::Hazard01, MetricId::BucketedHazard01] {
        let err = facility
            .price_with_metrics(&market, as_of, &[id], PricingOptions::default())
            .expect_err("assumed defaults have no market hazard exposure");
        assert!(
            err.to_string().contains("no credit curve dependencies"),
            "{err}"
        );
    }
}
