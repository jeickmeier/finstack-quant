use crate::fi::revolving_credit::RevolvingCredit;

/// Exercise the same registry, capture selection and details used by host prices.
pub(crate) fn captured(
    facility: &RevolvingCredit,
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
    // The named estimates are the details' two estimates, and the facility
    // value's standard error is also published as the `mc_stderr` measure.
    let estimates = result.estimates();
    assert_eq!(
        estimates.keys().copied().collect::<Vec<_>>(),
        ["pv", "draw_spread_attribution"]
    );
    assert_eq!(estimates["pv"].mean, result.value);
    assert_eq!(result.get_metric("mc_stderr"), estimates["pv"].stderr);
    let Some(ValuationDetails::RevolvingCredit(details)) = result.details else {
        panic!("missing revolver details")
    };
    let capture = result.capture.expect("requested capture");
    assert!(capture.error.is_none(), "{:?}", capture.error);
    let paths = capture.paths.expect("captured dataset");
    assert!(paths.is_complete());
    (details, paths)
}
