use super::pricing::*;
use crate::types::OptionType;
use finstack_quant_core::types::{BarrierType, PayoutTiming};

/// Historical binary64 regression from revision 1066eda63c. This tracks
/// rounding, integrated-vega limits and invalid-input sentinels. Independent
/// premium references for the same contracts are checked below.
#[rustfmt::skip]
const BARRIER_PRICE_PIN: &[u64] = &[
    0x0000000000000000, 0x0000000000000000, 0x4022743a10e31120, 0x40195200a7f17af0,
    0x401e590a762119da, 0x3fc412db373e2940, 0x3ffa3da6ae942198, 0x4018b169ce3789a6,
    0x3fbdef19a8147400, 0x4013431f57d390c4, 0x4022385bdd92e838, 0x3ff83b854077a8b0,
    0x0000000000000000, 0x0000000000000000, 0x4022743a10e31120, 0x40195200a7f17af0,
    0x3fdad8f6c591e3b0, 0x40239921d0f54b4e, 0x401a402433c1bc0d, 0x3fe3d562c05ee6a8,
    0x0000000000000000, 0x0000000000000000, 0x401bedb3a01ada48, 0x4024d677fcfb39b8,
    0x0000000000000000, 0x0000000000000000, 0x40219729ed6b6320, 0x401ec72b75fdd838,
    0x4021231829908a16, 0x3fed7188a2572248, 0x3fcd0470f6b64260, 0x401b18fa61b2f3ef,
    0x0000000000000000, 0x0000000000000000, 0x402fdff0135e51e8, 0x40069aa019175788,
    0x40177d9f923740d0, 0x0000000000000000, 0x402421204a42b180, 0x40069aa019175788,
    0x0000000000000000, 0x0000000000000000, 0x4022743a10e31120, 0x40195200a7f17af0,
    0x0000000000000000, 0x0000000000000000, 0x4022743a10e31120, 0x40195200a7f17af0,
    0x0000000000000000, 0x0000000000000000, 0x4022743a10e31120, 0x40195200a7f17af0,
    0x3f53fc292c8d8000, 0x0000000000000000, 0x4022739a2f99acb4, 0x40195200a7f17af0,
    0x0000000000000000, 0x0000000000000000, 0x0000000000000000, 0x0000000000000000,
    0x0000000000000000, 0x0000000000000000, 0x0000000000000000, 0x0000000000000000,
    0x4024000000000000, 0x0000000000000000, 0x0000000000000000, 0x0000000000000000,
    0x0000000000000000, 0x0000000000000000, 0x4024000000000000, 0x0000000000000000,
    0x0000000000000000, 0x0000000000000000, 0x3f4a25444256ac45, 0x3f4a2503d5aa0614,
    0x3f4a25444256ac45, 0x3f4a2503d5aa0614, 0x0000000000000000, 0x0000000000000000,
    0x0000000000000000, 0x0000000000000000, 0x40072ce6f3a94ea0, 0x0000000000000000,
    0x40072ce6f3a94ea0, 0x0000000000000000, 0x0000000000000000, 0x0000000000000000,
    0x40072ce6f3a94ea0, 0x0000000000000000, 0x0000000000000000, 0x0000000000000000,
    0x0000000000000000, 0x0000000000000000, 0x40072ce6f3a94ea0, 0x0000000000000000,
    0x0000000000000000, 0x0000000000000000, 0x40072ce6f3a94eba, 0x0000000000000000,
    0x40072ce6f3a94eba, 0x0000000000000000, 0x0000000000000000, 0x0000000000000000,
    0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000,
    0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000,
    0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000,
    0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000,
    0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000,
    0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000,
    0x0000000000000000, 0x0000000000000000, 0x7ff8000000000000, 0x7ff8000000000000,
    0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000, 0x7ff8000000000000,
    0x0000000000000000, 0x0000000000000000, 0x0000000000000000, 0x0000000000000000,
    0x0000000000000000, 0x0000000000000000, 0x0000000000000000, 0x0000000000000000,
];

fn barrier_price_pin_values() -> Vec<u64> {
    // (spot, strike, barrier, time, rate, div_yield, vol)
    let sets: [(f64, f64, f64, f64, f64, f64, f64); 18] = [
        (100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.20),
        (100.0, 100.0, 110.0, 1.0, 0.05, 0.02, 0.20),
        (100.0, 105.0, 120.0, 0.5, 0.03, 0.0, 0.30),
        (100.0, 95.0, 80.0, 2.0, -0.01, 0.01, 0.15),
        (100.0, 85.0, 95.0, 0.75, 0.04, 0.06, 0.25),
        (100.0, 100.0, 100.0, 1.0, 0.05, 0.02, 0.20),
        (100.0, 100.0, 99.999, 1.0, 0.05, 0.02, 0.20),
        (100.0, 100.0, 90.0, 0.0, 0.05, 0.02, 0.20),
        (100.0, 90.0, 110.0, 0.0, 0.05, 0.02, 0.20),
        (100.0, 100.0, 90.0, 1e-8, 0.05, 0.02, 0.20),
        (100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.0),
        (100.0, 100.0, 110.0, 1.0, 0.05, 0.02, 0.0),
        (100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 1e-6),
        (-1.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.20),
        (100.0, 0.0, 90.0, 1.0, 0.05, 0.02, 0.20),
        (100.0, 100.0, f64::NAN, 1.0, 0.05, 0.02, 0.20),
        (100.0, 100.0, 90.0, 1.0, 0.05, 0.02, f64::NAN),
        (100.0, 100.0, 110.0, -1.0, 0.05, 0.02, 0.20),
    ];
    let types = [
        BarrierType::UpAndOut,
        BarrierType::UpAndIn,
        BarrierType::DownAndOut,
        BarrierType::DownAndIn,
    ];
    let mut out = Vec::new();
    for (spot, strike, barrier, time, rate, div_yield, vol) in sets {
        let p = BarrierParams::new(spot, strike, barrier, time, rate, div_yield, vol);
        for ty in types {
            out.push(barrier_price(&p, ty, OptionType::Call).to_bits());
            out.push(barrier_price(&p, ty, OptionType::Put).to_bits());
        }
    }
    out
}

#[test]
fn barrier_price_bit_pin() {
    assert_eq!(barrier_price_pin_values().as_slice(), BARRIER_PRICE_PIN);
}

#[test]
fn small_deviation_barrier_prices_agree_with_independent_vanilla_limits() {
    // The upper barrier has already been crossed. For the lower barrier,
    // log(100/90) is over 5,000 deviations away, so a touch contributes
    // less than the smallest representable premium. References evaluated
    // with 130 decimal digits using the Gaussian integral power series.
    for (time, vol, side, reference) in [
        (
            1e-8,
            0.20,
            OptionType::Call,
            0.000_797_899_560_600_064_6_f64,
        ),
        (1e-8, 0.20, OptionType::Put, 0.000_797_869_560_600_075),
        (1.0, 1e-6, OptionType::Call, 2.896_924_880_604_129_4),
    ] {
        let params = BarrierParams::new(100.0, 100.0, 90.0, time, 0.05, 0.02, vol);
        for kind in [BarrierType::UpAndIn, BarrierType::DownAndOut] {
            let price = barrier_price(&params, kind, side);
            assert!(price.to_bits().abs_diff(reference.to_bits()) <= 2);
        }
    }
}

#[test]
fn low_volatility_barriers_preserve_exact_payoff_identities() {
    // Independent 100-digit Gaussian integration at the forward strikes.
    // Every positive-payoff path crosses the specified barrier.
    for (strike, barrier, rate, eta, side, knock_in, knock_out, expected) in [
        (
            164.87212707001282,
            150.0,
            0.1,
            1.0,
            OptionType::Call,
            BarrierType::UpAndIn,
            BarrierType::UpAndOut,
            0.8920434737986311,
        ),
        (
            60.653065971263345,
            75.0,
            -0.1,
            -1.0,
            OptionType::Put,
            BarrierType::DownAndIn,
            BarrierType::DownAndOut,
            0.8920434737986359,
        ),
    ] {
        let params = BarrierParams::new(100.0, strike, barrier, 5.0, rate, 0.0, 0.01);
        let vanilla = vanilla_option_price(100.0, strike, 5.0, rate, 0.0, 0.01, eta);
        let active = barrier_price(&params, knock_in, side);
        assert!((vanilla - expected).abs() < 1e-12);
        assert!((active - expected).abs() < 1e-12);
        assert_eq!(active, vanilla);
        assert_eq!(barrier_price(&params, knock_out, side), 0.0);
    }
}

#[test]
fn touch_probability_retains_diffusion_when_reflection_power_overflows() {
    // At the median terminal spot, the reflection power exceeds binary64.
    // Independent Gaussian tail evaluated at 40 standard deviations.
    let probability =
        barrier_touch_probability(100.0, 110.51709180756477, 1.0, 0.1000125, 0.0, 0.005, true);
    assert!((probability - 0.509_967_335_188_301_3).abs() < 1e-11);
}

// Offline Brownian bridge integration of the discounted payoff conditional
// on terminal log return. Split at the strike and barrier, integrate over
// +/-20 standard deviations. 128 and 256 Gauss-Legendre points per interval
// agree within 1e-11 in price units. Allow 1e-10 for f64 reflection terms,
// or 1e-9 under extreme drift relative to volatility.
#[test]
fn low_volatility_barrier_prices_match_conditional_bridge_integrals() {
    for (params, kind, side, expected) in [
        (
            BarrierParams::new(100.0, 105.0, 110.51709180756477, 1.0, 0.1000125, 0.0, 0.005),
            BarrierType::UpAndOut,
            OptionType::Call,
            2.2475264352053874,
        ),
        (
            BarrierParams::new(100.0, 95.0, 90.48374180359595, 1.0, -0.0999875, 0.0, 0.005),
            BarrierType::DownAndOut,
            OptionType::Put,
            2.2458678463090895,
        ),
    ] {
        let actual = barrier_price(&params, kind, side);
        assert!((actual - expected).abs() < 1e-9, "{kind:?} price={actual}");
    }
}

#[test]
fn at_hit_rebates_discount_at_the_deterministic_crossing_time() {
    // Unit first-passage Laplace transform. The probability of no hit by
    // two years is below 1e-100 here. Columns correspond to the three
    // volatilities and include the deterministic limit.
    for (barrier, rate, dividend, kind, references) in [
        (
            105.0,
            0.1,
            0.0,
            BarrierType::UpAndOut,
            [0.9523809523809523, 0.9523809523809523, 0.9523809523809523],
        ),
        (
            95.0,
            0.1,
            0.2,
            BarrierType::DownAndOut,
            [0.95, 0.9500000000004872, 0.9500000048728623],
        ),
        (
            95.0,
            -0.1,
            0.0,
            BarrierType::DownAndOut,
            [1.0526315789473684, 1.0526315789473684, 1.0526315789473684],
        ),
    ] {
        for (vol, expected) in [0.0, 1e-6, 1e-4].into_iter().zip(references) {
            let params = BarrierParams::new(100.0, 100.0, barrier, 2.0, rate, dividend, vol);
            let actual = barrier_rebate(&params, 1.0, kind, PayoutTiming::AtHit);
            assert!(
                (actual - expected).abs() < 1e-10,
                "vol={vol} at-hit={actual}"
            );
        }
    }
}

// Rebate and probability references throughout use offline integration of
// the first-passage density in square-root time, with and without discounting.
// Gauss-Legendre quadrature at 128 and 256 nodes agrees to 1e-12. Allow
// 1e-10 for the negative-rate quadrature and 1e-12 for direct probabilities.
#[test]
fn negative_rate_at_hit_rebates_match_first_passage_density() {
    // Both sides of the real-root boundary at zero dividend yield.
    for (dividend, barrier, up, kind, probability, at_hit) in [
        (
            -0.02,
            110.0,
            true,
            BarrierType::UpAndOut,
            0.6032611578563873,
            0.6069987701035655,
        ),
        (
            -0.02,
            90.0,
            false,
            BarrierType::DownAndOut,
            0.6296441493382614,
            0.6338676566678854,
        ),
        (
            -1e-08,
            110.0,
            true,
            BarrierType::UpAndOut,
            0.5725376231169972,
            0.576074519720468,
        ),
        (
            -1e-08,
            90.0,
            false,
            BarrierType::DownAndOut,
            0.6603943322672818,
            0.6648118650099502,
        ),
        (
            0.0,
            110.0,
            true,
            BarrierType::UpAndOut,
            0.5725376077152469,
            0.5760745042166768,
        ),
        (
            0.0,
            90.0,
            false,
            BarrierType::DownAndOut,
            0.6603943474647853,
            0.6648118803009674,
        ),
        (
            1e-08,
            110.0,
            true,
            BarrierType::UpAndOut,
            0.5725375923134965,
            0.5760744887128858,
        ),
        (
            1e-08,
            90.0,
            false,
            BarrierType::DownAndOut,
            0.6603943626622885,
            0.6648118955919845,
        ),
    ] {
        let params = BarrierParams::new(100.0, 100.0, barrier, 1.0, -0.02, dividend, 0.2);
        let actual = barrier_rebate(&params, 1.0, kind, PayoutTiming::AtHit);
        let p_hit = barrier_touch_probability(100.0, barrier, 1.0, -0.02, dividend, 0.2, up);
        assert!(
            (actual - at_hit).abs() < 1e-10,
            "q={dividend} barrier={barrier} at-hit={actual}"
        );
        assert!((p_hit - probability).abs() < 1e-12);
    }
}

#[test]
fn barrier_prices_match_independent_bridge_premiums() {
    // Column pairs are call and put premiums, in order of the barrier
    // variants below. Each leg is independently integrated.
    let legs = [
        (BarrierType::UpAndOut, OptionType::Call),
        (BarrierType::UpAndOut, OptionType::Put),
        (BarrierType::UpAndIn, OptionType::Call),
        (BarrierType::UpAndIn, OptionType::Put),
        (BarrierType::DownAndOut, OptionType::Call),
        (BarrierType::DownAndOut, OptionType::Put),
        (BarrierType::DownAndIn, OptionType::Call),
        (BarrierType::DownAndIn, OptionType::Put),
    ];
    for (params, references) in [
        // Market inputs in the bit regression. Expired options settle at intrinsic.
        (
            BarrierParams::new(100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.2),
            [
                0.0,
                0.0,
                9.227005508153987,
                6.330080627550002,
                7.586953969736354,
                0.15682544896509884,
                1.6400515384176335,
                6.173255178584903,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 110.0, 1.0, 0.05, 0.02, 0.2),
            [
                0.11692962983621207,
                4.815549251830953,
                9.110075878317916,
                1.514531375718931,
                0.0,
                0.0,
                9.227005508154129,
                6.330080627549885,
            ],
        ),
        (
            BarrierParams::new(100.0, 105.0, 120.0, 0.5, 0.03, 0.0, 0.3),
            [
                0.41949242872176645,
                9.799086122458501,
                6.56263810033771,
                0.6197980649223763,
                0.0,
                0.0,
                6.982130529059477,
                10.418884187380879,
            ],
        ),
        (
            BarrierParams::new(100.0, 95.0, 80.0, 2.0, -0.01, 0.01, 0.15),
            [
                0.0,
                0.0,
                8.795241755827652,
                7.6945017276941154,
                8.56854371919052,
                0.9201090975484881,
                0.2266980366371325,
                6.774392630145628,
            ],
        ),
        (
            BarrierParams::new(100.0, 85.0, 95.0, 0.75, 0.04, 0.06, 0.25),
            [
                0.0,
                0.0,
                15.937378506911937,
                2.8255006752251,
                5.872679028150869,
                0.0,
                10.064699478761067,
                2.8255006752251,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 100.0, 1.0, 0.05, 0.02, 0.2),
            [
                0.0,
                0.0,
                9.227005508153987,
                6.330080627549885,
                0.0,
                0.0,
                9.227005508153987,
                6.330080627549885,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 99.999, 1.0, 0.05, 0.02, 0.2),
            [
                0.0,
                0.0,
                9.227005508153987,
                6.330080627549885,
                0.001219787796988526,
                1.5792405562713812e-17,
                9.225785720356999,
                6.330080627549885,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 90.0, 0.0, 0.05, 0.02, 0.2),
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        ),
        (
            BarrierParams::new(100.0, 90.0, 110.0, 0.0, 0.05, 0.02, 0.2),
            [10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.0],
        ),
        (
            BarrierParams::new(100.0, 100.0, 90.0, 1e-08, 0.05, 0.02, 0.2),
            [
                0.0,
                0.0,
                0.0007978995606000597,
                0.00079786956060007,
                0.0007978995606000597,
                0.00079786956060007,
                0.0,
                0.0,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.0),
            [
                0.0,
                0.0,
                2.8969248806041294,
                0.0,
                2.8969248806041294,
                0.0,
                0.0,
                0.0,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 110.0, 1.0, 0.05, 0.02, 0.0),
            [
                2.8969248806041294,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                2.8969248806041294,
                0.0,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 1e-06),
            [
                0.0,
                0.0,
                2.8969248806041237,
                0.0,
                2.8969248806041237,
                0.0,
                0.0,
                0.0,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 110.0, 0.0, 0.05, 0.02, 0.2),
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        ),
        // Strike/barrier regimes including Haug (2007) Table 4.17 inputs.
        (
            BarrierParams::new(100.0, 100.0, 120.0, 1.0, 0.05, 0.02, 0.2),
            [
                1.1324921409971864,
                6.099467318836727,
                8.094513367157004,
                0.23061330871315722,
                0.0,
                0.0,
                9.22700550815419,
                6.330080627549885,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 80.0, 1.0, 0.05, 0.02, 0.2),
            [
                0.0,
                0.0,
                9.227005508153987,
                6.33008062755003,
                9.133306436498058,
                1.7326777631695751,
                0.09369907165592757,
                4.597402864380455,
            ],
        ),
        (
            BarrierParams::new(100.0, 85.0, 115.0, 0.5, 0.08, 0.04, 0.25),
            [
                4.4133873134666,
                1.2087155328057706,
                13.174510379756562,
                0.026417157689102775,
                0.0,
                0.0,
                17.587897693223162,
                1.2351326904948732,
            ],
        ),
        (
            BarrierParams::new(100.0, 85.0, 90.0, 0.5, 0.08, 0.04, 0.25),
            [
                0.0,
                0.0,
                17.587897693222853,
                1.2351326904948732,
                13.145328007699923,
                0.0,
                4.442569685522929,
                1.2351326904948732,
            ],
        ),
        (
            BarrierParams::new(100.0, 105.0, 130.0, 0.5, 0.08, 0.04, 0.25),
            [
                2.0910307643495254,
                8.510191910126018,
                3.5744550578265915,
                0.018317692368358483,
                0.0,
                0.0,
                5.665485822176116,
                8.528509602494376,
            ],
        ),
        (
            BarrierParams::new(100.0, 105.0, 90.0, 0.5, 0.08, 0.04, 0.25),
            [
                0.0,
                0.0,
                5.665485822175996,
                8.52850960249457,
                5.045560005438011,
                0.6811219019628721,
                0.6199258167379844,
                7.847387700531698,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 90.0, 0.5, 0.08, 0.04, 0.25),
            [
                0.0,
                0.0,
                7.849427622447742,
                5.908504207004675,
                6.779799683776928,
                0.22013910424559296,
                1.0696279386708138,
                5.688365102759082,
            ],
        ),
        (
            BarrierParams::new(100.0, 90.0, 95.0, 0.5, 0.08, 0.04, 0.25),
            [
                0.0,
                0.0,
                13.833287101796689,
                2.284469294830279,
                6.744729727765272,
                0.0,
                7.088557374031417,
                2.284469294830279,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 110.0, 0.5, 0.08, 0.04, 0.25),
            [
                0.16369866859127102,
                4.804868295187142,
                7.6857289538566045,
                1.10363591181741,
                0.0,
                0.0,
                7.849427622447875,
                5.908504207004552,
            ],
        ),
        (
            BarrierParams::new(100.0, 110.0, 105.0, 0.5, 0.08, 0.04, 0.25),
            [
                0.0,
                5.17337313572607,
                3.979519689849358,
                6.473117530203321,
                0.0,
                0.0,
                3.979519689849358,
                11.64649066592939,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 120.0, 0.5, 0.08, 0.04, 0.25),
            [
                1.4425641824564028,
                5.795489276066259,
                6.406863439991519,
                0.11301493093829339,
                0.0,
                0.0,
                7.849427622447923,
                5.908504207004552,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 115.0, 0.5, 0.08, 0.04, 0.25),
            [
                0.6285461661408879,
                5.529242952939408,
                7.22088145630702,
                0.37926125406514405,
                0.0,
                0.0,
                7.849427622447908,
                5.908504207004552,
            ],
        ),
        // High volatility, coincident and nearby levels, zero yield and one day.
        (
            BarrierParams::new(50.0, 55.0, 65.0, 0.25, 0.1, 0.0, 0.4),
            [
                0.4707016238653955,
                6.143492408422437,
                2.0876252767129415,
                0.05687965371410256,
                0.0,
                0.0,
                2.558326900578337,
                6.200372062136541,
            ],
        ),
        (
            BarrierParams::new(50.0, 55.0, 40.0, 0.25, 0.1, 0.0, 0.4),
            [
                0.0,
                0.0,
                2.5583269005782787,
                6.200372062136667,
                2.5462685296825556,
                2.536164564025328,
                0.012058370895722993,
                3.6642074981113395,
            ],
        ),
        (
            BarrierParams::new(100.0, 95.0, 95.0, 0.5, 0.05, 0.02, 0.25),
            [
                0.0,
                0.0,
                10.392429683991734,
                4.041887951766591,
                5.489824992008174,
                0.0,
                4.9026046919835595,
                4.041887951766591,
            ],
        ),
        (
            BarrierParams::new(100.01, 100.0, 100.0, 0.5, 0.05, 0.02, 0.2),
            [
                0.0,
                0.0,
                6.31328137898565,
                4.829388708564628,
                0.011604210311824847,
                0.0,
                6.301677168673826,
                4.829388708564628,
            ],
        ),
        (
            BarrierParams::new(99.99, 100.0, 100.0, 0.5, 0.05, 0.02, 0.2),
            [
                0.0,
                0.0082702359979703,
                6.301991680502013,
                4.829629770758014,
                0.0,
                0.0,
                6.301991680502013,
                4.8379000067559845,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 85.0, 1.0, 0.05, 0.0, 0.2),
            [
                0.0,
                0.0,
                10.450583572185494,
                5.573526022257073,
                9.949270308634143,
                0.6558773416800792,
                0.5013132635513501,
                4.917648680576994,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 115.0, 1.0, 0.05, 0.0, 0.2),
            [
                0.48147995877200894,
                5.001486650173049,
                9.969103613413681,
                0.5720393720838923,
                0.0,
                0.0,
                10.45058357218569,
                5.573526022256941,
            ],
        ),
        (
            BarrierParams::new(100.0, 100.0, 120.0, 0.0027397260273972603, 0.05, 0.02, 0.2),
            [
                0.42171198089611295,
                0.4134935909141858,
                1.3002801920568694e-66,
                1.1757658477127518e-267,
                0.0,
                0.0,
                0.42171198089611295,
                0.4134935909141858,
            ],
        ),
        (
            BarrierParams::new(110.0, 90.0, 100.0, 1.0, 0.05, 0.02, 0.25),
            [
                0.0,
                0.0,
                24.51368476561998,
                2.3024789069411975,
                13.999173411437928,
                0.0,
                10.514511354182053,
                2.3024789069411975,
            ],
        ),
        (
            BarrierParams::new(90.0, 110.0, 100.0, 1.0, 0.05, 0.02, 0.25),
            [
                0.0,
                11.423854370269988,
                3.5181737523776553,
                8.511675479578233,
                0.0,
                0.0,
                3.5181737523776553,
                19.93552984984822,
            ],
        ),
    ] {
        for ((kind, side), expected) in legs.into_iter().zip(references) {
            let actual = barrier_price(&params, kind, side);
            assert!(
                actual >= 0.0 && (actual - expected).abs() < 1e-10,
                "{params:?} {kind:?} {side:?} price={actual} expected={expected}"
            );
        }
    }
}

#[test]
fn rate_and_discount_factor_inputs_match_independent_premiums() {
    // One-year 5% continuously compounded discount factor. The call and
    // put have strike 100. The five-unit rebate pays at expiry.
    for (barrier, kind, call, put, rebate) in [
        (
            120.0,
            BarrierType::UpAndIn,
            8.094513367157004,
            0.23061330871315722,
            2.9553672146763494,
        ),
        (
            120.0,
            BarrierType::UpAndOut,
            1.1324921409971864,
            6.099467318836727,
            1.8007799078272209,
        ),
        (
            80.0,
            BarrierType::DownAndIn,
            0.09369907165592757,
            4.597402864380455,
            3.5670442154820767,
        ),
        (
            80.0,
            BarrierType::DownAndOut,
            9.133306436498058,
            1.7326777631695751,
            1.1891029070214933,
        ),
    ] {
        for params in [
            BarrierParams::new(100.0, 100.0, barrier, 1.0, 0.05, 0.02, 0.2),
            BarrierParams::with_df(100.0, 100.0, barrier, 1.0, 0.951229424500714, 0.02, 0.2)
                .expect("positive df"),
        ] {
            let actual_call = barrier_price(&params, kind, OptionType::Call);
            let actual_put = barrier_price(&params, kind, OptionType::Put);
            assert!((actual_call - call).abs() < 1e-10);
            assert!((actual_put - put).abs() < 1e-10);
        }
        for params in [
            BarrierParams::new(100.0, barrier, barrier, 1.0, 0.05, 0.02, 0.2),
            BarrierParams::with_df(100.0, barrier, barrier, 1.0, 0.951229424500714, 0.02, 0.2)
                .expect("positive df"),
        ] {
            let actual = barrier_rebate_at_expiry(&params, 5.0, kind);
            assert!((actual - rebate).abs() < 1e-10);
        }
    }
}

#[test]
fn barrier_prices_at_zero_time_or_zero_volatility() {
    // No intrinsic value and no remaining uncertainty.
    for (barrier, kind) in [
        (120.0, BarrierType::UpAndOut),
        (100.0, BarrierType::UpAndIn),
        (80.0, BarrierType::DownAndOut),
        (100.0, BarrierType::DownAndIn),
    ] {
        for params in [
            BarrierParams::new(100.0, 100.0, barrier, 0.0, 0.05, 0.02, 0.2),
            BarrierParams::new(100.0, 100.0, barrier, 1.0, 0.0, 0.0, 0.0),
        ] {
            for side in [OptionType::Call, OptionType::Put] {
                assert_eq!(barrier_price(&params, kind, side), 0.0);
            }
        }
    }
}

#[test]
fn test_up_out_call_knocked_out() {
    let price = barrier_price(
        &BarrierParams::new(125.0, 100.0, 120.0, 1.0, 0.05, 0.02, 0.2),
        BarrierType::UpAndOut,
        OptionType::Call,
    );
    assert_eq!(price, 0.0, "Already above barrier should be zero");
}

#[test]
fn test_down_out_call_knocked_out() {
    let price = barrier_price(
        &BarrierParams::new(75.0, 100.0, 80.0, 1.0, 0.05, 0.02, 0.2),
        BarrierType::DownAndOut,
        OptionType::Call,
    );
    assert_eq!(price, 0.0, "Already below barrier should be zero");
}

#[test]
fn test_touch_probability_and_rebate_handle_deterministic_and_near_zero_vol_cases() {
    let hit_up = barrier_touch_probability(100.0, 120.0, 1.0, 0.30, 0.0, 0.0, true);
    let no_hit_up = barrier_touch_probability(100.0, 120.0, 1.0, 0.0, 0.0, 0.0, true);
    let hit_down = barrier_touch_probability(100.0, 80.0, 1.0, -0.30, 0.0, 0.0, false);

    assert_eq!(
        hit_up, 1.0,
        "zero-vol up barrier should deterministically hit"
    );
    assert_eq!(
        no_hit_up, 0.0,
        "zero-vol up barrier should deterministically miss"
    );
    assert_eq!(
        hit_down, 1.0,
        "zero-vol down barrier should deterministically hit"
    );

    let p_no_hit = BarrierParams::new(100.0, 120.0, 120.0, 1.0, 0.0, 0.0, 0.0);
    let rebate_no_hit = barrier_rebate_at_expiry(&p_no_hit, 5.0, BarrierType::UpAndIn);
    assert_eq!(
        rebate_no_hit, 5.0,
        "knock-in rebate should pay in full when zero-vol path never hits"
    );

    let near_zero_prob = barrier_touch_probability(100.0, 120.0, 0.1, 0.05, 0.0, 1e-4, true);
    assert_eq!(near_zero_prob, 0.0);
}

#[test]
fn test_rebate_is_not_discounted_after_expiry() {
    let p_rate = BarrierParams::new(130.0, 120.0, 120.0, -0.25, 0.05, 0.0, 0.2);
    let rate_rebate = barrier_rebate_at_expiry(&p_rate, 5.0, BarrierType::UpAndOut);
    let p_df = BarrierParams::with_df(130.0, 120.0, 120.0, -0.25, 0.95, 0.0, 0.2)
        .expect("positive df is valid");
    let df_rebate = barrier_rebate_at_expiry(&p_df, 5.0, BarrierType::UpAndOut);

    assert_eq!(
        rate_rebate, 5.0,
        "expired rebate should settle immediately without negative-time discounting"
    );
    assert_eq!(
        df_rebate, 5.0,
        "df-first rebate should match the same expired settlement convention"
    );
}

/// Audit item 1: `BarrierParams::with_df` previously coerced a non-positive
/// discount factor (corrupt / inverted curve) to `rate = 0.0`, silently
/// mispricing the barrier rather than surfacing the bad input.
///
/// Failure mode locked in: `df <= 0` must produce a validation `Err`, not a
/// `BarrierParams` carrying a fabricated zero rate.
#[test]
fn with_df_rejects_non_positive_discount_factor() {
    assert!(
        BarrierParams::with_df(100.0, 100.0, 120.0, 1.0, 0.0, 0.02, 0.2).is_err(),
        "df == 0 must be rejected, not coerced to rate=0"
    );
    assert!(
        BarrierParams::with_df(100.0, 100.0, 120.0, 1.0, -0.5, 0.02, 0.2).is_err(),
        "negative df (inverted curve) must be rejected, not coerced to rate=0"
    );
    // A NaN discount factor is also unrepresentable as a rate.
    assert!(
        BarrierParams::with_df(100.0, 100.0, 120.0, 1.0, f64::NAN, 0.02, 0.2).is_err(),
        "non-finite df must be rejected"
    );
    // Positive df still constructs successfully.
    assert!(
        BarrierParams::with_df(100.0, 100.0, 120.0, 1.0, 0.95, 0.02, 0.2).is_ok(),
        "positive df must still construct"
    );
}

/// Audit item 2: barrier inputs (spot/strike/barrier) were validated only by
/// `debug_assert`, so release builds fed a non-positive spot/strike/barrier
/// straight into `.ln()` and produced a silent NaN price with no diagnostic.
///
/// Failure mode locked in: non-positive spot/strike/barrier must NOT yield a
/// plausible finite price — `barrier_helper` returns `Err`, and the public
/// wrappers surface a non-finite (NaN) sentinel rather than a quiet number.
#[test]
fn barrier_helper_rejects_non_positive_market_inputs() {
    // Non-positive spot.
    let bad_spot = BarrierParams::new(-100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.2);
    assert!(barrier_helper(&bad_spot, 1.0, -1.0).is_err());
    // Non-positive strike.
    let bad_strike = BarrierParams::new(100.0, 0.0, 90.0, 1.0, 0.05, 0.02, 0.2);
    assert!(barrier_helper(&bad_strike, 1.0, -1.0).is_err());
    // Non-positive barrier.
    let bad_barrier = BarrierParams::new(100.0, 100.0, -90.0, 1.0, 0.05, 0.02, 0.2);
    assert!(barrier_helper(&bad_barrier, 1.0, -1.0).is_err());
    // Valid inputs still succeed.
    let good = BarrierParams::new(100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.2);
    let down_in = barrier_helper(&good, 1.0, -1.0).expect("valid barrier");
    assert!((down_in - 1.6400515384176335).abs() < 1e-10);
}

/// Audit item 2: the public barrier wrappers must not return a plausible
/// finite price for a corrupt non-positive spot/strike/barrier. They surface
/// a non-finite value (NaN) — a loud poison that downstream `is_finite()`
/// checks reject — instead of the previous silent release-build NaN with no
/// validation path at all.
#[test]
fn public_wrappers_do_not_return_finite_price_for_non_positive_inputs() {
    // Negative spot through every call/put wrapper.
    assert!(
        !barrier_price(
            &BarrierParams::new(-100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.2),
            BarrierType::DownAndOut,
            OptionType::Call
        )
        .is_finite()
    );
    assert!(
        !barrier_price(
            &BarrierParams::new(-100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.2),
            BarrierType::DownAndIn,
            OptionType::Call
        )
        .is_finite()
    );
    assert!(
        !barrier_price(
            &BarrierParams::new(100.0, 100.0, -120.0, 1.0, 0.05, 0.02, 0.2),
            BarrierType::UpAndOut,
            OptionType::Call
        )
        .is_finite()
    );
    assert!(
        !barrier_price(
            &BarrierParams::new(100.0, 0.0, 120.0, 1.0, 0.05, 0.02, 0.2),
            BarrierType::UpAndIn,
            OptionType::Call
        )
        .is_finite()
    );
    assert!(
        !barrier_price(
            &BarrierParams::new(100.0, -100.0, 90.0, 1.0, 0.05, 0.02, 0.2),
            BarrierType::DownAndOut,
            OptionType::Put
        )
        .is_finite()
    );
    assert!(
        !barrier_price(
            &BarrierParams::new(-100.0, 100.0, 90.0, 1.0, 0.05, 0.02, 0.2),
            BarrierType::DownAndIn,
            OptionType::Put
        )
        .is_finite()
    );
    assert!(
        !barrier_price(
            &BarrierParams::new(100.0, 100.0, -120.0, 1.0, 0.05, 0.02, 0.2),
            BarrierType::UpAndOut,
            OptionType::Put
        )
        .is_finite()
    );
    assert!(
        !barrier_price(
            &BarrierParams::new(0.0, 100.0, 120.0, 1.0, 0.05, 0.02, 0.2),
            BarrierType::UpAndIn,
            OptionType::Put
        )
        .is_finite()
    );
}

#[test]
fn knock_out_rebate_timing_matches_first_passage_values() {
    for (barrier, kind, up, rate, vol, probability, expiry, hit) in [
        (
            120.0,
            BarrierType::UpAndOut,
            true,
            0.05,
            0.3,
            0.5488641627493247,
            2.610478708305532,
            2.6938802449484656,
        ),
        (
            80.0,
            BarrierType::DownAndOut,
            false,
            0.05,
            0.3,
            0.4513329883772376,
            2.146606093961336,
            2.208664418166621,
        ),
        (
            120.0,
            BarrierType::UpAndOut,
            true,
            0.0,
            0.25,
            0.4238287755643438,
            2.119143877821719,
            2.119143877821719,
        ),
    ] {
        let p = BarrierParams::new(100.0, 100.0, barrier, 1.0, rate, 0.0, vol);
        let at_expiry = barrier_rebate(&p, 5.0, kind, PayoutTiming::AtExpiry);
        let at_hit = barrier_rebate(&p, 5.0, kind, PayoutTiming::AtHit);
        let p_hit = barrier_touch_probability(100.0, barrier, 1.0, rate, 0.0, vol, up);
        assert!((at_expiry - expiry).abs() < 1e-12);
        assert!((at_hit - hit).abs() < 1e-12);
        assert!((p_hit - probability).abs() < 1e-12);
        assert_eq!(at_expiry, barrier_rebate_at_expiry(&p, 5.0, kind));
    }
}

/// A knock-in (no-hit) rebate is only determined at expiry: `AtHit` is
/// unsupported and yields the NaN sentinel instead of being silently
/// repriced at expiry. An already-breached KO barrier pays immediately
/// (undiscounted) under at-hit timing.
#[test]
fn rebate_timing_edge_cases() {
    let p = BarrierParams::new(100.0, 100.0, 120.0, 1.0, 0.05, 0.0, 0.25);
    for bt in [BarrierType::UpAndIn, BarrierType::DownAndIn] {
        assert!(barrier_rebate(&p, 5.0, bt, PayoutTiming::AtHit).is_nan());
        assert!(expired_barrier_payoff(bt, false, 1.0, Some((5.0, PayoutTiming::AtHit))).is_nan());
        assert_eq!(
            expired_barrier_payoff(bt, false, 1.0, Some((5.0, PayoutTiming::AtExpiry))),
            5.0
        );
        assert_eq!(expired_barrier_payoff(bt, false, 1.0, None), 0.0);
    }
    let ki_exp = barrier_rebate(&p, 5.0, BarrierType::UpAndIn, PayoutTiming::AtExpiry);
    assert!((ki_exp - 2.418848598529816).abs() < 1e-12);

    let breached = BarrierParams::new(125.0, 100.0, 120.0, 1.0, 0.05, 0.0, 0.25);
    let v = barrier_rebate(&breached, 5.0, BarrierType::UpAndOut, PayoutTiming::AtHit);
    assert!(
        (v - 5.0).abs() < 1e-12,
        "already-breached at-hit KO rebate pays the full undiscounted amount, got {v}"
    );
}
