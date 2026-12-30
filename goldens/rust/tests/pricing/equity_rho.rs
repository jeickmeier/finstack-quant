//! The native Greeks provider against QuantLib.

use finstack_quant_goldens::pricing::resolve_market;
use finstack_quant_goldens::schema::GoldenFixture;
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};
use finstack_quant_valuations_core::instruments::{
    GreekBumps, OptionGreekKind, OptionGreeksProvider, OptionGreeksRequest,
};
use time::macros::date;

/// The native provider reports rho in currency per 1bp.
///
/// Reference: the QuantLib `spx_atm_call_1y` golden (AnalyticEuropeanEngine,
/// rho rescaled to per 1bp). Both sides use the same Black-Scholes-Merton
/// closed form, so the golden's own 1e-7 absolute tolerance applies.
#[test]
fn equity_option_native_rho_is_per_bp() {
    let fixture: GoldenFixture = serde_json::from_str(include_str!(
        "../../../data/pricing/quantlib/equity_option/spx_atm_call_1y_quantlib.json"
    ))
    .expect("golden fixture parses");
    let pricing = fixture.pricing().expect("pricing body");
    let envelope: InstrumentEnvelope =
        serde_json::from_value(pricing.instrument.clone()).expect("instrument envelope");
    let InstrumentJson::EquityOption(option) = envelope.instrument else {
        panic!("expected an equity option");
    };
    let market = resolve_market(&pricing.market).expect("market snapshot");
    let quantlib_rho = fixture.expected["rho"];

    let rho = option
        .option_greeks(
            &market,
            date!(2026 - 04 - 30),
            &OptionGreeksRequest {
                greek: OptionGreekKind::Rho,
                base_pv: None,
                bumps: GreekBumps::default(),
            },
        )
        .expect("native Greeks")
        .rho_bp
        .expect("native rho");
    assert!(
        (rho - quantlib_rho).abs() < 1e-7,
        "Native rho must be per 1bp: got {rho}, QuantLib {quantlib_rho}"
    );
}
