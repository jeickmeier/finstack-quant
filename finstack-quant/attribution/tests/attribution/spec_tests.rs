//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_attribution::{AttributionEnvelope, AttributionMethod, AttributionSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, create_date};
use finstack_quant_core::market_data::context::MarketContextState;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use std::collections::BTreeMap;
use time::Month;

fn empty_market_state() -> MarketContextState {
    MarketContextState {
        fixing_cutoff: None,
        fixings_known_through: None,
        published_fixings: Default::default(),
        schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
        curves: vec![],
        fx: None,
        surfaces: vec![],
        prices: BTreeMap::new(),
        series: vec![],
        inflation_indices: vec![],
        dividends: vec![],
        credit_indices: vec![],
        fx_delta_vol_surfaces: vec![],
        hierarchy: None,
        overnight_projections: Default::default(),
        student_t_fits: Vec::new(),
        cap_floor_hw1f_models: Vec::new(),
        swaption_hw1f_models: Vec::new(),
        stochastic_vol_models: Vec::new(),
        vol_cubes: vec![],
    }
}

fn test_dates() -> (Date, Date) {
    (
        create_date(2025, Month::January, 1).expect("Valid date"),
        create_date(2025, Month::January, 2).expect("Valid date"),
    )
}

#[test]
fn spec_rejects_unknown_metrics() {
    let bond = {
    let __issue = create_date(2024, Month::January, 1).expect("Valid issue date");
    let __maturity = create_date(2034, Month::January, 1).expect("Valid maturity");
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("TEST-BOND".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("Bond construction should succeed");

    let (as_of_t0, as_of_t1) = test_dates();

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: empty_market_state(),
            market_t1: empty_market_state(),
            options: finstack_quant_attribution::AttributionOptions {
                metrics: Some(vec!["dv01".to_string(), "unknown_metric".to_string()]),
                ..finstack_quant_attribution::AttributionOptions::new(
                    as_of_t0,
                    as_of_t1,
                    AttributionMethod::MetricsBased,
                )
            },
        },
    };

    let envelope = AttributionEnvelope::new(spec);
    let result = finstack_quant_attribution::attribute_pnl_envelope(&envelope);
    assert!(
        result.is_err(),
        "Unknown metrics should trigger validation error"
    );

    let err = result.unwrap_err();
    if let finstack_quant_core::Error::Validation(msg) = err {
        assert!(
            msg.contains("unknown_metric"),
            "Error message should include unknown metric name: {msg}"
        );
    } else {
        panic!("Expected validation error, got {:?}", err);
    }
}

#[test]
fn batch_shared_inputs_preserve_order_and_single_results() {
    use finstack_quant_valuations::pricer::ParsedInstrument;

    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../fixtures/production_convertible_credit.json"
    ))
    .unwrap();
    let mut spec: AttributionSpec = serde_json::from_value(serde_json::json!({
        "instrument": fixture["instrument"]["instrument"],
        "market_t0": fixture["market_t0"],
        "market_t1": fixture["market_t1"],
        "as_of_t0": fixture["as_of_t0"],
        "as_of_t1": fixture["as_of_t1"],
        "method": "parallel",
    }))
    .unwrap();
    let first = spec.execute().unwrap().attribution;
    let mut second_payload = serde_json::to_value(&spec.instrument).unwrap();
    second_payload["spec"]["id"] = "SECOND".into();
    let second = serde_json::from_value(second_payload).unwrap();
    let prepare =
        |instrument| ParsedInstrument::from_instrument_json(instrument, None, None).unwrap();
    let (market_t0, market_t1) = spec.inputs.evaluation_markets().unwrap();
    let batch = finstack_quant_attribution::attribute_pnl_many(
        &spec.inputs.options,
        &market_t0,
        &market_t1,
        vec![prepare(spec.instrument.clone()), prepare(second)],
    )
    .unwrap();
    assert_eq!(batch[0].meta.instrument_id, first.meta.instrument_id);
    assert_eq!(batch[1].meta.instrument_id, "SECOND");
    assert_eq!(
        serde_json::to_value(&batch[0]).unwrap(),
        serde_json::to_value(&first).unwrap()
    );
    assert_eq!(batch[1].total_pnl, first.total_pnl);
    assert!(
        finstack_quant_attribution::attribute_pnl_many(
            &spec.inputs.options,
            &market_t0,
            &market_t1,
            vec![]
        )
        .unwrap()
        .is_empty()
    );
    spec.inputs.options.as_of_t1 = spec.inputs.options.as_of_t0 - time::Duration::days(1);
    assert!(
        finstack_quant_attribution::attribute_pnl_many(
            &spec.inputs.options,
            &market_t0,
            &market_t1,
            vec![prepare(spec.instrument)]
        )
        .is_err()
    );
}
