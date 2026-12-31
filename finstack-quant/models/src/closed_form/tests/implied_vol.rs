use super::*;

fn invert_black(price: f64, forward: f64, strike: f64, expiry: f64, is_call: bool) -> Result<f64> {
    implied_vol(
        &OptionModel::Black76 {
            forward,
            strike,
            expiry,
            is_call,
        },
        price,
        &IvControls::new(20.0, 1e-15, 200, 0.0, 1e-8)?,
    )
}
fn invert_normal(price: f64, forward: f64, strike: f64, expiry: f64, is_call: bool) -> Result<f64> {
    implied_vol(
        &OptionModel::Bachelier {
            forward,
            strike,
            expiry,
            is_call,
        },
        price,
        &IvControls::new(1e3, 1e-17, 200, 0.0, 1e-8)?,
    )
}

// Independent 100-digit Decimal Gaussian power series at the exact binary64
// inputs. Round each unit quote to binary64, then invert that rounded quote
// offline before tabulating the reference volatility. This matters for short
// ITM quotes. A fixed 1e-13 covers numerical inversion and reference rounding.
#[test]
fn black_implied_volatility_from_independent_call_and_put_quotes() {
    for (forward, strike, expiry, call, call_iv, put, put_iv) in [
        (
            0.05,
            0.05,
            0.25,
            0.0019938805838372463,
            0.2,
            0.0019938805838372463,
            0.2,
        ),
        (
            0.05,
            0.05,
            0.5,
            0.0028185988898508313,
            0.2,
            0.0028185988898508313,
            0.2,
        ),
        (
            0.05,
            0.05,
            1.0,
            0.003982783727702899,
            0.2,
            0.003982783727702899,
            0.2,
        ),
        (
            0.05,
            0.05,
            2.0,
            0.005623145800914245,
            0.2,
            0.005623145800914245,
            0.2,
        ),
        (
            0.05,
            0.05,
            5.0,
            0.008846836312093927,
            0.2,
            0.008846836312093927,
            0.2,
        ),
        (
            0.05,
            0.05,
            10.0,
            0.012408518297707538,
            0.2,
            0.012408518297707538,
            0.2,
        ),
        (
            0.05,
            0.05,
            30.0,
            0.020805878961481745,
            0.2,
            0.020805878961481745,
            0.2,
        ),
        (
            0.05,
            0.05,
            1.0,
            1.9947113188941917e-05,
            0.001,
            1.9947113188941917e-05,
            0.001,
        ),
        (
            0.05,
            0.05,
            1.0,
            0.00019947030907408226,
            0.01,
            0.00019947030907408226,
            0.01,
        ),
        (
            0.05,
            0.05,
            1.0,
            0.0009972518195238043,
            0.05,
            0.0009972518195238043,
            0.05,
        ),
        (
            0.05,
            0.05,
            1.0,
            0.0019938805838372463,
            0.1,
            0.0019938805838372463,
            0.1,
        ),
        (
            0.05,
            0.05,
            1.0,
            0.009870632568292372,
            0.5,
            0.009870632568292372,
            0.5,
        ),
        (
            0.05,
            0.05,
            1.0,
            0.01914624612740131,
            1.0,
            0.01914624612740131,
            1.0,
        ),
        (
            0.05,
            0.05,
            1.0,
            0.034134474606854294,
            2.0,
            0.034134474606854294,
            2.0,
        ),
        (
            0.05,
            0.05,
            1.0,
            0.043319279873114194,
            3.0,
            0.043319279873114194,
            3.0,
        ),
        (
            0.05,
            0.055,
            1.0,
            0.002146005470704945,
            0.2,
            0.0071460054707049424,
            0.2,
        ),
        (
            0.05,
            0.06,
            1.0,
            0.0010736494052890743,
            0.2,
            0.01107364940528907,
            0.2,
        ),
        (
            0.05,
            0.07,
            1.0,
            0.00022501622595405473,
            0.2,
            0.02022501622595406,
            0.2,
        ),
        (
            0.05,
            0.08,
            1.0,
            3.979877398277807e-05,
            0.2,
            0.030039798773982777,
            0.2,
        ),
        (
            0.05,
            0.1,
            1.0,
            9.431090880750194e-07,
            0.2,
            0.05000094310908808,
            0.2,
        ),
        (
            0.05,
            0.045,
            1.0,
            0.0067945540580274045,
            0.2,
            0.0017945540580273998,
            0.2,
        ),
        (
            0.05,
            0.04,
            1.0,
            0.010592964756605214,
            0.2,
            0.0005929647566052127,
            0.2,
        ),
        (
            0.05,
            0.03,
            1.0,
            0.020013055905953623,
            0.2,
            1.3055905953620292e-05,
            0.2,
        ),
        (
            0.05,
            0.02,
            1.0,
            0.030000002924383738,
            0.20000000000226845,
            2.9243837343818624e-09,
            0.2,
        ),
        (
            0.05,
            0.025,
            1.0,
            0.02500047155454404,
            0.2,
            4.715545440375097e-07,
            0.2,
        ),
        (
            0.05,
            0.05,
            0.01,
            0.0003989356314631604,
            0.2,
            0.0003989356314631604,
            0.2,
        ),
        (
            0.05,
            0.055,
            0.01,
            1.9211000065242126e-10,
            0.2,
            0.005000000192109998,
            0.19999999999992168,
        ),
        (
            0.05,
            0.045,
            0.01,
            0.005000000011650067,
            0.20000000001146306,
            1.1650062838442106e-11,
            0.2,
        ),
        (
            100.0,
            80.0,
            0.5,
            21.42543555527689,
            0.3,
            1.4254355552768916,
            0.3,
        ),
        (
            100.0,
            90.0,
            0.5,
            13.98983329721205,
            0.3,
            3.9898332972120496,
            0.3,
        ),
        (
            100.0,
            100.0,
            0.5,
            8.447002662322806,
            0.3,
            8.447002662322806,
            0.3,
        ),
        (
            100.0,
            110.0,
            0.5,
            4.745683813458088,
            0.3,
            14.745683813458088,
            0.3,
        ),
        (
            100.0,
            120.0,
            0.5,
            2.5037752087322374,
            0.3,
            22.503775208732236,
            0.3,
        ),
        (
            0.05,
            0.06,
            1.0,
            0.0018529415429469362,
            0.25,
            0.011852941542946931,
            0.25,
        ),
        (
            0.05,
            0.04,
            1.0,
            0.011132795065265915,
            0.25,
            0.0011327950652659138,
            0.25,
        ),
        (
            100.0,
            100.0,
            1.0,
            7.965567455405797,
            0.2,
            7.965567455405797,
            0.2,
        ),
        (
            100.0,
            110.0,
            0.5,
            3.4412147063992466,
            0.25,
            13.441214706399247,
            0.25,
        ),
    ] {
        for (quote, is_call, expected) in [(call, true, call_iv), (put, false, put_iv)] {
            let actual = invert_black(quote, forward, strike, expiry, is_call).unwrap();
            assert!(
                (actual - expected).abs() < 1e-13,
                "F={forward} K={strike} t={expiry} call={is_call}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn black_near_cap_iv_is_invariant_under_exact_rescaling() {
    // Q/scale = erf(sigma / sqrt(8)). The same target gap 2^-53
    // must survive even when ln(price) rounds to ln(scale).
    for (level, quote) in [
        (1.0, 0.999_999_999_999_999_9),
        (1.267_650_600_228_229_4e30, 1.267_650_600_228_229_3e30),
        (3.273_390_607_896_142e150, 3.273_390_607_896_141_5e150),
    ] {
        let vol = invert_black(quote, level, level, 1.0, true).unwrap();
        assert!(
            (vol - 16.584_722_151_627_19).abs() < 1e-10,
            "{level}: {vol}"
        );
    }
}

#[test]
fn black_intrinsic_only() {
    let f = 0.05;
    let k = 0.04;
    let t = 1.0;
    let intrinsic = 0.010_000_000_000_000_002;
    let vol = invert_black(intrinsic, f, k, t, true).expect("intrinsic should succeed");
    assert_eq!(vol, 0.0, "Intrinsic price should give vol = 0");
}

#[test]
fn black_zero_price_otm() {
    let f = 0.05;
    let k = 0.06;
    let t = 1.0;
    let vol = invert_black(0.0, f, k, t, true).expect("zero OTM should succeed");
    assert_eq!(vol, 0.0);
}

#[test]
fn black_err_negative_price() {
    assert!(invert_black(-0.001, 0.05, 0.05, 1.0, true).is_err());
}

#[test]
fn black_err_nan_price() {
    assert!(invert_black(f64::NAN, 0.05, 0.05, 1.0, true).is_err());
}

#[test]
fn black_err_non_positive_forward() {
    assert!(invert_black(0.001, 0.0, 0.05, 1.0, true).is_err());
    assert!(invert_black(0.001, -0.01, 0.05, 1.0, true).is_err());
}

#[test]
fn black_err_non_positive_strike() {
    assert!(invert_black(0.001, 0.05, 0.0, 1.0, true).is_err());
}

#[test]
fn black_err_non_positive_time() {
    assert!(invert_black(0.001, 0.05, 0.05, 0.0, true).is_err());
    assert!(invert_black(0.001, 0.05, 0.05, -1.0, true).is_err());
}

#[test]
fn black_err_arbitrage_below_intrinsic() {
    let f = 0.05;
    let k = 0.04;
    assert!(invert_black(0.009_000_000_000_000_001, f, k, 1.0, true).is_err());
}

#[test]
fn black_err_price_at_upper_bound() {
    // Call price = forward → vol = ∞ (not representable)
    assert!(invert_black(0.05, 0.05, 0.05, 1.0, true).is_err());
    // Put price = strike → vol = ∞
    assert!(invert_black(0.05, 0.05, 0.05, 1.0, false).is_err());
}

#[test]
fn black_err_infinite_inputs() {
    assert!(invert_black(0.001, f64::INFINITY, 0.05, 1.0, true).is_err());
    assert!(invert_black(0.001, 0.05, f64::INFINITY, 1.0, true).is_err());
    assert!(invert_black(0.001, 0.05, 0.05, f64::INFINITY, true).is_err());
}

#[test]
fn normal_implied_volatility_from_independent_call_and_put_quotes() {
    for (forward, strike, expiry, call, call_iv, put, put_iv) in [
        (
            0.03,
            0.03,
            0.25,
            0.0009973557010035817,
            0.005,
            0.0009973557010035817,
            0.005,
        ),
        (
            0.03,
            0.03,
            0.5,
            0.0014104739588693908,
            0.005,
            0.0014104739588693908,
            0.005,
        ),
        (
            0.03,
            0.03,
            1.0,
            0.0019947114020071634,
            0.005,
            0.0019947114020071634,
            0.005,
        ),
        (
            0.03,
            0.03,
            2.0,
            0.0028209479177387815,
            0.005,
            0.0028209479177387815,
            0.005,
        ),
        (
            0.03,
            0.03,
            5.0,
            0.004460310290381928,
            0.005,
            0.004460310290381928,
            0.005,
        ),
        (
            0.03,
            0.03,
            10.0,
            0.006307831305050401,
            0.005,
            0.006307831305050401,
            0.005,
        ),
        (
            0.03,
            0.03,
            1.0,
            0.0003989422804014327,
            0.001,
            0.0003989422804014327,
            0.001,
        ),
        (
            0.03,
            0.03,
            1.0,
            0.0007978845608028654,
            0.002,
            0.0007978845608028654,
            0.002,
        ),
        (
            0.03,
            0.03,
            1.0,
            0.003989422804014327,
            0.01,
            0.003989422804014327,
            0.01,
        ),
        (
            0.03,
            0.03,
            1.0,
            0.007978845608028654,
            0.02,
            0.007978845608028654,
            0.02,
        ),
        (
            0.03,
            0.035,
            1.0,
            0.0004165773529384308,
            0.005,
            0.005416577352938435,
            0.005,
        ),
        (
            0.03,
            0.04,
            1.0,
            4.245351308414815e-05,
            0.005,
            0.01004245351308415,
            0.005,
        ),
        (
            0.03,
            0.05,
            1.0,
            3.572629216202822e-08,
            0.005,
            0.020000035726292165,
            0.005,
        ),
        (
            0.03,
            0.025,
            1.0,
            0.005416577352938429,
            0.005,
            0.0004165773529384319,
            0.005,
        ),
        (
            0.03,
            0.02,
            1.0,
            0.010042453513084146,
            0.005,
            4.245351308414823e-05,
            0.005,
        ),
        (
            0.03,
            0.01,
            1.0,
            0.02000003572629216,
            0.005,
            3.572629216202839e-08,
            0.005,
        ),
        (
            100.0,
            90.0,
            0.5,
            10.984211791698833,
            15.0,
            0.9842117916988335,
            15.0,
        ),
        (
            100.0,
            110.0,
            0.5,
            0.9842117916988335,
            15.0,
            10.984211791698833,
            15.0,
        ),
        (
            100.0,
            100.0,
            1.0,
            7.978845608028654,
            20.0,
            7.978845608028654,
            20.0,
        ),
        (
            -0.005,
            0.0,
            1.0,
            0.0006798293476436002,
            0.006,
            0.0056798293476436005,
            0.006,
        ),
        (
            -0.02,
            -0.01,
            2.0,
            0.0011702025539845095,
            0.008,
            0.01117020255398451,
            0.008,
        ),
    ] {
        for (quote, is_call, expected) in [(call, true, call_iv), (put, false, put_iv)] {
            let actual = invert_normal(quote, forward, strike, expiry, is_call).unwrap();
            assert!(
                (actual - expected).abs() < 1e-13,
                "F={forward} K={strike} t={expiry} call={is_call}: {actual} vs {expected}"
            );
        }
    }
}

#[test]
fn bach_intrinsic_only() {
    let f = 0.03;
    let k = 0.02;
    let intrinsic = 0.009_999_999_999_999_998;
    let vol = invert_normal(intrinsic, f, k, 1.0, true).expect("intrinsic should succeed");
    assert_eq!(vol, 0.0);
}

#[test]
fn bach_zero_price_otm() {
    let vol = invert_normal(0.0, 0.03, 0.04, 1.0, true).expect("zero OTM should succeed");
    assert_eq!(vol, 0.0);
}

#[test]
fn bach_err_negative_price() {
    assert!(invert_normal(-0.001, 0.03, 0.03, 1.0, true).is_err());
}

#[test]
fn bach_err_non_positive_time() {
    assert!(invert_normal(0.001, 0.03, 0.03, 0.0, true).is_err());
    assert!(invert_normal(0.001, 0.03, 0.03, -1.0, true).is_err());
}

#[test]
fn bach_err_nan_inputs() {
    assert!(invert_normal(f64::NAN, 0.03, 0.03, 1.0, true).is_err());
    assert!(invert_normal(0.001, f64::NAN, 0.03, 1.0, true).is_err());
    assert!(invert_normal(0.001, 0.03, f64::NAN, 1.0, true).is_err());
    assert!(invert_normal(0.001, 0.03, 0.03, f64::NAN, true).is_err());
}

#[test]
fn bach_err_infinite_inputs() {
    assert!(invert_normal(0.001, f64::INFINITY, 0.03, 1.0, true).is_err());
    assert!(invert_normal(0.001, 0.03, f64::INFINITY, 1.0, true).is_err());
}

#[test]
fn bach_err_arbitrage_below_intrinsic() {
    let f = 0.03;
    let k = 0.02;
    assert!(invert_normal(0.008_999_999_999_999_998, f, k, 1.0, true).is_err());
}

#[test]
fn black_and_normal_vols_for_one_independent_atm_quote() {
    let quote = 0.003_982_783_727_702_899;
    let black = invert_black(quote, 0.05, 0.05, 1.0, true).unwrap();
    let normal = invert_normal(quote, 0.05, 0.05, 1.0, true).unwrap();
    assert!((black - 0.20).abs() < 1e-13);
    assert!((normal - 0.00998335830360034).abs() < 1e-13);
}

#[test]
fn discounted_cap_is_checked_before_binary64_rounding() {
    // A = exp(2^-54) is strictly above the quote even though round(A)=1.
    // B = A, so the ATM target has a finite positive inverse below 20.
    let model = OptionModel::BlackScholes {
        spot: 1.0,
        strike: 1.0,
        rate: -5.551_115_123_125_783e-17,
        div_yield: -5.551_115_123_125_783e-17,
        expiry: 1.0,
        is_call: true,
    };
    let controls = IvControls::new(20.0, 1e-12, 200, 0.0, 1e-9).unwrap();
    let iv = implied_vol(&model, 1.0, &controls).unwrap();
    assert!((16.0..17.0).contains(&iv));
    assert!(implied_vol(&model, 1.0_f64.next_up(), &controls).is_err());
}
