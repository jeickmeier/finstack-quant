//! Tests for the surrounding crate component and its documented behavior.
//!

use std::sync::Arc;

use super::test_helpers::{sample_base_correlation_curve, sample_hazard_curve};
use finstack_quant_core::market_data::term_structures::{
    CreditIndexData, CreditIndexDataBuilder, CreditMember,
};

fn builder() -> CreditIndexDataBuilder {
    CreditIndexData::builder()
        .index_credit_curve(Arc::new(sample_hazard_curve("CDX")))
        .base_correlation_curve(Arc::new(sample_base_correlation_curve("CDX-BC")))
}

#[test]
fn composition_and_references_are_required() {
    assert!(builder().build().is_err());
    assert!(
        CreditIndexData::builder()
            .homogeneous(125, 0.4)
            .index_credit_curve(Arc::new(sample_hazard_curve("CDX")))
            .build()
            .is_err()
    );
    assert!(
        CreditIndexData::builder()
            .homogeneous(125, 0.4)
            .base_correlation_curve(Arc::new(sample_base_correlation_curve("BC")))
            .build()
            .is_err()
    );
    assert!(builder().homogeneous(0, 0.4).build().is_err());
    for recovery in [-0.1, 1.1, f64::NAN, f64::INFINITY] {
        assert!(builder().homogeneous(125, recovery).build().is_err());
    }
}

#[test]
fn anonymous_names_do_not_have_issuer_keys() {
    for recovery in [0.0, 0.4, 1.0] {
        let data = builder().homogeneous(125, recovery).build().unwrap();
        assert_eq!(data.num_constituents(), 125);
        assert_eq!(data.recovery_rate(), Some(recovery));
        assert!(data.issuer_ids().is_empty());
        assert!(matches!(
            data.get_issuer_curve("A"),
            Err(finstack_quant_core::Error::Validation(_))
        ));
        assert!(data.get_issuer_weight("A").is_err());
        assert!(data.get_issuer_recovery("A").is_err());
    }
}

#[test]
fn named_roster_preserves_exact_identity_and_effective_cash_inputs() {
    let hazard = Arc::new(sample_hazard_curve("PROXY"));
    let data = builder()
        .named([
            (
                "a".into(),
                CreditMember {
                    curve: Arc::clone(&hazard),
                    recovery_rate: 0.0,
                    weight: 0.0,
                },
            ),
            (
                "A".into(),
                CreditMember {
                    curve: Arc::clone(&hazard),
                    recovery_rate: 1.0,
                    weight: 0.35,
                },
            ),
            (
                " B ".into(),
                CreditMember {
                    curve: Arc::clone(&hazard),
                    recovery_rate: 0.2,
                    weight: 0.65,
                },
            ),
        ])
        .build()
        .unwrap();
    assert_eq!(data.num_constituents(), 3);
    assert_eq!(data.recovery_rate(), None);
    assert_eq!(data.issuer_ids(), [" B ", "A", "a"]);
    assert!(Arc::ptr_eq(data.get_issuer_curve("A").unwrap(), &hazard));
    assert_eq!(data.get_issuer_recovery("a").unwrap(), 0.0);
    assert_eq!(data.get_issuer_recovery("A").unwrap(), 1.0);
    assert_eq!(data.get_issuer_weight("a").unwrap(), 0.0);
    assert_eq!(data.get_issuer_weight(" B ").unwrap(), 0.65);
    for id in ["B", "", "PROXY"] {
        assert!(matches!(
            data.get_issuer_curve(id),
            Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::NotFound { .. }
            ))
        ));
        assert!(data.get_issuer_weight(id).is_err());
        assert!(data.get_issuer_recovery(id).is_err());
    }
}

#[test]
fn issuer_keys_and_weight_mass_are_validated_before_pricing() {
    let hazard = Arc::new(sample_hazard_curve("PROXY"));
    let member = |recovery_rate, weight| CreditMember {
        curve: Arc::clone(&hazard),
        recovery_rate,
        weight,
    };
    assert!(builder().named([]).build().is_err());
    assert!(
        builder()
            .named([(" ".into(), member(0.4, 1.0))])
            .build()
            .is_err()
    );
    assert!(
        builder()
            .named([
                ("A".into(), member(0.4, 0.5)),
                ("A".into(), member(0.4, 0.5))
            ])
            .build()
            .is_err()
    );
    for weight in [0.0, -0.1, 1.0000000000000002, 0.9999999999999996, f64::NAN] {
        assert!(
            builder()
                .named([("A".into(), member(0.4, weight))])
                .build()
                .is_err()
        );
    }
    for recovery in [-0.1, 1.1, f64::NAN] {
        assert!(
            builder()
                .named([("A".into(), member(recovery, 1.0))])
                .build()
                .is_err()
        );
    }
    let equal = builder()
        .equal_weighted((0..49).map(|i| (i.to_string(), Arc::clone(&hazard))), 0.3)
        .build()
        .unwrap();
    assert_eq!(equal.get_issuer_weight("10").unwrap(), 0.02040816326530612);
    assert_eq!(equal.get_issuer_recovery("10").unwrap(), 0.3);
    assert!(
        builder()
            .equal_weighted(
                (0..65536).map(|i| (i.to_string(), Arc::clone(&hazard))),
                0.4
            )
            .build()
            .is_err()
    );
}

#[test]
fn wire_requires_mode_and_disallows_mixed_or_partial_composition() {
    use finstack_quant_core::market_data::context::CreditIndexState;
    for composition in [
        r#"{"num_constituents":1,"recovery_rate":0.4}"#,
        r#"{"mode":"homogeneous","num_constituents":1,"recovery_rate":0.4,"members":[]}"#,
        r#"{"mode":"named","num_constituents":1,"members":[]}"#,
        r#"{"mode":"named","members":[{"issuer_id":"A","credit_curve_id":"HAZ","weight":1.0}]}"#,
        r#"{"mode":"named","members":[{"issuer_id":"A","credit_curve_id":"HAZ","recovery_rate":0.4}]}"#,
    ] {
        let wire = format!(
            r#"{{"id":"CDX","index_credit_curve_id":"HAZ","base_correlation_curve_id":"BC","composition":{composition}}}"#
        );
        assert!(
            serde_json::from_str::<CreditIndexState>(&wire).is_err(),
            "{wire}"
        );
    }
}

#[test]
fn fitted_correlation_cannot_be_assigned_to_another_pool() {
    use finstack_quant_core::market_data::{
        context::MarketContext, term_structures::TrancheCorrelationBinding,
    };
    let maturity = time::macros::date!(2030 - 06 - 20);
    let fitted = builder()
        .homogeneous(125, 0.4)
        .correlation_bindings(vec![TrancheCorrelationBinding {
            series: 40,
            index_version: 1,
            maturity,
            market_origin: time::macros::date!(2025 - 01 - 01),
            quote_ids: vec![
                "CDX-40-5Y-3".into(),
                "CDX-40-5Y-7".into(),
                "CDX-40-5Y-10".into(),
            ],
            copula_fingerprint:
                "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
            curve_id: "CDX-BC".into(),
        }])
        .build()
        .unwrap();
    let curve = fitted
        .base_correlation_curve()
        .as_ref()
        .clone()
        .with_tranche_fit("IG", &fitted, &fitted.correlation_bindings()[0])
        .unwrap();
    let mut market = MarketContext::new()
        .insert(Arc::clone(fitted.index_credit_curve()))
        .unwrap()
        .insert(curve)
        .unwrap()
        .insert_credit_index("IG", fitted)
        .unwrap();
    let other = builder().homogeneous(100, 0.25).build().unwrap();
    assert!(market.insert_credit_index_mut("HY", other).is_err());
    assert!(market.get_credit_index("HY").is_err());
    let original = market.get_credit_index("IG").unwrap();
    let other_pool = builder()
        .homogeneous(100, 0.4)
        .correlation_bindings(original.correlation_bindings().to_vec())
        .build()
        .unwrap();
    assert!(market.insert_credit_index_mut("IG", other_pool).is_err());
    assert_eq!(
        market.get_credit_index("IG").unwrap().num_constituents(),
        125
    );
    assert!(market.get_tranche_index("IG", 40, 1, maturity).is_ok());
    let source = original.base_correlation_curve();
    let shocked = source
        .apply_bucket_bump(None, 0.01)
        .expect("permitted level shock");
    market
        .insert_mut(shocked)
        .expect("same fit and detachment coordinates");
    let mut wire = serde_json::to_value(source.as_ref()).unwrap();
    wire["detachment_points"][0] = serde_json::json!(4.0);
    let shifted = serde_json::from_value::<
        finstack_quant_core::market_data::term_structures::BaseCorrelationCurve,
    >(wire)
    .unwrap();
    assert!(market.insert_mut(shifted).is_err());
    let numeric = builder().homogeneous(125, 0.4).build().unwrap();
    assert!(
        market
            .insert_mut(Arc::clone(numeric.base_correlation_curve()))
            .is_err()
    );
    market
        .get_tranche_index("IG", 40, 1, maturity)
        .expect("failed downgrade is atomic");
    let mut relabeled = original.correlation_bindings().to_vec();
    relabeled[0].quote_ids.swap(0, 1);
    let other_quotes = original
        .to_builder()
        .correlation_bindings(relabeled)
        .build()
        .unwrap();
    assert!(market.insert_credit_index_mut("IG", other_quotes).is_err());
    assert!(market.get_tranche_index("IG", 41, 1, maturity).is_err());
    assert!(market.get_tranche_index("IG", 40, 2, maturity).is_err());
    assert!(
        market
            .get_tranche_index("IG", 40, 1, time::macros::date!(2030 - 06 - 21))
            .is_err()
    );
}

#[test]
fn numeric_correlation_requires_explicit_nonconflicting_contracts() {
    use finstack_quant_core::market_data::context::MarketContext;
    use time::macros::date;

    let origin = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 06 - 20);
    // Opaque digests at the core boundary. The model owner supplies the
    // canonical fingerprints of the selected dependence specifications.
    let a = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let b = "sha256:abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
    let unbound = builder().homogeneous(125, 0.4).build().unwrap();
    let mut market = MarketContext::new()
        .insert(Arc::clone(unbound.index_credit_curve()))
        .unwrap()
        .insert(Arc::clone(unbound.base_correlation_curve()))
        .unwrap()
        .insert_credit_index("IG", unbound.clone())
        .unwrap();
    assert!(market.get_tranche_index("IG", 40, 1, maturity).is_err());

    let bound = unbound
        .to_builder()
        .numeric_tranche(40, 1, maturity, origin, a.into())
        .numeric_tranche(40, 1, maturity, origin, b.into())
        .numeric_tranche(40, 1, date!(2032 - 06 - 20), origin, b.into())
        .build()
        .unwrap();
    market.insert_credit_index_mut("IG", bound.clone()).unwrap();
    let index = market.get_tranche_index("IG", 40, 1, maturity).unwrap();
    assert_eq!(index.base_correlation_curve().id().as_str(), "CDX-BC");
    assert_eq!(index.correlation_bindings().len(), 3);
    let changed = index
        .to_builder()
        .homogeneous(100, 0.4)
        .build()
        .unwrap_err();
    assert!(changed.to_string().contains("cannot inherit"));
    let shocked = index.to_builder().homogeneous(125, 0.5).build().unwrap();
    assert_eq!(shocked.correlation_bindings(), index.correlation_bindings());
    assert!(
        bound
            .to_builder()
            .numeric_tranche(40, 1, maturity, origin, a.into())
            .build()
            .is_err()
    );
    assert!(
        unbound
            .to_builder()
            .numeric_tranche(40, 1, maturity, maturity, a.into())
            .build()
            .is_err()
    );

    let reselected = bound
        .to_builder()
        .homogeneous(100, 0.4)
        .correlation_bindings(Vec::new())
        .numeric_tranche(40, 1, maturity, origin, a.into())
        .build()
        .expect("explicit new selection on a changed pool");
    market.insert_credit_index_mut("IG", reselected).unwrap();
    let replacement = market.get_tranche_index("IG", 40, 1, maturity).unwrap();
    assert_eq!(replacement.num_constituents(), 100);
    assert_eq!(replacement.correlation_bindings().len(), 1);
    assert!(
        market
            .get_tranche_index("IG", 40, 1, date!(2032 - 06 - 20))
            .is_err()
    );

    let mut mixed = bound.correlation_bindings().to_vec();
    mixed[0].quote_ids = vec!["IG40-3".into()];
    assert!(
        bound
            .to_builder()
            .correlation_bindings(mixed)
            .build()
            .is_err()
    );
    let mut ambiguous = bound.correlation_bindings().to_vec();
    ambiguous[0].curve_id = "IG40-OTHER".into();
    assert!(
        bound
            .to_builder()
            .correlation_bindings(ambiguous)
            .build()
            .is_err()
    );
}
