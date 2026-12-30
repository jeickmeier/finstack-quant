//! Panel dependence tests distinguish cancellation of signed correlations from their
//! absolute magnitudes on unbalanced calendars.
//! Exact-calendar pairing, residual dependence and alignment of saved panel fits.

use finstack_quant_econ::{
    Covariance, FeFit, FeSpec, PanelDependence, PanelIndex, fixed_effects, panel_dependence,
};

fn fit(entities: &[i32], periods: &[i32], x: &[f64], y: &[f64], time: bool) -> FeFit {
    let spec = FeSpec {
        names: vec!["x".into()],
        covariance: Covariance::Classical,
        level: 0.95,
        panel: PanelIndex {
            entities: entities.to_vec(),
            periods: periods.to_vec(),
            time_effects: time,
        },
    };
    fixed_effects(x, y, &spec).unwrap()
}

fn close(value: Option<f64>, expected: f64) {
    let actual = value.unwrap();
    assert!((actual - expected).abs() < 1e-10, "{actual} vs {expected}");
}

#[test]
fn signed_pairs_and_absolute_mean_capture_cancellation() {
    let fit = fit(
        &[5, 5, 5, 8, 8, 8, -1, -1, -1],
        &[1, 2, 3, 1, 2, 3, 1, 2, 3],
        &[1., -2., 1., 1., -2., 1., 1., -2., 1.],
        &[0., -2., 2., 0., -2., 2., 2., -2., 0.],
        false,
    );
    let test = panel_dependence(&fit).unwrap();
    assert_eq!(
        (test.entities, test.valid_pairs, test.excluded_pairs),
        (3, 3, 0)
    );
    assert!(test.reason.is_none());
    // Two opposite pairs and one identical pair, each with three periods.
    close(test.mean_correlation, -0.3333333333333333);
    close(test.mean_absolute_correlation, 1.);
    close(test.cd, -1.);
    close(test.p_value, 0.317310507862914);
    let saved: PanelDependence =
        serde_json::from_slice(&serde_json::to_vec(&test).unwrap()).unwrap();
    close(saved.cd, -1.);
}

#[test]
fn unbalanced_calendar_matches_r_plm_and_explicit_dummy_residuals() {
    let mut entities = [5, 5, 5, 5, 5, -4, -4, -4, -4, 8, 8, 8, 8, 99];
    let mut periods = [7, 1, 8, 0, -1, 1, 3, 7, 8, 0, 1, 7, 8, 10];
    let mut x = [1., -2., 1., 2., 1., 2., 8., 1., 0., 5., 1., 1., 3., 4.];
    let mut y = [0., -2., 2., 1., -7., 10., 4., 2., 1., 3., 5., 8., 1., 0.];
    // R 4.6.1 with plm 2.6-7. For the above columns in a data frame d:
    // d <- subset(d, entity != 99)
    // fit <- plm::plm(y ~ x, data=d, index=c("entity","period"),
    //                 model="within", effect="individual")
    // plm::pcdtest(fit, test="cd")   # z and two-sided p
    // plm::pcdtest(fit, test="rho")
    // plm::pcdtest(fit, test="absrho")
    // Independently check every overlap count and pair correlation:
    // d$e <- resid(lm(y ~ x + factor(entity), d))
    // pair <- combn(sort(unique(d$entity)), 2, function(ids) {
    //   m <- merge(subset(d,entity==ids[1]),subset(d,entity==ids[2]),by="period")
    //   c(nrow(m), cor(m$e.x,m$e.y))
    // })
    // cd <- sum(sqrt(pair[1,])*pair[2,])/sqrt(ncol(pair))
    // 2*pnorm(-abs(cd))
    for singleton in [13, 0] {
        let result = fit(&entities, &periods, &x, &y, false);
        assert_eq!(result.panel.singleton_rows, [singleton]);
        let test = panel_dependence(&result).unwrap();
        assert_eq!(test.pairs.len(), 3);
        for (pair, (left, right, count, rho)) in test.pairs.iter().zip([
            (-4, 5, 3, -0.910981089324637),
            (-4, 8, 3, 0.183126764343463),
            (5, 8, 4, -0.607301578058467),
        ]) {
            assert_eq!((pair.left, pair.right, pair.overlap), (left, right, count));
            close(pair.correlation, rho);
            assert!(pair.reason.is_none());
        }
        close(test.cd, -1.429105784123854);
        close(test.p_value, 0.152973831295634);
        close(test.mean_correlation, -0.445051967679880);
        close(test.mean_absolute_correlation, 0.567136477242189);
        entities.reverse();
        periods.reverse();
        x.reverse();
        y.reverse();
    }
}

#[test]
fn insufficient_and_constant_pairs_retain_descriptive_evidence() {
    let fit = fit(
        &[1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4],
        &[1, 2, 3, 1, 2, 3, 1, 2, 3, 3, 4, 5],
        &[1., -2., 1., 1., -2., 1., 0., 0., 0., 1., -2., 1.],
        &[0., -2., 2., 2., -2., 0., 0., 0., 0., 0., -2., 2.],
        false,
    );
    let test = panel_dependence(&fit).unwrap();
    assert_eq!((test.valid_pairs, test.excluded_pairs), (1, 5));
    close(test.mean_correlation, -1.);
    close(test.mean_absolute_correlation, 1.);
    assert_eq!(test.reason.as_deref(), Some("undefined_pairs"));
    assert!(test.cd.is_none() && test.p_value.is_none());
    let constant = &test.pairs[1];
    assert_eq!(constant.overlap, 3);
    assert_eq!(constant.reason.as_deref(), Some("constant_residuals"));
    let short = &test.pairs[2];
    assert_eq!(short.overlap, 1);
    assert_eq!(short.reason.as_deref(), Some("insufficient_overlap"));
    assert!(constant.correlation.is_none() && short.correlation.is_none());
}

#[test]
fn exact_fit_roundoff_has_no_residual_correlation() {
    let fit = fit(
        &[1, 1, 1, 1, 2, 2, 2, 2],
        &[1, 2, 3, 4, 1, 2, 3, 4],
        &[1., 2., 4., 7., 1., 2., 4., 7.],
        &[3., 6., 12., 21., 5., 8., 14., 23.],
        false,
    );
    assert!(fit.fit.negligible_residuals);
    let test = panel_dependence(&fit).unwrap();
    assert_eq!(test.pairs[0].reason.as_deref(), Some("constant_residuals"));
    assert_eq!(test.excluded_pairs, 1);
    assert!(test.mean_correlation.is_none() && test.mean_absolute_correlation.is_none());
    assert!(test.cd.is_none() && test.p_value.is_none());
}

#[test]
fn exact_fit_issuers_stay_excluded_when_outcome_units_change() {
    let entities = (0..11).flat_map(|id| [id; 3]).collect::<Vec<_>>();
    let periods = [1, 2, 3].repeat(11);
    let x = [1., 2., 3.].repeat(11);
    for scale in [1e-6, 1., 10., 1e6] {
        let mut y = x.clone();
        // Only this issuer has variation. Its residuals [1,-2,1] are
        // orthogonal to the common slope and entity effects.
        y[30..].copy_from_slice(&[2., 0., 4.]);
        y.iter_mut().for_each(|v| *v *= scale);
        let saved = fit(&entities, &periods, &x, &y, false);
        assert!(!saved.fit.negligible_residuals);
        let decoded: FeFit = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
        let report = panel_dependence(&decoded).unwrap();
        assert_eq!((report.valid_pairs, report.excluded_pairs), (0, 55));
        assert!(report.cd.is_none() && report.p_value.is_none());
        assert!(
            report
                .pairs
                .iter()
                .all(|p| p.reason.as_deref() == Some("constant_residuals"))
        );
    }
}

#[test]
fn residual_variation_must_be_resolved_on_the_common_dates_only() {
    let entities = [1, 1, 1, 1, 2, 2, 2, 2];
    let periods = [1, 2, 3, 4, 1, 2, 5, 6];
    let x = [1., 2., 3., 4.].repeat(2);
    // Residuals [1,1,-5,3] and [1,-1,-1,1] are both orthogonal to x.
    // Their common dates have constant first residual up to roundoff.
    let y = [2. + 1e-15, 3., -2., 7., 2., 1., 2., 5.];
    let report = panel_dependence(&fit(&entities, &periods, &x, &y, false)).unwrap();
    assert_eq!(report.pairs[0].overlap, 2);
    assert_eq!(
        report.pairs[0].reason.as_deref(),
        Some("constant_residuals")
    );
    let small = 1e-10;
    let y = [
        1. + small,
        2. - small,
        3. - small,
        4. + small,
        2.,
        1.,
        2.,
        5.,
    ];
    let report = panel_dependence(&fit(&entities, &periods, &x, &y, false)).unwrap();
    assert_eq!(report.valid_pairs, 1);
    close(report.mean_correlation, 1.);
}

#[test]
fn absorbed_dates_suppress_normal_inference() {
    let fit = fit(
        &[1, 1, 1, 2, 2, 2],
        &[1, 2, 3, 1, 2, 3],
        &[1., -2., 1., -1., 2., -1.],
        &[0., -2., 2., 0., 2., -2.],
        true,
    );
    let test = panel_dependence(&fit).unwrap();
    assert_eq!(test.reason.as_deref(), Some("time_effects"));
    close(test.mean_correlation, -1.);
    assert!(test.cd.is_none() && test.p_value.is_none());
}

#[test]
fn no_pairs_have_no_means_or_inference() {
    let fit = fit(
        &[1, 1, 1],
        &[1, 2, 3],
        &[1., -2., 1.],
        &[0., -2., 2.],
        false,
    );
    let test = panel_dependence(&fit).unwrap();
    assert!(test.pairs.is_empty());
    assert_eq!(test.reason.as_deref(), Some("too_few_entities"));
    assert!(test.mean_correlation.is_none() && test.mean_absolute_correlation.is_none());
    assert!(test.cd.is_none() && test.p_value.is_none());
}

#[test]
fn saved_fit_requires_original_sample_and_finite_residuals() {
    let mut fit = fit(
        &[5, 5, 5, 8, 8, 8, 9],
        &[1, 2, 3, 1, 2, 3, 1],
        &[1., -2., 1., 1., -2., 1., 1.],
        &[0., -2., 2., 2., -2., 0., 0.],
        false,
    );
    assert!(panel_dependence(&fit).is_ok());
    let upper = fit.fit.upper[0].take();
    assert!(panel_dependence(&fit).is_err());
    fit.fit.upper[0] = upper;
    fit.panel.time_effects = true;
    assert!(panel_dependence(&fit).is_err());
    fit.panel.time_effects = false;
    fit.periods[0] = 2;
    assert!(panel_dependence(&fit).is_err());
    fit.periods[0] = 1;
    fit.entities[0] = 9;
    assert!(panel_dependence(&fit).is_err());
    fit.entities[0] = 5;
    fit.residual_tolerances[0] = -1.;
    assert!(panel_dependence(&fit).is_err());
    fit.residual_tolerances[0] = f64::NAN;
    assert!(panel_dependence(&fit).is_err());
    fit.residual_tolerances[0] = 0.;
    fit.periods.pop();
    assert!(panel_dependence(&fit).is_err());
    fit.periods.push(3);
    fit.panel.entities = 3;
    assert!(panel_dependence(&fit).is_err());
    fit.panel.entities = 2;
    fit.panel.periods = 1;
    assert!(panel_dependence(&fit).is_err());
    fit.panel.periods = 3;
    assert!(panel_dependence(&fit).is_ok());
    fit.panel.singleton_rows[0] = 0;
    assert!(panel_dependence(&fit).is_err());
    fit.panel.singleton_rows[0] = 6;
    fit.panel.rows[0] = usize::MAX;
    fit.fit.rows[0] = usize::MAX;
    assert!(panel_dependence(&fit).is_err());
    fit.panel.rows[0] = 0;
    fit.fit.rows[0] = 0;
    fit.fit.residuals[4] = f64::INFINITY;
    assert!(panel_dependence(&fit).is_err());
}

#[test]
fn quadratic_pair_table_is_checked_before_allocation() {
    let entities: Vec<_> = (0..5_000).flat_map(|i| [i, i]).collect();
    let periods = [0, 1].repeat(5_000);
    let fit = fit(
        &entities,
        &periods,
        &[0., 1.].repeat(5_000),
        &[1., 2., 3., 5.].repeat(2_500),
        false,
    );
    let error = panel_dependence(&fit).unwrap_err();
    assert!(error.to_string().contains("workspace"));
}
