//! Reduced-form VAR example with one lag and no intercept. Equal bounds fix the first of
//! two forecast values at two while leaving the second unconstrained.

pub(super) fn var_analysis() -> crate::VarAnalysisSpec {
    crate::VarAnalysisSpec {
        x: vec![1., 1., 0., 0., 1.],
        model: crate::VarSpec {
            names: vec!["y".into()],
            lags: 1,
            intercept: false,
            horizon: 2,
        },
        diagnostic_lags: 2,
        bootstrap: None,
        conditions: Some(crate::VarConditions {
            restrictions: vec![crate::VarRestriction {
                weights: vec![1., 0.],
                lower: Some(2.),
                upper: Some(2.),
            }],
            simulation: None,
        }),
    }
}
