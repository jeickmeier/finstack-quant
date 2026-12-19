//! Contractual ledger prepared offline with Gregorian dates and 60-digit
//! Decimal ACT/365F. USD 1mm at 6%, monthly on the 15th from 2025-01-15.
//! Synthetic queries advance 30 calendar days at a time starting Jan 30.
//! The early, middle and late bands repeat each 15-day accrual four times.
//! Coupon tuples hold start, end, fraction and amount. Query tuples hold
//! the as-of date, half-open active row range and accrued amount in USD.

use finstack_quant_core::dates::Date;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
pub(crate) struct CaseData {
    pub(crate) queries: Vec<(Date, usize, usize, f64)>,
    pub(crate) total: f64,
}

#[derive(Deserialize)]
struct Ledger {
    coupons: Vec<(Date, Date, f64, f64)>,
    cases: BTreeMap<String, CaseData>,
}

pub(crate) struct Reference {
    pub(crate) coupons: Vec<(Date, Date, f64, f64)>,
    pub(crate) results: CaseData,
}

pub(crate) fn load(periods: usize, shape: &str) -> Reference {
    let mut ledger: Ledger =
        serde_json::from_str(include_str!("accrual_reference.json")).expect("monthly ledger");
    let results = ledger
        .cases
        .remove(&format!("{shape}-{periods}"))
        .expect("registered case");
    assert_eq!(results.queries.len(), periods);
    ledger.coupons.truncate(periods);
    assert_eq!(ledger.coupons.len(), periods);
    Reference {
        coupons: ledger.coupons,
        results,
    }
}
