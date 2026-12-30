//! Quarterly X-11 adjustment example beginning in the first quarter of 2018. The additive
//! series uses a single candidate with one seasonal difference.

pub(super) fn seasonal_adjustment() -> crate::SeasonalSpec {
    crate::SeasonalSpec {
        y: vec![
            12., 15., 17., 14., 14., 17., 20., 16., 15., 19., 22., 18., 17., 20., 24., 19., 18.,
            23., 26., 21., 20., 25., 28., 23.,
        ],
        period: 4,
        start_year: 2018,
        start_period: 1,
        method: crate::SeasonalMethod::X11,
        transform: crate::SeasonalTransform::Additive,
        orders: vec![crate::SarimaOrder {
            p: 0,
            d: 0,
            q: 0,
            seasonal_p: 0,
            seasonal_d: 1,
            seasonal_q: 0,
        }],
        estimation: crate::SarimaMethod::Css,
        term: crate::SarimaTerm::None,
        search: crate::SarimaSearch::Grid,
        criterion: crate::SarimaCriterion::Aic,
        fixed: Some(crate::SarimaFixed {
            ar: vec![],
            ma: vec![],
            seasonal_ar: vec![],
            seasonal_ma: vec![],
            regression: vec![],
            constant: 0.,
            variance: 1.,
        }),
        interventions: vec![],
        calendar: None,
        x11: None,
        differencing: None,
        detect: None,
        horizon: 2,
        revise: false,
    }
}
pub(super) fn seasonal_reconstruction() -> crate::SeasonalReconstructionSpec {
    crate::SeasonalReconstructionSpec {
        scale: crate::SeasonalScale::Additive,
        trend: vec![20.],
        seasonal: vec![4.],
        irregular: vec![-1.],
        calendar: None,
    }
}
