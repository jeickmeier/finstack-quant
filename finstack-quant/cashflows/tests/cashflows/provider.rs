//! Cashflow provider lifecycle, principal tracking and dated settlement output.

use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowSchedule, CashflowRepresentation, Opening,
};
use finstack_quant_cashflows::{
    CashflowProvider, CashflowScheduleSource, DatedFlowJson, schedule_from_dated_flows,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use time::Month;

#[test]
fn from_flows_rejects_invalid_principal_state() {
    let date = Date::from_calendar_date(2025, Month::June, 15).expect("valid date");
    let schedule = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                date,
                None,
                Money::from((150_i64, Currency::USD)),
                CFKind::Amortization,
                0.0,
                None,
            )
            .with_principal(Money::from((-150_i64, Currency::USD)), date)
            .build()
            .expect("valid cashflow"),
        ],
        Some(Opening {
            opening_date: date,
            balance: Money::from((100_i64, Currency::USD)),
            through_date: date,
        }),
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    );
    let error = schedule.expect_err("over-amortization must fail before publication");
    assert!(error.to_string().contains("repayments exceed outstanding"));
}

#[test]
fn native_settlements_support_multiple_principal_currencies() {
    let date = Date::from_calendar_date(2025, Month::June, 15).expect("valid date");
    let schedule = CashFlowSchedule::from_flows(
        vec![
            (
                Money::from((100_i64, Currency::USD)),
                Money::from((-100_i64, Currency::USD)),
            ),
            (
                Money::from((90_i64, Currency::EUR)),
                Money::from((-90_i64, Currency::EUR)),
            ),
        ]
        .into_iter()
        .map(|(cash, delta)| {
            CashFlowParams::new(date, None, cash, CFKind::Notional, 0.0, None)
                .with_principal(delta, date)
                .build()
                .expect("valid cashflow")
        })
        .collect(),
        None,
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .expect("untracked native settlements");
    schedule
        .validate()
        .expect("currency-tagged cash collection");
    assert!(schedule.outstanding_by_date().is_err());
    // Same-date settlements in different currencies follow alphabetic
    // currency order (EUR before USD).
    let expected = vec![
        (date, Money::from((90_i64, Currency::EUR))),
        (date, Money::from((100_i64, Currency::USD))),
    ];
    assert_eq!(
        schedule
            .get_settlements(date, true)
            .expect("native settlements"),
        expected
    );
    let decoded: Vec<DatedFlowJson> = schedule
        .get_settlements(date, true)
        .expect("native settlements")
        .into_iter()
        .map(DatedFlowJson::from)
        .collect();
    assert_eq!(
        decoded
            .into_iter()
            .map(|flow| (flow.date, flow.amount))
            .collect::<Vec<(Date, Money)>>(),
        expected
    );
}

#[test]
fn settlements_omit_non_cash_state_and_match_json() {
    let date = Date::from_calendar_date(2025, Month::June, 15).expect("valid date");
    // The fixture independently identifies settlement and noncash rows.
    let rows = vec![
        CashFlowParams::new(
            date,
            None,
            Money::from((10_i64, Currency::USD)),
            CFKind::Fixed,
            0.0,
            None,
        )
        .build()
        .expect("cash coupon"),
        CashFlowParams::new(
            date,
            None,
            Money::zero(Currency::USD),
            CFKind::Pik,
            0.0,
            None,
        )
        .with_principal(Money::from((5_i64, Currency::USD)), date)
        .build()
        .expect("PIK"),
        CashFlowParams::new(
            date,
            None,
            Money::zero(Currency::USD),
            CFKind::DefaultedNotional,
            0.0,
            None,
        )
        .with_principal(Money::from((-20_i64, Currency::USD)), date)
        .build()
        .expect("writedown"),
    ];
    let schedule = CashFlowSchedule::from_flows(
        rows,
        Some(Opening {
            opening_date: date,
            balance: Money::from((100_i64, Currency::USD)),
            through_date: date,
        }),
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .expect("valid schedule fixture");

    let typed = schedule
        .get_settlements(date, true)
        .expect("valid schedule");
    assert_eq!(typed, vec![(date, Money::from((10_i64, Currency::USD)))]);
    let decoded: Vec<DatedFlowJson> = typed.iter().copied().map(DatedFlowJson::from).collect();
    assert_eq!(
        decoded
            .into_iter()
            .map(|flow| (flow.date, flow.amount))
            .collect::<Vec<(Date, Money)>>(),
        typed
    );
}

// The source only supplies an already validated input schedule. The
// production CashflowProvider blanket implementation owns the lifecycle.
struct SuppliedSchedule(CashFlowSchedule);
impl CashflowScheduleSource for SuppliedSchedule {
    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        Ok(self.0.clone())
    }
}

#[test]
fn settlements_match_schedule_contents() {
    let curves = MarketContext::new();
    let d1 = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let d2 = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");
    let flows = vec![
        (d1, Money::from((100_i64, Currency::USD))),
        (d2, Money::from((250_i64, Currency::USD))),
    ];
    let raw = schedule_from_dated_flows(
        flows,
        CFKind::Fixed,
        Some(Opening {
            opening_date: d1,
            balance: Money::from((1_000_000_i64, Currency::USD)),
            through_date: d2,
        }),
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .expect("dated input schedule");
    let dated_flows = SuppliedSchedule(raw)
        .get_settlements(&curves, d1, d1, true)
        .expect("should build flows");
    assert_eq!(dated_flows.len(), 2);
    assert_eq!(dated_flows[0].1.amount(), 100.0);
    assert_eq!(dated_flows[1].1.amount(), 250.0);
}

#[test]
fn provider_separates_information_date_from_payment_cutoff() {
    let curves = MarketContext::new();
    let early = time::macros::date!(2025 - 01 - 01);
    let late = time::macros::date!(2025 - 07 - 01);
    let rows = vec![
        (early, Money::from((100_i64, Currency::USD))),
        (late, Money::from((250_i64, Currency::USD))),
    ];
    let raw = schedule_from_dated_flows(
        rows.clone(),
        CFKind::Fixed,
        None,
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .unwrap();
    let source = SuppliedSchedule(raw);
    assert_eq!(
        source.cashflow_schedule(&curves, late).unwrap().dates(),
        vec![early, late]
    );
    assert_eq!(
        source.get_settlements(&curves, late, early, true).unwrap(),
        rows
    );
    assert_eq!(
        source.get_settlements(&curves, early, late, true).unwrap(),
        vec![(late, Money::from((250_i64, Currency::USD)))]
    );
    assert!(
        source
            .get_settlements(&curves, late, late, false)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn empty_classified_schedule_preserves_non_default_representation() {
    let schedule = CashFlowSchedule::from_flows(
        Vec::new(),
        Some(Opening {
            opening_date: time::macros::date!(2025 - 01 - 01),
            balance: Money::from((1_000_000_i64, Currency::USD)),
            through_date: time::macros::date!(2025 - 01 - 01),
        }),
        CashFlowMeta::new(CashflowRepresentation::NoResidual),
    )
    .expect("valid schedule fixture");
    assert!(schedule.get_flows().is_empty());
    assert_eq!(
        schedule.get_meta().representation,
        CashflowRepresentation::NoResidual
    );
}

#[test]
fn schedule_from_dated_flows_uses_declared_balance() {
    let flows = vec![(
        Date::from_calendar_date(2025, Month::January, 1).expect("valid date"),
        Money::from((100_i64, Currency::USD)),
    )];
    let notional = Money::from((5_000_000_i64, Currency::USD));
    let schedule = schedule_from_dated_flows(
        flows,
        CFKind::Fixed,
        Some(Opening {
            opening_date: time::macros::date!(2025 - 01 - 01),
            balance: notional,
            through_date: time::macros::date!(2025 - 01 - 01),
        }),
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .expect("valid schedule");
    assert_eq!(
        schedule
            .get_opening()
            .expect("tracked principal")
            .balance
            .amount(),
        5_000_000.0
    );
    assert_eq!(
        schedule
            .get_opening()
            .expect("tracked principal")
            .balance
            .currency(),
        Currency::USD
    );
}

#[test]
fn from_flows_preserves_kinds() {
    let date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let flows = vec![
        {
            let cash = Money::from((20_i64, Currency::USD));
            CashFlowParams::new(date, None, cash, CFKind::PrePayment, 0.0, None)
                .with_principal(Money::from((-20_i64, Currency::USD)), date)
                .build()
                .expect("valid cashflow")
        },
        CashFlowParams::new(
            date,
            None,
            Money::zero(Currency::USD),
            CFKind::DefaultedNotional,
            0.0,
            None,
        )
        .with_principal(Money::from((-5_i64, Currency::USD)), date)
        .build()
        .expect("valid cashflow"),
    ];

    let schedule = CashFlowSchedule::from_flows(
        flows,
        Some(Opening {
            opening_date: date,
            balance: Money::from((100_i64, Currency::USD)),
            through_date: date,
        }),
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .expect("valid schedule fixture");

    assert_eq!(schedule.get_flows().len(), 2);
    assert_eq!(schedule.get_flows()[0].get_kind(), CFKind::PrePayment);
    assert_eq!(
        schedule.get_flows()[1].get_kind(),
        CFKind::DefaultedNotional
    );
}

#[test]
fn schedule_from_dated_flows_with_kind_applies_requested_kind() {
    let flows = vec![(
        Date::from_calendar_date(2025, Month::January, 1).expect("valid date"),
        Money::from((100_i64, Currency::USD)),
    )];

    let schedule = schedule_from_dated_flows(
        flows.clone(),
        CFKind::Fee,
        Some(Opening {
            opening_date: time::macros::date!(2025 - 01 - 01),
            balance: Money::from((100_i64, Currency::USD)),
            through_date: time::macros::date!(2025 - 01 - 01),
        }),
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .expect("valid schedule");

    assert_eq!(schedule.get_flows().len(), 1);
    assert_eq!(schedule.get_flows()[0].get_kind(), CFKind::Fee);
    // A dated amount cannot state a principal effect, so principal kinds
    // are rejected (record CORE-CONVENTIONS-015 #4).
    let error = schedule_from_dated_flows(
        flows,
        CFKind::Notional,
        None,
        CashFlowMeta::new(CashflowRepresentation::Contractual),
    )
    .expect_err("principal kinds need explicit effects");
    assert!(error.to_string().contains("full event details"));
}

#[test]
fn from_flows_preserves_opening_and_meta() {
    let date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let flows = vec![
        CashFlowParams::new(
            date,
            None,
            Money::from((25_i64, Currency::USD)),
            CFKind::Fee,
            0.0,
            None,
        )
        .build()
        .expect("valid cashflow"),
    ];
    let notional = Money::from((250_i64, Currency::USD));
    let meta = CashFlowMeta {
        coupon_calculations: Vec::new(),
        retained_fixings: None,
        overnight_coupons: Vec::new(),
        projected_fixings: Vec::new(),
        representation: CashflowRepresentation::Contractual,
        calendar_ids: vec!["weekends_only".to_string()],
        commitment: Some(Money::from((500_i64, Currency::USD))),
        issue_date: Some(date),
        maturity: None,
    };

    let schedule = CashFlowSchedule::from_flows(
        flows,
        Some(Opening {
            opening_date: date,
            balance: notional,
            through_date: date,
        }),
        meta.clone(),
    )
    .expect("valid schedule fixture");

    assert_eq!(
        schedule
            .get_opening()
            .expect("tracked principal")
            .balance
            .amount(),
        notional.amount()
    );
    assert_eq!(schedule.get_meta().issue_date, meta.issue_date);
    assert_eq!(schedule.get_meta().commitment, meta.commitment);
    assert_eq!(schedule.get_meta().calendar_ids, meta.calendar_ids);
}
