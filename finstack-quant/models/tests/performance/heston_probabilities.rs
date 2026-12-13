//! Optional diagnostics for the bounded Heston scalar inversion.

use super::fourier_prices::{heston_price, initial_panels, select_cutoff};
use crate::types::{OptionContractParams, OptionType};
use crate::volatility::heston::HestonParams;
use serde_json::json;

#[test]
#[ignore = "export the independent Heston inversion reference panel"]
fn ccm_heston_probability_panel() -> Result<(), Box<dyn std::error::Error>> {
    let mut records = Vec::new();
    for (v0, kappa, sigma, rho, call, put) in [
        (0.04, 2.0, 0.5, -0.7, 8.252848982578, 6.292418962512),
        (0.0, 1.5, 0.4, -0.5, 6.122205138776, 4.161775118710),
        (0.04, 0.25, 0.8, 0.75, 6.120320340709, 4.159890320643),
    ] {
        let model = HestonParams::new(v0, kappa, 0.04, sigma, rho)?;
        let (cutoff, tail) = select_cutoff(&model, 1.0)?;
        let panels = initial_panels(&model, 1.0, 0.02, cutoff)?;
        for (option_type, reference) in [(OptionType::Call, call), (OptionType::Put, put)] {
            let contract = OptionContractParams {
                spot: 100.0,
                strike: 100.0,
                rate: 0.03,
                dividend_yield: 0.01,
                time_to_expiry: 1.0,
                option_type,
            };
            let price = heston_price(&contract, &model)?;
            let error = (price - reference).abs();
            assert!(error < 1e-10);
            records.push(json!({
                "contract": contract, "model": model, "cutoff": cutoff,
                "initial_panels": panels, "tail_bound": tail,
                "reference": reference, "price": price, "absolute_error": error,
            }));
        }
    }
    if let Some(path) = std::env::var_os("CCM_HESTON_NUMERICS_OUTPUT") {
        let report = json!({
            "schema": "ccm-heston-probabilities-v2",
            "reference": "MODELS-ANALYTIC-09 independent bounded inversion",
            "record_count": records.len(), "records": records,
        });
        std::fs::write(path, serde_json::to_vec_pretty(&report)?)?;
    }
    Ok(())
}
