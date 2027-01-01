//! Economic regressions for simplicity-review corrections.
use finstack_quant_cashflows::builder::{CashFlowMeta, CashFlowSchedule};
use finstack_quant_core::{
    cashflow::{CFKind, CashFlowParams},
    currency::Currency,
    dates::{DayCount, Tenor},
    money::Money,
};
use time::macros::date;

#[test]
fn tied_custom_coupon_intervals_choose_shorter_frequency() {
    let dates = [
        date!(2025 - 01 - 01),
        date!(2025 - 04 - 01),
        date!(2025 - 10 - 01),
    ];
    let mut flows: Vec<_> = dates
        .iter()
        .map(|&date| {
            CashFlowParams::new(
                date,
                None,
                Money::from((10_i64, Currency::USD)),
                CFKind::Fixed,
                0.25,
                Some(0.04),
            )
            .build()
            .expect("valid cashflow")
        })
        .collect();
    flows.push({
        let cash = Money::from((1000_i64, Currency::USD));
        CashFlowParams::new(dates[2], None, cash, CFKind::Notional, 0.0, None)
            .with_principal(cash.checked_neg(), dates[2])
            .build()
            .expect("valid cashflow")
    });
    let schedule = CashFlowSchedule::from_flows(
        flows,
        Some(finstack_quant_cashflows::builder::Opening {
            opening_date: date!(2024 - 10 - 01),
            balance: finstack_quant_core::money::Money::new(1000.0, Currency::USD)
                .expect("notional"),
            through_date: dates[2],
        }),
        CashFlowMeta {
            issue_date: Some(date!(2024 - 10 - 01)),
            maturity: Some(dates[2]),
            ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
            )
        },
    )
    .expect("valid schedule fixture");
    let bond = {
    let __schedule: finstack_quant_cashflows::builder::CashFlowSchedule = schedule;
    __schedule.validate().and_then(|()| {
        let __notional = __schedule.get_opening().ok_or_else(|| {
            finstack_quant_core::Error::Validation("tracked principal required".into())
        })?.balance;
        let __dates = __schedule.dates();
        if __dates.len() < 2 {
            return Err(finstack_quant_core::InputError::TooFewPoints.into());
        }
        let __issue = __schedule.get_meta().issue_date.unwrap_or(__dates[0]);
        let __maturity = __schedule.get_meta().maturity.unwrap_or(
            __dates.last().copied().ok_or(finstack_quant_core::InputError::TooFewPoints)?,
        );
        let __spec = finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
            0.0,
            Tenor::quarterly(),
            DayCount::Act365F,
        )?;
        let __overrides = finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default();
        __overrides.validate()?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("TIED".into())
            .notional(__notional)
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(__spec)
            .quote_compounding(finstack_quant_core::math::Compounding::QUARTERLY)
            .discount_curve_id("USD-OIS".into())
            .instrument_pricing_overrides(__overrides)
            .custom_cashflows_opt(Some(__schedule))
            .build()
    })
}
    .expect("custom bond");
    assert_eq!(bond.cashflow_spec.frequency(), Tenor::quarterly());
}

#[test]
fn structured_credit_json_acceptance_enforces_canonical_rules() {
    use finstack_quant_valuations::instruments::fixed_income::structured_credit::AdvanceRate;
    let valid = serde_json::json!({"asset_class":"*", "rate":0.8});
    let rate: AdvanceRate = serde_json::from_value(valid).unwrap();
    assert_eq!(rate.rate, 0.8);
    assert!(
        serde_json::from_value::<AdvanceRate>(serde_json::json!({"asset_class":"*", "rate":1.1}))
            .is_err()
    );
}

#[test]
fn tranche_table_retains_empty_schema_sums_duplicates_and_rejects_currency_loss() {
    use finstack_quant_core::table::TableColumnData;
    use finstack_quant_valuations::instruments::fixed_income::structured_credit::TrancheCashflows;
    let zero = Money::from((0_i64, Currency::USD));
    let mut cashflows = TrancheCashflows {
        tranche_id: "TABLE".into(),
        cashflows: Vec::new(),
        detailed_flows: Vec::new(),
        accrual_periods: Vec::new(),
        interest_flows: Vec::new(),
        principal_flows: Vec::new(),
        pik_flows: Vec::new(),
        deferred_flows: Vec::new(),
        writedown_flows: Vec::new(),
        final_balance: zero,
        total_interest: zero,
        total_principal: zero,
        total_pik: zero,
        total_deferred: zero,
        total_writedown: zero,
    };
    let table = cashflows.to_table().unwrap();
    assert_eq!(table.get_row_count(), 0);
    assert_eq!(table.get_columns().len(), 7);
    assert!(
        matches!(&table.get_columns()[0].data, TableColumnData::String(values) if values.is_empty())
    );
    let date = date!(2025 - 01 - 02);
    cashflows.interest_flows = vec![
        (date, Money::from((2_i64, Currency::USD))),
        (date, Money::from((3_i64, Currency::USD))),
    ];
    let table = cashflows.to_table().unwrap();
    assert_eq!(table.get_row_count(), 1);
    assert!(
        matches!(&table.get_columns()[2].data, TableColumnData::Float64(values) if values == &[5.0])
    );
    cashflows
        .principal_flows
        .push((date, Money::from((1_i64, Currency::EUR))));
    assert!(matches!(
        cashflows.to_table(),
        Err(finstack_quant_core::Error::CurrencyMismatch { .. })
    ));
}

#[test]
fn retired_public_options_are_rejected_in_json() {
    use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
        StochasticUtilizationSpec, UtilizationProcess,
    };
    use finstack_quant_valuations::instruments::rates::swaption::Swaption;
    let mut swaption = serde_json::to_value(Swaption::example().unwrap()).unwrap();
    swaption["exercise_style"] = serde_json::json!("european");
    assert!(
        serde_json::from_value::<Swaption>(swaption)
            .unwrap_err()
            .to_string()
            .contains("exercise_style")
    );
    let spec = StochasticUtilizationSpec {
        utilization_process: UtilizationProcess::MeanReverting {
            theta: 0.5,
            kappa: 1.0,
            sigma: 0.1,
            spread_sensitivity: 0.0,
        },
        mc_config: None,
    };
    for value in [false, true] {
        let mut wire = serde_json::to_value(&spec).unwrap();
        wire["use_sobol_qmc"] = serde_json::json!(value);
        assert!(
            serde_json::from_value::<StochasticUtilizationSpec>(wire)
                .unwrap_err()
                .to_string()
                .contains("use_sobol_qmc")
        );
    }
}
