#[path = "../../../tests/variance_swap/market.rs"]
mod market;

use super::{VarianceSwap, compute_pv};
use finstack_quant_core::market_data::surfaces::{
    VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing::variance_observations::VariancePublication;
use market::build_market;
use time::macros::date;

#[test]
fn replication_rejects_incompatible_surface_contracts() {
    let as_of = date!(2025 - 01 - 02);
    let target = date!(2026 - 01 - 02);
    let mut swap = VarianceSwap::example().expect("swap");
    swap.vol_surface_id = "SPX-VOL".into();
    swap.start_date = date!(2025 - 01 - 03);
    swap.settlement_date = target;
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
                Some(&[10.0; 5]),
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
        let error = swap
            .seasoned_expected_variance(&invalid_market, as_of)
            .expect_err("Black replication requires unshifted Black strike surfaces");
        let message = error.to_string();
        assert!(message.contains("SPX-VOL"), "{message}");
        assert!(message.contains(expected), "{message}");
    }
}

#[test]
fn replication_rejects_more_than_a_million_option_evaluations() {
    let as_of = date!(2025 - 01 - 01);
    let mut swap = VarianceSwap::example().expect("swap");
    swap.start_date = date!(2025 - 01 - 02);
    swap.maturity = date!(2025 - 05 - 27);
    swap.settlement_date = swap.maturity;
    swap.publication = VariancePublication::released(as_of);
    assert_eq!(swap.observation_dates().expect("schedule").len(), 101);
    // Each of the 101 expiries adds 130 evaluations to the quoted strikes.
    let strikes: Vec<_> = (0..9_771).map(|i| 50.0 + 0.01 * f64::from(i)).collect();
    let row = vec![0.20; strikes.len()];
    let surface = VolSurface::builder("SPX-VOL")
        .expiries(&[0.25, 0.5])
        .secondary_values(&strikes)
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&row)
        .row(&row)
        .build()
        .expect("dense strike grid");
    let error = swap
        .value(&build_market(as_of).insert_surface(surface), as_of)
        .expect_err("replication work limit")
        .to_string();
    assert!(
        error.contains("(101 expiries x 9901 steps) exceeds cap 1000000"),
        "{error}"
    );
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

#[test]
fn strip_preserves_quote_clock_total_variation_on_forward_boundaries() {
    use finstack_quant_core::dates::{DayCount, VolatilityClock};
    let as_of = date!(2025 - 01 - 01);
    let mut swap = VarianceSwap::example().expect("swap");
    swap.start_date = date!(2025 - 01 - 02);
    swap.maturity = date!(2025 - 01 - 03);
    swap.settlement_date = swap.maturity;
    swap.publication = VariancePublication::released(as_of);
    let market = build_market(as_of);
    let surface = market.get_surface("SPX-VOL").expect("strike grid");
    let dated = |origin| {
        surface.as_ref().clone().with_expiry_clock(
            VolatilityClock::new(origin, DayCount::Act360, Default::default())
                .expect("quote clock"),
        )
    };
    let valid = market.clone().insert_surface(dated(as_of));
    // Independent erfc Black premiums on the forward-split refined strike
    // mesh, with 20% ACT/360 variation and 3% ACT/365F carry: one day of
    // quote-clock variance annualized at 252, 0.04 x 252/360 plus carry.
    // Both expiries are positive.
    let expected = swap
        .seasoned_expected_variance(&valid, as_of)
        .expect("mapped strip");
    assert!(
        (expected - 0.028_072_094_985_187_895).abs() < 1e-12,
        "{expected}"
    );
    let pv = swap.value(&valid, as_of).expect("dated PV");
    assert!((pv.amount() + 11_925.944_424_451_65).abs() < 1e-6, "{pv:?}");
    let stale = market.insert_surface(dated(date!(2024 - 12 - 31)));
    let err = swap
        .value(&stale, as_of)
        .expect_err("mismatched quote origin");
    assert!(err.to_string().contains("replication clock"), "{err}");

    // A roll before inception crosses no observations. A frozen grid dated
    // at the actual opening remains usable on the new time-to-expiry axis.
    let opening = date!(2024 - 12 - 31);
    swap.publication = VariancePublication::released(opening);
    let old_market = build_market(opening).insert_surface(dated(opening));
    let rolled = swap
        .theta_observed_state(&old_market, opening, as_of, swap.default_model())
        .expect("roll")
        .expect("held origin");
    let conditioned = old_market
        .condition_from(opening, as_of)
        .expect("held market");
    let rolled_pv = rolled.value(&conditioned, as_of).expect("held quote");
    assert!(
        (rolled_pv.amount() + 11_925.944_424_451_65).abs() < 1e-6,
        "{rolled_pv:?}"
    );
    assert!(swap.value(&conditioned, as_of).is_err());
}

#[test]
fn adjusted_history_settles_without_mixing_in_raw_spot() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    let start = date!(2025 - 01 - 02);
    let end = date!(2025 - 01 - 03);
    let mut swap = VarianceSwap::example().expect("swap");
    swap.start_date = start;
    swap.maturity = end;
    swap.settlement_date = end;
    swap.publication = VariancePublication::released(start);
    swap.publication.basis = "adjusted".into();
    let series = ScalarTimeSeries::new(
        "SPX",
        vec![(start, 50.0), (end, 50.0)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("series")
    .with_authority(swap.publication.authority())
    .expect("authority");
    let market = build_market(start).insert_series(series);
    assert_eq!(
        swap.get_historical_prices(&market, start)
            .expect("qualified opening"),
        [50.0]
    );
    let error = swap.value(&market, start).expect_err("raw live spot");
    assert!(error.to_string().contains("require raw equity levels"));
    assert!(
        swap.theta_observed_state(&market, start, end, swap.default_model())
            .is_err()
    );

    // Two identical adjusted closes realize zero. A receive swap pays
    // the full 4% strike on its USD 1 million variance notional.
    swap.publication.as_of = end;
    assert_eq!(
        swap.value(&market, end)
            .expect("adjusted settlement")
            .amount(),
        -40_000.0
    );
}

#[test]
fn replication_rejects_expiry_outside_surface_domain() {
    let as_of = date!(2025 - 01 - 02);
    let target = date!(2026 - 01 - 02);
    let mut swap = VarianceSwap::example().expect("swap");
    swap.vol_surface_id = "SPX-VOL".into();
    swap.start_date = date!(2025 - 01 - 03);
    swap.settlement_date = target;
    swap.maturity = target;
    let market = build_market(as_of);
    let base = market
        .get_surface("SPX-VOL")
        .expect("surface")
        .as_ref()
        .clone();
    let short_surface = VolSurface::from_grid(
        base.id(),
        &[0.1, 0.5],
        base.secondary_values(),
        &base.vols()[..2 * base.secondary_values().len()],
        VolGridOpts {
            secondary_axis: base.secondary_axis(),
            quote_type: base.quote_type(),
            interpolation_mode: base.interpolation_mode(),
        },
        None,
    )
    .expect("short-expiry surface");
    let market = market.insert_surface(short_surface);
    let error = compute_pv(&swap, &market, as_of)
        .expect_err("out-of-range expiry must error without clamping");
    let message = error.to_string();
    assert!(message.contains("out of bounds"), "{message}");
}
