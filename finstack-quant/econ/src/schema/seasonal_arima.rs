//! Gaussian AR(1) example using exact likelihood with the seasonal terms disabled. The
//! coefficient and innovation variance are fixed for a two-step forecast.

use crate::{
    SarimaCriterion, SarimaFixed, SarimaMethod, SarimaOrder, SarimaSearch, SarimaSpec, SarimaTerm,
};

pub(super) fn sarima() -> SarimaSpec {
    SarimaSpec {
        differencing: None,
        y: vec![3., 2., 1., 4.],
        x: vec![],
        future_x: vec![],
        orders: vec![SarimaOrder {
            p: 1,
            d: 0,
            q: 0,
            seasonal_p: 0,
            seasonal_d: 0,
            seasonal_q: 0,
        }],
        period: 1,
        method: SarimaMethod::Exact,
        term: SarimaTerm::None,
        search: SarimaSearch::Grid,
        criterion: SarimaCriterion::Aic,
        horizon: 2,
        level: 0.95,
        fixed: Some(SarimaFixed {
            ar: vec![0.5],
            ma: vec![],
            seasonal_ar: vec![],
            seasonal_ma: vec![],
            regression: vec![],
            constant: 0.,
            variance: 2.,
        }),
    }
}
