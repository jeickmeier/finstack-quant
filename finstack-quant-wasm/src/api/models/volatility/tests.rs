use super::sabr::*;

#[test]
fn sabr_params_retain_explicit_values() {
    let p = JsSabrParameters::from_inner(
        finstack_quant_models::volatility::sabr::SabrParameters::new(0.20, 1., 0.3, -0.2, None)
            .expect("checked parameters"),
    );
    assert!((p.alpha() - 0.20).abs() < 1e-12);
    assert!((p.beta() - 1.0).abs() < 1e-12);
}
