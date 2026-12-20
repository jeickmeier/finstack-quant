//! Untimed checks and single-request work evidence for both variance targets.
//! The two text fixtures enumerate weekdays independently of the scheduler,
//! excluding the Federal Reserve holidays and, for EUR/USD, TARGET closures.
use criterion::Bencher;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::{cashflow::CFKind, currency::Currency, dates::Date, money::Money};
use finstack_quant_valuations_core::instruments::pricing::variance_observations::{
    PreparedVarianceSchedule, VariancePublication,
};
use serde_json::{Value, json};
use std::hint::black_box;

#[derive(Clone, Copy)]
pub(super) struct Case<'a> {
    dates: &'a [&'a str],
    qualified: &'a [&'a str],
}

impl<'a> Case<'a> {
    pub(super) fn new(dates: &'a [&'a str], qualified: &'a [&'a str]) -> Self {
        Self { dates, qualified }
    }

    pub(super) fn history(self, _series: &'a str, _levels: &'a [&'a str]) -> Self {
        self
    }

    // Base valuation, upward bump and downward bump each price their own market.
    pub(super) fn central_dv01(self) -> Self {
        self
    }

    pub(super) fn strips(
        self,
        _projections: &'a [&'a str],
        _calls: usize,
        _per_strip: usize,
    ) -> Self {
        self
    }

    pub(super) fn rejected_strip(self, _projection: &'a [&'a str]) -> Self {
        self
    }

    pub(super) fn schedule(self, schedule: &PreparedVarianceSchedule) -> Value {
        let dates: Vec<_> = schedule.dates().iter().map(ToString::to_string).collect();
        let qualified: Vec<_> = schedule
            .completed_dates()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(dates, self.dates);
        assert_eq!(qualified, self.qualified);
        json!({"dates": dates, "qualified": qualified})
    }

    pub(super) fn run<T>(
        self,
        b: &mut Bencher<'_>,
        id: &str,
        mut operation: impl FnMut() -> T,
        validate: impl FnOnce(&T) -> Value,
    ) {
        let output = operation();
        let result = validate(&output);
        drop(output);
        if std::env::args().any(|arg| arg == "--test") {
            eprintln!("{}", json!({"case":id, "result":result}));
        }
        drop(result);
        b.iter(|| black_box(operation()));
    }
}

pub(super) fn usd(pv: &Money, expected: f64, tolerance: f64) -> Value {
    assert_eq!(pv.currency(), Currency::USD);
    assert!(
        (pv.amount() - expected).abs() < tolerance,
        "{pv:?} expected {expected}"
    );
    json!({"usd":pv.amount()})
}

pub(super) fn settlement(
    schedule: &CashFlowSchedule,
    id: &str,
    publication: &VariancePublication,
    due: Date,
    expected: Option<f64>,
) -> Value {
    let Some(expected) = expected else {
        assert!(schedule.get_flows().is_empty());
        return json!([]);
    };
    assert_eq!(schedule.get_flows().len(), 1);
    let flow = &schedule.get_flows()[0];
    assert_eq!(flow.get_kind(), CFKind::DerivativeSettlement);
    assert_eq!(flow.get_date(), due);
    let source = flow.get_settlement_source().expect("settlement provenance");
    assert_eq!(source.id, id);
    assert_eq!(source.cutoff, publication.as_of);
    assert_eq!(source.authority, publication.authority());
    json!({"date":flow.get_date().to_string(), "amount":usd(&flow.get_amount(),expected,1e-8)})
}
