//! Autocallable note and cliquet option.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId, PriceId};
use finstack_quant_models::monte_carlo::payoff::autocallable::FinalPayoffType;
use finstack_quant_models::monte_carlo::payoff::cliquet::CliquetPayoffType;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_equity::autocallable::{AutocallRow, Autocallable};
use finstack_quant_valuations_equity::cliquet_option::CliquetOption;
use time::macros::date;

pub(crate) fn autocallable_note(mc_paths: usize) -> Autocallable {
    let observations = [
        date!(2025 - 04 - 01),
        date!(2025 - 07 - 01),
        date!(2025 - 10 - 01),
        date!(2026 - 01 - 01),
    ]
    .map(|date| AutocallRow {
        date,
        payment_date: Some(date),
        call: Some(1.0),
        coupon: Some((0.70, 0.02)),
        coupon_status: None,
    })
    .to_vec();
    Autocallable {
        id: "AUTO-BENCH".into(),
        underlying_ticker: "SPOT".into(),
        expiry: date!(2026 - 01 - 01),
        observations,
        memory_coupons: false,
        final_payoff_type: FinalPayoffType::Participation {
            cap_level: 1.5,
            participation_rate: 1.0,
        },
        principal_status: None,
        notional: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        day_count: DayCount::Act365F,
        discount_curve_id: CurveId::new("USD-OIS"),
        spot_id: "SPOT".into(),
        vol_surface_id: CurveId::new("SPOT_VOL"),
        div_yield_id: Some(PriceId::new("SPOT_DIV")),
        strike_setting_date: None,
        initial_level: Some(100.0),
        past_fixings: vec![],
        instrument_pricing_overrides: InstrumentPricingOverrides::default().with_mc_paths(mc_paths),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Attributes::new(),
    }
}

pub(crate) fn make_cliquet(as_of: Date, n_resets: usize) -> CliquetOption {
    let reset_dates: Vec<Date> = (1..=n_resets)
        .map(|i| {
            let days = (365 * i / n_resets) as i64;
            as_of + time::Duration::days(days)
        })
        .collect();

    CliquetOption::builder()
        .id(InstrumentId::new("CLIQ-BENCH"))
        .underlying_ticker("SPOT".to_string())
        .payoff_type(CliquetPayoffType::Additive)
        .strike_setting_date_opt(Some(as_of))
        .reset_dates(reset_dates)
        .expiry(as_of + time::Duration::days(365))
        .local_cap(0.05)
        .local_floor(0.0)
        .global_cap(0.20)
        .global_floor(0.0)
        .notional(Money::new(100_000.0, Currency::USD).expect("valid money fixture"))
        .day_count(DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .spot_id("SPOT".into())
        .vol_surface_id(CurveId::new("SPOT_VOL"))
        .div_yield_id_opt(Some(PriceId::new("SPOT_DIV")))
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .expect("cliquet option")
}
