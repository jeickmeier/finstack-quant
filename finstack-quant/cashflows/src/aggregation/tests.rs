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
        let first = totals
            .get_period("2025Q1".parse().expect("period id"))
            .expect("present period");
        assert_eq!(first.len(), 2);
        assert_eq!(
            totals.get_amount("2025Q1".parse().expect("period id"), Currency::USD),
            first.get(&Currency::USD).copied()
        );
        assert!(
            totals
                .get_period("2025Q2".parse().expect("period id"))
                .expect("present empty period")
                .is_empty()
        );
        assert_eq!(
            totals.get_amount("2025Q2".parse().expect("period id"), Currency::USD),
            None
        );
        let absent = PeriodId::quarter(2025, 3).expect("period id");
        assert_eq!(totals.get_period(absent), None);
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
            aggregation.get_amount("2025Q1".parse().expect("period id"), Currency::USD),
            Some(Money::from((140_i64, Currency::USD)))
        );
        assert_eq!(
            aggregation.get_amount("2025Q1".parse().expect("period id"), Currency::EUR),
            None
        );
        assert_eq!(
            aggregation.get_amount("2025Q2".parse().expect("period id"), Currency::USD),
            None
        );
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
            rows,
            [
                CalendarYearCash {
                    year: 2027,
                    principal_cash: Money::zero(Currency::EUR),
                    other_cash: eur,
                },
                CalendarYearCash {
                    year: 2027,
                    principal_cash: usd(0),
                    other_cash: usd(425_000),
                },
                CalendarYearCash {
                    year: 2034,
                    principal_cash: usd(10_000_000),
                    other_cash: usd(0),
                },
            ]
        );
    }

    #[test]
    fn keeps_a_year_whose_cash_nets_to_zero() {
        let rows = calendar_year_ladder(&[
            row(2027, usd(100), CFKind::Fixed),
            row(2027, usd(-100), CFKind::Fixed),
        ])
        .expect("ladder");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].other_cash, usd(0));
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
