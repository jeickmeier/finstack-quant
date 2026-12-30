//! Fixed effects checks against indicator regressions. Cases track original row order
//! through singleton pruning and cover repeated cells and disconnected panels.

use finstack_quant_econ::{Covariance, FeSpec, LinearSpec, PanelIndex, fixed_effects, linear};

const METHODS: [Covariance; 3] = [Covariance::Classical, Covariance::Cr0, Covariance::Cr1];

fn close(actual: f64, expected: f64) {
    let tolerance = 1e-10 * (1.0 + expected.abs());
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected}, got {actual}"
    );
}

fn spec(entities: &[i32], periods: &[i32], time_effects: bool) -> FeSpec {
    FeSpec {
        names: vec!["x".into()],
        panel: PanelIndex {
            entities: entities.to_vec(),
            periods: periods.to_vec(),
            time_effects,
        },
        covariance: Covariance::Classical,
        level: 0.95,
    }
}

#[test]
fn disconnected_unbalanced_panel_matches_explicit_indicators() {
    // A 3 × 3 block with one missing cell and a disjoint 2 × 3 block.
    // The periods are deliberately nonconsecutive and include negative IDs.
    let entities = [1, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4, 5, 5, 5];
    let periods = [-8, 2, 10, -8, 2, 10, -8, 2, 40, 42, 100, 40, 42, 100];
    let y = [3., 8., 5., 9., 4., 8., 4., 1., 6., 3., 9., 2., 7., 5.];
    let x1 = [2., 4., 6., 5., 7., 1., 4., 7., 1., 5., 3., 7., 6., 9.];
    let x2 = [5., 1., 3., 0., 2., 7., 6., 7., 4., 5., 1., 0., 8., 5.];
    let mut design = Vec::new();
    let mut explicit = Vec::new();
    for i in 0..y.len() {
        design.extend([x1[i], x2[i]]);
        explicit.extend([x1[i], x2[i]]);
        explicit.extend((1..=5).map(|unit| f64::from(unit == entities[i])));
        // Drop one date per connected component.
        explicit.extend([2, 10, 42, 100].map(|date| f64::from(date == periods[i])));
    }
    for covariance in METHODS {
        let mut fe = spec(&entities, &periods, true);
        fe.names.push("w".into());
        fe.covariance = covariance;
        let reference = linear(
            &explicit,
            &y,
            &LinearSpec {
                periods: None,
                names: (0..11).map(|i| format!("x{i}")).collect(),
                intercept: false,
                covariance,
                clusters: (covariance != Covariance::Classical).then(|| entities.to_vec()),
                other_clusters: None,
                weights: None,
                level: fe.level,
            },
        )
        .unwrap();
        let result = fixed_effects(&design, &y, &fe).unwrap();
        assert_eq!(result.panel.components, 2);
        assert_eq!(result.panel.entities, 5);
        assert_eq!(result.panel.periods, 6);
        assert_eq!(result.panel.absorbed_rank, 9);
        assert!(result.panel.iterations > 1);
        assert!(result.panel.max_relative_mean <= 1e-12);
        assert_eq!(result.fit.rank, 11);
        assert_eq!(result.fit.residual_df, 3);
        assert_eq!(result.fit.reference_df, reference.reference_df);
        assert_eq!(result.fit.cluster_count, reference.cluster_count);
        assert!(result.fit.leverage.is_none());
        assert_eq!(result.fit.names, fe.names);
        assert_eq!(result.fit.rows, (0..y.len()).collect::<Vec<_>>());
        for i in 0..2 {
            close(result.fit.coefficients[i], reference.coefficients[i]);
            for j in 0..2 {
                close(result.fit.covariance[i][j], reference.covariance[i][j]);
            }
        }
        for (&actual, expected) in result.fit.residuals.iter().zip(reference.residuals) {
            close(actual, expected);
        }
    }
    // The second column is a shift of the first by absorbed effects.
    // Loose projection tolerances can make the numerical design full rank.
    let dependent: Vec<_> = (0..y.len())
        .flat_map(|i| [x1[i], x1[i] + f64::from(periods[i] + entities[i])])
        .collect();
    let mut fe = spec(&entities, &periods, true);
    fe.names.push("dependent".into());
    assert!(fixed_effects(&dependent, &y, &fe).is_err());
}

#[test]
fn cascading_singletons_are_reported_in_original_row_order() {
    // Removing (3,3) and (4,4) makes unit 4 and then period 3 singletons.
    // Removing the chain leaves a 2 × 3 block.
    let entities = [3, 1, 1, 4, 2, 2, 1, 2, 1, 4];
    let periods = [3, 0, 1, 3, 0, 1, 2, 2, 3, 4];
    let x = [7., 1., 2., 9., 1., 1., 4., 2., 10., 20.];
    let y = [3., 2., 4., 2., 8., 3., 9., 1., 9., 4.];
    let mut fe = spec(&entities, &periods, true);
    fe.covariance = Covariance::Cr1;
    let original = fixed_effects(&x, &y, &fe).unwrap();
    assert_eq!(original.panel.singleton_rows, [0, 3, 8, 9]);
    assert_eq!(original.panel.rows, [1, 2, 4, 5, 6, 7]);
    assert_eq!(original.entities, [1, 1, 2, 2, 1, 2]);
    assert_eq!(original.periods, [0, 1, 0, 1, 2, 2]);
    let diagnostic = finstack_quant_econ::panel_dependence(&original).unwrap();
    assert_eq!(diagnostic.reason.as_deref(), Some("time_effects"));
    assert_eq!(diagnostic.pairs[0].overlap, 3);
    assert_eq!(original.fit.rows, original.panel.rows);
    assert_eq!(original.panel.absorbed_rank, 4);
    assert_eq!(original.fit.residual_df, 1);

    let permutation = [9, 4, 7, 0, 1, 2, 6, 8, 3, 5];
    let mut shuffled = spec(
        &permutation.map(|i| entities[i]),
        &permutation.map(|i| periods[i]),
        true,
    );
    shuffled.covariance = Covariance::Cr1;
    let other = fixed_effects(
        &permutation.map(|i| x[i]),
        &permutation.map(|i| y[i]),
        &shuffled,
    )
    .unwrap();
    close(original.fit.coefficients[0], other.fit.coefficients[0]);
    close(original.fit.covariance[0][0], other.fit.covariance[0][0]);
    assert_eq!(other.panel.singleton_rows, [0, 3, 7, 8]);
    for (i, &retained) in other.panel.rows.iter().enumerate() {
        let source = original
            .panel
            .rows
            .iter()
            .position(|&j| j == permutation[retained])
            .unwrap();
        close(other.fit.residuals[i], original.fit.residuals[source]);
    }
}

#[test]
fn entity_only_retains_unique_periods_and_removes_singleton_units() {
    let fe = spec(&[1, 1, 1, 2, 2, 2, 3], &[1, 10, 21, 3, 5, 8, 100], false);
    let x = [0., 1., 2., -1., 0., 1., 2.];
    let y = [11., 12., 15., 3., 5., 7., 0.];
    let result = fixed_effects(&x, &y, &fe).unwrap();
    assert_eq!(result.panel.absorbed_rank, 2);
    assert_eq!(result.panel.singleton_rows, [6]);
    assert_eq!(result.panel.periods, 6);
    assert_eq!(result.panel.iterations, 1);
    assert_eq!(result.fit.residual_df, 3);
    close(result.fit.coefficients[0], 2.);
    close(result.fit.covariance[0][0], 0.05555555555555555);
}

#[test]
fn rejects_unidentified_columns_and_invalid_samples_before_pruning() {
    let mut fe = spec(&[1, 1, 1, 2, 2, 2, 3, 3], &[1, 2, 3, 1, 2, 3, 1, 2], true);
    let y = [1., 2., 3., 1., 7., 3., 2., 3.];
    let x = [2., 4., 1., 0., 4., 3., 6., 1.];
    for absorbed in [
        [1.; 8],
        [1., 1., 1., 2., 2., 2., 3., 3.],
        [1., 2., 3., 1., 2., 3., 1., 2.],
        [3., 4., 5., 4., 5., 6., 5., 6.],
    ] {
        assert!(fixed_effects(&absorbed, &y, &fe).is_err());
    }
    assert!(fixed_effects(&x[..7], &y, &fe).is_err());
    fe.covariance = Covariance::Hc2;
    assert!(fixed_effects(&x, &y, &fe).is_err());
    fe.covariance = Covariance::Classical;
    fe.panel.periods[1] = 1;
    assert!(fixed_effects(&x, &y, &fe).is_err());
    fe.panel.periods[1] = 2;
    fe.panel.entities[7] = 4;
    let mut bad = y;
    bad[7] = f64::NAN;
    assert!(fixed_effects(&x, &bad, &fe).is_err());
    fe.panel.entities = (0..8).collect();
    assert!(fixed_effects(&x, &y, &fe).is_err());
}
