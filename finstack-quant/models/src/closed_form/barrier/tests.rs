use super::pricing::*;
use crate::types::OptionType;
use finstack_quant_core::types::{BarrierDirection, BarrierType, PayoutTiming};

#[test]
fn remote_positive_tails_report_underflow() {
    // Remote bridge legs below the smallest binary64 premium must fail
    // explicitly. The representable vanilla limits are checked below.
    for (time, vol) in [(1e-8, 0.2), (1., 1e-6)] {
        let p = BarrierParams::new(100., 90., time, 0.05, 0.02, vol).unwrap();
        for side in [OptionType::Call, OptionType::Put] {
            assert!(barrier_price(&p, 100., BarrierType::DownAndIn, side).is_err());
        }
    }
    let p = BarrierParams::new(100., 90., 1., 0.05, 0.02, 1e-6).unwrap();
    for kind in [BarrierType::UpAndIn, BarrierType::DownAndOut] {
        assert!(barrier_price(&p, 100., kind, OptionType::Put).is_err());
    }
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
        let params = BarrierParams::new(100.0, 90.0, time, 0.05, 0.02, vol).unwrap();
        for kind in [BarrierType::UpAndIn, BarrierType::DownAndOut] {
            let price = barrier_price(&params, 100., kind, side).unwrap();
            assert!(price.to_bits().abs_diff(reference.to_bits()) <= 2);
        }
    }
}

#[test]
fn low_volatility_barriers_preserve_exact_payoff_identities() {
    // Independent 100-digit Gaussian integration at the forward strikes.
    // Every positive-payoff path crosses the specified barrier.
    for (strike, barrier, rate, side, knock_in, knock_out, expected) in [
        (
            164.87212707001282,
            150.0,
            0.1,
            OptionType::Call,
            BarrierType::UpAndIn,
            BarrierType::UpAndOut,
            0.8920434737986311,
        ),
        (
            60.653065971263345,
            75.0,
            -0.1,
            OptionType::Put,
            BarrierType::DownAndIn,
            BarrierType::DownAndOut,
            0.8920434737986359,
        ),
    ] {
        let params = BarrierParams::new(100.0, barrier, 5.0, rate, 0.0, 0.01).unwrap();
        let vanilla = crate::closed_form::bs_price(&crate::types::OptionMarketParams {
            spot: 100.,
            strike,
            time_to_expiry: 5.,
            rate,
            dividend_yield: 0.,
            volatility: 0.01,
            option_type: side,
        })
        .unwrap();
        let active = barrier_price(&params, strike, knock_in, side).unwrap();
        assert!((vanilla - expected).abs() < 1e-12);
        assert!((active - expected).abs() < 1e-12);
        assert_eq!(active, vanilla);
        assert_eq!(
            barrier_price(&params, strike, knock_out, side).unwrap(),
            0.0
        );
    }
}

#[test]
fn touch_probability_retains_diffusion_when_reflection_power_overflows() {
    // At the median terminal spot, the reflection power exceeds binary64.
    // Independent Gaussian tail evaluated at 40 standard deviations.
    let probability = barrier_touch_probability(
        &BarrierParams::new(100.0, 110.51709180756477, 1.0, 0.1000125, 0.0, 0.005).unwrap(),
        BarrierDirection::Up,
    )
    .unwrap();
    assert!((probability - 0.509_967_335_188_301_3).abs() < 1e-11);
}

// Offline Brownian bridge integration of the discounted payoff conditional
// on terminal log return. Split at the strike and barrier, integrate over
// +/-20 standard deviations. 128 and 256 Gauss-Legendre points per interval
// agree within 1e-11 in price units. Allow 1e-10 for f64 reflection terms,
// or 1e-9 under extreme drift relative to volatility.
#[test]
fn low_volatility_barrier_prices_match_conditional_bridge_integrals() {
    for (params, strike, kind, side, expected) in [
        (
            BarrierParams::new(100.0, 110.51709180756477, 1.0, 0.1000125, 0.0, 0.005).unwrap(),
            105.,
            BarrierType::UpAndOut,
            OptionType::Call,
            2.2475264352053874,
        ),
        (
            BarrierParams::new(100.0, 90.48374180359595, 1.0, -0.0999875, 0.0, 0.005).unwrap(),
            95.,
            BarrierType::DownAndOut,
            OptionType::Put,
            2.2458678463090895,
        ),
    ] {
        let actual = barrier_price(&params, strike, kind, side).unwrap();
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
            let params = BarrierParams::new(100.0, barrier, 2.0, rate, dividend, vol).unwrap();
            let actual =
                barrier_cash(&params, kind.direction(), BarrierCash::HitAtHit, 1.0).unwrap();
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
    for (dividend, barrier, kind, probability, at_hit) in [
        (
            -0.02,
            110.0,
            BarrierType::UpAndOut,
            0.6032611578563873,
            0.6069987701035655,
        ),
        (
            -0.02,
            90.0,
            BarrierType::DownAndOut,
            0.6296441493382614,
            0.6338676566678854,
        ),
        (
            -1e-08,
            110.0,
            BarrierType::UpAndOut,
            0.5725376231169972,
            0.576074519720468,
        ),
        (
            -1e-08,
            90.0,
            BarrierType::DownAndOut,
            0.6603943322672818,
            0.6648118650099502,
        ),
        (
            0.0,
            110.0,
            BarrierType::UpAndOut,
            0.5725376077152469,
            0.5760745042166768,
        ),
        (
            0.0,
            90.0,
            BarrierType::DownAndOut,
            0.6603943474647853,
            0.6648118803009674,
        ),
        (
            1e-08,
            110.0,
            BarrierType::UpAndOut,
            0.5725375923134965,
            0.5760744887128858,
        ),
        (
            1e-08,
            90.0,
            BarrierType::DownAndOut,
            0.6603943626622885,
            0.6648118955919845,
        ),
    ] {
        let params = BarrierParams::new(100.0, barrier, 1.0, -0.02, dividend, 0.2).unwrap();
        let actual = barrier_cash(&params, kind.direction(), BarrierCash::HitAtHit, 1.0).unwrap();
        let p_hit = barrier_touch_probability(&params, kind.direction()).unwrap();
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
    for (params, strike, references) in [
        // Independent terminal bridge integrals. Expired options settle at intrinsic.
        (
            BarrierParams::new(100.0, 90.0, 1.0, 0.05, 0.02, 0.2).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 110.0, 1.0, 0.05, 0.02, 0.2).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 120.0, 0.5, 0.03, 0.0, 0.3).unwrap(),
            105.0,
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
            BarrierParams::new(100.0, 80.0, 2.0, -0.01, 0.01, 0.15).unwrap(),
            95.0,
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
            BarrierParams::new(100.0, 95.0, 0.75, 0.04, 0.06, 0.25).unwrap(),
            85.0,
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
            BarrierParams::new(100.0, 100.0, 1.0, 0.05, 0.02, 0.2).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 99.999, 1.0, 0.05, 0.02, 0.2).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 90.0, 0.0, 0.05, 0.02, 0.2).unwrap(),
            100.0,
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        ),
        (
            BarrierParams::new(100.0, 110.0, 0.0, 0.05, 0.02, 0.2).unwrap(),
            90.0,
            [10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.0],
        ),
        (
            BarrierParams::new(100.0, 90.0, 1.0, 0.05, 0.02, 0.0).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 110.0, 1.0, 0.05, 0.02, 0.0).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 110.0, 0.0, 0.05, 0.02, 0.2).unwrap(),
            100.0,
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        ),
        // Strike/barrier regimes including Haug (2007) Table 4.17 inputs.
        (
            BarrierParams::new(100.0, 120.0, 1.0, 0.05, 0.02, 0.2).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 80.0, 1.0, 0.05, 0.02, 0.2).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 115.0, 0.5, 0.08, 0.04, 0.25).unwrap(),
            85.0,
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
            BarrierParams::new(100.0, 90.0, 0.5, 0.08, 0.04, 0.25).unwrap(),
            85.0,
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
            BarrierParams::new(100.0, 130.0, 0.5, 0.08, 0.04, 0.25).unwrap(),
            105.0,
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
            BarrierParams::new(100.0, 90.0, 0.5, 0.08, 0.04, 0.25).unwrap(),
            105.0,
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
            BarrierParams::new(100.0, 90.0, 0.5, 0.08, 0.04, 0.25).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 95.0, 0.5, 0.08, 0.04, 0.25).unwrap(),
            90.0,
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
            BarrierParams::new(100.0, 110.0, 0.5, 0.08, 0.04, 0.25).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 105.0, 0.5, 0.08, 0.04, 0.25).unwrap(),
            110.0,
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
            BarrierParams::new(100.0, 120.0, 0.5, 0.08, 0.04, 0.25).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 115.0, 0.5, 0.08, 0.04, 0.25).unwrap(),
            100.0,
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
            BarrierParams::new(50.0, 65.0, 0.25, 0.1, 0.0, 0.4).unwrap(),
            55.0,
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
            BarrierParams::new(50.0, 40.0, 0.25, 0.1, 0.0, 0.4).unwrap(),
            55.0,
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
            BarrierParams::new(100.0, 95.0, 0.5, 0.05, 0.02, 0.25).unwrap(),
            95.0,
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
            BarrierParams::new(100.01, 100.0, 0.5, 0.05, 0.02, 0.2).unwrap(),
            100.0,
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
            BarrierParams::new(99.99, 100.0, 0.5, 0.05, 0.02, 0.2).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 85.0, 1.0, 0.05, 0.0, 0.2).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 115.0, 1.0, 0.05, 0.0, 0.2).unwrap(),
            100.0,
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
            BarrierParams::new(100.0, 120.0, 0.0027397260273972603, 0.05, 0.02, 0.2).unwrap(),
            100.0,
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
            BarrierParams::new(110.0, 100.0, 1.0, 0.05, 0.02, 0.25).unwrap(),
            90.0,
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
            BarrierParams::new(90.0, 100.0, 1.0, 0.05, 0.02, 0.25).unwrap(),
            110.0,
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
            let actual = barrier_price(&params, strike, kind, side).unwrap();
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
        let params = BarrierParams::new(100.0, barrier, 1.0, 0.05, 0.02, 0.2).unwrap();
        let actual_call = barrier_price(&params, 100., kind, OptionType::Call).unwrap();
        let actual_put = barrier_price(&params, 100., kind, OptionType::Put).unwrap();
        assert!((actual_call - call).abs() < 1e-10);
        assert!((actual_put - put).abs() < 1e-10);
        let actual = barrier_cash(
            &params,
            kind.direction(),
            BarrierCash::from_rebate(kind, PayoutTiming::AtExpiry).unwrap(),
            5.,
        )
        .unwrap();
        assert!((actual - rebate).abs() < 1e-10);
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
            BarrierParams::new(100.0, barrier, 0.0, 0.05, 0.02, 0.2).unwrap(),
            BarrierParams::new(100.0, barrier, 1.0, 0.0, 0.0, 0.0).unwrap(),
        ] {
            for side in [OptionType::Call, OptionType::Put] {
                assert_eq!(barrier_price(&params, 100., kind, side).unwrap(), 0.0);
            }
        }
    }
}

#[test]
fn test_up_out_call_knocked_out() {
    let price = barrier_price(
        &BarrierParams::new(125.0, 120.0, 1.0, 0.05, 0.02, 0.2).unwrap(),
        100.,
        BarrierType::UpAndOut,
        OptionType::Call,
    )
    .unwrap();
    assert_eq!(price, 0.0, "Already above barrier should be zero");
}

#[test]
fn test_down_out_call_knocked_out() {
    let price = barrier_price(
        &BarrierParams::new(75.0, 80.0, 1.0, 0.05, 0.02, 0.2).unwrap(),
        100.,
        BarrierType::DownAndOut,
        OptionType::Call,
    )
    .unwrap();
    assert_eq!(price, 0.0, "Already below barrier should be zero");
}

#[test]
fn test_touch_probability_and_rebate_handle_deterministic_and_near_zero_vol_cases() {
    let hit_up = barrier_touch_probability(
        &BarrierParams::new(100.0, 120.0, 1.0, 0.30, 0.0, 0.0).unwrap(),
        BarrierDirection::Up,
    )
    .unwrap();
    let no_hit_up = barrier_touch_probability(
        &BarrierParams::new(100.0, 120.0, 1.0, 0.0, 0.0, 0.0).unwrap(),
        BarrierDirection::Up,
    )
    .unwrap();
    let hit_down = barrier_touch_probability(
        &BarrierParams::new(100.0, 80.0, 1.0, -0.30, 0.0, 0.0).unwrap(),
        BarrierDirection::Down,
    )
    .unwrap();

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

    let p_no_hit = BarrierParams::new(100.0, 120.0, 1.0, 0.0, 0.0, 0.0).unwrap();
    let rebate_no_hit = barrier_cash(
        &p_no_hit,
        BarrierDirection::Up,
        BarrierCash::NoHitAtExpiry,
        5.,
    )
    .unwrap();
    assert_eq!(
        rebate_no_hit, 5.0,
        "knock-in rebate should pay in full when zero-vol path never hits"
    );

    let near_zero_prob = barrier_touch_probability(
        &BarrierParams::new(100.0, 120.0, 0.1, 0.05, 0.0, 1e-4).unwrap(),
        BarrierDirection::Up,
    )
    .unwrap();
    assert_eq!(near_zero_prob, 0.0);
}

#[test]
fn checked_terms_precede_shortcuts() {
    for bad in [0., -100., f64::NAN, f64::INFINITY] {
        assert!(BarrierParams::new(bad, 90., 1., 0.05, 0.02, 0.2).is_err());
        assert!(BarrierParams::new(100., bad, 1., 0.05, 0.02, 0.2).is_err());
        let p = BarrierParams::new(100., 90., 0., 0.05, 0.02, 0.).unwrap();
        assert!(barrier_price(&p, bad, BarrierType::UpAndOut, OptionType::Call).is_err());
    }
    assert!(BarrierParams::new(130., 120., -0.25, 0.05, 0., 0.2).is_err());
    assert!(BarrierParams::new(100., 90., 1., 0.05, 0., f64::NAN).is_err());
}

#[test]
fn adjacent_down_and_out_call_retains_the_surviving_premium() {
    // USD per EUR, before any rebate. Independently integrated the
    // discounted terminal payoff times the conditional Brownian bridge
    // survival probability over the terminal normal, from exercise to
    // +16 SD. Decimal(60) Simpson grids of 8192 and 16384 cells differ
    // by under 1e-29. Allow 1e-27 for floating-point moment differencing.
    let p = BarrierParams::new(0.950_000_000_000_000_1, 0.95, 1., 0.04, 0.025, 0.1).unwrap();
    let call = barrier_price(&p, 1.1, BarrierType::DownAndOut, OptionType::Call).unwrap();
    assert!((call - 2.326_859_397_261_54e-17).abs() < 1e-27);
}

#[test]
fn scaled_first_passage_and_killed_density() {
    // Independent first-passage and killed-density bounds in record 05.
    let p = BarrierParams::new(1., 1f64.next_down(), 1., 0.03125, 0., 0.25).unwrap();
    let put = barrier_price(&p, 1., BarrierType::DownAndOut, OptionType::Put).unwrap();
    assert!((put / 1.25325083246e-63 - 1.).abs() < 1e-11);
    let p = BarrierParams::new(1., 1f64.next_up(), 1., 0., -8., 4.).unwrap();
    let cash = barrier_cash(&p, BarrierDirection::Up, BarrierCash::NoHitAtExpiry, 1.).unwrap();
    assert!((cash / 4.42914905198e-17 - 1.).abs() < 1e-11);
    let p = BarrierParams::new(1., 235385266837020000., 1., 0., -0.5, 1.).unwrap();
    let cash = barrier_cash(
        &p,
        BarrierDirection::Up,
        BarrierCash::HitAtExpiry,
        2f64.powi(1023),
    )
    .unwrap();
    assert!((cash / 6.57217472029e-42 - 1.).abs() < 1e-11);
    let p = BarrierParams::new(1., 1.25, 1., -0.125, -0.15625, 0.25).unwrap();
    let cash = barrier_cash(&p, BarrierDirection::Up, BarrierCash::HitAtHit, 1.).unwrap();
    assert!((cash - 0.39569660547230932).abs() < 1e-12);
}

#[test]
fn knock_out_rebate_timing_matches_first_passage_values() {
    for (barrier, kind, rate, vol, probability, expiry, hit) in [
        (
            120.0,
            BarrierType::UpAndOut,
            0.05,
            0.3,
            0.5488641627493247,
            2.610478708305532,
            2.6938802449484656,
        ),
        (
            80.0,
            BarrierType::DownAndOut,
            0.05,
            0.3,
            0.4513329883772376,
            2.146606093961336,
            2.208664418166621,
        ),
        (
            120.0,
            BarrierType::UpAndOut,
            0.0,
            0.25,
            0.4238287755643438,
            2.119143877821719,
            2.119143877821719,
        ),
    ] {
        let p = BarrierParams::new(100.0, barrier, 1.0, rate, 0.0, vol).unwrap();
        let at_expiry = barrier_cash(&p, kind.direction(), BarrierCash::HitAtExpiry, 5.0).unwrap();
        let at_hit = barrier_cash(&p, kind.direction(), BarrierCash::HitAtHit, 5.0).unwrap();
        let p_hit = barrier_touch_probability(&p, kind.direction()).unwrap();
        assert!((at_expiry - expiry).abs() < 1e-12);
        assert!((at_hit - hit).abs() < 1e-12);
        assert!((p_hit - probability).abs() < 1e-12);
    }
}

#[test]
fn rebate_timing_edge_cases() {
    let p = BarrierParams::new(100.0, 120.0, 1.0, 0.05, 0.0, 0.25).unwrap();
    for bt in [BarrierType::UpAndIn, BarrierType::DownAndIn] {
        assert!(BarrierCash::from_rebate(bt, PayoutTiming::AtHit).is_err());
    }
    let ki_exp = barrier_cash(&p, BarrierDirection::Up, BarrierCash::NoHitAtExpiry, 5.).unwrap();
    assert!((ki_exp - 2.418848598529816).abs() < 1e-12);

    let breached = BarrierParams::new(125.0, 120.0, 1.0, 0.05, 0.0, 0.25).unwrap();
    let v = barrier_cash(
        &breached,
        BarrierType::UpAndOut.direction(),
        BarrierCash::HitAtHit,
        5.0,
    )
    .unwrap();
    assert!(
        (v - 5.0).abs() < 1e-12,
        "already-breached at-hit KO rebate pays the full undiscounted amount, got {v}"
    );
}
