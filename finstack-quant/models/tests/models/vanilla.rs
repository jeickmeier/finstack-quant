use finstack_quant_models::closed_form::{
    bs_greeks, bs_greeks_many, bs_price, bs_price_many, checked_closed_form_value,
    vanilla_expiry_payoff,
};
use finstack_quant_models::types::{OptionMarketParams, OptionType};

#[test]
fn broadcast_rows_match_scalar_prices_and_greeks_exactly() {
    // At S = 100, sigma = 0.2, T = 0.5, reassociating S * sigma * sqrt(T)
    // changes the last bit of gamma.
    for option_type in [OptionType::Call, OptionType::Put] {
        for (volatility, time_to_expiry) in [(0.2, 0.5), (0.0, 0.5), (0.2, 0.0)] {
            let market = OptionMarketParams {
                spot: 100.0,
                strike: 100.0,
                rate: -0.02,
                dividend_yield: 0.0,
                volatility,
                time_to_expiry,
                option_type,
            };
            let spots = &[100.0, 80.0, 125.0][..];
            let strikes = &[100.0, 90.0, 120.0][..];
            for (s, k) in [
                (None, None),
                (Some(spots), None),
                (None, Some(strikes)),
                (Some(spots), Some(strikes)),
                (Some(&spots[..1]), Some(strikes)),
                (Some(spots), Some(&strikes[..1])),
            ] {
                let prices = bs_price_many(&market, s, k).unwrap();
                let greeks = bs_greeks_many(&market, s, k, 360.0).unwrap();
                let n = if s.is_none() && k.is_none() { 1 } else { 3 };
                assert_eq!(prices.len(), n);
                assert_eq!(greeks.len(), n);
                for i in 0..n {
                    let row = OptionMarketParams {
                        spot: s.map_or(market.spot, |v| v[i % v.len()]),
                        strike: k.map_or(market.strike, |v| v[i % v.len()]),
                        ..market.clone()
                    };
                    assert_eq!(prices[i], bs_price(&row).unwrap());
                    assert_eq!(greeks[i], bs_greeks(&row, 360.0).unwrap());
                }
            }
        }
    }
}

#[test]
fn batches_reject_empty_mismatched_or_invalid_coordinates() {
    let market = OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.03,
        dividend_yield: 0.01,
        volatility: 0.2,
        time_to_expiry: 1.0,
        option_type: OptionType::Call,
    };
    let strikes = &[100.0, 101.0][..];
    for spots in [
        &[][..],
        &[90.0, 95.0, 100.0],
        &[90.0, 0.0],
        &[90.0, f64::NAN],
    ] {
        for (s, k) in [(spots, strikes), (strikes, spots)] {
            assert!(bs_price_many(&market, Some(s), Some(k)).is_err());
            assert!(bs_greeks_many(&market, Some(s), Some(k), 365.0).is_err());
        }
    }
    assert!(bs_greeks_many(&market, None, None, 0.0).is_err());
    let overridden = OptionMarketParams {
        spot: 0.0,
        strike: 0.0,
        ..market
    };
    let spots = Some(std::slice::from_ref(&market.spot));
    let strikes = Some(std::slice::from_ref(&market.strike));
    assert_eq!(
        bs_price_many(&overridden, spots, strikes).unwrap(),
        [bs_price(&market).unwrap()]
    );
    assert_eq!(
        bs_greeks_many(&overridden, spots, strikes, 365.0).unwrap(),
        [bs_greeks(&market, 365.0).unwrap()]
    );
    let overflow = OptionMarketParams {
        volatility: 0.0,
        rate: -710.0,
        ..market
    };
    assert!(bs_price_many(&overflow, None, None).is_err());
}

#[test]
fn vanilla_expiry_payoff_matches_intrinsic() {
    let call = vanilla_expiry_payoff(110.0, 100.0, OptionType::Call).expect("call");
    let put = vanilla_expiry_payoff(90.0, 100.0, OptionType::Put).expect("put");
    assert!((call - 10.0).abs() < 1e-12);
    assert!((put - 10.0).abs() < 1e-12);
    assert!((vanilla_expiry_payoff(90.0, 100.0, OptionType::Call).expect("otm")).abs() < 1e-12);
    assert!(vanilla_expiry_payoff(100.0, 0.0, OptionType::Call).is_err());
    assert!(vanilla_expiry_payoff(-1.0, 100.0, OptionType::Call).is_err());
    assert!(
        (vanilla_expiry_payoff(0.0, 100.0, OptionType::Put).expect("zero spot") - 100.0).abs()
            < 1e-12
    );
}

#[test]
fn checked_closed_form_value_rejects_non_finite_result() {
    let err = checked_closed_form_value(f64::NAN, "Black-Scholes price")
        .expect_err("non-finite closed-form values must error");
    let message = err.to_string();
    assert!(
        message.contains("Black-Scholes price is not finite"),
        "unexpected error: {message}"
    );
}

#[test]
fn checked_price_rejects_negative_volatility() {
    let error = bs_price(&OptionMarketParams {
        spot: 100.0,
        strike: 102.0,
        rate: 0.05,
        dividend_yield: 0.0,
        volatility: -0.2,
        time_to_expiry: 1.0,
        option_type: OptionType::Call,
    })
    .expect_err("negative volatility must be rejected");
    assert!(error.to_string().contains("non-negative"));
}

#[test]
fn test_bs_greeks_display() {
    let greeks = bs_greeks(
        &OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.02,
            option_type: OptionType::Call,
        },
        365.0,
    )
    .unwrap()
    .unwrap();
    let s = format!("{}", greeks);
    assert!(s.contains("Δ="));
    assert!(s.contains("Γ="));
    assert!(s.contains("V="));
}

#[test]
fn test_bs_greeks_is_valid() {
    // Normal ATM call should be valid
    let greeks = bs_greeks(
        &OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.02,
            option_type: OptionType::Call,
        },
        365.0,
    )
    .unwrap()
    .unwrap();
    assert!(greeks.is_valid(), "ATM call Greeks should be valid");

    // Normal ATM put should be valid
    let put_greeks = bs_greeks(
        &OptionMarketParams {
            spot: 100.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 1.0,
            dividend_yield: 0.02,
            option_type: OptionType::Put,
        },
        365.0,
    )
    .unwrap()
    .unwrap();
    assert!(put_greeks.is_valid(), "ATM put Greeks should be valid");

    // Deep ITM call should still be valid
    let deep_itm = bs_greeks(
        &OptionMarketParams {
            spot: 200.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 0.01,
            dividend_yield: 0.02,
            option_type: OptionType::Call,
        },
        365.0,
    )
    .unwrap()
    .unwrap();
    assert!(deep_itm.is_valid(), "Deep ITM call Greeks should be valid");

    // Deep OTM put should still be valid
    let deep_otm = bs_greeks(
        &OptionMarketParams {
            spot: 200.0,
            strike: 100.0,
            rate: 0.05,
            volatility: 0.20,
            time_to_expiry: 0.01,
            dividend_yield: 0.02,
            option_type: OptionType::Put,
        },
        365.0,
    )
    .unwrap()
    .unwrap();
    assert!(deep_otm.is_valid(), "Deep OTM put Greeks should be valid");
}

#[test]
fn whole_greek_bundle_is_unavailable_at_expiry() {
    for spot in [90.0, 100.0, 110.0] {
        for option_type in [OptionType::Call, OptionType::Put] {
            let inputs = OptionMarketParams {
                spot,
                strike: 100.0,
                rate: 0.05,
                volatility: 0.2,
                time_to_expiry: 0.0,
                dividend_yield: 0.02,
                option_type,
            };
            assert!(bs_greeks(&inputs, 365.0).unwrap().is_none());
        }
    }
}
