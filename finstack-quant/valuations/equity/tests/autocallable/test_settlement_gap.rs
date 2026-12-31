//! Settlement-gap regression: an autocallable whose `expiry` (settlement) is
//! strictly after the final observation date must FIX the terminal payoff on
//! the final observation date and only DEFER payment to expiry.
//!
//! Before the fix, the Monte Carlo path state kept overwriting `final_spot` on
//! every step at-or-past the last observation date, so the terminal payoff
//! sampled the spot at the grid endpoint (`expiry`) — picking up an extra
//! `e^{(r-q)·gap}` of risk-neutral drift that the contract does not pay.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::helpers::*;
use finstack_quant_core::dates::DayCount;
use finstack_quant_valuations_core::instruments::Instrument;
use time::macros::date;

fn pv(inst: &finstack_quant_valuations_equity::autocallable::Autocallable) -> f64 {
    let as_of = date!(2025 - 01 - 01);
    // Near-zero vol makes every path deterministic: S(t) = S0 / DF(as_of, t)
    // (q = 0), so the MC mean equals the analytic value to high precision.
    let market = build_market_with_day_count(as_of, 100.0, 1e-4, 0.03, 0.0, DayCount::Act365F);
    inst.value(&market, as_of)
        .expect("autocallable pv")
        .amount()
}

#[test]
fn terminal_payoff_is_fixed_on_last_observation_not_at_expiry() {
    let observation_dates = vec![
        date!(2025 - 04 - 01),
        date!(2025 - 07 - 01),
        date!(2025 - 10 - 01),
        date!(2026 - 01 - 01),
    ];

    let mut at_obs =
        create_quarterly_autocallable(observation_dates, DayCount::Act365F, Some("base"));
    // Barriers far above the deterministic ~3%/yr drift so the note never
    // autocalls and always reaches the terminal payoff.
    for row in &mut at_obs.observations {
        row.call = Some(1.5);
        row.coupon = Some((0.7, 0.));
    }

    let mut deferred = at_obs.clone();
    deferred.expiry = date!(2026 - 07 - 01); // six-month settlement gap
    deferred.observations.last_mut().unwrap().payment_date = Some(deferred.expiry);

    // Independent USD values at 3% continuous ACT/365F. The fully participating
    // note carries no net discount until the 181-day settlement gap starts.
    let expected = 98523.3399247085;
    assert!((pv(&deferred) - expected).abs() / expected < 1e-4);
    assert!((pv(&at_obs) - 100_000.0).abs() / 100_000.0 < 1e-4);
}

#[test]
fn early_autocall_is_discounted_to_contractual_payment_date() {
    let as_of = date!(2025 - 01 - 01);
    let observation_dates = vec![
        date!(2025 - 04 - 01),
        date!(2025 - 07 - 01),
        date!(2025 - 10 - 01),
        date!(2026 - 01 - 01),
    ];
    let mut same_day =
        create_quarterly_autocallable(observation_dates, DayCount::Act365F, Some("base"));
    for row in &mut same_day.observations {
        row.call = Some(1.);
        row.coupon = Some((2., 0.));
    }

    let mut delayed = same_day.clone();
    delayed.observations[0].payment_date = Some(date!(2025 - 05 - 01));

    let market = build_market_with_day_count(as_of, 100.0, 1e-4, 0.03, 0.0, DayCount::Act365F);
    // USD 100,000 on day 90 or 120 at 3% continuous ACT/365F.
    let same_pv = same_day
        .value(&market, as_of)
        .expect("same-day pv")
        .amount();
    let delayed_pv = delayed.value(&market, as_of).expect("delayed pv").amount();
    let expected_same = 99263.0032118035;
    let expected_delayed = 99018.5466303754;
    assert!((same_pv - expected_same).abs() / expected_same < 1e-4);
    assert!((delayed_pv - expected_delayed).abs() / expected_delayed < 1e-4);
}

#[test]
fn terminal_principal_and_last_coupon_use_their_own_payment_dates() {
    use finstack_quant_models::monte_carlo::payoff::autocallable::FinalPayoffType;

    let as_of = date!(2025 - 01 - 01);
    let observations = vec![date!(2025 - 07 - 01), date!(2026 - 01 - 01)];
    let market = build_market_with_day_count(as_of, 100.0, 0.0, 0.08, 0.0, DayCount::Act365F);
    // Independent USD cashflow values at 8% continuous ACT/365F. Principal
    // pays on day 546. Coupons pay on days 181 and 365 or 396. The day-365
    // values exclude coupons already paid by the roll date.
    use finstack_quant_valuations_core::instruments::PaymentDisposition::Discharged;
    for (coupon, final_coupon_payment, last_status, expected, expected_rolled) in [
        (
            0.0,
            date!(2026 - 01 - 01),
            Some(Discharged),
            88721.2074935624,
            96110.5367062828,
        ),
        (
            0.0,
            date!(2026 - 02 - 01),
            None,
            88721.2074935624,
            96110.5367062828,
        ),
        (
            0.02,
            date!(2026 - 01 - 01),
            Some(Discharged),
            92489.6509204614,
            96110.5367062828,
        ),
        (
            0.02,
            date!(2026 - 02 - 01),
            None,
            92477.1491742754,
            98096.9937263163,
        ),
    ] {
        let mut note = create_quarterly_autocallable(
            observations.clone(),
            DayCount::Act365F,
            Some("separate-settlement"),
        );
        note.expiry = date!(2026 - 07 - 01);
        note.observations[1].payment_date = Some(final_coupon_payment);
        for row in &mut note.observations {
            row.call = Some(10.);
            row.coupon = Some((0.1, coupon));
        }
        note.final_payoff_type = FinalPayoffType::CapitalProtection {
            cap_level: 1.5,
            floor: 1.0,
            participation_rate: 0.0,
        };

        let actual = note.value(&market, as_of).unwrap().amount();
        assert!(
            (actual - expected).abs() < 1e-7,
            "coupon={coupon}, last_coupon={final_coupon_payment}: {actual} vs {expected}"
        );

        // Roll across the final observation with its known fixing.
        let roll_date = observations[1];
        note.initial_level = Some(100.0);
        note.observations[0].coupon_status = Some(Discharged);
        note.observations[1].coupon_status = last_status;
        note.past_fixings = observations.iter().map(|&date| (date, 100.0)).collect();
        let rolled_pv = note.value(&market, roll_date).unwrap().amount();
        assert!((rolled_pv - expected_rolled).abs() < 1e-7);
    }
}
