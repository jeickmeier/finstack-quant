use super::periods::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

mod period_aggregation_tests {
    use super::*;
    use finstack_quant_core::dates::{FiscalConfig, PeriodId, build_fiscal_periods, build_periods};
    use serde_json::json;
    use time::macros::date;

    #[test]
    fn aggregate_by_period_preserves_currency_separation() {
        let flows = [
            (date!(2025 - 02 - 01), Money::from((100_i64, Currency::USD))),
            (date!(2025 - 02 - 15), Money::from((70_i64, Currency::EUR))),
            (date!(2025 - 03 - 01), Money::from((50_i64, Currency::USD))),
        ];
        let plan = build_periods("2025Q1..Q1", None).unwrap();
        let out = aggregate_by_period(&flows, &plan).expect("aggregation succeeds");
        let q1 = out
            .get_period(PeriodId::quarter(2025, 1).unwrap())
            .unwrap()
            .expect("Q1 present");
        assert_eq!(q1.len(), 2, "one entry per currency");
        assert_eq!(q1[&Currency::USD], Money::from((150_i64, Currency::USD)));
        assert_eq!(q1[&Currency::EUR], Money::from((70_i64, Currency::EUR)));
    }

    #[test]
    fn boundary_flow_buckets_into_next_period_half_open() {
        let flows = [(date!(2025 - 04 - 01), Money::from((100_i64, Currency::USD)))];
        let plan = build_periods("2025Q1..Q2", None).unwrap();
        let out = aggregate_by_period(&flows, &plan).expect("aggregation succeeds");
        assert_eq!(
            out.get_period(PeriodId::quarter(2025, 1).unwrap()).unwrap(),
            None
        );
        assert_eq!(
            out.get_amount(PeriodId::quarter(2025, 2).unwrap(), Currency::USD)
                .unwrap(),
            Some(Money::from((100_i64, Currency::USD)))
        );
    }

    #[test]
    fn exact_period_lookup_is_bound_to_the_supplied_plan() {
        let flows = [
            (date!(2025 - 02 - 15), Money::from((100_i64, Currency::USD))),
            (date!(2025 - 03 - 15), Money::from((40_i64, Currency::USD))),
        ];
        let plan = build_periods("2025Q1..Q1", None).unwrap();
        let out = aggregate_by_period(&flows, &plan).unwrap();
        assert_eq!(
            out.get_amount("2025Q1".parse().unwrap(), Currency::USD)
                .unwrap(),
            Some(Money::from((140_i64, Currency::USD)))
        );
        assert_eq!(
            out.get_amount("2025Q1".parse().unwrap(), Currency::EUR)
                .unwrap(),
            None
        );
        assert!(
            out.get_amount("2025Q2".parse().unwrap(), Currency::USD)
                .is_err()
        );
    }

    #[test]
    fn fiscal_plan_retains_boundaries_flags_and_empty_periods() {
        let plan = build_fiscal_periods(
            "FY2025Q1..FY2025Q3",
            FiscalConfig::new(4, 1).unwrap(),
            Some("FY2025Q1"),
        )
        .unwrap();
        let usd = Money::from((100_i64, Currency::USD));
        let eur = Money::zero(Currency::EUR);
        let flows = [
            (date!(2024 - 07 - 01), usd),
            (date!(2024 - 03 - 31), usd),
            (date!(2024 - 04 - 01), usd),
            (date!(2024 - 04 - 01), usd.checked_neg()),
            (date!(2024 - 04 - 02), eur),
            (date!(2025 - 01 - 01), usd),
        ];
        let agg = aggregate_by_period(&flows, &plan).unwrap();
        let first = "FY2025Q1".parse().unwrap();
        let second = "FY2025Q2".parse().unwrap();
        let third = "FY2025Q3".parse().unwrap();
        assert_eq!(agg.get_plan(), &plan);
        assert_eq!(
            agg.rows(),
            [
                (first, Currency::EUR, eur),
                (first, Currency::USD, Money::zero(Currency::USD)),
                (second, Currency::USD, usd),
            ]
        );
        assert_eq!(agg.get_period(third).unwrap(), None);
        assert_eq!(agg.get_amount(second, Currency::EUR).unwrap(), None);
        assert!(agg.get_period(PeriodId::quarter(2025, 1).unwrap()).is_err());
        assert!(
            agg.get_amount("FY2025Q4".parse().unwrap(), Currency::USD)
                .is_err()
        );
        let restored: PeriodAggregation =
            serde_json::from_slice(&serde_json::to_vec(&agg).unwrap()).unwrap();
        assert_eq!(restored, agg);
        let empty = aggregate_by_period(&[], &plan).unwrap();
        assert_eq!(empty.get_plan(), &plan);
        assert!(empty.rows().is_empty());
    }

    #[test]
    fn restoration_rejects_invalid_rows_before_map_construction() {
        let plan = build_periods("2025Q1..Q2", None).unwrap();
        let usd =
            json!({"period":"2025Q1","currency":"USD","amount":{"currency":"USD","amount":"1"}});
        let eur =
            json!({"period":"2025Q1","currency":"EUR","amount":{"currency":"EUR","amount":"0"}});
        let later =
            json!({"period":"2025Q2","currency":"EUR","amount":{"currency":"EUR","amount":"0"}});
        let mut mislabeled = usd.clone();
        mislabeled["currency"] = json!("EUR");
        let mut outside = usd.clone();
        outside["period"] = json!("2025Q3");
        for totals in [
            json!([usd, usd]),
            json!([usd, eur]),
            json!([later, usd]),
            json!([outside]),
            json!([mislabeled]),
            json!([{}]),
            json!({"2025Q1":{}}),
        ] {
            assert!(
                serde_json::from_value::<PeriodAggregation>(json!({"plan":plan,"totals":totals}))
                    .is_err()
            );
        }
        let wire = serde_json::to_string(&plan).unwrap();
        for document in [
            format!(r#"{{"plan":{wire},"totals":[],"totals":[]}}"#),
            format!(r#"{{"plan":{wire},"totals":[],"unexpected":true}}"#),
            format!(
                r#"{{"plan":{wire},"totals":[{{"period":"2025Q1","period":"2025Q2","currency":"USD","amount":{{"currency":"USD","amount":"1"}}}}]}}"#
            ),
        ] {
            assert!(serde_json::from_str::<PeriodAggregation>(&document).is_err());
        }
    }

    #[test]
    fn decimal_export_and_wide_cancellation_preserve_subcent_cash() {
        let plan = build_periods("2025Q1..Q1", None).unwrap();
        let date = date!(2025 - 01 - 01);
        let maximum = Money::from_decimal(rust_decimal::Decimal::MAX, Currency::USD);
        let tiny =
            Money::from_decimal_str("0.0000000000000000000000000001", Currency::USD).unwrap();
        let report = aggregate_by_period(
            &[(date, maximum), (date, tiny), (date, maximum.checked_neg())],
            &plan,
        )
        .unwrap();
        assert_eq!(
            report
                .get_amount(PeriodId::quarter(2025, 1).unwrap(), Currency::USD)
                .unwrap(),
            Some(tiny)
        );
        assert_eq!(
            report.to_table().unwrap().column("amount").unwrap().data,
            finstack_quant_core::table::TableColumnData::String(vec![
                "0.0000000000000000000000000001".into()
            ])
        );
    }
}

mod calendar_year_ladder_tests {
    use super::*;
    use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowParams};
    use finstack_quant_core::dates::Date;
    use time::Month;

    fn usd(amount: i64) -> Money {
        Money::from((amount, Currency::USD))
    }

    fn row(year: i32, amount: Money, kind: CFKind) -> CashFlow {
        let date = Date::from_calendar_date(year, Month::March, 15).expect("valid date");
        let mut params = CashFlowParams::new(date, None, amount, kind, 0.0, None);
        if kind.is_principal_like() {
            params = params.with_principal(amount.checked_neg(), date);
        }
        params.build().expect("valid row")
    }

    #[test]
    fn splits_principal_from_other_cash_by_year_and_currency() {
        let eur = Money::from((40_i64, Currency::EUR));
        let rows = calendar_year_ladder(&[
            row(2034, usd(10_000_000), CFKind::Notional),
            row(2027, usd(212_500), CFKind::Fixed),
            row(2027, eur, CFKind::Fee),
            row(2027, usd(212_500), CFKind::Fixed),
        ])
        .expect("ladder");
        assert_eq!(
            rows.iter()
                .map(|r| (r.get_year(), r.get_principal_cash(), r.get_other_cash()))
                .collect::<Vec<_>>(),
            [
                (2027, Money::zero(Currency::EUR), eur),
                (2027, usd(0), usd(425_000)),
                (2034, usd(10_000_000), usd(0)),
            ]
        );
        let wire = serde_json::to_value(&rows).unwrap();
        assert_eq!(
            serde_json::from_value::<CalendarYearLadder>(wire.clone()).unwrap(),
            rows
        );
        for invalid in [
            serde_json::json!([wire[0], wire[0]]),
            serde_json::json!([wire[1], wire[0]]),
            serde_json::json!([wire[2], wire[1]]),
        ] {
            assert!(serde_json::from_value::<CalendarYearLadder>(invalid).is_err());
        }
        let mut invalid = wire.clone();
        invalid[0]["year"] = serde_json::json!(10000);
        assert!(serde_json::from_value::<CalendarYearLadder>(invalid).is_err());
        let mut mismatched = wire;
        mismatched[0]["principal_cash"]["currency"] = serde_json::json!("USD");
        assert!(serde_json::from_value::<CalendarYearLadder>(mismatched).is_err());
    }

    #[test]
    fn keeps_a_year_whose_cash_nets_to_zero() {
        let rows = calendar_year_ladder(&[
            row(2027, usd(100), CFKind::Fixed),
            row(2027, usd(-100), CFKind::Fixed),
        ])
        .expect("ladder");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].get_other_cash(), usd(0));
        assert!(calendar_year_ladder(&[]).expect("no cash").is_empty());
    }

    #[test]
    fn rejects_non_cash_rows() {
        for kind in [CFKind::Pik, CFKind::DefaultedNotional] {
            let err = calendar_year_ladder(&[row(2027, usd(0), kind)]).expect_err("non-cash row");
            assert!(err.to_string().contains("takes cash rows"), "{err}");
        }
    }
}
