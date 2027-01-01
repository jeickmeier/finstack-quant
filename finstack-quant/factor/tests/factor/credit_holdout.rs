//! Independent fixed references for the sequential peel on a future period.

use std::collections::BTreeMap;

use finstack_quant_core::dates::create_date;
use finstack_quant_core::types::IssuerId;
use finstack_quant_factor::credit::calibration::{
    BetaShrinkage, BucketSizeThresholds, BucketWeighting, CorrelationRepairConfig,
    CovarianceStrategy, CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator,
    GenericFactorSeries, HistoryPanel, IssuerTagPanel, PanelFrequency, PanelSpace, VolModelChoice,
};
use finstack_quant_factor::credit::decomposition::{decompose_levels, decompose_period};
use finstack_quant_factor::credit::hierarchy::{
    AdderVolSource, BetaSource, CreditFactorModel, CreditHierarchySpec, GenericFactorSpec,
    HierarchyDimension, IssuerBetaPolicy, IssuerTags, ResidualUnavailable,
};
use time::Month;

#[test]
fn frozen_loadings_on_disjoint_months_and_measured_zero_in_the_peer_pool() {
    let config = CreditCalibrationConfig {
        policy: IssuerBetaPolicy::Dynamic {
            min_history: 3,
            overrides: BTreeMap::new(),
        },
        hierarchy: CreditHierarchySpec {
            levels: vec![HierarchyDimension::Rating],
        },
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![1] },
        allow_unit_beta_proxy: true,
        min_residual_peers: Some(5),
        allow_global_residual_proxy: true,
        bucket_weighting: BucketWeighting::Equal,
        beta_shrinkage: BetaShrinkage::None,
        use_returns_or_levels: PanelSpace::Returns,
        panel_frequency: PanelFrequency::Monthly,
        daily_calendar: None,
        vol_model: VolModelChoice::Sample,
        covariance_strategy: CovarianceStrategy::Diagonal,
        correlation_repair: CorrelationRepairConfig {
            max_iter: 200,
            tol: 1e-10,
            max_distance: 0.25,
        },
    };

    // FACTOR-013. The three monthly changes in bp are x + a v, where
    // x = [-1,0,1], v = [1,-2,1] are centered and orthogonal. The generic
    // slopes are one. In IG the multipliers a are [1,2], in HY [1,2,3].
    // Each LOO slope is a divided by the mean of the remaining multipliers.
    let mut spreads = BTreeMap::new();
    let mut tags = BTreeMap::new();
    for (name, rating, observations) in [
        ("A", "IG", [0.0100, 0.0100, 0.0098, 0.0100]),
        ("B", "IG", [0.0100, 0.0101, 0.0097, 0.0100]),
        ("C", "HY", [0.0100, 0.0100, 0.0098, 0.0100]),
        ("D", "HY", [0.0100, 0.0101, 0.0097, 0.0100]),
        ("E", "HY", [0.0110, 0.0112, 0.0106, 0.0110]),
        ("F", "NR", [0.0100, 0.0100, 0.0098, 0.0100]),
    ] {
        spreads.insert(IssuerId::new(name), observations.map(Some).to_vec());
        tags.insert(
            IssuerId::new(name),
            IssuerTags(BTreeMap::from([("rating".into(), rating.into())])),
        );
    }
    let inputs = CreditCalibrationInputs::from_panel(
        HistoryPanel {
            observation_cut: "New York close".into(),
            dates: vec![
                create_date(2024, Month::January, 31).unwrap(),
                create_date(2024, Month::February, 29).unwrap(),
                create_date(2024, Month::March, 31).unwrap(),
                create_date(2024, Month::April, 30).unwrap(),
            ],
            spreads,
        },
        IssuerTagPanel { tags },
        GenericFactorSeries {
            observation_cut: "New York close".into(),
            spec: GenericFactorSpec {
                name: "Generic".into(),
                series_id: "generic".into(),
            },
            values: vec![0.0050, 0.0049, 0.0049, 0.0050],
        },
        BTreeMap::new(),
    )
    .unwrap();
    let model = CreditCalibrator::new(config).calibrate(inputs).unwrap();

    // Inclusive factors are 1.5v and 2v, leaving residual multiples
    // [1/4, -1, 1/5, 0, -1]. Annualized sample volatility of v is 6 bp.
    // The tolerance covers decimal-to-bp rounding at 100 bp, differencing,
    // two centered slopes and annualization. All regressors vary by >=1 bp.
    const TOL: f64 = 5e-12;
    assert_eq!(model.issuer_betas.len(), 6);
    for (i, name, beta, vol) in [
        (0, "A", 0.5, 1.5),
        (1, "B", 2., 6.),
        (2, "C", 0.4, 1.2),
        (3, "D", 1., 0.),
        (4, "E", 2., 6.),
    ] {
        let row = &model.issuer_betas[i];
        assert_eq!(row.issuer_id.as_str(), name);
        assert_eq!(row.loadings[0].source, BetaSource::Fitted);
        assert!((row.betas.pc - 1.).abs() < TOL);
        assert_eq!(row.loadings[1].source, BetaSource::Fitted);
        assert!((row.loadings[1].raw_slope.unwrap() - beta).abs() < TOL);
        assert!((row.betas.levels[0] - beta).abs() < TOL);
        assert_eq!(row.adder_vol_source, AdderVolSource::FromHistory);
        assert!((row.adder_vol_annualized - vol).abs() < TOL);
    }

    // FACTOR-015. Only F is erased structurally. D qualifies even though
    // its measured volatility is zero. The five-name mean is 14.7 / 5 bp.
    assert_eq!(model.issuer_betas[3].adder_vol_annualized, 0.0);
    let singleton = &model.issuer_betas[5];
    assert_eq!(singleton.issuer_id.as_str(), "F");
    assert_eq!(singleton.loadings[1].source, BetaSource::UnitProxy);
    assert_eq!(
        singleton.loadings[1].reason.as_deref(),
        Some("no leave-one-out peers")
    );
    assert_eq!(
        singleton.adder_vol_source,
        AdderVolSource::GlobalPeerProxy {
            eligible_count: 5,
            reason: ResidualUnavailable::Singleton,
        }
    );
    assert!((singleton.adder_vol_annualized - 2.94).abs() < TOL);

    // May and June are both outside the calibration window. Generic moves
    // -2 bp, so the pre-bucket moves are [3,-2,-3,5,4,-6] bp. The three
    // bucket means are 0.5, 2 and -6. Apply the frozen LOO coefficients
    // to those inclusive means. D's out-of-sample residual is nonzero.
    let may = decompose_levels(
        &model,
        &BTreeMap::from([
            (IssuerId::new("A"), 0.0103),
            (IssuerId::new("B"), 0.0101),
            (IssuerId::new("C"), 0.0106),
            (IssuerId::new("D"), 0.0102),
            (IssuerId::new("E"), 0.0108),
            (IssuerId::new("F"), 0.0104),
        ]),
        0.0051,
        create_date(2024, Month::May, 31).unwrap(),
        None,
    )
    .unwrap();
    let june = decompose_levels(
        &model,
        &BTreeMap::from([
            (IssuerId::new("A"), 0.0104),
            (IssuerId::new("B"), 0.0097),
            (IssuerId::new("C"), 0.0101),
            (IssuerId::new("D"), 0.0105),
            (IssuerId::new("E"), 0.0110),
            (IssuerId::new("F"), 0.0096),
        ]),
        0.0049,
        create_date(2024, Month::June, 30).unwrap(),
        None,
    )
    .unwrap();
    let period = decompose_period(&may, &june).unwrap();
    assert!((period.d_generic + 2.).abs() < TOL);
    let buckets = &period.by_level[0].deltas;
    assert!((buckets["IG"] - 0.5).abs() < TOL);
    assert!((buckets["HY"] - 2.).abs() < TOL);
    assert!((buckets["NR"] + 6.).abs() < TOL);
    for (name, movement) in [
        ("A", 2.75),
        ("B", -3.),
        ("C", -3.8),
        ("D", 3.),
        ("E", 0.),
        ("F", 0.),
    ] {
        assert!((period.d_adder[&IssuerId::new(name)] - movement).abs() < TOL);
    }
}

#[test]
fn nearly_equal_residual_and_total_squares_preserve_negative_r_squared() {
    // In bp the decimal levels round to [100,101,99+d,100+d], d=2^-30.
    // The generic moves [-1,0,1] are orthogonal to [1,-2+d,1], giving
    // zero slope. RSS exceeds TSS by d²/3, so R² = -1/20752587070038343682.
    // Issuer B has changes [1-d,-2,1+d] and slope d. Its residuals are
    // [1,-2,1], giving R² = 1/3458764513820540929. Both tolerances allow
    // two binary64 rounding units on the respective exact ratios.
    let inputs = CreditCalibrationInputs::from_panel(
        HistoryPanel {
            observation_cut: "New York close".into(),
            dates: vec![
                create_date(2024, Month::January, 31).unwrap(),
                create_date(2024, Month::February, 29).unwrap(),
                create_date(2024, Month::March, 31).unwrap(),
                create_date(2024, Month::April, 30).unwrap(),
            ],
            spreads: BTreeMap::from([
                (
                    IssuerId::new("A"),
                    vec![
                        Some(0.01),
                        Some(0.0101),
                        Some(0.009900000000093133),
                        Some(0.010000000000093132),
                    ],
                ),
                (
                    IssuerId::new("B"),
                    vec![
                        Some(0.0105),
                        Some(0.010599999999906868),
                        Some(0.010399999999906867),
                        Some(0.0105),
                    ],
                ),
            ]),
        },
        IssuerTagPanel {
            tags: BTreeMap::new(),
        },
        GenericFactorSeries {
            observation_cut: "New York close".into(),
            spec: GenericFactorSpec {
                name: "Generic".into(),
                series_id: "generic".into(),
            },
            values: vec![0.0050, 0.0049, 0.0049, 0.0050],
        },
        BTreeMap::new(),
    )
    .unwrap();
    let model = CreditCalibrator::new(CreditCalibrationConfig {
        policy: IssuerBetaPolicy::Dynamic {
            min_history: 3,
            overrides: BTreeMap::new(),
        },
        hierarchy: CreditHierarchySpec { levels: vec![] },
        min_bucket_size_per_level: BucketSizeThresholds { per_level: vec![] },
        allow_unit_beta_proxy: false,
        min_residual_peers: None,
        allow_global_residual_proxy: false,
        bucket_weighting: BucketWeighting::Equal,
        beta_shrinkage: BetaShrinkage::None,
        use_returns_or_levels: PanelSpace::Returns,
        panel_frequency: PanelFrequency::Monthly,
        daily_calendar: None,
        vol_model: VolModelChoice::Sample,
        covariance_strategy: CovarianceStrategy::Diagonal,
        correlation_repair: CorrelationRepairConfig {
            max_iter: 200,
            tol: 1e-10,
            max_distance: 0.25,
        },
    })
    .calibrate(inputs)
    .unwrap();
    let restored = CreditFactorModel::from_json(&model.to_json().unwrap()).unwrap();
    for artifact in [&model, &restored] {
        let row = &artifact.issuer_betas[0];
        assert_eq!(row.betas.pc, 0.0);
        let quality = row.fit_quality.as_ref().unwrap();
        assert!((quality.r_squared + 4.818676325149625e-20).abs() < 1.21e-35);
        let positive = &artifact.issuer_betas[1];
        assert_eq!(positive.betas.pc, 9.313225746154785e-10);
        let quality = positive.fit_quality.as_ref().unwrap();
        assert!((quality.r_squared - 2.8912057932946783e-19).abs() < 9.64e-35);
        let counts = artifact.diagnostics.r_squared_histogram.as_ref().unwrap();
        assert_eq!(counts["(-inf,0.0)"], 1);
        assert_eq!(counts["[0.0,0.2)"], 1);
    }
}
