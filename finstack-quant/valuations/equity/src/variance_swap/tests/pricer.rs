#[path = "../../../tests/variance_swap/market.rs"]
mod market;

use super::{VarianceSwap, compute_pv, spot_variance_to_date};
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_valuations_core::instruments::Instrument;
use market::build_market;
use time::macros::date;

#[test]
fn replication_rejects_incompatible_surface_contracts() {
    let as_of = date!(2025 - 01 - 02);
    let target = date!(2026 - 01 - 02);
    let mut swap = VarianceSwap::example().expect("swap");
    swap.vol_surface_id = "SPX-VOL".into();
    swap.start_date = as_of;
    swap.maturity = target;
    let market = build_market(as_of);
    let base = market
        .get_surface("SPX-VOL")
        .expect("surface")
        .as_ref()
        .clone();
    let incompatible = [
        (
            finstack_quant_valuations_test_support::volatility::relabel_quote_type(
                &base,
                VolQuoteType::Normal,
            )
            .expect("normal surface"),
            "black_lognormal",
        ),
        (
            VolSurface::from_grid(
                base.id(),
                base.expiries(),
                base.secondary_values(),
                base.vols(),
                VolGridOpts {
                    secondary_axis: base.secondary_axis(),
                    quote_type: VolQuoteType::ShiftedBlackLognormal,
                    interpolation_mode: base.interpolation_mode(),
                },
                Some(&[10.0; 4]),
            )
            .expect("shifted surface"),
            "black_lognormal",
        ),
        (
            VolSurface::from_grid(
                base.id(),
                base.expiries(),
                base.secondary_values(),
                base.vols(),
                VolGridOpts {
                    secondary_axis: VolSurfaceAxis::Tenor,
                    quote_type: base.quote_type(),
                    interpolation_mode: base.interpolation_mode(),
                },
                None,
            )
            .expect("tenor surface"),
            "strike",
        ),
    ];
    for (surface, expected) in incompatible {
        let invalid_market = market.clone().insert_surface(surface);
        let error = spot_variance_to_date(&swap, &invalid_market, as_of, target)
            .expect_err("Black replication requires unshifted Black strike surfaces");
        let message = error.to_string();
        assert!(message.contains("SPX-VOL"), "{message}");
        assert!(message.contains(expected), "{message}");
    }
}

#[test]
fn variance_swap_pricer_compute_pv_matches_instrument_value() {
    // Use as_of strictly before start_date so the swap has no past
    // observations; this exercises the pricer/instrument parity check
    // without requiring historical price data.
    let swap = VarianceSwap::example().expect("example swap");
    let as_of = date!(2023 - 12 - 31); // before example's start_date 2024-01-01
    let market = build_market(as_of);

    let via_pricer = compute_pv(&swap, &market, as_of).expect("pricer pv");
    let via_instrument = swap.value(&market, as_of).expect("instrument pv");

    assert_eq!(via_pricer, via_instrument);
}
