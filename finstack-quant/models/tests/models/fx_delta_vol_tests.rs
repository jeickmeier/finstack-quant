//! Independent premium-unadjusted forward-delta strikes from Python NormalDist
//! inverse Gaussian quantiles. EUR/USD forwards use spot 1.10 and 3% / 1%
//! continuous curves. Quote tolerances cover binary64 interpolation error.
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::surfaces::{
    FxDeltaVolSurface, VolInterpolationMode, interpolate_fx_wing_vols,
};
use finstack_quant_core::money::fx::CurrencyPair;
use finstack_quant_models::volatility::{VolBoundary, VolPoint};
use finstack_quant_models::volatility::{
    VolSource, delta_to_strike, get_fx_delta_pillar_vols, get_fx_delta_vol,
    get_surface_vol_clamped, materialize_fx_delta_surface, strike_to_delta,
};
use std::sync::Arc;

fn eurusd_pair() -> CurrencyPair {
    CurrencyPair::new(Currency::EUR, Currency::USD).expect("EUR/USD pair must be valid")
}

fn build_surface_3pt(
    id: &str,
    expiries: &[f64],
    atm_vols: &[f64],
    rr_25d: &[f64],
    bf_25d: &[f64],
) -> FxDeltaVolSurface {
    FxDeltaVolSurface::from_params(
        finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
            id: id.into(),
            pair: eurusd_pair(),
            expiries: expiries.to_vec(),
            atm_vols: atm_vols.to_vec(),
            rr_25d: rr_25d.to_vec(),
            bf_25d: bf_25d.to_vec(),
            rr_10d: None,
            bf_10d: None,
            expiry_clock: None,
        },
    )
    .expect("3-point FX delta surface must validate")
}

fn delta_surface_5pt() -> FxDeltaVolSurface {
    FxDeltaVolSurface::from_params(
        finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
            id: "EURUSD-VOL".into(),
            pair: eurusd_pair(),
            expiries: vec![0.5, 1.0],
            atm_vols: vec![0.10, 0.11],
            rr_25d: vec![0.01, 0.015],
            bf_25d: vec![0.002, 0.003],
            rr_10d: Some(vec![0.02, 0.028]),
            bf_10d: Some(vec![0.004, 0.006]),
            expiry_clock: None,
        },
    )
    .expect("5-point FX delta surface must validate")
}

#[test]
fn five_point_smile_evaluates_and_clamps_wings() {
    let delta_surface = delta_surface_5pt();
    let fwd_05 = 1.1110551837925848;
    let fwd_10 = 1.1222214740294314;
    let materialized = materialize_fx_delta_surface(
        &delta_surface,
        &[fwd_05, fwd_10],
        VolInterpolationMode::Vol,
        "FX-STRIKES",
        1e-3,
    )
    .expect("materialization must succeed");
    assert_eq!(materialized.expiries(), &[0.5, 1.0]);
    assert_eq!(materialized.interpolation_mode(), VolInterpolationMode::Vol);

    let pillars_1y = get_fx_delta_pillar_vols(&delta_surface, 1).expect("pillar vols at t=1");
    let [atm, sp25, sc25, sp10, sc10] = [0.11, 0.1055, 0.1205, 0.102, 0.130];

    for (actual, expected) in [
        pillars_1y.atm,
        pillars_1y.put_25d,
        pillars_1y.call_25d,
        pillars_1y.put_10d.expect("10d put"),
        pillars_1y.call_10d.expect("10d call"),
    ]
    .iter()
    .zip([atm, sp25, sc25, sp10, sc10])
    {
        assert!((actual - expected).abs() < 1e-12);
    }
    let k_p10 = 0.9898458254187511;
    let k_p25 = 1.0509732463617973;
    let k_atm = 1.1290314934841947;
    let k_c25 = 1.2261097100721072;
    let k_c10 = 1.3369112063681468;
    for (call, delta, vol, strike) in [
        (false, 0.1, sp10, k_p10),
        (false, 0.25, sp25, k_p25),
        (true, 0.25, sc25, k_c25),
        (true, 0.1, sc10, k_c10),
    ] {
        assert!(
            (delta_to_strike(call, delta, fwd_10, vol, 1.0, 1e-3).unwrap() - strike).abs() < 1e-12
        );
    }
    for &(k, expected) in &[
        (k_p10, sp10),
        (k_p25, sp25),
        (k_atm, atm),
        (k_c25, sc25),
        (k_c10, sc10),
    ] {
        let got = get_fx_delta_vol(&delta_surface, 1.0, k, fwd_10, VolBoundary::Flat, 1e-3)
            .expect("direct vol at pillar")
            .sigma;
        assert!((got - expected).abs() < 1e-12);
        let mat_got =
            get_surface_vol_clamped(&materialized, 1.0, k).expect("valid volatility lookup");
        assert!((mat_got - expected).abs() < 1e-12);
    }

    // Flat wing extrapolation outside extreme 10d strikes.
    let far_down = get_fx_delta_vol(
        &delta_surface,
        1.0,
        0.49492291270937555,
        fwd_10,
        VolBoundary::Flat,
        1e-3,
    )
    .expect("downside wing")
    .sigma;
    let far_up = get_fx_delta_vol(
        &delta_surface,
        1.0,
        2.4064401714626644,
        fwd_10,
        VolBoundary::Flat,
        1e-3,
    )
    .expect("upside wing")
    .sigma;
    assert!((far_down - sp10).abs() < 1e-12);
    assert!((far_up - sc10).abs() < 1e-12);
}

#[test]
fn three_point_smile_evaluates_and_roundtrips_delta() {
    let delta_surface = build_surface_3pt("EURUSD-VOL-3PT", &[1.0], &[0.12], &[0.01], &[0.002]);
    let forward = 1.12;
    let pillars = get_fx_delta_pillar_vols(&delta_surface, 0).expect("3-pt pillars");
    assert!(pillars.put_10d.is_none() && pillars.call_10d.is_none());
    let [atm, sp25, sc25] = [0.12, 0.117, 0.127];
    for (actual, expected) in [pillars.atm, pillars.put_25d, pillars.call_25d]
        .iter()
        .zip([atm, sp25, sc25])
    {
        assert!((actual - expected).abs() < 1e-12);
    }
    let k_p25 = 1.0421208177371493;
    let k_atm = 1.1280931001985524;
    let k_c25 = 1.2300482344087535;
    assert!(
        (delta_to_strike(false, 0.25, forward, sp25, 1.0, 1e-3).unwrap() - k_p25).abs() < 1e-12
    );
    assert!((delta_to_strike(true, 0.25, forward, sc25, 1.0, 1e-3).unwrap() - k_c25).abs() < 1e-12);
    assert!(
        (strike_to_delta(false, k_p25, forward, sp25, 1.0).expect("put delta") - 0.25).abs() < 1e-9
    );
    assert!(
        (strike_to_delta(true, k_c25, forward, sc25, 1.0).expect("call delta") - 0.25).abs() < 1e-9
    );

    let vol_put = get_fx_delta_vol(&delta_surface, 1.0, k_p25, forward, VolBoundary::Flat, 1e-3)
        .expect("put 25d vol")
        .sigma;
    let vol_atm = get_fx_delta_vol(&delta_surface, 1.0, k_atm, forward, VolBoundary::Flat, 1e-3)
        .expect("atm vol")
        .sigma;
    let vol_call = get_fx_delta_vol(&delta_surface, 1.0, k_c25, forward, VolBoundary::Flat, 1e-3)
        .expect("call 25d vol")
        .sigma;
    assert!((vol_put - sp25).abs() < 1e-12);
    assert!((vol_atm - atm).abs() < 1e-12);
    assert!((vol_call - sc25).abs() < 1e-12);
}

#[test]
fn strict_expiry_bounds_and_singleton_expiry_behavior() {
    let multi = build_surface_3pt(
        "EURUSD-BOUNDS",
        &[0.5, 1.0],
        &[0.10, 0.12],
        &[0.01, 0.015],
        &[0.002, 0.003],
    );
    let forward = 1.10;
    assert!(get_fx_delta_vol(&multi, 0.5, 0.01, forward, VolBoundary::Strict, 1e-3).is_err());
    assert!(get_fx_delta_vol(&multi, 0.5, 1.10, forward, VolBoundary::Flat, 1e-3).is_ok());
    assert!(get_fx_delta_vol(&multi, 1.0, 1.10, forward, VolBoundary::Flat, 1e-3).is_ok());
    assert!(get_fx_delta_vol(&multi, 0.49, 1.10, forward, VolBoundary::Flat, 1e-3).is_err());
    assert!(get_fx_delta_vol(&multi, 1.01, 1.10, forward, VolBoundary::Flat, 1e-3).is_err());

    let vol_source = VolSource::FxDelta(Arc::new(multi));
    // Clamped lookup extrapolates strike flat beyond wings, but still enforces strict expiry bounds.
    assert!(
        vol_source
            .quote(
                VolPoint::FxDelta {
                    expiry: 0.5,
                    strike: 0.10,
                    forward,
                    delta_rel_tol: 1e-3
                },
                VolBoundary::Flat
            )
            .is_ok()
    );
    assert!(
        vol_source
            .quote(
                VolPoint::FxDelta {
                    expiry: 0.49,
                    strike: 1.10,
                    forward,
                    delta_rel_tol: 1e-3
                },
                VolBoundary::Flat
            )
            .is_err()
    );
    assert!(
        vol_source
            .quote(
                VolPoint::FxDelta {
                    expiry: 1.01,
                    strike: 1.10,
                    forward,
                    delta_rel_tol: 1e-3
                },
                VolBoundary::Flat
            )
            .is_err()
    );

    let single = build_surface_3pt("EURUSD-SINGLE", &[1.0], &[0.12], &[0.01], &[0.002]);
    assert!(get_fx_delta_vol(&single, 1.0, 1.10, forward, VolBoundary::Flat, 1e-3).is_ok());
    assert!(get_fx_delta_vol(&single, 0.99, 1.10, forward, VolBoundary::Flat, 1e-3).is_err());
    assert!(get_fx_delta_vol(&single, 1.01, 1.10, forward, VolBoundary::Flat, 1e-3).is_err());
}

#[test]
fn midpoint_cancellation_and_extreme_scalar_delta_checks() {
    // 5 * 2^-55 cancellation test across tight bracket around 0.125 (= 2^-3, ulp = 2^-55).

    let t0 = 0.125;
    let t1 = 0.12500000000000022;
    let t_query = 0.12500000000000014;
    let atm0 = 0.10;
    let atm1 = 0.18;
    let surface = build_surface_3pt(
        "EURUSD-CANCEL",
        &[t0, t1],
        &[atm0, atm1],
        &[0.0, 0.0],
        &[0.0, 0.0],
    );
    let expected_atm = 0.15;
    let forward = 1.25;
    let k_dns = 1.2517590490414747;
    let got = get_fx_delta_vol(&surface, t_query, k_dns, forward, VolBoundary::Flat, 1e-3)
        .expect("tight bracket interp")
        .sigma;
    assert!((got - expected_atm).abs() < 1e-15);

    // Extreme put tail (|delta_p| = 1e-20) round-trips cleanly within tolerance.
    let k_tail = delta_to_strike(false, 1e-20, 1.0, 0.2, 1.0, 1e-3).expect("deep tail put strike");
    let d_tail = strike_to_delta(false, k_tail, 1.0, 0.2, 1.0).expect("deep tail put delta");
    assert!((d_tail - 1e-20).abs() / 1e-20 < 1e-3);

    // Tiny vol*sqrt(T) = 1e-17 fails delta-roundtrip tolerance when K collapses to F.
    assert!(delta_to_strike(true, 0.25, 1.0, 1e-17, 1.0, 1e-3).is_err());

    // Extreme small forward & large std dev (F = 1e-300, w = 40, put 0.50) avoids overflow/underflow.
    let k_scaled =
        delta_to_strike(false, 0.5, 1e-300, 40.0, 1.0, 1e-3).expect("extreme forward strike");
    assert!(k_scaled.is_finite() && k_scaled > 0.0);
    let d_scaled =
        strike_to_delta(false, k_scaled, 1e-300, 40.0, 1.0).expect("extreme forward delta");
    assert!((d_scaled - 0.5).abs() < 1e-12);
}

#[test]
fn crossed_interior_bracket_fails_smile_monotonicity() {
    // At t0 = 1.0: 0.5*(1.08^2 - 0.60^2)*1 = 0.3888 < 0.67449*0.60 = 0.4047 (monotone).
    // At t1 = 3.0: 0.5*(0.28^2 - 0.10^2)*3 = 0.1026 < 0.67449*0.10*sqrt(3) = 0.1168 (monotone).
    // At t  = 2.0: 0.5*(0.68^2 - 0.35^2)*2 = 0.3399 > 0.67449*0.35*sqrt(2) = 0.3338 (K_c25 <= K_atm crossed).
    let surface = build_surface_3pt(
        "EURUSD-CROSSED-MID",
        &[1.0, 3.0],
        &[1.08, 0.28],
        &[0.0, 0.0],
        &[-0.48, -0.18],
    );
    let fwd = 1.0;
    assert!(get_fx_delta_vol(&surface, 1.0, 1.0, fwd, VolBoundary::Flat, 1e-3).is_ok());
    assert!(get_fx_delta_vol(&surface, 3.0, 1.0, fwd, VolBoundary::Flat, 1e-3).is_ok());
    assert!(get_fx_delta_vol(&surface, 2.0, 1.0, fwd, VolBoundary::Flat, 1e-3).is_err());
}

#[test]
fn materialized_strike_union_does_not_coalesce_close_strikes() {
    let surface = build_surface_3pt(
        "EURUSD-UNION",
        &[1.0, 2.0],
        &[0.10, 0.10],
        &[0.0, 0.0],
        &[0.0, 0.0],
    );
    let fwd0 = 1.0;
    // Choose fwd1 so K_atm(2.0) differs from K_atm(1.0) by ~1e-12 (relative),
    // verifying exact IEEE-754 strike union without tolerance coalescing.
    let k_atm_0 = 1.005012520859401;

    let fwd1 = 0.9950124791936774;
    let materialized = materialize_fx_delta_surface(
        &surface,
        &[fwd0, fwd1],
        VolInterpolationMode::Vol,
        "FX-STRIKES",
        1e-3,
    )
    .expect("materialization succeeds");
    let strikes = materialized.secondary_values();
    let near_k0 = strikes
        .iter()
        .filter(|&&k| (k - k_atm_0).abs() / k_atm_0 < 1e-10)
        .count();
    assert_eq!(
        near_k0, 2,
        "1e-12-separated strikes must both survive union: {strikes:?}"
    );
}

#[test]
fn materialized_vol_grid_diverges_off_knot_from_direct_delta_eval() {
    let surface = build_surface_3pt(
        "EURUSD-DIVERGE",
        &[0.5, 1.5],
        &[0.08, 0.22],
        &[-0.02, 0.03],
        &[0.005, 0.015],
    );
    let fwd0 = 1.10;
    let fwd1 = 1.20;
    let materialized = materialize_fx_delta_surface(
        &surface,
        &[fwd0, fwd1],
        VolInterpolationMode::Vol,
        "FX-STRIKES",
        1e-3,
    )
    .expect("materialization succeeds");
    assert_eq!(materialized.interpolation_mode(), VolInterpolationMode::Vol);

    // Exact match on stored expiry knot with matching delivery forward.
    let k_on_knot = 1.14;
    let on_knot_direct = get_fx_delta_vol(&surface, 0.5, k_on_knot, fwd0, VolBoundary::Flat, 1e-3)
        .expect("knot direct")
        .sigma;
    let on_knot_grid =
        get_surface_vol_clamped(&materialized, 0.5, k_on_knot).expect("valid volatility lookup");
    assert!((on_knot_direct - 0.07520848078827716).abs() < 1e-12);
    assert!((on_knot_grid - 0.07520848078827716).abs() < 1e-12);
    assert!((on_knot_direct - on_knot_grid).abs() < 1e-12);

    // Off-knot linear quote interpolation diverges from bilinear Vol-grid interpolation.
    let t_mid = 1.0;
    let fwd_mid = 1.15;
    let k_mid = 1.25;
    let direct_mid = get_fx_delta_vol(&surface, t_mid, k_mid, fwd_mid, VolBoundary::Flat, 1e-3)
        .expect("direct mid")
        .sigma;
    let grid_mid =
        get_surface_vol_clamped(&materialized, t_mid, k_mid).expect("valid volatility lookup");
    assert!((direct_mid - 0.1579221624426965).abs() < 1e-12);
    assert!((grid_mid - 0.14778038893556383).abs() < 1e-12);
    assert!((direct_mid - grid_mid).abs() > 1e-4);
}

#[test]
fn models_analytic_17_table_fixtures_hold() {
    // Fixture 1: exact compensated wing recovery avoids cancellation to zero.
    let (atm, put_wing, call_wing) = interpolate_fx_wing_vols(
        0.5,
        (1.0, -2.5, 0.25_f64.next_up()),
        0.5,
        (1.0_f64.next_up(), -2.5, 0.25),
    )
    .expect("exact compensated wing recovery succeeds");
    assert!((atm - 1.0).abs() <= 2.0_f64.powi(-52));
    assert!((put_wing - 2.5).abs() <= 1e-15);
    assert_eq!(call_wing, 1.3877787807814457e-16);

    // Fixture 2: endpoint smiles are ordered at T=1 and T=3, but K_put > K_DNS at T=2.
    let crossed = build_surface_3pt(
        "EURUSD-ADR-FIXTURE2",
        &[1.0, 3.0],
        &[0.1, 0.2],
        &[-1.0, -0.6],
        &[0.6, 0.3],
    );
    assert!(get_fx_delta_vol(&crossed, 1.0, 1.0, 1.0, VolBoundary::Flat, 1e-3).is_ok());
    assert!(get_fx_delta_vol(&crossed, 3.0, 1.0, 1.0, VolBoundary::Flat, 1e-3).is_ok());
    assert!(get_fx_delta_vol(&crossed, 2.0, 1.0, 1.0, VolBoundary::Flat, 1e-3).is_err());

    // Fixture 3: direct quote interpolation at (T=2, K=exp(0.04)) returns flat ATM 0.20,
    // while the materialized strike grid returns ~0.20473735.
    let div_surface = build_surface_3pt(
        "EURUSD-ADR-FIXTURE3",
        &[1.0, 3.0],
        &[0.2, 0.2],
        &[0.0, 0.0],
        &[0.05, 0.05],
    );
    let query_k = 1.0408107741923882;
    let direct = get_fx_delta_vol(&div_surface, 2.0, query_k, 1.0, VolBoundary::Flat, 1e-3)
        .expect("direct eval at T=2")
        .sigma;
    assert!((direct - 0.20).abs() < 1e-12);
    let mat = materialize_fx_delta_surface(
        &div_surface,
        &[1.0, 1.0],
        VolInterpolationMode::Vol,
        "FX-STRIKES",
        1e-3,
    )
    .expect("materialization for ADR fixture 3 succeeds");
    let grid = get_surface_vol_clamped(&mat, 2.0, query_k).expect("valid volatility lookup");
    assert!((grid - 0.20473735).abs() < 1e-6);
}

#[test]
fn materialized_fx_grid_applies_the_selected_interpolation() {
    let surface = build_surface_3pt("FX", &[1.0, 2.0], &[0.20, 0.15], &[0.0; 2], &[0.0; 2]);
    for (mode, expected) in [
        (VolInterpolationMode::Vol, 0.175),
        (VolInterpolationMode::TotalVariance, 0.16832508230603463),
    ] {
        let grid =
            materialize_fx_delta_surface(&surface, &[1.0; 2], mode, "FX-STRIKES", 1e-3).unwrap();
        assert_eq!(grid.interpolation_mode(), mode);
        let vol = finstack_quant_models::volatility::get_surface_vol(&grid, 1.5, 1.0).unwrap();
        assert!((vol - expected).abs() < 1e-14);
    }
}

#[test]
fn delivery_forward_reconstructs_asymmetric_eurusd_delta_wings() {
    // CORE-MARKET-15. Spot 1.20, delivery DFs EUR 0.985 / USD 0.97.
    // Offline Decimal and NormalDist references use premium-unadjusted
    // forward deltas, a delta-neutral ATM strike, RR 0.02 and BF 0.005.
    let surface = build_surface_3pt("EURUSD", &[1.0], &[0.12], &[0.02], &[0.005]);
    let forward = 1.2185567010309278;
    let vols = get_fx_delta_pillar_vols(&surface, 0).unwrap();
    assert!(vols.put_10d.is_none() && vols.call_10d.is_none());
    for (actual, expected) in [vols.atm, vols.put_25d, vols.call_25d]
        .iter()
        .zip([0.12, 0.115, 0.135])
    {
        assert!((actual - expected).abs() < 1e-14);
    }
    for (strike, expected) in [
        (1.1350915462799133, 0.115),
        (1.2273619702086604, 0.12),
        (1.3469405249548698, 0.135),
    ] {
        let sigma = get_fx_delta_vol(&surface, 1.0, strike, forward, VolBoundary::Flat, 1e-3)
            .unwrap()
            .sigma;
        assert!((sigma - expected).abs() < 1e-12);
    }
}

#[test]
fn direct_quote_records_flat_wing_coordinates_and_checks_the_tail_budget() {
    // Independent Decimal/NormalDist put pillar from the EUR/USD delivery example.
    let surface = build_surface_3pt("EURUSD", &[1.0], &[0.12], &[0.02], &[0.005]);
    let quote = get_fx_delta_vol(
        &surface,
        1.0,
        0.50,
        1.2185567010309278,
        VolBoundary::Flat,
        1e-3,
    )
    .unwrap();
    assert_eq!(quote.source_id.as_str(), "EURUSD");
    assert_eq!(quote.pair, eurusd_pair());
    assert_eq!(quote.forward, 1.2185567010309278);
    assert_eq!(quote.expiry, 1.0);
    assert_eq!(quote.requested_strike, 0.50);
    assert_eq!(quote.boundary, VolBoundary::Flat);
    assert!(quote.expiry_clock.is_none());
    assert!((quote.effective_strike - 1.1350915462799133).abs() < 1e-12);
    assert!((quote.sigma - 0.115).abs() < 1e-14);
    for tol in [0.0, 1.0, f64::NAN] {
        assert!(get_fx_delta_vol(&surface, 1., 1., 1., VolBoundary::Flat, tol).is_err());
        assert!(delta_to_strike(true, 0.25, 1., 0.12, 1., tol).is_err());
    }
    assert!(matches!(
        delta_to_strike(true, 0.25, 1.0, 1e-17, 1.0, 1e-3),
        Err(finstack_quant_core::Error::Computation(_))
    ));
}
