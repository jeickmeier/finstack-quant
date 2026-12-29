use finstack_quant_core::types::Attributes;
use finstack_quant_statements_analytics::analysis::{
    CompanyId, CompanyMetrics, CompositeExclusion, DimensionExclusion, MetricExtractor, Multiple,
    PeerFilter, PeerSet, PeriodBasis, RelativeValueDimension, RelativeValueReport,
    RelativeValueReportConfig, ScoreDirection, ScoringDimension, relative_value_report,
    score_relative_value,
};

fn company(id: &str, leverage: Option<f64>, oas_bp: Option<f64>) -> CompanyMetrics {
    let mut metrics = CompanyMetrics::new(id);
    metrics.attributes = Attributes::default().with_meta("gics_sector", "Energy");
    metrics.leverage = leverage;
    metrics.oas_bp = oas_bp;
    metrics
}

fn with_ev(mut metrics: CompanyMetrics, ev: f64, ebitda: Option<f64>) -> CompanyMetrics {
    metrics.enterprise_value = Some(ev);
    metrics.ebitda = ebitda;
    metrics
}

fn subject() -> CompanyMetrics {
    with_ev(company("SUBJ", Some(2.5), Some(300.0)), 1000.0, Some(100.0))
}

/// P1-P4 regress exactly as in `scoring_composite_is_standardized_residual`.
/// P5 has OAS and EV/EBITDA but no leverage. OUT is another sector. The
/// subject's own row is in the universe.
fn universe() -> Vec<CompanyMetrics> {
    let mut out = company("OUT", Some(1.0), Some(9_999.0));
    out.attributes = Attributes::default().with_meta("gics_sector", "Tech");
    vec![
        with_ev(company("P1", Some(1.0), Some(100.0)), 800.0, Some(100.0)),
        out,
        with_ev(company("P2", Some(2.0), Some(200.0)), 900.0, Some(100.0)),
        subject(),
        with_ev(company("P3", Some(3.0), Some(310.0)), 1200.0, Some(100.0)),
        with_ev(company("P4", Some(4.0), Some(380.0)), 500.0, None),
        with_ev(company("P5", None, Some(250.0)), 1100.0, Some(100.0)),
    ]
}

fn energy() -> PeerFilter {
    PeerFilter {
        gics_sectors: vec!["Energy".to_string()],
        ..Default::default()
    }
}

fn named(name: &str) -> MetricExtractor {
    MetricExtractor::Named(name.to_string())
}

fn spread_on_leverage(weight: f64) -> ScoringDimension {
    ScoringDimension {
        label: "Spread vs Leverage".to_string(),
        y_extractor: named("oas_bp"),
        x_extractor: Some(named("leverage")),
        weight,
        direction: ScoreDirection::HigherIsCheap,
    }
}

fn spread_level(weight: f64) -> ScoringDimension {
    ScoringDimension {
        label: "Spread Level".to_string(),
        y_extractor: named("oas_bp"),
        x_extractor: None,
        weight,
        direction: ScoreDirection::HigherIsRich,
    }
}

fn config(
    dimensions: Vec<ScoringDimension>,
    multiples: Vec<Multiple>,
) -> RelativeValueReportConfig {
    RelativeValueReportConfig {
        filter: energy(),
        period_basis: PeriodBasis::Ltm,
        dimensions,
        multiples,
    }
}

fn report(dimensions: Vec<ScoringDimension>) -> RelativeValueReport {
    relative_value_report(&subject(), &universe(), &config(dimensions, vec![]))
        .expect("valid request")
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} is not {expected}"
    );
}

#[test]
fn a_missing_positive_weight_dimension_withholds_the_composite() {
    let dimensions = vec![
        spread_on_leverage(2.0),
        ScoringDimension {
            label: "Unavailable PE".into(),
            y_extractor: MetricExtractor::Multiple(Multiple::Pe),
            ..spread_level(1.0)
        },
    ];
    let observed = report(dimensions.clone());
    assert!(observed.dimensions[0].signal.is_some());
    assert!(observed.composite.is_none());
    assert_eq!(
        observed.composite_excluded_reason,
        Some(CompositeExclusion::IncompleteDimensions)
    );
    let (peer_set, _) =
        PeerSet::from_universe(subject(), &universe(), &energy(), PeriodBasis::Ltm).unwrap();
    assert!(score_relative_value(&peer_set, &dimensions).is_err());
}

#[test]
fn table_holds_one_value_per_multiple_with_the_subject_first() {
    let report = relative_value_report(
        &subject(),
        &universe(),
        &config(
            vec![],
            vec![Multiple::SpreadPerTurn, Multiple::EvEbitda, Multiple::Pe],
        ),
    )
    .expect("valid request");

    assert_eq!(report.subject_id, CompanyId::new("SUBJ"));
    assert_eq!(report.period_basis, PeriodBasis::Ltm);
    assert_eq!(report.peer_count, 5);
    // OUT only: the subject's own universe row is not counted.
    assert_eq!(report.excluded_count, 1);

    let ids: Vec<_> = report.companies.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["SUBJ", "P1", "P2", "P3", "P4", "P5"]);
    let subjects: Vec<_> = report.companies.iter().map(|c| c.is_subject).collect();
    assert_eq!(subjects, [true, false, false, false, false, false]);

    // Columns in config order: OAS / leverage, EV / EBITDA, P/E (no inputs).
    assert_eq!(report.companies[0].values, [Some(120.0), Some(10.0), None]);
    assert_eq!(report.companies[1].values, [Some(100.0), Some(8.0), None]);
    // P4 has no EBITDA, P5 no leverage: only those cells are empty.
    assert_eq!(report.companies[4].values, [Some(95.0), None, None]);
    assert_eq!(report.companies[5].values, [None, Some(11.0), None]);

    // EV/EBITDA: peers 8, 9, 12, 11. Mean 10; deviations -2, -1, 2, 1;
    // sample variance 10/3. The subject's 10 is above 8 and 9: rank 2/4; z 0.
    let ev_ebitda = &report.multiples[1];
    assert_eq!(ev_ebitda.multiple, Multiple::EvEbitda);
    assert_eq!(ev_ebitda.subject_value, Some(10.0));
    let stats = ev_ebitda.peer_stats.as_ref().expect("four peer values");
    assert_eq!(stats.count, 4);
    close(stats.mean, 10.0);
    close(stats.median, 10.0);
    close(stats.std_dev, 1.8257418583505538);
    assert_eq!(ev_ebitda.percentile, Some(0.5));
    close(ev_ebitda.z_score.expect("peers differ"), 0.0);

    // No company has the P/E inputs.
    let pe = &report.multiples[2];
    assert_eq!(pe.multiple, Multiple::Pe);
    assert_eq!(pe.subject_value, None);
    assert_eq!(pe.peer_stats, None);
    assert_eq!(pe.percentile, None);
    assert_eq!(pe.z_score, None);

    assert_eq!(report.dimensions, []);
    assert_eq!(report.composite, None);
    assert_eq!(
        report.composite_excluded_reason,
        Some(CompositeExclusion::NoDimensions)
    );
}

#[test]
fn regression_dimension_matches_the_hand_calculation() {
    let report = report(vec![spread_on_leverage(1.0)]);
    let dim = &report.dimensions[0];

    assert_eq!(dim.label, "Spread vs Leverage");
    assert_eq!(dim.weight, 1.0);
    assert_eq!(dim.direction, ScoreDirection::HigherIsCheap);
    assert_eq!(dim.y, named("oas_bp"));
    assert_eq!(dim.x, Some(named("leverage")));
    assert_eq!(dim.subject_y, Some(300.0));
    assert_eq!(dim.subject_x, Some(2.5));

    // Y over all five peers, P5 included: 100, 200, 310, 380, 250.
    // Mean 248. Squared deviations 21904 + 2304 + 3844 + 17424 + 4 = 45480;
    // sample variance 11370. Three of five are at or below 300.
    let stats = dim.peer_stats.as_ref().expect("five peer values");
    assert_eq!(stats.count, 5);
    close(stats.mean, 248.0);
    close(stats.median, 250.0);
    close(stats.std_dev, 106.6302021005306);
    assert_eq!(stats.min, 100.0);
    assert_eq!(stats.max, 380.0);
    assert_eq!(dim.percentile, Some(0.6));
    close(dim.z_score.expect("peers differ"), 0.487666711453614);

    // The fit uses the four pairs. Means x 2.5, y 247.5; Sxx 5; Sxy 475;
    // Syy 45475. Slope 95, intercept 10, R^2 = 475^2 / (5 * 45475).
    // Fitted at 2.5: 247.5. Residual: 300 - 247.5 = 52.5.
    let regression = dim.regression.as_ref().expect("four pairs");
    close(regression.slope, 95.0);
    close(regression.intercept, 10.0);
    close(regression.r_squared, 0.9923034634414514);
    close(regression.fitted_value, 247.5);
    close(regression.residual, 52.5);
    assert_eq!(regression.n, 4);

    // Peer residuals -5, 0, 15, -10: squares sum 350, sample variance 350/3.
    close(dim.signal.expect("used"), 4.860555523805895);
    assert_eq!(dim.excluded_reason, None);

    assert!(report.companies.iter().any(|c| c.id.as_str() == "P5"));

    // Subject first, then peers with both metrics; P5 has no point.
    let expected = [
        ("SUBJ", 2.5, 300.0, 247.5),
        ("P1", 1.0, 100.0, 105.0),
        ("P2", 2.0, 200.0, 200.0),
        ("P3", 3.0, 310.0, 295.0),
        ("P4", 4.0, 380.0, 390.0),
    ];
    assert_eq!(dim.points.len(), expected.len());
    for (index, (point, (id, x, y, fitted))) in dim.points.iter().zip(expected).enumerate() {
        assert_eq!(point.company_id.as_str(), id);
        assert_eq!(point.is_subject, index == 0);
        assert_eq!(point.x, x);
        assert_eq!(point.y, y);
        close(point.fitted_y.expect("regression"), fitted);
    }
}

#[test]
fn used_dimensions_agree_exactly_with_the_score() {
    let dimensions = vec![
        spread_on_leverage(0.7),
        spread_on_leverage(0.0),
        spread_level(0.3),
    ];
    let report = relative_value_report(
        &subject(),
        &universe(),
        &config(dimensions.clone(), vec![Multiple::EvEbitda]),
    )
    .expect("valid request");
    let (peer_set, _) =
        PeerSet::from_universe(subject(), &universe(), &energy(), PeriodBasis::Ltm).unwrap();
    let score = score_relative_value(&peer_set, &dimensions).expect("usable dimensions");

    assert_eq!(report.composite.as_ref(), Some(&score));
    assert_eq!(report.composite_excluded_reason, None);
    assert_eq!(report.dimensions.len(), 3);

    let used: Vec<_> = report
        .dimensions
        .iter()
        .filter(|dim| dim.excluded_reason.is_none())
        .collect();
    assert_eq!(used.len(), score.dimensions.len());
    for (row, scored) in used.iter().zip(&score.dimensions) {
        assert_eq!(row.label, scored.label);
        assert_eq!(row.percentile, Some(scored.percentile));
        assert_eq!(row.z_score, Some(scored.z_score));
        assert_eq!(
            row.regression.as_ref().map(|reg| reg.residual),
            scored.regression_residual
        );
        assert_eq!(
            row.regression.as_ref().map(|reg| reg.r_squared),
            scored.r_squared
        );
        assert_eq!(row.weight, scored.weight);
    }

    // Four-pair OLS residual signal and inverted five-peer spread
    // z-score, weighted 70/30, with confidence from the OLS fit.
    close(used[0].signal.unwrap(), 4.860555523805895);
    close(used[1].signal.unwrap(), -0.487666711453614);
    close(used[1].z_score.unwrap(), 0.487666711453614);
    close(score.composite_score, 3.2560888532280425);
    close(score.confidence, 0.9923034634414514);
}

fn exclusion_of(
    subject: CompanyMetrics,
    peers: Vec<CompanyMetrics>,
    dim: ScoringDimension,
) -> RelativeValueDimension {
    let mut config = config(vec![dim], vec![]);
    config.filter = PeerFilter::default();
    relative_value_report(&subject, &peers, &config)
        .expect("valid request")
        .dimensions
        .remove(0)
}

#[test]
fn every_exclusion_reason_is_reported_with_no_signal() {
    let subject = || company("SUBJ", Some(2.5), Some(300.0));
    let fitted_peers = || {
        vec![
            company("P1", Some(1.0), Some(100.0)),
            company("P2", Some(2.0), Some(200.0)),
            company("P3", Some(3.0), Some(310.0)),
        ]
    };

    let zero = exclusion_of(subject(), fitted_peers(), spread_on_leverage(0.0));
    assert_eq!(zero.excluded_reason, Some(DimensionExclusion::ZeroWeight));
    assert_eq!(zero.signal, None);
    // Its figures are still there to draw.
    assert!(zero.regression.is_some());
    assert_eq!(zero.points.len(), 4);

    let no_subject = exclusion_of(
        company("SUBJ", Some(2.5), None),
        fitted_peers(),
        spread_on_leverage(1.0),
    );
    assert_eq!(
        no_subject.excluded_reason,
        Some(DimensionExclusion::NoSubjectValue)
    );
    assert_eq!(no_subject.signal, None);
    assert_eq!(no_subject.percentile, None);
    assert_eq!(no_subject.regression, None);
    // The peers are still plotted, without a line, and the subject is not.
    assert_eq!(no_subject.points.len(), 3);
    assert!(no_subject.points.iter().all(|p| !p.is_subject));
    assert!(no_subject.points.iter().all(|p| p.fitted_y.is_none()));

    let no_peers = exclusion_of(
        subject(),
        vec![company("P1", Some(1.0), None)],
        spread_level(1.0),
    );
    assert_eq!(
        no_peers.excluded_reason,
        Some(DimensionExclusion::NoPeerValues)
    );
    assert_eq!(no_peers.peer_stats, None);

    for peers in [
        vec![company("P1", None, Some(100.0))],
        vec![
            company("P1", None, Some(100.0)),
            company("P2", None, Some(100.0)),
        ],
    ] {
        let flat = exclusion_of(subject(), peers, spread_level(1.0));
        assert_eq!(flat.excluded_reason, Some(DimensionExclusion::NoDispersion));
        assert_eq!(flat.signal, None);
        assert!(flat.percentile.is_some());
        assert!(flat.peer_stats.is_some());
    }

    let no_x = exclusion_of(
        company("SUBJ", None, Some(300.0)),
        fitted_peers(),
        spread_on_leverage(1.0),
    );
    assert_eq!(no_x.excluded_reason, Some(DimensionExclusion::NoSubjectX));
    assert_eq!(no_x.subject_x, None);
    // It never falls back to the z-score it has.
    assert!(no_x.z_score.is_some());
    assert_eq!(no_x.signal, None);

    let too_few_pairs = exclusion_of(
        subject(),
        vec![
            company("P1", Some(1.0), Some(100.0)),
            company("P2", Some(2.0), Some(200.0)),
        ],
        spread_on_leverage(1.0),
    );
    assert_eq!(
        too_few_pairs.excluded_reason,
        Some(DimensionExclusion::RegressionUnusable)
    );
    assert_eq!(too_few_pairs.regression, None);
    assert!(too_few_pairs.points.iter().all(|p| p.fitted_y.is_none()));

    let flat_x = exclusion_of(
        subject(),
        vec![
            company("P1", Some(2.0), Some(100.0)),
            company("P2", Some(2.0), Some(200.0)),
            company("P3", Some(2.0), Some(310.0)),
        ],
        spread_on_leverage(1.0),
    );
    assert_eq!(
        flat_x.excluded_reason,
        Some(DimensionExclusion::RegressionUnusable)
    );

    // Peers exactly on y = 100x: the line is reported, the residual cannot
    // be standardized.
    let on_the_line = exclusion_of(
        subject(),
        vec![
            company("P1", Some(1.0), Some(100.0)),
            company("P2", Some(2.0), Some(200.0)),
            company("P3", Some(3.0), Some(300.0)),
        ],
        spread_on_leverage(1.0),
    );
    assert_eq!(
        on_the_line.excluded_reason,
        Some(DimensionExclusion::NoResidualDispersion)
    );
    assert_eq!(on_the_line.signal, None);
    close(on_the_line.regression.expect("fit").slope, 100.0);
}

#[test]
fn composite_is_none_while_the_table_still_has_values() {
    let request = config(vec![spread_on_leverage(0.0)], vec![Multiple::EvEbitda]);
    let all_zero = relative_value_report(&subject(), &universe(), &request).expect("valid request");
    assert_eq!(all_zero.composite, None);
    assert_eq!(
        all_zero.composite_excluded_reason,
        Some(CompositeExclusion::NoUsableDimension)
    );
    assert_eq!(all_zero.companies[0].values, [Some(10.0)]);
    assert_eq!(all_zero.multiples[0].percentile, Some(0.5));

    let unusable = report(vec![ScoringDimension {
        label: "Nobody has it".to_string(),
        y_extractor: MetricExtractor::Custom("missing".to_string()),
        x_extractor: None,
        weight: 1.0,
        direction: ScoreDirection::HigherIsCheap,
    }]);
    assert_eq!(unusable.composite, None);
    assert_eq!(
        unusable.composite_excluded_reason,
        Some(CompositeExclusion::NoUsableDimension)
    );
    assert_eq!(unusable.companies.len(), 6);
}

#[test]
fn composite_too_large_to_represent_leaves_the_table() {
    // Each z-score is about 1.4e308; their weighted sum overflows.
    let huge = company("SUBJ", None, Some(1e308));
    let peers = [
        company("P1", None, Some(1.0)),
        company("P2", None, Some(2.0)),
    ];
    let mut request = config(
        vec![spread_level(1.0), spread_level(1.0)],
        vec![Multiple::SpreadPerTurn],
    );
    request.filter = PeerFilter::default();
    let report = relative_value_report(&huge, &peers, &request).expect("valid request");
    assert_eq!(report.composite, None);
    assert_eq!(
        report.composite_excluded_reason,
        Some(CompositeExclusion::NonFiniteScore)
    );
    assert!(
        report
            .dimensions
            .iter()
            .all(|d| d.excluded_reason.is_none())
    );
}

#[test]
fn invalid_requests_are_errors() {
    let empty = config(vec![], vec![]);
    assert!(relative_value_report(&subject(), &universe(), &empty).is_err());
    for weight in [-1.0, f64::NAN, f64::INFINITY] {
        let request = config(vec![spread_level(weight)], vec![Multiple::EvEbitda]);
        assert!(relative_value_report(&subject(), &universe(), &request).is_err());
    }
}

#[test]
fn request_is_strict_and_filter_defaults_to_empty() {
    let request: RelativeValueReportConfig = serde_json::from_value(serde_json::json!({
        "period_basis": {"custom": "FY2025E"},
        "dimensions": [],
        "multiples": ["ev_ebitda"],
    }))
    .expect("filter may be omitted");
    let report = relative_value_report(&subject(), &universe(), &request).expect("valid request");
    // Every member but the subject is a peer, the other sector included.
    assert_eq!(report.peer_count, 6);
    assert_eq!(report.excluded_count, 0);
    assert_eq!(
        report.period_basis,
        PeriodBasis::Custom("FY2025E".to_string())
    );

    let error = serde_json::from_value::<RelativeValueReportConfig>(serde_json::json!({
        "period_basis": "ltm",
        "dimensions": [],
        "multiples": [],
        "guess": true,
    }))
    .expect_err("unknown field");
    assert!(error.to_string().contains("guess"));

    // A partial filter screens on the fields it names only.
    let partial: RelativeValueReportConfig = serde_json::from_value(serde_json::json!({
        "filter": {"gics_sectors": ["Energy"]},
        "period_basis": "ltm",
        "dimensions": [],
        "multiples": ["ev_ebitda"],
    }))
    .expect("a partial filter deserializes");
    let report = relative_value_report(&subject(), &universe(), &partial).expect("valid request");
    assert_eq!(report.peer_count, 5);
    assert_eq!(report.excluded_count, 1);

    let error = serde_json::from_value::<RelativeValueReportConfig>(serde_json::json!({
        "filter": {"rating": ["BB"]},
        "period_basis": "ltm",
        "dimensions": [],
        "multiples": ["ev_ebitda"],
    }))
    .expect_err("misspelt filter field");
    assert!(error.to_string().contains("rating"), "{error}");
}

#[test]
fn report_round_trips_through_json() {
    let report = report(vec![spread_on_leverage(1.0), spread_level(1.0)]);
    let json = serde_json::to_string(&report).expect("serialize");
    let back: RelativeValueReport = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, report);
    assert_eq!(
        serde_json::to_value(DimensionExclusion::NoResidualDispersion).expect("serialize"),
        "no_residual_dispersion"
    );
    assert_eq!(
        serde_json::to_value(CompositeExclusion::NoUsableDimension).expect("serialize"),
        "no_usable_dimension"
    );
}
