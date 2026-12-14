//! Cashflow provider lifecycle, principal tracking and dated settlement output.

use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowSchedule, CashflowRepresentation, Notional,
};
use finstack_quant_cashflows::{
    CashflowProvider, CashflowScheduleSource, DatedFlowJson, ScheduleBuildOpts,
    schedule_from_classified_flows, schedule_from_dated_flows,
};
use finstack_quant_core::cashflow::{CFKind, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use time::Month;

#[test]
fn dated_flows_rejects_invalid_principal_state() {
    let date = Date::from_calendar_date(2025, Month::June, 15).expect("valid date");
    let schedule = schedule_from_classified_flows(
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
        DayCount::Act360,
        ScheduleBuildOpts {
            notional_hint: Some(Money::from((100_i64, Currency::USD))),
            ..Default::default()
        },
    );
    let error = schedule.expect_err("over-amortization must fail before publication");
    assert!(error.to_string().contains("repayments exceed outstanding"));
}

#[test]
fn native_settlements_support_multiple_principal_currencies() {
    let date = Date::from_calendar_date(2025, Month::June, 15).expect("valid date");
    let schedule = schedule_from_classified_flows(
        vec![
            (date, Money::from((100_i64, Currency::USD))),
            (date, Money::from((90_i64, Currency::EUR))),
        ]
        .into_iter()
        .map(|(date, cash)| {
            CashFlowParams::new(date, None, cash, CFKind::Notional, 0.0, None)
                .with_principal(cash.checked_neg(), date)
                .build()
                .expect("valid cashflow")
        })
        .collect(),
        DayCount::Act360,
        ScheduleBuildOpts {
            notional_hint: Some(Money::from((100_i64, Currency::USD))),
            meta: CashFlowMeta {
                untracked_principal: true,
                ..Default::default()
            },
        },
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
        schedule.dated_flows().expect("native settlements"),
        expected
    );
    let decoded: Vec<DatedFlowJson> = schedule
        .dated_flows()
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
fn dated_flows_omits_non_cash_state_and_matches_json() {
    let date = Date::from_calendar_date(2025, Month::June, 15).expect("valid date");
    let rows = [
        (CFKind::Fixed, 10_i64),
        (CFKind::Pik, 5),
        (CFKind::DefaultedNotional, 20),
    ]
    .into_iter()
    .map(|(kind, amount)| {
        let value = Money::from((amount, Currency::USD));
        if kind.is_cash_settlement() {
            CashFlowParams::new(date, None, value, kind, 0.0, None)
                .build()
                .expect("valid cashflow")
        } else {
            // Noncash balance events carry zero cash and an explicit delta.
            let delta = if kind == CFKind::Pik {
                value
            } else {
                value.checked_neg()
            };
            CashFlowParams::new(date, None, Money::zero(Currency::USD), kind, 0.0, None)
                .with_principal(delta, date)
                .build()
                .expect("valid cashflow")
        }
    })
    .collect();
    let schedule = schedule_from_classified_flows(
        rows,
        DayCount::Act360,
        ScheduleBuildOpts {
            notional_hint: Some(Money::from((100_i64, Currency::USD))),
            ..Default::default()
        },
    )
    .expect("valid schedule fixture");

    let typed = schedule.dated_flows().expect("valid schedule");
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

struct DummyInstrument;

impl CashflowScheduleSource for DummyInstrument {
    fn notional(&self) -> finstack_quant_core::Result<Option<Money>> {
        Ok(Some(Money::from((1_000_000_i64, Currency::USD))))
    }

    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        let d1 = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let d2 = Date::from_calendar_date(2025, Month::July, 1).expect("valid date");
        let flows = vec![
            (d1, Money::from((100_i64, Currency::USD))),
            (d2, Money::from((250_i64, Currency::USD))),
        ];
        schedule_from_dated_flows(
            flows,
            CFKind::Fixed,
            DayCount::Act365F,
            ScheduleBuildOpts {
                notional_hint: self.notional().expect("valid notional"),
                ..Default::default()
            },
        )
    }
}

#[test]
fn dated_cashflows_matches_schedule_contents() {
    let curves = MarketContext::new();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let dummy = DummyInstrument;
    let dated_flows = dummy
        .dated_cashflows(&curves, as_of)
        .expect("should build flows");
    assert_eq!(dated_flows.len(), 2);
    assert_eq!(dated_flows[0].1.amount(), 100.0);
    assert_eq!(dated_flows[1].1.amount(), 250.0);
}

struct LifecycleInstrument;

impl CashflowScheduleSource for LifecycleInstrument {
    fn raw_cashflow_schedule(
        &self,
        _curves: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<CashFlowSchedule> {
        let past = Date::from_calendar_date(2024, Month::December, 31).expect("valid date");
        let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let future = Date::from_calendar_date(2025, Month::February, 1).expect("valid date");
        let flows = vec![
            CashFlowParams::new(
                future,
                None,
                Money::from((30_i64, Currency::USD)),
                CFKind::Fixed,
                0.0,
                None,
            )
            .build()
            .expect("valid cashflow"),
            CashFlowParams::new(
                future,
                None,
                Money::zero(Currency::USD),
                CFKind::Pik,
                0.0,
                None,
            )
            .with_principal(Money::from((40_i64, Currency::USD)), future)
            .build()
            .expect("valid cashflow"),
            CashFlowParams::new(
                past,
                None,
                Money::from((10_i64, Currency::USD)),
                CFKind::Fixed,
                0.0,
                None,
            )
            .build()
            .expect("valid cashflow"),
            CashFlowParams::new(
                as_of,
                None,
                Money::from((20_i64, Currency::USD)),
                CFKind::Fixed,
                0.0,
                None,
            )
            .build()
            .expect("valid cashflow"),
            CashFlowParams::new(
                future,
                None,
                Money::zero(Currency::USD),
                CFKind::DefaultedNotional,
                0.0,
                None,
            )
            .with_principal(Money::from((-50_i64, Currency::USD)), future)
            .build()
            .expect("valid cashflow"),
        ];
        schedule_from_classified_flows(
            flows,
            DayCount::Act365F,
            ScheduleBuildOpts {
                notional_hint: Some(Money::from((100_i64, Currency::USD))),
                meta: CashFlowMeta {
                    representation: CashflowRepresentation::Projected,
                    ..Default::default()
                },
            },
        )
    }
}

#[test]
fn public_provider_owns_the_complete_cashflow_lifecycle() {
    let curves = MarketContext::new();
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let instrument = LifecycleInstrument;

    let schedule = instrument
        .cashflow_schedule(&curves, as_of)
        .expect("public schedule");
    assert_eq!(
        schedule.get_meta().representation,
        CashflowRepresentation::Projected
    );
    assert_eq!(schedule.get_flows().len(), 4);
    assert_eq!(schedule.get_flows()[0].get_date(), as_of);
    assert_eq!(
        schedule.get_flows()[1].get_date(),
        as_of + time::Duration::days(31)
    );
    assert_eq!(
        schedule.get_flows()[2].get_date(),
        as_of + time::Duration::days(31)
    );
    let capitalization = schedule
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::Pik)
        .expect("PIK principal movement");
    assert_eq!(capitalization.get_amount().amount(), 0.0);
    assert_eq!(
        capitalization
            .get_principal_delta()
            .expect("PIK delta")
            .amount(),
        40.0
    );

    let dated = instrument
        .dated_cashflows(&curves, as_of)
        .expect("dated cash settlements");
    assert_eq!(dated.len(), 2);
    assert_eq!(dated[0].1.amount(), 20.0);
    assert_eq!(dated[1].1.amount(), 30.0);
}

#[test]
fn empty_classified_schedule_preserves_non_default_representation() {
    let schedule = schedule_from_classified_flows(
        Vec::new(),
        DayCount::Act365F,
        ScheduleBuildOpts {
            notional_hint: Some(Money::from((1_000_000_i64, Currency::USD))),
            meta: CashFlowMeta {
                representation: CashflowRepresentation::Placeholder,
                ..Default::default()
            },
        },
    )
    .expect("valid schedule fixture");
    assert!(schedule.get_flows().is_empty());
    assert_eq!(
        schedule.get_meta().representation,
        CashflowRepresentation::Placeholder
    );
}

#[test]
fn schedule_from_dated_flows_uses_notional_hint() {
    let flows = vec![(
        Date::from_calendar_date(2025, Month::January, 1).expect("valid date"),
        Money::from((100_i64, Currency::USD)),
    )];
    let notional = Money::from((5_000_000_i64, Currency::USD));
    let schedule = schedule_from_dated_flows(
        flows,
        CFKind::Fixed,
        DayCount::Act365F,
        ScheduleBuildOpts {
            notional_hint: Some(notional),
            ..Default::default()
        },
    )
    .expect("valid schedule");
    assert_eq!(schedule.get_notional().initial.amount(), 5_000_000.0);
    assert_eq!(schedule.get_notional().initial.currency(), Currency::USD);
}

#[test]
fn schedule_from_dated_flows_defaults_currency() {
    let flows = vec![(
        Date::from_calendar_date(2025, Month::January, 1).expect("valid date"),
        Money::from((100_i64, Currency::EUR)),
    )];
    let schedule = schedule_from_dated_flows(
        flows,
        CFKind::Fixed,
        DayCount::Thirty360,
        ScheduleBuildOpts::default(),
    )
    .expect("valid schedule");
    assert_eq!(schedule.get_notional().initial.amount(), 0.0);
    assert_eq!(schedule.get_notional().initial.currency(), Currency::EUR);
    assert_eq!(schedule.get_day_count(), DayCount::Thirty360);
}

#[test]
fn schedule_from_classified_flows_preserves_kinds() {
    let date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
    let flows = vec![
        {
            let cash = Money::from((20_i64, Currency::USD));
            CashFlowParams::new(date, None, cash, CFKind::PrePayment, 0.0, None)
                .with_principal(cash.checked_neg(), date)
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

    let schedule = schedule_from_classified_flows(
        flows,
        DayCount::Act365F,
        ScheduleBuildOpts {
            notional_hint: Some(Money::from((100_i64, Currency::USD))),
            ..Default::default()
        },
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
        DayCount::Act365F,
        ScheduleBuildOpts {
            notional_hint: Some(Money::from((100_i64, Currency::USD))),
            ..Default::default()
        },
    )
    .expect("valid schedule");

    assert_eq!(schedule.get_flows().len(), 1);
    assert_eq!(schedule.get_flows()[0].get_kind(), CFKind::Fee);
    // A dated amount cannot state a principal effect, so principal kinds
    // are rejected (record CORE-CONVENTIONS-015 #4).
    let error = schedule_from_dated_flows(
        flows,
        CFKind::Notional,
        DayCount::Act365F,
        ScheduleBuildOpts::default(),
    )
    .expect_err("principal kinds need explicit effects");
    assert!(error.to_string().contains("explicit principal_delta"));
}

#[test]
fn schedule_from_classified_flows_preserves_notional_and_meta() {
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
    let notional = Notional::par(250.0, Currency::USD).expect("valid notional fixture");
    let meta = CashFlowMeta {
        overnight_coupons: Vec::new(),
        untracked_principal: false,
        projected_fixings: Vec::new(),
        representation: CashflowRepresentation::Contractual,
        calendar_ids: vec!["weekends_only".to_string()],
        commitment: Some(Money::from((500_i64, Currency::USD))),
        issue_date: Some(date),
        maturity: None,
    };

    let schedule = schedule_from_classified_flows(
        flows,
        DayCount::Act365F,
        ScheduleBuildOpts {
            notional_hint: Some(notional.initial),
            meta: meta.clone(),
        },
    )
    .expect("valid schedule fixture");

    assert_eq!(
        schedule.get_notional().initial.amount(),
        notional.initial.amount()
    );
    assert_eq!(schedule.get_meta().issue_date, meta.issue_date);
    assert_eq!(schedule.get_meta().commitment, meta.commitment);
    assert_eq!(schedule.get_meta().calendar_ids, meta.calendar_ids);
}

#[test]
fn schedule_build_opts_wire_defaults_every_field_and_rejects_unknown_ones() {
    let empty: ScheduleBuildOpts = serde_json::from_str("{}").expect("empty options parse");
    assert!(empty.notional_hint.is_none());
    assert_eq!(
        empty.meta.representation,
        CashflowRepresentation::Contractual
    );
    assert_eq!(
        serde_json::to_value(&empty).expect("serialize")["meta"]["representation"],
        "contractual"
    );

    let hinted: ScheduleBuildOpts =
        serde_json::from_str(r#"{"notional_hint":{"amount":"250","currency":"USD"}}"#)
            .expect("hint parses");
    assert_eq!(
        hinted.notional_hint,
        Some(Money::from((250_i64, Currency::USD)))
    );
    let round_trip: ScheduleBuildOpts =
        serde_json::from_value(serde_json::to_value(&hinted).expect("serialize"))
            .expect("round trip");
    assert_eq!(round_trip.notional_hint, hinted.notional_hint);

    assert!(serde_json::from_str::<ScheduleBuildOpts>(r#"{"notional":1}"#).is_err());
}
