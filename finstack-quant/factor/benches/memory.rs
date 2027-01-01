//! Peak heap and allocation counts of the largest `factor_model_scale` cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-factor
//! ```

use std::cell::Cell;

use finstack_quant_factor::FactorCovarianceMatrix;
use finstack_quant_factor::credit::calibration::{
    CreditCalibrationConfig, CreditCalibrationInputs, CreditCalibrator,
};
use finstack_quant_factor::credit::decomposition::{LevelsAtDate, decompose_levels};
use finstack_quant_factor::credit::hierarchy::CreditFactorModel;
use finstack_quant_test_utils::memory;

#[path = "support/covariance.rs"]
mod covariance;
#[path = "support/credit_book.rs"]
mod credit_book;
#[path = "support/sensitivity.rs"]
mod sensitivity;

use covariance::{factor_ids, psd_matrix};
use credit_book::{ISSUER_COUNTS, MONTHS, credit_config, credit_inputs};
use sensitivity::zero_sensitivity_matrix;

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

/// Input that the measured call consumes, as the timed case does.
fn owned<T>(input: T) -> Cell<Option<T>> {
    Cell::new(Some(input))
}

fn take<T>(input: &Cell<Option<T>>) -> T {
    input.take().expect("each input is used once")
}

fn levels(model: &CreditFactorModel, inputs: &CreditCalibrationInputs) -> LevelsAtDate {
    let generic = *inputs.generic_factor.values.last().expect("generic values");
    decompose_levels(model, &inputs.as_of_spreads, generic, inputs.as_of, None)
        .expect("decompose levels")
}

fn main() {
    let [.., issuers] = ISSUER_COUNTS;
    let book = format!("{issuers}x{MONTHS}x3");

    memory::report(
        "scaling_covariance_construction/200",
        || owned((factor_ids(200), psd_matrix(200))),
        |input| {
            let (ids, data) = take(input);
            FactorCovarianceMatrix::new(ids, data).expect("covariance matrix")
        },
    );
    memory::report(
        &format!("scaling_calibration/full_sample_globally_off/{book}"),
        || owned(credit_inputs(issuers, MONTHS, 3)),
        |input| {
            CreditCalibrator::new(credit_config(3))
                .calibrate(take(input))
                .expect("calibrate book")
        },
    );
    memory::report(
        &format!("scaling_calibration_json/{book}"),
        || {
            serde_json::to_string(&(credit_config(3), credit_inputs(issuers, MONTHS, 3)))
                .expect("serialize request")
        },
        |wire| {
            let (config, inputs): (CreditCalibrationConfig, CreditCalibrationInputs) =
                serde_json::from_str(wire).expect("decode request");
            CreditCalibrator::new(config)
                .calibrate(inputs)
                .expect("calibrate book")
        },
    );
    memory::report(
        &format!("scaling_decompose_levels/{book}"),
        || {
            let inputs = credit_inputs(issuers, MONTHS, 3);
            let model = CreditCalibrator::new(credit_config(3))
                .calibrate(inputs.clone())
                .expect("calibrate book");
            // The timed model has already made its one-time check.
            levels(&model, &inputs);
            (model, inputs)
        },
        |(model, inputs)| levels(model, inputs),
    );
    memory::report(
        "scaling_sensitivity_matrix/zeros/5000x50",
        || (),
        |()| zero_sensitivity_matrix(5_000, 50),
    );
}
