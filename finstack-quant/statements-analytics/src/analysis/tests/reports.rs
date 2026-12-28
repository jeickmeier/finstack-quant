use super::*;
use crate::test_support::HandSetResult;
use finstack_quant_core::dates::PeriodKind;

/// Record every period a node has a value in as a result period; only the
/// ids matter to fixed-frequency windows. Fiscal fixtures here use an
/// October 1 opening; unprefixed ids are Gregorian.
fn record_periods(results: &mut StatementResult) {
    let mut ids: Vec<PeriodId> = results
        .cells
        .values()
        .flat_map(|values| values.keys().copied())
        .collect();
    ids.sort();
    ids.dedup();
    let calendar = if ids.first().is_some_and(PeriodId::is_fiscal) {
        finstack_quant_core::dates::PeriodCalendar::Fiscal(
            finstack_quant_core::dates::FiscalConfig::new(10, 1).expect("valid fiscal start"),
        )
    } else {
        finstack_quant_core::dates::PeriodCalendar::Gregorian
    };
    results.periods = Some(
        finstack_quant_core::dates::PeriodPlan::new(
            calendar,
            ids.into_iter()
                .map(|id| {
                    let range = format!("{id}..{id}");
                    let plan = match calendar.fiscal_config() {
                        Some(config) => {
                            finstack_quant_core::dates::build_fiscal_periods(&range, config, None)
                        }
                        None => finstack_quant_core::dates::build_periods(&range, None),
                    }
                    .expect("valid reporting period");
                    plan[0].clone()
                })
                .collect(),
        )
        .expect("valid period plan"),
    );
}

#[test]
fn test_empty_table() {
    let table = TableBuilder::new();
    assert_eq!(table.build(), "");
}

#[test]
fn test_simple_table() {
    let mut table = TableBuilder::new();
    table.add_header("Name");
    table.add_header("Value");
    table.add_row(vec!["Revenue".to_string(), "100".to_string()]);
    table.add_row(vec!["COGS".to_string(), "40".to_string()]);

    let output = table.build();
    assert!(output.contains("Name"));
    assert!(output.contains("Value"));
    assert!(output.contains("Revenue"));
    assert!(output.contains("COGS"));
    assert!(output.contains("┌"));
    assert!(output.contains("└"));
}

#[test]
fn test_alignment() {
    let table = TableBuilder::new();
    assert_eq!(table.align_text("test", 10, Alignment::Left), "test      ");
    assert_eq!(table.align_text("test", 10, Alignment::Right), "      test");
}

#[test]
fn test_column_width_calculation() {
    let mut table = TableBuilder::new();
    table.add_header("A");
    table.add_header("B");
    table.add_row(vec!["short".to_string(), "much longer text".to_string()]);

    let widths = table.calculate_column_widths();
    assert_eq!(widths[0], 5); // "short" is longer than "A"
    assert_eq!(widths[1], 16); // "much longer text" is longer than "B"
}

#[test]
fn credit_assessment_formats_the_computed_point() {
    let mut results = StatementResult::new();
    for (quarter, ebitda) in [(1, 10.0), (2, 20.0), (3, 30.0), (4, 40.0)] {
        results
            .set_scalar(
                "ebitda",
                PeriodId::quarter(2025, quarter).expect("valid period fixture"),
                ebitda,
            )
            .expect("finite");
    }
    for (quarter, interest) in [(1, 1.0), (2, 2.0), (3, 3.0), (4, 4.0)] {
        results
            .set_scalar(
                "interest_expense",
                PeriodId::quarter(2025, quarter).expect("valid period fixture"),
                interest,
            )
            .expect("finite");
    }
    let period = PeriodId::quarter(2025, 4).expect("valid period fixture");
    results
        .set_scalar("total_debt", period, 300.0)
        .expect("finite");
    results
        .set_scalar("free_cash_flow", period, 2_500_000.0)
        .expect("finite");
    record_periods(&mut results);
    let assessment = credit_assessment(&results, period).expect("known period");

    assert_eq!(assessment.period, period.to_string());
    assert_eq!(assessment.currency, None);
    assert_eq!(assessment.leverage_ratio, Some(3.0));
    assert_eq!(assessment.interest_coverage, Some(10.0));
    assert_eq!(assessment.free_cash_flow, Some(2_500_000.0));
    assert_eq!(
        assessment.series.last(),
        Some(&CreditAssessmentPoint {
            period: assessment.period.clone(),
            leverage_ratio: assessment.leverage_ratio,
            net_leverage: assessment.net_leverage,
            interest_coverage: assessment.interest_coverage,
            cash_interest_coverage: assessment.cash_interest_coverage,
            ebitda_less_capex_coverage: assessment.ebitda_less_capex_coverage,
            fcf_to_debt: assessment.fcf_to_debt,
            free_cash_flow: assessment.free_cash_flow,
            total_liquidity: assessment.total_liquidity,
        }),
    );
    assert_eq!(
        assessment.to_text(),
        concat!(
            "Credit Assessment as of 2025Q4\n\n",
            "Total Debt / TTM EBITDA:    3.00x\n",
            "TTM EBITDA / TTM Interest:  10.00x\n",
            "Free Cash Flow:             2500000.00\n",
        ),
    );

    // Monetary EUR model prints exact ISO currency code (never `$` or `/ 1e6`).
    let eur_period = PeriodId::annual(2025).expect("annual");
    let eur = |v: f64| finstack_quant_core::money::Money::new(v, Currency::EUR).expect("eur");
    let mut eur_res = StatementResult::new();
    eur_res.set_money_series(
        "total_debt",
        [(eur_period, eur(400.0))].into_iter().collect(),
    );
    eur_res.set_money_series("ebitda", [(eur_period, eur(100.0))].into_iter().collect());
    eur_res.set_money_series(
        "interest_expense",
        [(eur_period, eur(25.0))].into_iter().collect(),
    );
    eur_res.set_money_series(
        "cash_interest",
        [(eur_period, eur(20.0))].into_iter().collect(),
    );
    eur_res.set_money_series("cash", [(eur_period, eur(50.0))].into_iter().collect());
    eur_res.set_money_series("capex", [(eur_period, eur(20.0))].into_iter().collect());
    eur_res.set_money_series(
        "free_cash_flow",
        [(eur_period, eur(40.0))].into_iter().collect(),
    );
    eur_res.set_money_series(
        "total_liquidity",
        [(eur_period, eur(120.0))].into_iter().collect(),
    );
    record_periods(&mut eur_res);
    let eur_assessment = credit_assessment(&eur_res, eur_period).expect("eur");
    assert_eq!(eur_assessment.currency, Some(Currency::EUR));
    assert_eq!(eur_assessment.leverage_ratio, Some(4.0));
    assert_eq!(eur_assessment.net_leverage, Some(3.5));
    assert_eq!(eur_assessment.interest_coverage, Some(4.0));
    assert_eq!(eur_assessment.cash_interest_coverage, Some(5.0));
    assert_eq!(eur_assessment.ebitda_less_capex_coverage, Some(4.0));
    assert_eq!(eur_assessment.fcf_to_debt, Some(0.10));
    assert_eq!(eur_assessment.total_liquidity, Some(120.0));
    let text = eur_assessment.to_text();
    assert!(text.contains("EUR 40.00"), "{text}");
    assert!(text.contains("EUR 120.00"), "{text}");
    assert!(!text.contains('$'), "{text}");
}

#[test]
fn credit_assessment_series_covers_periods_with_ttm() {
    let mut results = StatementResult::new();
    for (quarter, ebitda) in [(1, 10.0), (2, 20.0), (3, 30.0), (4, 40.0)] {
        results
            .set_scalar(
                "ebitda",
                PeriodId::quarter(2025, quarter).expect("valid period fixture"),
                ebitda,
            )
            .expect("finite");
    }
    results
        .set_scalar(
            "total_debt",
            PeriodId::quarter(2025, 4).expect("valid period fixture"),
            300.0,
        )
        .expect("finite");

    record_periods(&mut results);
    let assessment = credit_assessment(
        &results,
        PeriodId::quarter(2025, 4).expect("valid period fixture"),
    )
    .expect("known period");

    let q4 = assessment
        .series
        .iter()
        .find(|p| {
            p.period
                == PeriodId::quarter(2025, 4)
                    .expect("valid period fixture")
                    .to_string()
        })
        .expect("Q4 point present");
    assert_eq!(q4.leverage_ratio, Some(3.0));

    let q1 = assessment
        .series
        .iter()
        .find(|p| {
            p.period
                == PeriodId::quarter(2025, 1)
                    .expect("valid period fixture")
                    .to_string()
        })
        .expect("Q1 point present");
    assert_eq!(q1.leverage_ratio, None);
}

#[test]
fn credit_report_uses_ttm_ebitda_for_leverage() {
    let mut results = StatementResult::new();
    for (quarter, ebitda) in [(1, 10.0), (2, 20.0), (3, 30.0), (4, 40.0)] {
        results
            .set_scalar(
                "ebitda",
                PeriodId::quarter(2025, quarter).expect("valid period fixture"),
                ebitda,
            )
            .expect("finite");
    }
    results
        .set_scalar(
            "interest_expense",
            PeriodId::quarter(2025, 1).expect("valid period fixture"),
            1.0,
        )
        .expect("finite");
    results
        .set_scalar(
            "interest_expense",
            PeriodId::quarter(2025, 2).expect("valid period fixture"),
            2.0,
        )
        .expect("finite");
    results
        .set_scalar(
            "interest_expense",
            PeriodId::quarter(2025, 3).expect("valid period fixture"),
            3.0,
        )
        .expect("finite");
    results
        .set_scalar(
            "interest_expense",
            PeriodId::quarter(2025, 4).expect("valid period fixture"),
            4.0,
        )
        .expect("finite");
    results
        .set_scalar(
            "total_debt",
            PeriodId::quarter(2025, 4).expect("valid period fixture"),
            300.0,
        )
        .expect("finite");

    record_periods(&mut results);
    let report = credit_assessment(
        &results,
        PeriodId::quarter(2025, 4).expect("valid period fixture"),
    )
    .expect("valid window");

    assert_eq!(report.leverage_ratio, Some(3.0));
    assert_eq!(report.interest_coverage, Some(10.0));
}

#[test]
fn fiscal_quarterly_credit_window_crosses_year_boundary() {
    let mut results = StatementResult::new();
    for label in ["FY2024Q3", "FY2024Q4", "FY2025Q1", "FY2025Q2"] {
        let period: PeriodId = label.parse().expect("fiscal quarter");
        results.set_scalar("ebitda", period, 1.0).expect("finite");
        results
            .set_scalar("interest_expense", period, 0.5)
            .expect("finite");
    }
    let at: PeriodId = "FY2025Q2".parse().expect("fiscal quarter");
    results.set_scalar("total_debt", at, 4.0).expect("finite");
    record_periods(&mut results);
    let assessment = credit_assessment(&results, at).expect("known period");
    assert_eq!(assessment.leverage_ratio, Some(1.0));
    assert_eq!(assessment.interest_coverage, Some(2.0));
    results
        .cells
        .get_mut("ebitda")
        .expect("ebitda")
        .swap_remove(&"FY2024Q4".parse::<PeriodId>().expect("quarter"));
    assert_eq!(
        credit_assessment(&results, at)
            .expect("known period")
            .leverage_ratio,
        None
    );
}

#[test]
fn daily_credit_windows_use_calendar_years_including_leap_days() {
    for (year, days) in [(2024, 366), (2025, 365)] {
        let mut results = StatementResult::new();
        let mut rows = Vec::new();
        for ordinal in 1..=days {
            let period = PeriodId::day(year, ordinal).expect("day");
            rows.push(
                finstack_quant_core::dates::Period::new(
                    period,
                    finstack_quant_core::dates::PeriodCalendar::Gregorian,
                    true,
                )
                .expect("canonical period"),
            );
            results.set_scalar("ebitda", period, 1.0).expect("finite");
        }
        results.periods = Some(
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                rows,
            )
            .unwrap(),
        );
        let at = PeriodId::day(year, days).expect("last day");
        results
            .set_scalar("total_debt", at, f64::from(days))
            .expect("finite");
        assert_eq!(
            credit_assessment(&results, at)
                .expect("known period")
                .leverage_ratio,
            Some(1.0)
        );
        // A gap near the beginning must not be replaced with a shorter
        // 252-observation financial-market annualization window.
        results
            .cells
            .get_mut("ebitda")
            .expect("ebitda")
            .swap_remove(&PeriodId::day(year, 1).expect("day"));
        assert_eq!(
            credit_assessment(&results, at)
                .expect("known period")
                .leverage_ratio,
            None
        );
    }
}

#[test]
fn business_day_credit_window_is_not_a_complete_daily_year() {
    use finstack_quant_core::dates::Date;
    use time::Month;
    // Two years of weekdays only: absent rows do not prove weekends or
    // holidays, so a business-day grid is never a complete daily LTM
    // (record CORE-CONVENTIONS-014 #11).
    let mut results = StatementResult::new();
    let mut rows = Vec::new();
    let mut date = Date::from_calendar_date(2024, Month::January, 1).expect("start");
    let last = Date::from_calendar_date(2025, Month::December, 31).expect("end");
    while date <= last {
        if date.weekday().number_days_from_monday() < 5 {
            let id = PeriodId::from_date(date, PeriodKind::Daily, None).expect("day");
            rows.push(
                finstack_quant_core::dates::Period::new(
                    id,
                    finstack_quant_core::dates::PeriodCalendar::Gregorian,
                    true,
                )
                .expect("canonical period"),
            );
            results.set_scalar("ebitda", id, 1.0).expect("finite");
        }
        date = date.next_day().expect("next day");
    }
    results.periods = Some(
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            rows,
        )
        .unwrap(),
    );
    let at = PeriodId::from_date(last, PeriodKind::Daily, None).expect("day");
    assert_eq!(
        trailing_sum_at(&results, "ebitda", &at).expect("valid window"),
        None
    );
    // A year-end inside the first year of history has no full window.
    let early = PeriodId::from_date(
        Date::from_calendar_date(2024, Month::December, 30).expect("day"),
        PeriodKind::Daily,
        None,
    )
    .expect("day");
    assert_eq!(
        trailing_sum_at(&results, "ebitda", &early).expect("valid window"),
        None
    );
}

#[test]
fn daily_rolling_year_handles_february_boundaries() {
    use finstack_quant_core::dates::Date;
    use time::Month;
    for (start, end, expected) in [
        (
            (2023, Month::February, 28),
            (2024, Month::February, 29),
            366.0,
        ),
        ((2023, Month::March, 1), (2024, Month::March, 1), 366.0),
        ((2024, Month::March, 1), (2025, Month::March, 1), 365.0),
    ] {
        let mut date = Date::from_calendar_date(start.0, start.1, start.2).expect("start");
        let end = Date::from_calendar_date(end.0, end.1, end.2).expect("end");
        let mut results = StatementResult::new();
        let mut rows = Vec::new();
        while date < end {
            let period = PeriodId::from_date(date, PeriodKind::Daily, None).expect("daily period");
            rows.push(
                finstack_quant_core::dates::Period::new(
                    period,
                    finstack_quant_core::dates::PeriodCalendar::Gregorian,
                    true,
                )
                .expect("canonical period"),
            );
            results.set_scalar("ebitda", period, 1.0).expect("finite");
            date = date.next_day().expect("next day");
        }
        results.periods = Some(
            finstack_quant_core::dates::PeriodPlan::new(
                finstack_quant_core::dates::PeriodCalendar::Gregorian,
                rows,
            )
            .unwrap(),
        );
        let at = PeriodId::from_date(
            end.previous_day().expect("last day"),
            PeriodKind::Daily,
            None,
        )
        .expect("daily period");
        assert_eq!(
            trailing_sum_at(&results, "ebitda", &at).expect("valid window"),
            Some(expected)
        );
    }
}

#[test]
fn credit_windows_without_a_full_year_of_periods_are_unavailable() {
    // A daily window without a year of days is unavailable; a weekly
    // window is not twelve months, so it is an error (record
    // CORE-CONVENTIONS-014 #11, #12).
    for (label, weekly) in [
        ("2025W52", true),
        ("FY2025W52", true),
        ("FY2025D365", false),
    ] {
        let at: PeriodId = label.parse().expect("period");
        let mut results = StatementResult::new();
        results.set_scalar("ebitda", at, 1.0).expect("finite");
        record_periods(&mut results);
        let window = trailing_sum_at(&results, "ebitda", &at);
        if weekly {
            assert!(window.is_err(), "{label}");
        } else {
            assert_eq!(window.expect("valid window"), None, "{label}");
        }
    }
}
