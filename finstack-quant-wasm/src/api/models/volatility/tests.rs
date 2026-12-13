use super::sabr::*;

#[test]
fn sabr_params_equity_default_roundtrip() {
    let p = JsSabrParameters::equity_default();
    assert!((p.alpha() - 0.20).abs() < 1e-12);
    assert!((p.beta() - 1.0).abs() < 1e-12);
}
