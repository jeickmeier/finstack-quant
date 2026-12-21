use super::*;
use serde_json::json;
use time::macros::date;

fn case() -> FinancialReviewSpec {
    serde_json::from_value(json!({
        "issuer":"Acme", "currency":"USD", "as_of":"2025-05-01", "conversion_floor":0.7,
        "observations":[{
            "period":"2025Q1", "period_end":"2025-03-31", "available":"2025-04-30", "source":"filing p5",
            "revenue":1320,"ebitda":200,"contractual_ebitda":205,
            "free_cash_flow":120, "operating_cash_flow":150,"capex":30,"net_income":160,
            "total_assets":600,"total_liabilities":400,"total_equity":200,"total_debt":300,
            "cash":60,"opening_cash":35,"cash_change":25,"cash_interest":15,"pik_interest":10,
            "cogs":500,"accounts_receivable":60,"inventory":40,"accounts_payable":20,
            "adjustments":[{"id":"legal","amount":12,"source":"note 2"}],
            "sales":[{"product":"x","price":12,"volume":110}]
        }],
        "plans":[
            {"period":"2025Q1","source":"early","kind":"forecast","available":"2025-01-01","revenue":950},
            {"period":"2025Q1","source":"plan","kind":"budget","available":"2024-12-15","revenue":1000,
             "ebitda":175,"free_cash_flow":150,"sales":[{"product":"x","price":10,"volume":100}]},
            {"period":"2025Q1","source":"revision","kind":"budget","available":"2025-01-02","revenue":1200},
            {"period":"2025Q1","source":"march","kind":"forecast","available":"2025-03-10","revenue":1150},
            {"period":"2025Q1","source":"hindsight","kind":"forecast","available":"2025-04-30","revenue":1320}
        ]
    })).unwrap()
}

#[test]
fn quarter_reports_separate_bases_and_dated_comparators() {
    let spec = case();
    let report = financial_review(&spec).unwrap();
    let quarter = &report.quarters[0];
    assert_eq!(quarter.reported_ebitda, Some(200.0));
    assert_eq!(quarter.adjusted_ebitda, Some(212.0));
    assert_eq!(quarter.contractual_ebitda, Some(205.0));
    assert!((quarter.ebitda_margin.unwrap() - 0.15151515151515152).abs() < 1e-12);
    assert_eq!(quarter.debt_share, Some(0.5));
    assert_eq!(quarter.cash_share, Some(0.1));
    assert_eq!(quarter.cash_conversion, Some(0.6));
    assert_eq!(quarter.accruals, Some(10.0));
    assert_eq!(quarter.balance_gap, Some(0.0));
    assert_eq!(quarter.cash_gap, Some(0.0));
    assert_eq!(quarter.free_cash_flow_gap, Some(0.0));
    for flag in [
        "noncash_interest",
        "earnings_exceed_operating_cash",
        "weak_cash_conversion",
    ] {
        assert!(quarter.flags.iter().any(|x| x == flag));
    }
    assert!(quarter.ttm.is_none());
    assert!(report.annual.is_empty());
    let budget = quarter.budget.as_ref().unwrap();
    assert_eq!(budget.source, "plan");
    assert_eq!(budget.revenue_change, Some(320.0));
    assert_eq!(budget.free_cash_flow_change, Some(-30.0));
    let bridge = budget.sales_bridge.as_ref().unwrap();
    assert_eq!(
        (bridge.volume, bridge.price, bridge.interaction),
        (100.0, 200.0, 20.0)
    );
    assert_eq!((bridge.change, bridge.unexplained), (320.0, 0.0));
    assert_eq!(quarter.forecast.as_ref().unwrap().source, "march");
    assert_eq!(
        quarter.forecast.as_ref().unwrap().revenue_change,
        Some(170.0)
    );
}

#[test]
fn revisions_never_change_an_earlier_report_or_reopen_plans() {
    let mut spec = case();
    let first = financial_review(&spec).unwrap();
    let mut later = spec.observations[0].clone();
    later.revision = 1;
    later.available = date!(2025 - 05 - 15);
    later.source = "restatement".into();
    later.ebitda = Some(-25.0);
    later.contractual_ebitda = None;
    spec.observations.insert(0, later);
    assert_eq!(financial_review(&spec).unwrap(), first);
    spec.as_of = date!(2025 - 05 - 15);
    let row = &financial_review(&spec).unwrap().quarters[0];
    assert_eq!(row.reported_ebitda, Some(-25.0));
    assert_eq!(row.adjusted_ebitda, Some(-13.0));
    assert!(row.contractual_ebitda.is_none());
    assert!(row.cash_conversion.is_none());
    assert_eq!(row.budget.as_ref().unwrap().ebitda_change, Some(-200.0));
    assert!(row.budget.as_ref().unwrap().ebitda_growth.is_none());
    assert_eq!(row.forecast.as_ref().unwrap().source, "march");
    spec.observations[0].revision = spec.observations[1].revision;
    assert!(financial_review(&spec).is_err());
    spec.as_of = date!(2025 - 04 - 29);
    assert!(financial_review(&spec).is_err());
}

#[test]
fn fiscal_rollups_require_contiguous_quarters_and_sum_only_flows() {
    let mut spec = case();
    spec.fiscal = Some(finstack_quant_core::dates::FiscalConfig::new(10, 1).unwrap());
    spec.as_of = date!(2025 - 11 - 01);
    spec.plans.clear();
    let template = spec.observations.pop().unwrap();
    for (label, end) in [
        ("FY2025Q4", date!(2025 - 09 - 30)),
        ("FY2025Q1", date!(2024 - 12 - 31)),
        ("FY2025Q3", date!(2025 - 06 - 30)),
        ("FY2025Q2", date!(2025 - 03 - 31)),
    ] {
        spec.observations.push(FinancialObservation {
            period: label.parse().unwrap(),
            period_end: end,
            available: end.next_day().unwrap(),
            source: label.into(),
            ..template.clone()
        });
    }
    let reviewed = financial_review(&spec).unwrap();
    assert_eq!(reviewed.quarters[0].period.to_string(), "FY2025Q1");
    // Each isolated filing ties, but Q2 rewrites the Q1 closing cash balance.
    assert_eq!(reviewed.quarters[1].cash_gap, Some(0.0));
    assert!(
        reviewed.quarters[1]
            .flags
            .iter()
            .any(|x| x.starts_with("check:cash_reconciliation:"))
    );
    assert!(
        reviewed.quarters[1]
            .flags
            .iter()
            .any(|x| x == "repeated_addback:legal")
    );
    let full = reviewed.quarters[3].ttm.as_ref().unwrap();
    assert_eq!(reviewed.annual[0], *full);
    assert_eq!(full.reported_ebitda, Some(800.0));
    assert_eq!(full.adjusted_ebitda, Some(848.0));
    assert_eq!(full.contractual_ebitda, Some(820.0));
    assert_eq!(full.net_leverage, Some(0.3));
    assert_eq!(full.cash_conversion, Some(0.6));
    assert!((full.dso.unwrap() - 4.1477272727272725).abs() < 1e-12);
    spec.observations.pop();
    let missing = financial_review(&spec).unwrap();
    assert!(missing.quarters[1].prior.is_none());
    assert!(missing.quarters[2].ttm.is_none());
    assert!(missing.annual.is_empty());
}

#[test]
fn peer_membership_and_margins_are_frozen_at_cutoff() {
    let mut spec = case();
    let candidate = ReviewPeer {
        issuer: "Comparable".into(),
        sector: "A".into(),
        source: "peer-1".into(),
        period: spec.observations[0].period,
        available: date!(2025 - 04 - 20),
        revenue: Some(1000.0),
        ebitda: Some(150.0),
    };
    spec.peer_screen = Some(ReviewPeerScreen {
        sector: "A".into(),
        minimum_revenue: 500.0,
        maximum_revenue: 2000.0,
        peers: vec![
            candidate.clone(),
            ReviewPeer {
                issuer: "Other sector".into(),
                sector: "B".into(),
                ..candidate.clone()
            },
            ReviewPeer {
                issuer: "Other size".into(),
                revenue: Some(499.0),
                ..candidate.clone()
            },
            ReviewPeer {
                issuer: "Acme".into(),
                ..candidate.clone()
            },
            ReviewPeer {
                issuer: "Late".into(),
                available: date!(2025 - 05 - 02),
                ..candidate.clone()
            },
            ReviewPeer {
                issuer: "Comparable2".into(),
                ebitda: Some(250.0),
                ..candidate
            },
        ],
    });
    let report = financial_review(&spec).unwrap();
    let peers = report.quarters[0].peers.as_ref().unwrap();
    let margins = peers.margins.as_ref().unwrap();
    assert_eq!(margins.count, 2);
    assert_eq!(margins.median, 0.2);
    assert_eq!(peers.excluded.len(), 3);
}

#[test]
fn unavailable_ratios_and_reconciliation_exceptions_are_visible() {
    let mut spec = case();
    let row = &mut spec.observations[0];
    row.revenue = Some(0.0);
    row.total_assets = None;
    row.cash_change = Some(24.99);
    row.net_income = None;
    let review = financial_review(&spec).unwrap();
    let q = &review.quarters[0];
    assert!(q.ebitda_margin.is_none() && q.debt_share.is_none());
    assert!(q.balance_gap.is_none() && q.net_margin.is_none());
    assert_eq!(q.cash_gap, Some(0.01));
    assert!(q.flags.iter().any(|x| x == "unreconciled:cash"));
    assert!(q.flags.iter().any(|x| x == "missing:total_assets"));
}

#[test]
fn duplicate_addbacks_and_ambiguous_dates_fail_closed() {
    let mut spec = case();
    let adj = spec.observations[0].adjustments[0].clone();
    spec.observations[0].adjustments.push(adj);
    assert!(financial_review(&spec).is_err());
    spec.observations[0].adjustments.pop();
    spec.observations.push(spec.observations[0].clone());
    assert!(financial_review(&spec).is_err());
    spec.observations.pop();
    spec.observations[0].period_end = date!(2025 - 03 - 30);
    assert!(financial_review(&spec).is_err());
}

#[test]
fn review_tables_carry_quarter_measures_and_plan_gaps() {
    use finstack_quant_core::table::TableColumnData;
    let report = financial_review(&case()).unwrap();
    let quarters = report.to_table().unwrap();
    let column = |table: &finstack_quant_core::table::TableEnvelope, name: &str| {
        table.column(name).unwrap().data.clone()
    };
    // Values pinned in `quarter_reports_separate_bases_and_dated_comparators`
    // and the filing typed in `case`.
    assert_eq!(
        column(&quarters, "period"),
        TableColumnData::String(vec!["2025Q1".into()])
    );
    assert_eq!(
        column(&quarters, "free_cash_flow"),
        TableColumnData::NullableFloat64(vec![Some(120.0)])
    );
    assert_eq!(
        column(&quarters, "adjusted_ebitda"),
        TableColumnData::NullableFloat64(vec![Some(212.0)])
    );
    assert_eq!(
        column(&quarters, "cash_conversion"),
        TableColumnData::NullableFloat64(vec![Some(0.6)])
    );
    assert_eq!(
        column(&quarters, "peer_count"),
        TableColumnData::NullableInt64(vec![None])
    );

    let gaps = report.to_variance_table().unwrap();
    let TableColumnData::String(comparisons) = column(&gaps, "comparison") else {
        panic!("comparison is a string column");
    };
    let budget = comparisons
        .iter()
        .position(|label| label == "budget")
        .unwrap();
    let forecast = comparisons
        .iter()
        .position(|label| label == "forecast")
        .unwrap();
    let TableColumnData::String(sources) = column(&gaps, "source") else {
        panic!("source is a string column");
    };
    assert_eq!(
        (sources[budget].as_str(), sources[forecast].as_str()),
        ("plan", "march")
    );
    let TableColumnData::NullableFloat64(revenue) = column(&gaps, "revenue_change") else {
        panic!("revenue_change is a float column");
    };
    assert_eq!(
        (revenue[budget], revenue[forecast]),
        (Some(320.0), Some(170.0))
    );
    let TableColumnData::NullableFloat64(price) = column(&gaps, "sales_price") else {
        panic!("sales_price is a float column");
    };
    assert_eq!((price[budget], price[forecast]), (Some(200.0), None));
}

#[test]
fn flags_table_lists_each_flag_and_ttm_is_null_without_four_quarters() {
    use finstack_quant_core::table::TableColumnData;
    let mut spec = case();
    spec.observations[0].total_assets = None;
    let review = financial_review(&spec).unwrap();
    let flags = review.to_flags_table().unwrap();
    let TableColumnData::String(names) = flags.column("flag").unwrap().data.clone() else {
        panic!("flag is a string column");
    };
    assert!(names.iter().any(|flag| flag == "missing:total_assets"));
    assert_eq!(
        flags.column("period").unwrap().data,
        TableColumnData::String(vec!["2025Q1".into(); names.len()])
    );
    // One filed quarter cannot make a four-quarter window.
    let quarters = review.to_table().unwrap();
    assert_eq!(
        quarters.column("ttm_revenue").unwrap().data,
        TableColumnData::NullableFloat64(vec![None])
    );
}
