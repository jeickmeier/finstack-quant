//! Greeks of the two PDE pricers against independent references.
//!
//! The references use the metrics' own definitions: a one percent spot move
//! for speed, one volatility point each way for vanna and volga, and one
//! calendar day forward, per year, for charm and color. All values are per
//! share. They come from closed-form Black-Scholes, from Fourier integration
//! of the Heston characteristic function and from a smoothed binomial tree,
//! each evaluated offline in NumPy without this library.

use super::helpers::*;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_valuations_core::instruments::PricingOptions;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::ModelKey;
use finstack_quant_valuations_equity::equity_option::EquityOption;
use time::{Duration, macros::date};

const AS_OF: Date = date!(2024 - 01 - 01);

/// Check each requested metric of one share against its reference and
/// absolute tolerance.
fn assert_greeks(
    label: &str,
    option: &EquityOption,
    market: &MarketContext,
    model: ModelKey,
    expected: &[(MetricId, f64, f64)],
) {
    let metrics: Vec<MetricId> = expected.iter().map(|(id, _, _)| id.clone()).collect();
    let result = finstack_quant_valuations_equity::EQUITY
        .pricers()
        .price_with_metrics(
            option,
            model,
            market,
            AS_OF,
            &metrics,
            PricingOptions::default(),
        )
        .expect("PDE Greeks");
    let misses: Vec<String> = expected
        .iter()
        .filter(|(id, reference, tolerance)| {
            let error = result.get_measures()[id] - reference;
            !error.is_finite() || error.abs() > *tolerance
        })
        .map(|(id, reference, tolerance)| {
            format!(
                "{id}: {} against {reference}, tolerance {tolerance}",
                result.get_measures()[id]
            )
        })
        .collect();
    assert!(misses.is_empty(), "{label}: {misses:#?}");
}

fn share_call(days: i64) -> EquityOption {
    let mut option = create_call(AS_OF, AS_OF + Duration::days(days), 100.0);
    option.quantity = 1.0;
    option
}

/// Spot, volatility, days, then delta, gamma, vanna, volga, speed, charm,
/// color and spot-volatility cross gamma. Strike 100, rate 5%, no dividends.
#[test]
fn black_scholes_pde_greeks_match_the_closed_form() {
    for (spot, volatility, days, references) in [
        (
            108.0,
            0.2,
            365,
            [
                0.768770931856,
                0.0140997079717,
                -0.00815807063947,
                0.00647473895776,
                -0.00060966663208,
                0.00538405651357,
                0.00688095675179,
                -0.00881071629062,
            ],
        ),
        (
            90.0,
            0.2,
            730,
            [
                0.548736230477,
                0.0155548433702,
                0.00317601604782,
                -0.000494896609027,
                -0.00024743828092,
                -0.0859300917102,
                0.00430540298928,
                0.00285841444303,
            ],
        ),
        (
            115.0,
            0.2,
            1825,
            [
                0.863272564667,
                0.00425858384019,
                -0.00710250759436,
                0.0200079474316,
                -0.000127723844055,
                -0.0102963991547,
                0.000645332169654,
                -0.00816788373351,
            ],
        ),
        (
            85.0,
            0.4,
            730,
            [
                0.568408518619,
                0.0081746253115,
                0.00386605859617,
                -0.000800601168844,
                -0.000125450091314,
                -0.0734438480904,
                0.00230876030746,
                0.00328614980674,
            ],
        ),
    ] {
        let market = build_standard_market(AS_OF, spot, volatility, 0.05, 0.0);
        let [delta, gamma, vanna, volga, speed, charm, color, cross] = references;
        assert_greeks(
            &format!("spot {spot}, volatility {volatility}, {days} days"),
            &share_call(days),
            &market,
            ModelKey::PdeCrankNicolson1D,
            &[
                (MetricId::Delta, delta, 2e-4),
                (MetricId::Gamma, gamma, 2e-5),
                (MetricId::Vanna, vanna, 4e-5),
                (MetricId::Volga, volga, 8e-5),
                (MetricId::Speed, speed, 3e-6),
                (MetricId::Charm, charm, 5e-4),
                (MetricId::Color, color, 4e-5),
                (MetricId::CrossGammaSpotVol, cross, 4e-5),
            ],
        );
    }
}

/// American put, strike 100, rate 5%, volatility 20%. The tree values are
/// extrapolated from 2,001 and 4,001 steps.
#[test]
fn american_pde_delta_and_gamma_match_a_converged_tree() {
    for (spot, days, delta, gamma) in [
        (100.0, 365, -0.4110590, 0.0229886),
        (108.0, 365, -0.2545218, 0.0162403),
        (106.0, 1825, -0.2799186, 0.0104825),
    ] {
        let mut option = create_put(AS_OF, AS_OF + Duration::days(days), 100.0);
        option.quantity = 1.0;
        option.exercise_style = ExerciseStyle::American;
        assert_greeks(
            &format!("spot {spot}, {days} days"),
            &option,
            &build_standard_market(AS_OF, spot, 0.2, 0.05, 0.0),
            ModelKey::PdeCrankNicolson1D,
            &[
                (MetricId::Delta, delta, 5e-4),
                (MetricId::Gamma, gamma, 5e-5),
            ],
        );
    }
}

fn heston_market(spot: f64, [v0, kappa, theta, sigma_v, rho]: [f64; 5]) -> MarketContext {
    build_standard_market(AS_OF, spot, 0.2, 0.04, 0.015)
        .insert_stochastic_vol_model(
            finstack_quant_core::market_data::context::StochasticVolModel {
                underlying: "AAPL".into(),
                base_date: AS_OF,
                day_count: finstack_quant_core::dates::DayCount::Act365F,
                parameters:
                    finstack_quant_core::market_data::context::StochasticVolParameters::Heston {
                        v0,
                        kappa,
                        theta,
                        vol_of_vol: sigma_v,
                        rho,
                    },
            },
        )
        .expect("Heston block")
}

/// Strike 100, rate 4%, dividend yield 1.5%. Spot at and on each side of the
/// strike: the log-spot domain depends on which of the two is larger.
///
/// The delta tolerance follows the rule of the PDE golden cases: twice the
/// change when every grid dimension is doubled, which is 0.0004 at most here.
#[test]
fn heston_pde_greeks_match_fourier_integration() {
    const STEEP: [f64; 5] = [0.04, 1.0, 0.06, 0.6, -0.7];
    const SLOW: [f64; 5] = [0.16, 0.05, 0.09, 0.4, -0.4];
    for (parameters, days, spot, [delta, gamma, speed, charm, color]) in [
        (
            STEEP,
            1825,
            97.0,
            [
                0.705054595779,
                0.00667989729367,
                -0.000260372160105,
                -0.00214312271098,
                0.00115193742856,
            ],
        ),
        (
            STEEP,
            1825,
            100.0,
            [
                0.723972220741,
                0.00594782239282,
                -0.000228436900785,
                0.00102326392999,
                0.0009641783423,
            ],
        ),
        (
            STEEP,
            3650,
            100.0,
            [
                0.708731081284,
                0.00322598650451,
                -9.46571817544e-05,
                0.00444661199898,
                0.000315269006837,
            ],
        ),
        (
            SLOW,
            3650,
            100.0,
            [
                0.736437870376,
                0.00300797526812,
                -0.000110990046178,
                0.00288382829861,
                0.000283922126664,
            ],
        ),
        (
            SLOW,
            3650,
            103.0,
            [
                0.744984407744,
                0.00269675479176,
                -9.69070556367e-05,
                0.00368684010614,
                0.000252106902239,
            ],
        ),
    ] {
        assert_greeks(
            &format!("{parameters:?}, {days} days, spot {spot}"),
            &share_call(days),
            &heston_market(spot, parameters),
            ModelKey::PdeAdi2D,
            &[
                (MetricId::Delta, delta, 8e-4),
                (MetricId::Gamma, gamma, 2e-5),
                (MetricId::Speed, speed, 3e-6),
                (MetricId::Charm, charm, 5e-4),
                (MetricId::Color, color, 4e-5),
            ],
        );
    }
}

/// Short 250 calls: the Greeks are those of the position, with its sign. Two
/// cash dividends of 3 lower the spot of the one-dimensional model from 104 to
/// 98.17 and leave the slope with respect to the quoted spot unchanged. The
/// Heston model takes no cash dividends.
#[test]
fn pde_greeks_cover_position_size_sign_and_cash_dividends() {
    let mut option = share_call(365);
    option.quantity = -250.0;
    option.div_yield_id = None;
    option.discrete_dividends = [120, 300]
        .into_iter()
        .enumerate()
        .map(|(i, days)| {
            let d = AS_OF + Duration::days(days);
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                format!("div-{i}"),
                d,
                d,
                finstack_quant_core::money::Money::new(
                    3.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event")
        })
        .collect();
    assert_greeks(
        "cash dividends",
        &option,
        &build_standard_market(AS_OF, 104.0, 0.2, 0.05, 0.0),
        ModelKey::PdeCrankNicolson1D,
        &[
            (MetricId::Delta, -150.414132721, 5e-2),
            (MetricId::Gamma, -4.91393093951, 5e-3),
            (MetricId::Vanna, 0.279918202817, 1e-2),
            (MetricId::Volga, -0.0706138353497, 2e-2),
            (MetricId::Speed, 0.114335656384, 7.5e-4),
            (MetricId::Charm, 22.7967548595, 0.125),
            (MetricId::Color, -2.77581512287, 1e-2),
            (MetricId::CrossGammaSpotVol, 0.29111493093, 1e-2),
        ],
    );

    let mut option = share_call(1825);
    option.quantity = -250.0;
    assert_greeks(
        "Heston",
        &option,
        &heston_market(100.0, [0.04, 1.0, 0.06, 0.6, -0.7]),
        ModelKey::PdeAdi2D,
        &[
            (MetricId::Delta, -180.993055185, 0.2),
            (MetricId::Gamma, -1.48695559821, 5e-3),
        ],
    );
}

/// A scenario price shock of −10% scales the position's value, so it scales
/// delta and gamma by the same 0.9.
#[test]
fn pde_greeks_carry_the_scenario_price_shock() {
    let mut option = share_call(365);
    option
        .scenario_pricing_overrides
        .scenario_price_shock_decimal = Some(-0.1);
    assert_greeks(
        "10% price shock",
        &option,
        &build_standard_market(AS_OF, 108.0, 0.2, 0.05, 0.0),
        ModelKey::PdeCrankNicolson1D,
        &[
            (MetricId::Delta, 0.691893838670, 2e-4),
            (MetricId::Gamma, 0.0126897371745, 2e-5),
            (MetricId::Vanna, -0.00734226357552, 4e-5),
        ],
    );
}
