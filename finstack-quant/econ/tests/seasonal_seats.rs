//! SEATS decomposition checks distinguish endpoint weights for persistent and transitory
//! roots.
//! Direct controls from independent quadrature and stacked equations in reference/seasonal_seats.R.
use finstack_quant_econ::{
    SarimaCriterion, SarimaFixed, SarimaMethod, SarimaOrder, SarimaSearch, SarimaTerm,
    SeasonalMethod, SeasonalSpec, SeasonalTransform, seasonal_adjustment,
};

fn quarterly() -> SeasonalSpec {
    SeasonalSpec {
        y: vec![
            12., 15., 17., 14., 14., 17., 20., 16., 15., 19., 22., 18., 17., 20., 24., 19., 18.,
            23., 26., 21., 20., 25., 28., 23.,
        ],
        period: 4,
        start_year: 2018,
        start_period: 1,
        method: SeasonalMethod::Seats,
        transform: SeasonalTransform::Additive,
        orders: vec![SarimaOrder {
            p: 1,
            d: 1,
            q: 1,
            seasonal_p: 0,
            seasonal_d: 1,
            seasonal_q: 1,
        }],
        estimation: SarimaMethod::Css,
        term: SarimaTerm::None,
        search: SarimaSearch::Grid,
        criterion: SarimaCriterion::Aic,
        fixed: Some(SarimaFixed {
            ar: vec![0.65],
            ma: vec![-0.5],
            seasonal_ar: vec![],
            seasonal_ma: vec![-0.6],
            regression: vec![],
            constant: 0.,
            variance: 1.,
        }),
        interventions: vec![],
        calendar: None,
        detect: None,
        x11: None,
        differencing: None,
        horizon: 2,
        revise: false,
    }
}
fn compare(spec: &SeasonalSpec, expected: [f64; 5]) {
    let fit = seasonal_adjustment(spec).unwrap();
    assert_eq!(
        fit.method,
        Some(SeasonalMethod::Seats),
        "{:?}",
        fit.diagnostic
    );
    let c = fit.components.unwrap();
    let actual = [
        c.trend[0],
        c.seasonal[8],
        c.irregular[19],
        c.adjusted[23],
        c.trend[23],
    ];
    for (v, r) in actual.into_iter().zip(expected) {
        assert!((v - r).abs() < 2e-8, "{v} vs {r}");
    }
    assert_eq!(c.original.len(), spec.y.len());
    for (&v, &r) in c.original.iter().zip(&spec.y) {
        assert!((v - r).abs() < 2e-11, "{v} vs {r}");
    }
}

#[test]
fn persistent_and_transitory_ar_roots_have_distinct_endpoint_weights() {
    let mut spec = quarterly();
    compare(
        &spec,
        [
            14.245668553884153,
            -2.541441749516733,
            -0.06131156552488808,
            24.58544569753317,
            24.646853051381026,
        ],
    );
    spec.fixed.as_mut().unwrap().ar = vec![0.3];
    compare(
        &spec,
        [
            14.079421262313886,
            -2.523880485635742,
            -0.1191889058430834,
            24.603951469398897,
            24.690743015760887,
        ],
    );
    spec.fixed.as_mut().unwrap().ar = vec![-0.84];
    compare(
        &spec,
        [
            13.812824257255054,
            -2.668718451204249,
            -0.1109174119670345,
            24.775152833494026,
            24.786602743596006,
        ],
    );
    spec.orders[0].p = 2;
    spec.fixed.as_mut().unwrap().ar = vec![0., -0.81];
    compare(
        &spec,
        [
            13.769677195830663,
            -2.645697241096355,
            0.09172644558174987,
            24.772687466958985,
            24.728207270446063,
        ],
    );
}
#[test]
fn multiplicative_cross_lags_and_seasonal_root_clusters_match_quadrature() {
    let mut spec = quarterly();
    spec.orders[0].seasonal_p = 1;
    spec.fixed.as_mut().unwrap().seasonal_ar = vec![0.4096];
    compare(
        &spec,
        [
            13.881526909019401,
            -2.534977796092835,
            -0.005600507188682654,
            24.713550202655544,
            24.725029041316645,
        ],
    );
    spec.orders[0].p = 0;
    spec.fixed.as_mut().unwrap().ar.clear();
    compare(
        &spec,
        [
            13.77939537088731,
            -2.632239288068874,
            -0.009148118327325896,
            24.741036741386225,
            24.750764384209713,
        ],
    );
    spec.fixed.as_mut().unwrap().seasonal_ar = vec![-0.25];
    compare(
        &spec,
        [
            14.060334504453845,
            -2.524590017776432,
            -0.1382830037129606,
            24.606812780126294,
            24.697565450639086,
        ],
    );
}
#[test]
fn stationary_seasonal_ar_and_deterministic_terms_use_the_model_mean() {
    let mut spec = quarterly();
    spec.orders[0].d = 0;
    spec.term = SarimaTerm::Drift;
    spec.fixed.as_mut().unwrap().constant = 0.4;
    compare(
        &spec,
        [
            15.48210118558453,
            -2.687949195037824,
            0.1353778786263436,
            24.2552594243313,
            23.137796055385646,
        ],
    );
    spec.orders[0] = SarimaOrder {
        p: 0,
        d: 0,
        q: 0,
        seasonal_p: 1,
        seasonal_d: 0,
        seasonal_q: 0,
    };
    spec.term = SarimaTerm::Intercept;
    let fixed = spec.fixed.as_mut().unwrap();
    fixed.ar.clear();
    fixed.ma.clear();
    fixed.seasonal_ma.clear();
    fixed.seasonal_ar = vec![0.4096];
    fixed.constant = 10.6272;
    compare(
        &spec,
        [
            15.373579791653453,
            -2.457848712032158,
            0.2077185017024726,
            23.249228070184916,
            22.500126350356854,
        ],
    );
}
#[test]
fn moving_average_longer_than_difference_keeps_its_polynomial_tail() {
    let mut spec = quarterly();
    spec.orders[0].p = 0;
    spec.orders[0].q = 2;
    let fixed = spec.fixed.as_mut().unwrap();
    fixed.ar.clear();
    fixed.ma = vec![-0.5, 0.05];
    compare(
        &spec,
        [
            13.963547715734359,
            -2.513556680207439,
            -0.1271805621282251,
            24.62808772098592,
            24.74391637101787,
        ],
    );
}

#[test]
fn stationary_model_without_seasonal_poles_reports_failed_extraction() {
    let mut spec = quarterly();
    spec.orders[0].seasonal_d = 0;
    let result = seasonal_adjustment(&spec).unwrap();
    assert!(result.method.is_none());
    assert!(result.components.is_none());
    assert!(result.diagnostic.unwrap().contains("seasonal pole"));
}

#[test]
fn monthly_ar_signals_match_the_independent_twelve_period_solve() {
    let mut spec = quarterly();
    spec.period = 12;
    spec.y = vec![
        24., 21., 25., 30., 28., 29., 32., 35., 26., 24., 19., 27., 25., 23., 26., 32., 28., 30.,
        33., 34., 29., 26., 21., 30., 27., 25., 27., 34., 31., 33., 36., 38., 32., 28., 23., 31.,
        28., 26., 30., 35., 31., 35., 38., 39., 34., 29., 25., 32.,
    ];
    compare(
        &spec,
        [
            26.375782334637155,
            0.3605101987601026,
            -0.5123678152904324,
            29.798556812583293,
            29.516_041_814_618_31,
        ],
    );
}

#[test]
fn inadmissible_component_after_ar_allocation_is_reported() {
    let mut spec = quarterly();
    let fixed = spec.fixed.as_mut().unwrap();
    fixed.ma = vec![-0.4];
    fixed.seasonal_ma = vec![0.8];
    let result = seasonal_adjustment(&spec).unwrap();
    assert!(result.components.is_none());
    assert!(result.method.is_none());
    assert!(
        result
            .diagnostic
            .unwrap()
            .contains("negative canonical irregular variance")
    );
}
