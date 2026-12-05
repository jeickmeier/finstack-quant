use super::periods::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::PeriodId;
use finstack_quant_core::money::Money;

use indexmap::IndexMap;

mod period_aggregation_tests {
    use super::*;

    #[test]
    fn exact_period_lookup_preserves_empty_buckets_and_currency_totals() {
        let totals: PeriodAggregation = serde_json::from_str(
            r#"{"2025Q1":{"USD":{"amount":"100.25","currency":"USD"},"EUR":{"amount":"40","currency":"EUR"}},"2025Q2":{}}"#,
        ).expect("valid aggregation");
        let first = totals.get_period("2025Q1").expect("present period");
        assert_eq!(first.len(), 2);
        assert_eq!(
            totals.get_amount("2025Q1", Currency::USD),
            first.get(&Currency::USD).copied()
        );
        assert!(
            totals
                .get_period("2025Q2")
                .expect("present empty period")
                .is_empty()
        );
        assert_eq!(totals.get_amount("2025Q2", Currency::USD), None);
        for missing in ["2025Q3", "2025q1", " 2025Q1", "nope", ""] {
            assert!(
                totals.get_period(missing).is_none(),
                "unexpected match for {missing:?}"
            );
        }
    }

    #[test]
    fn checked_map_construction_rejects_currency_mismatch() {
        let period = PeriodId::quarter(2025, 1).expect("valid period");
        let mut per_currency = IndexMap::new();
        per_currency.insert(Currency::USD, Money::from((100_i64, Currency::EUR)));
        let mut map = IndexMap::new();
        map.insert(period, per_currency);

        assert!(matches!(
            PeriodAggregation::try_from(map),
            Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::USD,
                actual: Currency::EUR,
            })
        ));
    }

    #[test]
    fn serde_rejects_currency_mismatch() {
        let wire = r#"{"2025Q1":{"USD":{"amount":"100","currency":"EUR"}}}"#;
        let error = serde_json::from_str::<PeriodAggregation>(wire)
            .expect_err("mislabeled currency must fail");
        assert!(error.to_string().contains("USD"));
        assert!(error.to_string().contains("EUR"));
    }

    #[test]
    fn checked_map_and_serde_preserve_valid_currency_totals() {
        let period = PeriodId::quarter(2025, 1).expect("valid period");
        let mut per_currency = IndexMap::new();
        per_currency.insert(Currency::USD, Money::from((100_i64, Currency::USD)));
        per_currency.insert(Currency::EUR, Money::from((200_i64, Currency::EUR)));
        let mut map = IndexMap::new();
        map.insert(period, per_currency);
        let totals = PeriodAggregation::try_from(map).expect("matching currencies");
        let wire = serde_json::to_string(&totals).expect("serialize totals");
        let restored: PeriodAggregation = serde_json::from_str(&wire).expect("valid totals");

        assert_eq!(restored, totals);
        assert_eq!(
            restored.rows(),
            vec![
                (period, Currency::USD, Money::from((100_i64, Currency::USD))),
                (period, Currency::EUR, Money::from((200_i64, Currency::EUR))),
            ]
        );
    }
}

mod period_contract_tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{Date, Period, PeriodId};
    use finstack_quant_core::money::Money;
    use time::Month;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("valid month"), day)
            .expect("valid date")
    }

    #[test]
    fn get_amount_reads_one_period_and_currency_and_misses_quietly() {
        let periods = vec![Period {
            id: PeriodId::quarter(2025, 1).expect("valid period"),
            start: d(2025, 1, 1),
            end: d(2025, 4, 1),
            is_actual: true,
        }];
        let flows = vec![
            (d(2025, 2, 15), Money::from((100_i64, Currency::USD))),
            (d(2025, 3, 15), Money::from((40_i64, Currency::USD))),
        ];
        let aggregation = aggregate_by_period(&flows, &periods).expect("aggregates");

        assert_eq!(
            aggregation.get_amount("2025Q1", Currency::USD),
            Some(Money::from((140_i64, Currency::USD)))
        );
        assert_eq!(aggregation.get_amount("2025Q1", Currency::EUR), None);
        assert_eq!(aggregation.get_amount("2025Q2", Currency::USD), None);
        assert_eq!(aggregation.get_amount("not a period", Currency::USD), None);
    }

    fn period(id: PeriodId, start: Date, end: Date) -> Period {
        Period {
            id,
            start,
            end,
            is_actual: true,
        }
    }

    #[test]
    fn aggregate_by_period_rejects_unsorted_periods() {
        let flows = vec![(d(2025, 3, 15), Money::from((100_i64, Currency::USD)))];
        let periods = vec![
            period(
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                d(2025, 4, 1),
                d(2025, 7, 1),
            ),
            period(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                d(2025, 1, 1),
                d(2025, 4, 1),
            ),
        ];
        let err = aggregate_by_period(&flows, &periods).expect_err("unsorted periods rejected");
        assert!(format!("{err}").contains("sorted"), "got: {err}");
    }

    #[test]
    fn aggregate_by_period_rejects_overlapping_periods() {
        let flows = vec![(d(2025, 3, 15), Money::from((100_i64, Currency::USD)))];
        let periods = vec![
            period(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                d(2025, 1, 1),
                d(2025, 5, 1),
            ),
            period(
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                d(2025, 4, 1),
                d(2025, 7, 1),
            ),
        ];
        let err = aggregate_by_period(&flows, &periods).expect_err("overlapping periods rejected");
        assert!(format!("{err}").contains("non-overlapping"), "got: {err}");
    }

    #[test]
    fn aggregate_by_period_rejects_duplicate_period_ids() {
        let flows = vec![(d(2025, 3, 15), Money::from((100_i64, Currency::USD)))];
        let periods = vec![
            period(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                d(2025, 1, 1),
                d(2025, 4, 1),
            ),
            period(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                d(2025, 4, 1),
                d(2025, 7, 1),
            ),
        ];
        let err = aggregate_by_period(&flows, &periods).expect_err("duplicate ids rejected");
        assert!(format!("{err}").contains("duplicate"), "got: {err}");
    }

    #[test]
    fn aggregate_by_period_preserves_currency_separation() {
        // Two currencies through aggregate_by_period: per-currency map outputs
        // are separate and no cross-currency summation occurs.
        let flows = vec![
            (d(2025, 2, 1), Money::from((100_i64, Currency::USD))),
            (d(2025, 2, 15), Money::from((70_i64, Currency::EUR))),
            (d(2025, 3, 1), Money::from((50_i64, Currency::USD))),
        ];
        let periods = vec![period(
            PeriodId::quarter(2025, 1).expect("valid period fixture"),
            d(2025, 1, 1),
            d(2025, 4, 1),
        )];

        let out = aggregate_by_period(&flows, &periods).expect("aggregation succeeds");
        let q1 = out
            .get(&PeriodId::quarter(2025, 1).expect("valid period fixture"))
            .expect("Q1 present");
        assert_eq!(q1.len(), 2, "one entry per currency");
        assert!((q1[&Currency::USD].amount() - 150.0).abs() < 1e-12);
        assert!((q1[&Currency::EUR].amount() - 70.0).abs() < 1e-12);
        assert_eq!(q1[&Currency::USD].currency(), Currency::USD);
        assert_eq!(q1[&Currency::EUR].currency(), Currency::EUR);
    }

    #[test]
    fn boundary_flow_buckets_into_next_period_half_open() {
        // A flow exactly on a period boundary belongs to the NEXT period
        // (half-open [start, end) convention).
        let boundary = d(2025, 4, 1);
        let flows = vec![(boundary, Money::from((100_i64, Currency::USD)))];
        let periods = vec![
            period(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                d(2025, 1, 1),
                d(2025, 4, 1),
            ),
            period(
                PeriodId::quarter(2025, 2).expect("valid period fixture"),
                d(2025, 4, 1),
                d(2025, 7, 1),
            ),
        ];

        let out = aggregate_by_period(&flows, &periods).expect("aggregation succeeds");
        assert!(!out.contains_key(&PeriodId::quarter(2025, 1).expect("valid period fixture")));
        assert!(
            (out[&PeriodId::quarter(2025, 2).expect("valid period fixture")][&Currency::USD]
                .amount()
                - 100.0)
                .abs()
                < 1e-12
        );
    }
}

mod calendar_year_ladder_tests {
    use super::*;
    use finstack_quant_core::dates::Date;
    use time::Month;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_calendar_date(y, Month::try_from(m).expect("valid month"), day)
            .expect("valid date")
    }

    #[test]
    fn calendar_year_ladder_splits_non_principal_and_principal_by_year() {
        let dates = [d(2027, 3, 15), d(2027, 9, 15), d(2034, 3, 15)];
        let kinds = [" fixed ", "FiXeD", "Notional"];
        let amounts = [212_500.0, 212_500.0, 10_000_000.0];
        let pvs = [208_000.0, 206_000.0, 7_100_000.0];
        let rows = calendar_year_ladder(&dates, &kinds, &amounts, &pvs).expect("ladder");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].year, 2027);
        assert!((rows[0].non_principal - 425_000.0).abs() < 1e-9);
        assert!((rows[0].principal).abs() < 1e-12);
        assert_eq!(rows[1].year, 2034);
        assert!((rows[1].principal - 10_000_000.0).abs() < 1e-9);
        assert!((rows[1].pv - 7_100_000.0).abs() < 1e-9);
    }

    #[test]
    fn calendar_year_ladder_counts_only_cash_settlement() {
        let dates = [d(2027, 1, 1), d(2027, 6, 1), d(2028, 1, 1)];
        let rows = calendar_year_ladder(
            &dates,
            &["fixed", "pik", "defaulted_notional"],
            &[10.0, 5.0, 40.0],
            &[9.0, 4.0, 30.0],
        )
        .expect("ladder");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].year, 2027);
        assert_eq!(rows[0].non_principal, 10.0);
        assert_eq!(rows[0].principal, 0.0);
        assert_eq!(rows[0].pv, 9.0);
    }

    #[test]
    fn calendar_year_ladder_rejects_length_mismatch() {
        let err = calendar_year_ladder(&[d(2027, 1, 1)], &["fixed"], &[1.0], &[])
            .expect_err("length mismatch");
        assert!(err.to_string().contains("equal lengths"));
    }

    #[test]
    fn calendar_year_ladder_rejects_unknown_kind() {
        for label in ["redemption", "coupon", "principal"] {
            let err = calendar_year_ladder(&[d(2027, 1, 1)], &[label], &[1.0], &[0.9])
                .expect_err("unknown kind");
            assert!(
                err.to_string().contains("unknown cashflow kind"),
                "unexpected error: {err}"
            );
        }
    }

    #[test]
    fn calendar_year_ladder_rejects_non_finite_amount_or_pv() {
        let amount_err = calendar_year_ladder(&[d(2027, 1, 1)], &["fixed"], &[f64::NAN], &[1.0])
            .expect_err("nan amount");
        assert!(amount_err.to_string().contains("amount must be finite"));
        let pv_err = calendar_year_ladder(&[d(2027, 1, 1)], &["fixed"], &[1.0], &[f64::INFINITY])
            .expect_err("inf pv");
        assert!(pv_err.to_string().contains("pv must be finite"));
    }
}
