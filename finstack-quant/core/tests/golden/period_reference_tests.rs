//! Reporting periods and LTM windows against `data/period_calendar_reference.json`.
//!
//! The fixture is written by `goldens/generators/academic/period_calendar_reference.py`,
//! which derives every expectation without the engine: ISO 8601 week dates
//! through Python's `datetime`, year zero and negative years through the
//! proleptic Gregorian 400-year cycle, and the fiscal, grammar, range,
//! stepping, ordering, restoration and LTM rules of record
//! CORE-CONVENTIONS-014. Each case calls the public period API and compares
//! its output, or its rejection, with the fixture.

use finstack_quant_core::Error;
use finstack_quant_core::dates::{
    Date, FiscalConfig, Period, PeriodCalendar, PeriodId, PeriodKind, PeriodPlan,
    build_fiscal_periods, build_periods, ltm_window,
};
use finstack_quant_test_utils::golden::load_suite_from_path;
use finstack_quant_test_utils::golden_path;
use serde::Deserialize;
use time::Month;

type Ymd = [i32; 3];
type Config = Option<[u8; 2]>;

#[derive(Debug, Deserialize)]
#[serde(tag = "family", rename_all = "snake_case")]
enum Case {
    Parse {
        id: String,
        input: String,
        canonical: Option<String>,
        rejected: Option<String>,
    },
    Bounds {
        id: String,
        calendar: Config,
        period: String,
        start: Option<Ymd>,
        end: Option<Ymd>,
        rejected: Option<String>,
    },
    FromDate {
        id: String,
        calendar: Config,
        kind: PeriodKind,
        date: Ymd,
        period: Option<String>,
        rejected: Option<String>,
    },
    Range {
        id: String,
        calendar: Config,
        range: String,
        actuals_until: Option<String>,
        periods: Option<Vec<(String, bool)>>,
        summary: Option<RangeSummary>,
        rejected: Option<String>,
    },
    Shift {
        id: String,
        calendar: Config,
        period: String,
        by: i32,
        result: Option<String>,
        rejected: Option<String>,
    },
    Order {
        id: String,
        periods: Vec<String>,
        sorted: Vec<String>,
    },
    KindOrder {
        id: String,
        kinds: Vec<PeriodKind>,
        sorted: Vec<PeriodKind>,
    },
    Ltm {
        id: String,
        calendar: Config,
        plan: PlanSpec,
        target: String,
        slots: Option<Vec<String>>,
        slot_summary: Option<SlotSummary>,
        missing: Option<u32>,
        required: Option<usize>,
        window_start: Option<Ymd>,
        rejected: Option<String>,
    },
    Restore {
        id: String,
        target: String,
        payload: serde_json::Value,
        accepted: bool,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RangeSummary {
    count: usize,
    first: String,
    last: String,
    actual_count: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SlotSummary {
    count: usize,
    first: String,
    last: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanSpec {
    range: Option<String>,
    rows: Option<Vec<String>>,
}

fn date([year, month, day]: Ymd) -> Date {
    let month = Month::try_from(u8::try_from(month).expect("month")).expect("month");
    Date::from_calendar_date(year, month, u8::try_from(day).expect("day")).expect("fixture date")
}

fn fiscal_config(calendar: Config) -> Option<FiscalConfig> {
    calendar.map(|[month, day]| FiscalConfig::new(month, day).expect("fixture fiscal config"))
}

fn period_calendar(calendar: Config) -> PeriodCalendar {
    fiscal_config(calendar).map_or(PeriodCalendar::Gregorian, PeriodCalendar::Fiscal)
}

fn build(
    calendar: Config,
    range: &str,
    cutoff: Option<&str>,
) -> finstack_quant_core::Result<PeriodPlan> {
    match fiscal_config(calendar) {
        None => build_periods(range, cutoff),
        Some(config) => build_fiscal_periods(range, config, cutoff),
    }
}

/// Require a domain rejection: a validation or input error, never a panic or
/// another error family.
fn expect_rejection<T: std::fmt::Debug>(
    id: &str,
    result: finstack_quant_core::Result<T>,
    reason: &str,
) -> Result<(), String> {
    match result {
        Err(Error::Validation(_) | Error::Input(_)) => Ok(()),
        Err(other) => Err(format!(
            "{id}: rejected with an unexpected error family: {other}"
        )),
        Ok(value) => Err(format!(
            "{id}: expected rejection ({reason}), got {value:?}"
        )),
    }
}

fn check(case: &Case) -> Result<(), String> {
    match case {
        Case::Parse {
            id,
            input,
            canonical,
            rejected,
        } => {
            let parsed = input.parse::<PeriodId>();
            match (canonical, rejected) {
                (Some(expected), None) => {
                    let parsed = parsed.map_err(|e| format!("{id}: {e}"))?;
                    let text = parsed.to_string();
                    if &text != expected {
                        return Err(format!(
                            "{id}: '{input}' displays as {text}, expected {expected}"
                        ));
                    }
                    let again = text.parse::<PeriodId>().map_err(|e| format!("{id}: {e}"))?;
                    if again != parsed {
                        return Err(format!("{id}: canonical text {text} does not round-trip"));
                    }
                    Ok(())
                }
                (None, Some(reason)) => expect_rejection(id, parsed, reason),
                _ => Err(format!("{id}: malformed case")),
            }
        }
        Case::Bounds {
            id,
            calendar,
            period,
            start,
            end,
            rejected,
        } => {
            let resolved = period
                .parse::<PeriodId>()
                .and_then(|parsed| Period::new(parsed, period_calendar(*calendar), false));
            match (start, end, rejected) {
                (Some(start), Some(end), None) => {
                    let resolved = resolved.map_err(|e| format!("{id}: {e}"))?;
                    let got = (resolved.get_start(), resolved.get_end());
                    if got != (date(*start), date(*end)) {
                        return Err(format!(
                            "{id}: {period} resolves to {got:?}, expected [{start:?}, {end:?})"
                        ));
                    }
                    let parsed = resolved.get_id();
                    let found = PeriodId::from_date(got.0, parsed.kind(), fiscal_config(*calendar))
                        .map_err(|e| format!("{id}: {e}"))?;
                    if found != parsed {
                        return Err(format!("{id}: start date maps to {found}, not {parsed}"));
                    }
                    Ok(())
                }
                (None, None, Some(reason)) => expect_rejection(id, resolved, reason),
                _ => Err(format!("{id}: malformed case")),
            }
        }
        Case::FromDate {
            id,
            calendar,
            kind,
            date: ymd,
            period,
            rejected,
        } => {
            let found = PeriodId::from_date(date(*ymd), *kind, fiscal_config(*calendar));
            match (period, rejected) {
                (Some(expected), None) => {
                    let found = found.map_err(|e| format!("{id}: {e}"))?.to_string();
                    if &found != expected {
                        return Err(format!(
                            "{id}: {ymd:?} maps to {found}, expected {expected}"
                        ));
                    }
                    Ok(())
                }
                (None, Some(reason)) => expect_rejection(id, found, reason),
                _ => Err(format!("{id}: malformed case")),
            }
        }
        Case::Range {
            id,
            calendar,
            range,
            actuals_until,
            periods,
            summary,
            rejected,
        } => {
            let plan = build(*calendar, range, actuals_until.as_deref());
            if let Some(reason) = rejected {
                return expect_rejection(id, plan, reason);
            }
            let plan = plan.map_err(|e| format!("{id}: {e}"))?;
            plan.validate_canonical()
                .map_err(|e| format!("{id}: {e}"))?;
            let rows: Vec<(String, bool)> = plan
                .iter()
                .map(|period| (period.get_id().to_string(), period.is_actual()))
                .collect();
            if let Some(expected) = periods
                && &rows != expected
            {
                return Err(format!("{id}: built {rows:?}, expected {expected:?}"));
            }
            if let Some(summary) = summary {
                let actual_count = rows.iter().filter(|(_, actual)| *actual).count();
                let got = (
                    rows.len(),
                    rows.first().map(|row| row.0.as_str()),
                    rows.last().map(|row| row.0.as_str()),
                    actual_count,
                );
                let want = (
                    summary.count,
                    Some(summary.first.as_str()),
                    Some(summary.last.as_str()),
                    summary.actual_count,
                );
                if got != want {
                    return Err(format!("{id}: built {got:?}, expected {want:?}"));
                }
            }
            Ok(())
        }
        Case::Shift {
            id,
            calendar,
            period,
            by,
            result,
            rejected,
        } => {
            let shifted = period
                .parse::<PeriodId>()
                .and_then(|parsed| parsed.shift(*by, period_calendar(*calendar)));
            match (result, rejected) {
                (Some(expected), None) => {
                    let shifted = shifted.map_err(|e| format!("{id}: {e}"))?.to_string();
                    if &shifted != expected {
                        return Err(format!(
                            "{id}: {period} shifted by {by} is {shifted}, expected {expected}"
                        ));
                    }
                    Ok(())
                }
                (None, Some(reason)) => expect_rejection(id, shifted, reason),
                _ => Err(format!("{id}: malformed case")),
            }
        }
        Case::Order {
            id,
            periods,
            sorted,
        } => {
            let mut ids = periods
                .iter()
                .map(|text| text.parse::<PeriodId>())
                .collect::<finstack_quant_core::Result<Vec<_>>>()
                .map_err(|e| format!("{id}: {e}"))?;
            ids.sort();
            let got: Vec<String> = ids.iter().map(ToString::to_string).collect();
            if &got != sorted {
                return Err(format!("{id}: sorted {got:?}, expected {sorted:?}"));
            }
            for (i, left) in ids.iter().enumerate() {
                for (j, right) in ids.iter().enumerate() {
                    let ordering = left.cmp(right);
                    if ordering != right.cmp(left).reverse()
                        || (ordering == std::cmp::Ordering::Equal) != (left == right)
                        || (i < j && ordering == std::cmp::Ordering::Greater)
                    {
                        return Err(format!("{id}: {left} vs {right} breaks the total order"));
                    }
                }
            }
            Ok(())
        }
        Case::KindOrder { id, kinds, sorted } => {
            let mut got = kinds.clone();
            got.sort();
            if &got != sorted {
                return Err(format!("{id}: sorted {got:?}, expected {sorted:?}"));
            }
            Ok(())
        }
        Case::Ltm {
            id,
            calendar,
            plan,
            target,
            slots,
            slot_summary,
            missing,
            required,
            window_start,
            rejected,
        } => {
            let built = match (&plan.range, &plan.rows) {
                (Some(range), None) => build(*calendar, range, None),
                (None, Some(rows)) => rows
                    .iter()
                    .map(|row| {
                        row.parse::<PeriodId>().and_then(|parsed| {
                            Period::new(parsed, period_calendar(*calendar), true)
                        })
                    })
                    .collect::<finstack_quant_core::Result<Vec<_>>>()
                    .and_then(|rows| PeriodPlan::new(period_calendar(*calendar), rows)),
                _ => return Err(format!("{id}: malformed plan")),
            }
            .map_err(|e| format!("{id}: plan: {e}"))?;
            let window = target
                .parse::<PeriodId>()
                .and_then(|parsed| ltm_window(parsed, &built));
            if let Some(reason) = rejected {
                return expect_rejection(id, window, reason);
            }
            let window = window.map_err(|e| format!("{id}: {e}"))?;
            let names: Vec<String> = window.slots.iter().map(ToString::to_string).collect();
            if let Some(expected) = slots
                && &names != expected
            {
                return Err(format!("{id}: slots {names:?}, expected {expected:?}"));
            }
            if let Some(summary) = slot_summary {
                let got = (names.len(), names.first(), names.last());
                if got != (summary.count, Some(&summary.first), Some(&summary.last)) {
                    return Err(format!("{id}: slots {got:?}, expected {summary:?}"));
                }
            }
            if Some(window.missing) != *missing || Some(window.required()) != *required {
                return Err(format!(
                    "{id}: missing {} of {}, expected {missing:?} of {required:?}",
                    window.missing,
                    window.required()
                ));
            }
            if window.is_complete() != (*missing == Some(0)) {
                return Err(format!(
                    "{id}: completeness disagrees with the missing count"
                ));
            }
            if let (Some(start), Some(first)) = (window_start, window.slots.first())
                && window.is_complete()
            {
                let opening = built
                    .iter()
                    .find(|period| period.get_id() == *first)
                    .map(Period::get_start);
                if opening != Some(date(*start)) {
                    return Err(format!(
                        "{id}: window opens {opening:?}, expected {start:?}"
                    ));
                }
            }
            Ok(())
        }
        Case::Restore {
            id,
            target,
            payload,
            accepted,
        } => {
            let restored = match target.as_str() {
                "plan" => serde_json::from_value::<PeriodPlan>(payload.clone()).map(|plan| {
                    let json = serde_json::to_value(&plan).expect("serialize plan");
                    let again =
                        serde_json::from_value::<PeriodPlan>(json).expect("plan round trip");
                    assert_eq!(again, plan, "{id}: plan does not round-trip");
                }),
                "period" => serde_json::from_value::<Period>(payload.clone()).map(|period| {
                    let json = serde_json::to_value(&period).expect("serialize period");
                    let again = serde_json::from_value::<Period>(json).expect("period round trip");
                    assert_eq!(again, period, "{id}: period does not round-trip");
                }),
                "fiscal_config" => {
                    serde_json::from_value::<FiscalConfig>(payload.clone()).map(|_| ())
                }
                other => return Err(format!("{id}: unknown restore target {other}")),
            };
            match (restored, accepted) {
                (Ok(()), true) | (Err(_), false) => Ok(()),
                (Ok(()), false) => Err(format!("{id}: invalid state was restored")),
                (Err(e), true) => Err(format!("{id}: valid state was rejected: {e}")),
            }
        }
    }
}

#[test]
fn period_calendar_reference_cases() {
    let path = golden_path!("data/period_calendar_reference.json");
    let suite = load_suite_from_path::<Case>(&path).expect("load period_calendar_reference.json");
    assert_eq!(suite.meta.suite_id, "period_calendar_reference");
    assert_eq!(
        suite.meta.generated.by,
        "goldens.generators.academic.period_calendar_reference"
    );
    assert_eq!(suite.meta.status, "certified");
    let failures: Vec<String> = suite
        .cases
        .iter()
        .filter_map(|case| check(case).err())
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} reference cases failed:\n{}",
        failures.len(),
        suite.cases.len(),
        failures.join("\n")
    );
}
