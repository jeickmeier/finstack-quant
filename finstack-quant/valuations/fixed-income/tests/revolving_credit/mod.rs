//! Comprehensive revolving credit test suite.
//!
//! # Test Organization
//!
//! - `mc`: Monte Carlo pricing tests

pub mod mc;

mod analyst_coverage;
mod cashflows;
mod construction;
mod draw_option_cost;
pub mod error_propagation;
mod fixings;
pub mod metrics;
mod pricing;
mod review_fixes;
mod revolving_credit_acceptance;
mod revolving_credit_parity;
mod revolving_credit_properties;
mod test_pricing_review;
pub mod validation;
mod weighted_average_cost;

/// Exercise the same registry, capture selection and details used by host prices.
pub(crate) fn captured(
    facility: &finstack_quant_valuations_fixed_income::revolving_credit::RevolvingCredit,
    market: &finstack_quant_core::market_data::context::MarketContext,
    as_of: finstack_quant_core::dates::Date,
) -> (
    finstack_quant_valuations_core::results::RevolvingCreditValuationDetails,
    finstack_quant_models::capture::PathDataset,
) {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest};
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::results::ValuationDetails;
    let options = PricingOptions::default().with_capture(CaptureRequest {
        paths: Some(PathRequest::all()),
        tree: None,
    });
    let result = facility
        .price_with_metrics(market, as_of, &[], options)
        .unwrap_or_else(|e| panic!("stochastic pricing failed at {as_of}: {e}"));
    let Some(ValuationDetails::RevolvingCredit(details)) = result.details else {
        panic!("missing revolver details")
    };
    let capture = result.capture.expect("requested capture");
    assert!(capture.error.is_none(), "{:?}", capture.error);
    let paths = capture.paths.expect("captured dataset");
    assert!(paths.is_complete());
    (details, paths)
}
