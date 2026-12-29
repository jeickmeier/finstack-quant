use super::*;
use finstack_quant_core::types::Attributes;

// Explicit observations. The ten-company sector panel has a constant
// EV/EBITDA of 10 for the zero-dispersion exclusion case. Values in
// tests/analysis/relative_value_report.rs exercise a varying panel.
fn make_company(
    id: &str,
    sector: &str,
    rating: &str,
    country: &str,
    leverage: f64,
    oas_bp: f64,
    [market_cap, enterprise_value, ebitda]: [f64; 3],
) -> CompanyMetrics {
    CompanyMetrics {
        attributes: Attributes::default()
            .with_meta("gics_sector", sector)
            .with_meta("rating", rating)
            .with_meta("country", country),
        enterprise_value: Some(enterprise_value),
        market_cap: Some(market_cap),
        oas_bp: Some(oas_bp),
        leverage: Some(leverage),
        ebitda: Some(ebitda),
        ..CompanyMetrics::new(id)
    }
}

fn energy_peer(id: &str, leverage: f64, spread: f64) -> CompanyMetrics {
    make_company(
        id,
        "Energy",
        "BB",
        "US",
        leverage,
        spread,
        [5000., 7500., 750.],
    )
}

fn energy_subject(spread: f64) -> CompanyMetrics {
    make_company(
        "SUBJECT",
        "Energy",
        "BB",
        "US",
        4.,
        spread,
        [6500., 9750., 975.],
    )
}

fn make_universe() -> Vec<CompanyMetrics> {
    vec![
        energy_peer("A", 3.0, 250.0),
        make_company(
            "B",
            "Energy",
            "BB",
            "US",
            4.0,
            320.0,
            [8_000.0, 12000.0, 1200.0],
        ),
        make_company(
            "C",
            "Energy",
            "B",
            "US",
            5.5,
            450.0,
            [3_000.0, 4500.0, 450.0],
        ),
        make_company(
            "D",
            "Energy",
            "BB",
            "CA",
            3.5,
            280.0,
            [6_000.0, 9000.0, 900.0],
        ),
        make_company(
            "E",
            "Tech",
            "BBB",
            "US",
            2.0,
            150.0,
            [20_000.0, 30000.0, 3000.0],
        ),
        make_company(
            "F",
            "Energy",
            "BB",
            "US",
            4.5,
            380.0,
            [7_000.0, 10500.0, 1050.0],
        ),
        make_company(
            "G",
            "Energy",
            "CCC",
            "US",
            6.0,
            550.0,
            [2_000.0, 3000.0, 300.0],
        ),
        make_company(
            "H",
            "Financials",
            "A",
            "US",
            1.5,
            100.0,
            [50_000.0, 75000.0, 7500.0],
        ),
        make_company(
            "I",
            "Energy",
            "BB",
            "US",
            3.8,
            310.0,
            [9_000.0, 13500.0, 1350.0],
        ),
        make_company(
            "J",
            "Energy",
            "B",
            "CA",
            5.0,
            420.0,
            [4_000.0, 6000.0, 600.0],
        ),
    ]
}

// Percentile rank tests

#[test]
fn scoring_rejects_obsolete_predictor_vectors() {
    let error = serde_json::from_value::<ScoringDimension>(serde_json::json!({
        "label": "spread", "y_extractor": {"named": "oas_bp"},
        "x_extractors": [{"named": "leverage"}, {"named": "ebitda_margin"}],
        "weight": 1.0
    }))
    .expect_err("predictor vectors must not silently discard inputs");
    assert!(error.to_string().contains("x_extractors"));
}

#[test]
fn percentile_rank_correctness() {
    let values = [100.0, 200.0, 300.0, 400.0, 500.0];

    // 250 is > 100, 200 but not 300, 400, 500 => 2/5 = 0.4
    assert_eq!(percentile_rank(&values, 250.0), Some(0.4));

    // Value below all => 0/5 = 0.0
    assert_eq!(percentile_rank(&values, 50.0), Some(0.0));

    // Value at max => 5/5 = 1.0
    assert_eq!(percentile_rank(&values, 500.0), Some(1.0));

    // Value at min => 1/5 = 0.2
    assert_eq!(percentile_rank(&values, 100.0), Some(0.2));

    // Value above all => 5/5 = 1.0
    assert_eq!(percentile_rank(&values, 600.0), Some(1.0));

    // Empty slice
    assert_eq!(percentile_rank(&[], 100.0), None);
}

// Z-score tests

#[test]
fn z_score_known_values() {
    // mean = 3.0, std_dev = sqrt(var) where var = 2.5 (sample variance)
    let values = [1.0, 2.0, 3.0, 4.0, 5.0];
    let z = z_score(&values, 3.0).expect("z-score of mean should be defined");
    assert!(z.abs() < 1e-10, "z-score of the mean should be ~0, got {z}");

    // Value 1 standard deviation above
    let z_above = z_score(&values, 4.58113883008419).expect("z-score should be defined");
    assert!(
        (z_above - 1.0).abs() < 1e-10,
        "z-score should be 1.0, got {z_above}"
    );
}

#[test]
fn z_score_edge_cases() {
    // Fewer than 2 values
    assert_eq!(z_score(&[1.0], 1.0), None);
    assert_eq!(z_score(&[], 1.0), None);

    // All identical values (zero std dev)
    assert_eq!(z_score(&[5.0, 5.0, 5.0], 5.0), None);
}

// Regression tests

#[test]
fn regression_r_squared_positive_for_correlated_data() {
    // y = 2x + 1 (perfect linear relationship)
    let x = [1.0, 2.0, 3.0, 4.0, 5.0];
    let y = [3.0, 5.0, 7.0, 9.0, 11.0];

    let result = regression_fair_value(&x, &y, 3.0, 7.0).expect("regression should succeed");

    assert!(
        result.r_squared > 0.99,
        "R-squared should be ~1 for perfect linear data, got {}",
        result.r_squared
    );
    assert!(
        (result.slope - 2.0).abs() < 1e-8,
        "Slope should be ~2.0, got {}",
        result.slope
    );
    assert!(
        (result.intercept - 1.0).abs() < 1e-8,
        "Intercept should be ~1.0, got {}",
        result.intercept
    );
    assert!(
        result.residual.abs() < 1e-8,
        "Residual should be ~0 for point on line, got {}",
        result.residual
    );
}

#[test]
fn regression_residual_sign() {
    // y = 2x + 1
    let x = [1.0, 2.0, 3.0, 4.0, 5.0];
    let y = [3.0, 5.0, 7.0, 9.0, 11.0];

    // Subject above the line: actual 10 vs fitted 7 => positive residual (cheap)
    let above = regression_fair_value(&x, &y, 3.0, 10.0).expect("regression");
    assert_eq!(above.residual, 3.0);

    // Subject below the line: actual 4 vs fitted 7 => negative residual (rich)
    let below = regression_fair_value(&x, &y, 3.0, 4.0).expect("regression");
    assert_eq!(below.residual, -3.0);
}

#[test]
fn regression_with_noise() {
    // y ~ 50x + 100 + noise
    let x = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
    let y = [
        155.0, 198.0, 252.0, 305.0, 348.0, 402.0, 455.0, 498.0, 552.0, 605.0,
    ];

    let result = regression_fair_value(&x, &y, 5.5, 375.0).expect("regression");
    // Python statistics.linear_regression, subject at sample mean x.
    assert!((result.r_squared - 0.9995961821819342).abs() < 1e-12);
    assert!((result.slope - 50.07272727272727).abs() < 1e-10);
    assert!((result.intercept - 101.6).abs() < 1e-10);
    assert!((result.residual + 2.0).abs() < 1e-10);
}

#[test]
fn regression_too_few_points() {
    assert!(regression_fair_value(&[1.0, 2.0], &[3.0, 5.0], 1.5, 4.0).is_none());
}

// Peer stats tests

#[test]
fn peer_stats_correctness() {
    let values = [1.0, 2.0, 3.0, 4.0, 5.0];
    let stats = peer_stats(&values).expect("peer_stats should succeed");

    assert_eq!(stats.count, 5);
    assert!((stats.mean - 3.0).abs() < 1e-10);
    assert!((stats.median - 3.0).abs() < 1e-10);
    assert!((stats.min - 1.0).abs() < 1e-10);
    assert!((stats.max - 5.0).abs() < 1e-10);
    assert!((stats.q1 - 2.0).abs() < 1e-10);
    assert!((stats.q3 - 4.0).abs() < 1e-10);
    assert!((stats.std_dev - 1.5811388300841898).abs() < 1e-12);
}

#[test]
fn peer_stats_empty() {
    assert!(peer_stats(&[]).is_none());
}

#[test]
fn peer_stats_single_value() {
    let stats = peer_stats(&[42.0]).expect("single value stats");
    assert_eq!(stats.count, 1);
    assert!((stats.mean - 42.0).abs() < 1e-10);
    assert!((stats.median - 42.0).abs() < 1e-10);
    assert!((stats.min - 42.0).abs() < 1e-10);
    assert!((stats.max - 42.0).abs() < 1e-10);
}

// PeerFilter tests

#[test]
fn peer_filter_by_sector() {
    let universe = make_universe();
    let filter = PeerFilter {
        gics_sectors: vec!["Energy".to_string()],
        ..Default::default()
    };

    let accepted: Vec<_> = universe.iter().filter(|c| filter.accepts(c)).collect();
    assert_eq!(accepted.len(), 8); // A, B, C, D, F, G, I, J
    for c in &accepted {
        assert_eq!(c.attributes.get_meta("gics_sector"), Some("Energy"),);
    }
}

#[test]
fn peer_filter_by_sector_and_rating() {
    let universe = make_universe();
    let filter = PeerFilter {
        gics_sectors: vec!["Energy".to_string()],
        ratings: vec!["BB".to_string()],
        ..Default::default()
    };

    let accepted: Vec<_> = universe.iter().filter(|c| filter.accepts(c)).collect();
    // A(BB), B(BB), D(BB), F(BB), I(BB) - all Energy + BB
    assert_eq!(accepted.len(), 5);
}

#[test]
fn peer_filter_by_market_cap_range() {
    let universe = make_universe();
    let filter = PeerFilter {
        market_cap_min: Some(5_000.0),
        market_cap_max: Some(10_000.0),
        ..Default::default()
    };

    let accepted: Vec<_> = universe.iter().filter(|c| filter.accepts(c)).collect();
    // A(5k), B(8k), D(6k), F(7k), I(9k) = 5
    assert_eq!(accepted.len(), 5);
}

#[test]
fn peer_filter_by_country() {
    let universe = make_universe();
    let filter = PeerFilter {
        countries: vec!["CA".to_string()],
        ..Default::default()
    };

    let accepted: Vec<_> = universe.iter().filter(|c| filter.accepts(c)).collect();
    assert_eq!(accepted.len(), 2); // D and J
}

#[test]
fn peer_filter_empty_accepts_all() {
    let universe = make_universe();
    let filter = PeerFilter::default();

    let accepted: Vec<_> = universe.iter().filter(|c| filter.accepts(c)).collect();
    assert_eq!(accepted.len(), universe.len());
}

#[test]
fn peer_filter_with_tags() {
    let mut universe = make_universe();
    universe[0].attributes = universe[0].attributes.clone().with_tag("high_yield");
    universe[1].attributes = universe[1].attributes.clone().with_tag("high_yield");

    let filter = PeerFilter {
        required_tags: vec!["high_yield".to_string()],
        ..Default::default()
    };

    let accepted: Vec<_> = universe.iter().filter(|c| filter.accepts(c)).collect();
    assert_eq!(accepted.len(), 2);
}

#[test]
fn peer_filter_excluded_tags() {
    let mut universe = make_universe();
    universe[0].attributes = universe[0].attributes.clone().with_tag("exclude_me");

    let filter = PeerFilter {
        excluded_tags: vec!["exclude_me".to_string()],
        ..Default::default()
    };

    let accepted: Vec<_> = universe.iter().filter(|c| filter.accepts(c)).collect();
    assert_eq!(accepted.len(), 9);
}

// PeerSet construction tests

#[test]
fn peer_set_excludes_subject() {
    let universe = make_universe();
    let subject = universe[0].clone(); // Company A
    let filter = PeerFilter::default();

    let (peer_set, excluded) =
        PeerSet::from_universe(subject, &universe, &filter, PeriodBasis::Ltm).unwrap();

    // Subject should not appear in peers, nor count as excluded
    assert!(!peer_set.peers.iter().any(|p| p.id.as_str() == "A"));
    assert_eq!(peer_set.peer_count(), 9);
    assert_eq!(excluded, 0);
}

#[test]
fn peer_set_with_filter() {
    let universe = make_universe();
    let subject = energy_subject(330.0);
    let filter = PeerFilter {
        gics_sectors: vec!["Energy".to_string()],
        ratings: vec!["BB".to_string()],
        ..Default::default()
    };

    let (peer_set, excluded) =
        PeerSet::from_universe(subject, &universe, &filter, PeriodBasis::Ltm).unwrap();
    // Energy + BB: A, B, D, F, I
    assert_eq!(peer_set.peer_count(), 5);
    assert_eq!(excluded, 5);
}

// Multiples computation tests

#[test]
fn compute_ev_ebitda() {
    let c = make_company(
        "TEST",
        "Energy",
        "BB",
        "US",
        4.0,
        300.0,
        [10_000.0, 15000.0, 1500.0],
    );
    let ev_ebitda = compute_multiple(&c, Multiple::EvEbitda);
    assert!(ev_ebitda.is_some());
    // EV = 15000, EBITDA = 1500 => 10.0x
    let val = ev_ebitda.unwrap();
    assert!(
        (val - 10.0).abs() < 1e-10,
        "EV/EBITDA should be 10.0x, got {val}"
    );
}

#[test]
fn compute_multiple_missing_data() {
    let mut c = CompanyMetrics::new("EMPTY");
    c.enterprise_value = Some(1000.0);
    // EBITDA is None
    assert!(compute_multiple(&c, Multiple::EvEbitda).is_none());
}

#[test]
fn flat_metrics_and_selectors_use_canonical_field_registry() {
    let metrics = CompanyMetrics::from_flat_metrics(
        "SUBJECT",
        [
            ("enterprise_value".to_string(), Some(100.0)),
            ("ebitda".to_string(), Some(20.0)),
            ("custom_signal".to_string(), Some(3.0)),
            ("revenue".to_string(), None),
        ],
    );
    assert_eq!(metrics.revenue, None, "a None value is a missing metric");
    assert_eq!(compute_multiple(&metrics, Multiple::EvEbitda), Some(5.0));

    assert_eq!(metrics.named_metric("enterprise_value"), Some(100.0));
    assert_eq!(metrics.named_metric("ebitda"), Some(20.0));
    assert_eq!(metrics.named_metric("custom_signal"), None);
    assert_eq!(metrics.custom.get("custom_signal"), Some(&3.0));
    assert!(CompanyMetrics::is_named_metric("ebitda_margin"));
    assert!(!CompanyMetrics::is_named_metric("custom_signal"));

    assert!(matches!(
        "leverage".parse::<MetricExtractor>(),
        Ok(MetricExtractor::Named(name)) if name == "leverage"
    ));
    assert!(matches!(
        "custom:custom_signal".parse::<MetricExtractor>(),
        Ok(MetricExtractor::Custom(name)) if name == "custom_signal"
    ));
    assert!(matches!(
        "multiple:ev_ebitda".parse::<MetricExtractor>(),
        Ok(MetricExtractor::Multiple(Multiple::EvEbitda))
    ));
    assert!("multiple:not_real".parse::<MetricExtractor>().is_err());
    assert!("custom:".parse::<MetricExtractor>().is_err());
    assert_eq!(
        "higher_is_rich".parse::<ScoreDirection>(),
        Ok(ScoreDirection::HigherIsRich)
    );
}

/// A bare name that is not a `CompanyMetrics` field is ambiguous: a bare
/// multiple identifier could mean the computed multiple or a custom key of
/// that name. It is rejected with a message naming both explicit forms.
#[test]
fn bare_multiple_or_custom_name_is_rejected_with_both_explicit_forms() {
    for name in ["ev_ebitda", "pe", "custom_signal"] {
        let error = name
            .parse::<MetricExtractor>()
            .expect_err("a bare non-field name must be rejected");
        assert!(
            error.contains(&format!("'multiple:{name}'"))
                && error.contains(&format!("'custom:{name}'")),
            "error for '{name}' must name both explicit forms: {error}"
        );
    }
    assert!(
        "pe".parse::<MetricExtractor>()
            .expect_err("bare multiple")
            .contains("valuation multiple name")
    );
}

/// Each explicit form displays as it parses, so `ScoringDimension::y()`
/// feeds back into the parser unchanged.
#[test]
fn metric_extractor_display_round_trips_through_parse() {
    for text in ["leverage", "multiple:pe", "custom:pe"] {
        let extractor = text
            .parse::<MetricExtractor>()
            .expect("explicit form must parse");
        assert_eq!(extractor.to_string(), text);
    }
}

#[test]
fn compute_multiple_negative_denominator() {
    let mut c = CompanyMetrics::new("NEG");
    c.enterprise_value = Some(1000.0);
    c.ebitda = Some(-100.0); // Negative EBITDA
    assert!(compute_multiple(&c, Multiple::EvEbitda).is_none());
}

// Rich/cheap scoring tests

#[test]
fn scoring_single_dimension_univariate() {
    let universe = make_universe();
    let subject = energy_subject(330.0);
    let peer_set = PeerSet::new(subject, universe, PeriodBasis::Ltm).unwrap();

    let dimensions = vec![ScoringDimension {
        label: "Spread Level".to_string(),
        y_extractor: MetricExtractor::Named("oas_bp".to_string()),
        x_extractor: None,
        weight: 1.0,
        direction: ScoreDirection::default(),
    }];

    let result = score_relative_value(&peer_set, &dimensions).expect("scoring should succeed");

    assert_eq!(result.company_id, CompanyId::new("SUBJECT"));
    assert_eq!(result.dimensions.len(), 1);
    assert_eq!(result.peer_count, 10);

    let dim = &result.dimensions[0];
    // Six of ten spreads are at or below 330. Sample-standardized score.
    assert_eq!(dim.percentile, 0.6);
    assert!((dim.z_score - 0.06601289414800116).abs() < 1e-12);
    assert!((result.composite_score - 0.06601289414800116).abs() < 1e-12);
    assert!(dim.regression_residual.is_none()); // No X extractor
}

#[test]
fn scoring_regression_positive_residual_is_cheap() {
    let peers = vec![
        energy_peer("A", 1.0, 110.0),
        energy_peer("B", 2.0, 180.0),
        energy_peer("C", 3.0, 310.0),
    ];
    let subject = energy_peer("SUBJECT", 2.0, 250.0);
    let peer_set = PeerSet::new(subject, peers, PeriodBasis::Ltm).unwrap();

    let dimensions = vec![ScoringDimension {
        label: "Spread vs Leverage".to_string(),
        y_extractor: MetricExtractor::Named("oas_bp".to_string()),
        x_extractor: Some(MetricExtractor::Named("leverage".to_string())),
        weight: 1.0,
        direction: ScoreDirection::default(),
    }];

    let result = score_relative_value(&peer_set, &dimensions).expect("scoring should succeed");
    let dim = &result.dimensions[0];

    assert_eq!(dim.regression_residual, Some(50.0));
    // Peer residuals 10,-20,10. Sample residual deviation sqrt(300).
    assert_eq!(dim.percentile, 0.6666666666666666);
    assert!((result.composite_score - 2.8867513459481287).abs() < 1e-12);
}

#[test]
fn scoring_empty_dimensions_error() {
    let subject = energy_subject(330.0);
    let peer_set = PeerSet::new(subject, vec![], PeriodBasis::Ltm).unwrap();

    let result = score_relative_value(&peer_set, &[]);
    assert!(result.is_err());
}

#[test]
fn scoring_multi_dimension_weights() {
    let universe = make_universe();
    let subject = energy_subject(330.0);
    let peer_set = PeerSet::new(subject, universe, PeriodBasis::Ltm).unwrap();

    let dimensions = vec![
        ScoringDimension {
            label: "Spread vs Leverage".to_string(),
            y_extractor: MetricExtractor::Named("oas_bp".to_string()),
            x_extractor: Some(MetricExtractor::Named("leverage".to_string())),
            weight: 0.5,
            direction: ScoreDirection::default(),
        },
        ScoringDimension {
            label: "Spread Level".to_string(),
            y_extractor: MetricExtractor::Named("oas_bp".to_string()),
            x_extractor: None,
            weight: 0.3,
            direction: ScoreDirection::default(),
        },
        ScoringDimension {
            label: "EV/EBITDA".to_string(),
            y_extractor: MetricExtractor::Multiple(Multiple::EvEbitda),
            x_extractor: None,
            weight: 0.0,
            direction: ScoreDirection::default(),
        },
    ];

    let result = score_relative_value(&peer_set, &dimensions).expect("scoring should succeed");

    // EV/EBITDA is disabled: all peers have the same multiple.
    assert_eq!(result.dimensions.len(), 2);
    // Verify weights are preserved
    assert!((result.dimensions[0].weight - 0.5).abs() < 1e-10);
    // Independent OLS and sample SDs (Python statistics). Signals
    // -0.156317793061 and 0.066012894148 with relative weights 5:3.
    assert!((result.dimensions[0].regression_residual.unwrap() + 2.22904318374259).abs() < 1e-9);
    assert!((result.confidence - 0.9890606211515756).abs() < 1e-12);
    assert!((result.composite_score + 0.07294378535762802).abs() < 1e-10);
    assert!((result.dimensions[1].weight - 0.3).abs() < 1e-10);
}

// Serde round-trip tests

#[test]
fn serde_company_metrics_roundtrip() {
    let c = make_company(
        "TEST",
        "Energy",
        "BB",
        "US",
        4.0,
        300.0,
        [10_000.0, 15000.0, 1500.0],
    );
    let json = serde_json::to_string(&c).expect("serialize CompanyMetrics");
    let deserialized: CompanyMetrics =
        serde_json::from_str(&json).expect("deserialize CompanyMetrics");
    assert_eq!(deserialized.id, c.id);
    assert_eq!(deserialized.leverage, c.leverage);
    assert_eq!(deserialized.oas_bp, c.oas_bp);
}

#[test]
fn serde_peer_set_roundtrip() {
    let universe = make_universe();
    let subject = energy_subject(330.0);
    let peer_set = PeerSet::new(subject, universe, PeriodBasis::Ltm).unwrap();

    let json = serde_json::to_string(&peer_set).expect("serialize PeerSet");
    let deserialized: PeerSet = serde_json::from_str(&json).expect("deserialize PeerSet");
    assert_eq!(deserialized.subject.id, peer_set.subject.id);
    assert_eq!(deserialized.peers.len(), peer_set.peers.len());
}

#[test]
fn serde_peer_filter_roundtrip() {
    let filter = PeerFilter {
        gics_sectors: vec!["Energy".to_string()],
        ratings: vec!["BB".to_string(), "B".to_string()],
        market_cap_min: Some(1_000.0),
        ..Default::default()
    };

    let json = serde_json::to_string(&filter).expect("serialize PeerFilter");
    let deserialized: PeerFilter = serde_json::from_str(&json).expect("deserialize PeerFilter");
    assert_eq!(deserialized.gics_sectors, filter.gics_sectors);
    assert_eq!(deserialized.ratings, filter.ratings);
    assert_eq!(deserialized.market_cap_min, filter.market_cap_min);
}

#[test]
fn serde_relative_value_result_roundtrip() {
    let universe = make_universe();
    let subject = energy_subject(330.0);
    let peer_set = PeerSet::new(subject, universe, PeriodBasis::Ltm).unwrap();

    let dimensions = vec![ScoringDimension {
        label: "Spread vs Leverage".to_string(),
        y_extractor: MetricExtractor::Named("oas_bp".to_string()),
        x_extractor: Some(MetricExtractor::Named("leverage".to_string())),
        weight: 1.0,
        direction: ScoreDirection::default(),
    }];

    let result = score_relative_value(&peer_set, &dimensions).expect("scoring");

    let dim = &result.dimensions[0];
    assert!((dim.regression_residual.unwrap() + 2.22904318374259).abs() < 1e-9);
    assert!((dim.r_squared.unwrap() - 0.9890606211515756).abs() < 1e-12);
    assert!((result.confidence - 0.9890606211515756).abs() < 1e-12);
    assert!((result.composite_score + 0.15631779306100554).abs() < 1e-10);

    let json = serde_json::to_string(&result).expect("serialize RelativeValueResult");
    let deserialized: RelativeValueResult =
        serde_json::from_str(&json).expect("deserialize RelativeValueResult");
    assert_eq!(deserialized.company_id, result.company_id);
    assert!((deserialized.composite_score - result.composite_score).abs() < 1e-10);
    assert_eq!(deserialized.dimensions.len(), result.dimensions.len());
}

// Property-like tests

#[test]
fn percentile_rank_always_bounded() {
    let values = [10.0, 20.0, 30.0, 40.0, 50.0];
    for (test_val, rank) in [(0., 0.), (10., 0.2), (25., 0.4), (50., 1.), (100., 1.)] {
        assert_eq!(percentile_rank(&values, test_val), Some(rank));
    }
}

#[test]
fn z_score_of_mean_is_zero() {
    let values = [10.0, 20.0, 30.0, 40.0, 50.0];
    let z = z_score(&values, 30.0).expect("z-score of mean");
    assert!(z.abs() < 1e-10, "z-score of mean should be ~0, got {z}");
}

// Regression alignment / standardization / direction tests

/// Four peers with both metrics plus one peer missing leverage but
/// carrying a poison OAS value: misaligned x/y pairing would drag the
/// regression toward the poison value; pairwise extraction must drop
/// that peer entirely and reproduce the hand-computed aligned OLS.
#[test]
fn scoring_regression_aligns_pairs_when_peer_missing_one_metric() {
    let mut peers = vec![
        energy_peer("P1", 1.0, 100.0),
        energy_peer("P2", 2.0, 200.0),
        energy_peer("P3", 3.0, 310.0),
        energy_peer("P4", 4.0, 380.0),
        energy_peer("P5", 9.9, 9_999.0),
    ];
    // P5 has the y metric (oas) but is missing the x metric (leverage).
    peers[4].leverage = None;

    let subject = energy_peer("SUBJECT", 2.5, 300.0);
    let peer_set = PeerSet::new(subject, peers, PeriodBasis::Ltm).unwrap();

    let dimensions = vec![ScoringDimension {
        label: "Spread vs Leverage".to_string(),
        y_extractor: MetricExtractor::Named("oas_bp".to_string()),
        x_extractor: Some(MetricExtractor::Named("leverage".to_string())),
        weight: 1.0,
        direction: ScoreDirection::default(),
    }];

    let result = score_relative_value(&peer_set, &dimensions).expect("scoring");
    let dim = &result.dimensions[0];

    // Hand-computed OLS over the aligned pairs (1,100),(2,200),(3,310),(4,380):
    // slope = 95, intercept = 10, fitted(2.5) = 247.5, residual = 52.5.
    let residual = dim.regression_residual.expect("regression should run");
    assert!(
        (residual - 52.5).abs() < 1e-9,
        "aligned OLS residual should be 52.5, got {residual}"
    );
}

/// The composite uses the *standardized* residual: subject residual
/// divided by the sample std dev of peer residuals around the fitted
/// line (here sqrt(350/3)).
#[test]
fn scoring_composite_is_standardized_residual() {
    let peers = vec![
        energy_peer("P1", 1.0, 100.0),
        energy_peer("P2", 2.0, 200.0),
        energy_peer("P3", 3.0, 310.0),
        energy_peer("P4", 4.0, 380.0),
    ];
    let subject = energy_peer("SUBJECT", 2.5, 300.0);
    let peer_set = PeerSet::new(subject, peers, PeriodBasis::Ltm).unwrap();

    let dimensions = vec![ScoringDimension {
        label: "Spread vs Leverage".to_string(),
        y_extractor: MetricExtractor::Named("oas_bp".to_string()),
        x_extractor: Some(MetricExtractor::Named("leverage".to_string())),
        weight: 1.0,
        direction: ScoreDirection::default(),
    }];

    let result = score_relative_value(&peer_set, &dimensions).expect("scoring");

    // Peer residuals from the fitted line y = 10 + 95x: [-5, 0, 15, -10];
    // sample std = sqrt(350/3). Subject residual = 52.5.
    let expected = 4.860555523805895;
    assert!(
        (result.composite_score - expected).abs() < 1e-9,
        "composite should be the standardized residual {expected}, got {}",
        result.composite_score
    );
}

/// The direction flag must apply consistently to both scoring paths:
/// univariate (z-score) and regression (standardized residual).
#[test]
fn scoring_direction_flag_flips_sign_consistently() {
    let universe = make_universe();
    let subject = energy_subject(500.0);

    for (x_extractor, expected) in [
        (None, 1.3129231169435787),
        (
            Some(MetricExtractor::Named("leverage".to_string())),
            11.765400464434949,
        ),
    ] {
        let peer_set = PeerSet::new(subject.clone(), universe.clone(), PeriodBasis::Ltm).unwrap();
        let dims_cheap = vec![ScoringDimension {
            label: "dim".to_string(),
            y_extractor: MetricExtractor::Named("oas_bp".to_string()),
            x_extractor: x_extractor.clone(),
            weight: 1.0,
            direction: ScoreDirection::HigherIsCheap,
        }];
        let dims_rich = vec![ScoringDimension {
            label: "dim".to_string(),
            y_extractor: MetricExtractor::Named("oas_bp".to_string()),
            x_extractor,
            weight: 1.0,
            direction: ScoreDirection::HigherIsRich,
        }];

        let cheap = score_relative_value(&peer_set, &dims_cheap).expect("scoring");
        let rich = score_relative_value(&peer_set, &dims_rich).expect("scoring");

        assert!((cheap.composite_score - expected).abs() < 1e-12);
        assert!((rich.composite_score + expected).abs() < 1e-12);
    }
}

#[test]
fn scoring_dimension_direction_serde_default_and_names() {
    // Old payloads without `direction` deserialize to the default.
    let json = r#"{
        "label": "dim",
        "y_extractor": {"named": "oas_bp"},
        "x_extractor": null,
        "weight": 1.0
    }"#;
    let dim: ScoringDimension = serde_json::from_str(json).expect("deserialize");
    assert_eq!(dim.direction, ScoreDirection::HigherIsCheap);

    // Stable lowercase serde names.
    assert_eq!(
        serde_json::to_string(&ScoreDirection::HigherIsCheap).expect("serialize"),
        "\"higher_is_cheap\""
    );
    assert_eq!(
        serde_json::to_string(&ScoreDirection::HigherIsRich).expect("serialize"),
        "\"higher_is_rich\""
    );
}

// NaN hardening and PeerStats.iqr

#[test]
fn peer_stats_filters_non_finite_and_reports_iqr() {
    let values = [1.0, f64::NAN, 2.0, 3.0, f64::INFINITY, 4.0, 5.0];
    let stats = peer_stats(&values).expect("stats over finite subset");

    assert_eq!(stats.count, 5);
    assert!((stats.mean - 3.0).abs() < 1e-12);
    assert_eq!(stats.min, 1.0);
    assert_eq!(stats.max, 5.0);
    assert_eq!(stats.q1, 2.0);
    assert_eq!(stats.q3, 4.0);
    assert_eq!(stats.iqr, 2.0);
    assert!((stats.std_dev - 1.5811388300841898).abs() < 1e-12);

    // All-NaN input has no usable observations.
    assert!(peer_stats(&[f64::NAN, f64::NAN]).is_none());
}

#[test]
fn z_score_and_percentile_rank_ignore_non_finite_peers() {
    let clean = [1.0, 2.0, 3.0, 4.0, 5.0];
    let dirty = [1.0, f64::NAN, 2.0, 3.0, 4.0, f64::NEG_INFINITY, 5.0];

    assert_eq!(z_score(&clean, 4.0), z_score(&dirty, 4.0));
    assert_eq!(percentile_rank(&clean, 4.0), percentile_rank(&dirty, 4.0));

    // Non-finite subject value is undefined.
    assert_eq!(z_score(&clean, f64::NAN), None);
    assert_eq!(percentile_rank(&clean, f64::NAN), None);
}
