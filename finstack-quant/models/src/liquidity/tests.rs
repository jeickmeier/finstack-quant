use super::*;

fn profile(adv: f64) -> LiquidityProfile {
    LiquidityProfile::new("AC", 100.0, 99.9, 100.1, adv, 1.0, 0.0).expect("liquidity profile")
}

fn trade(profile: LiquidityProfile) -> TradeParams {
    TradeParams {
        quantity: 100_000.0,
        horizon_days: 5.0,
        daily_volatility: 0.02,
        profile,
        risk_aversion: None,
        reference_price: None,
    }
}

/// The calibrated model must assign less execution cost to a deeper market.
#[test]
fn uniform_impact_responds_to_avg_daily_volume() {
    let cost = |adv: f64| {
        let profile = profile(adv);
        AlmgrenChrissModel::from_profile(&profile, 0.02)
            .expect("calibrated model")
            .estimate_cost(&trade(profile))
            .expect("valid trade")
            .total_cost
    };
    let thin = cost(1e6);
    let deep = cost(1e9);
    assert!(
        (thin - deep).abs() > 0.0,
        "ADV must change the cost (thin {thin}, deep {deep})"
    );
    assert!(
        deep < thin,
        "a deeper market must cost less (thin {thin}, deep {deep})"
    );
}

/// The caller coefficients scale the ADV-derived calibration
/// multiplicatively, so doubling a coefficient doubles its component.
#[test]
fn uniform_impact_coefficients_scale_their_components() {
    let params = trade(profile(1e6));
    let model = AlmgrenChrissModel::from_profile(&params.profile, params.daily_volatility)
        .expect("calibrated model");
    let base = model.estimate_cost(&params).expect("valid trade");
    let scaled = AlmgrenChrissModel::new(2.0 * model.gamma(), model.eta(), model.delta())
        .expect("scaled model")
        .estimate_cost(&params)
        .expect("valid trade");
    assert!(
        (scaled.permanent_impact - 2.0 * base.permanent_impact).abs()
            <= 1e-9 * base.permanent_impact,
        "doubling the permanent coefficient must double the permanent cost"
    );
    assert!(
        (scaled.temporary_impact - base.temporary_impact).abs()
            <= 1e-9 * base.temporary_impact.abs().max(1.0),
        "the temporary component must be untouched"
    );
}
