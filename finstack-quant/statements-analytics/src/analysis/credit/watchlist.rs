//! Ordered borrower follow-up list from financial reviews and covenant tests.

use super::verified_covenants::StatementCovenantAssessment;
use crate::analysis::FinancialReview;
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::{Error, Result};
use finstack_quant_covenants::CovenantOutcome;
use finstack_quant_statements::evaluator::ObservationCutoff;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

fn invalid(message: impl Into<String>) -> Error {
    Error::Validation(message.into())
}

/// Borrower evidence and caller thresholds for one review date.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditWatchlistSpec {
    /// Review date. Every review and covenant assessment must use it as its publication cutoff.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Largest acceptable age of the latest filed quarter, in days from its period end to `as_of`.
    pub maximum_filing_age: i64,
    /// Smallest acceptable covenant headroom, as a decimal share of the threshold.
    pub minimum_headroom: f64,
    /// Quality flags of the latest filed quarter that escalate a borrower, matched exactly.
    pub flags: Vec<String>,
    /// Borrowers to rank, with unique issuers, in any order.
    pub borrowers: Vec<WatchlistBorrower>,
}

/// Evidence on one borrower at the review date.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatchlistBorrower {
    /// Point-in-time financial review.
    pub review: FinancialReview,
    /// Covenant tests over the periods the caller wants monitored.
    /// Omitted tests leave the borrower unresolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covenants: Option<StatementCovenantAssessment>,
}

/// Follow-up category, from most to least urgent.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WatchStatus {
    /// A monitored covenant test is breached.
    Breach,
    /// Covenant tests or filings are missing, so compliance cannot be stated.
    Unresolved,
    /// A test passes with less headroom than the caller requires.
    LowHeadroom,
    /// The latest filed quarter is older than the caller allows.
    StaleFiling,
    /// The latest filed quarter carries a flag the caller escalates.
    Flagged,
    /// No criterion applies.
    Clear,
}

/// One criterion that a borrower met.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatchReason {
    /// Category the criterion belongs to.
    pub status: WatchStatus,
    /// Fiscal period concerned, absent when no period was supplied.
    pub period: Option<PeriodId>,
    /// Covenant ID, quality flag or name of the missing evidence.
    pub detail: String,
}

/// One ranked borrower.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatchlistRow {
    /// Position in the list, from 1.
    pub rank: usize,
    /// Issuer identifier.
    pub issuer: String,
    /// Most urgent category among `reasons`.
    pub status: WatchStatus,
    /// Smallest headroom over all numeric tests, as a decimal share of the threshold.
    pub headroom: Option<f64>,
    /// Covenant with the smallest headroom.
    pub covenant_id: Option<String>,
    /// Period of the smallest headroom.
    pub period: Option<PeriodId>,
    /// Latest filed quarter known at the review date.
    pub filed_period: Option<PeriodId>,
    /// Days from the end of that quarter to the review date.
    pub filing_age: Option<i64>,
    /// Every criterion met, from most to least urgent. Empty for a clear borrower.
    pub reasons: Vec<WatchReason>,
}

fn row(spec: &CreditWatchlistSpec, borrower: &WatchlistBorrower) -> Result<WatchlistRow> {
    let review = &borrower.review;
    let issuer = &review.issuer;
    if review.as_of != spec.as_of {
        return Err(invalid(format!(
            "Review of '{issuer}' is dated {} instead of {}",
            review.as_of, spec.as_of
        )));
    }
    let mut reasons = Vec::new();
    let mut add = |status, period, detail: &str| {
        reasons.push(WatchReason {
            status,
            period,
            detail: detail.to_owned(),
        });
    };

    let mut tightest: Option<(f64, &str, PeriodId)> = None;
    match &borrower.covenants {
        None => add(WatchStatus::Unresolved, None, "covenant_tests"),
        Some(tests) => {
            if tests.provenance.observation_cutoff != ObservationCutoff::Through(spec.as_of) {
                return Err(invalid(format!(
                    "Covenant tests of '{issuer}' use a different publication cutoff than {}",
                    spec.as_of
                )));
            }
            if tests.periods.iter().all(|p| p.assessments.is_empty()) {
                add(WatchStatus::Unresolved, None, "covenant_tests");
            }
            for (period, test) in tests
                .periods
                .iter()
                .flat_map(|p| p.assessments.iter().map(|t| (p.period, t)))
            {
                let id = test.covenant_id.as_str();
                let headroom = test.report.as_ref().and_then(|r| r.headroom);
                match test.outcome {
                    CovenantOutcome::Breached => add(WatchStatus::Breach, Some(period), id),
                    CovenantOutcome::Indeterminate
                    | CovenantOutcome::Incomplete
                    | CovenantOutcome::RequiresExternalAssessment => {
                        add(WatchStatus::Unresolved, Some(period), id);
                    }
                    CovenantOutcome::Passed => match headroom {
                        None => add(WatchStatus::Unresolved, Some(period), id),
                        Some(h) if h < spec.minimum_headroom => {
                            add(WatchStatus::LowHeadroom, Some(period), id);
                        }
                        Some(_) => {}
                    },
                    CovenantOutcome::Inactive
                    | CovenantOutcome::Waived
                    | CovenantOutcome::Untriggered => continue,
                }
                if let Some(h) = headroom
                    && tightest.is_none_or(|(least, _, _)| h < least)
                {
                    tightest = Some((h, id, period));
                }
            }
        }
    }

    let filed = review.quarters.last();
    let filing_age = filed.map(|q| (spec.as_of - q.observation.period_end).whole_days());
    match (filed, filing_age) {
        (Some(quarter), Some(age)) => {
            if let Some(late) = review
                .quarters
                .iter()
                .find(|q| q.observation.available > spec.as_of)
            {
                return Err(invalid(format!(
                    "Filing of '{issuer}' for {} was published after {}",
                    late.period, spec.as_of
                )));
            }
            if age > spec.maximum_filing_age {
                add(WatchStatus::StaleFiling, Some(quarter.period), "filing_age");
            }
            for flag in quarter.flags.iter().filter(|f| spec.flags.contains(f)) {
                add(WatchStatus::Flagged, Some(quarter.period), flag);
            }
        }
        _ => add(WatchStatus::Unresolved, None, "filings"),
    }
    reasons.sort_by_key(|reason| reason.status);
    Ok(WatchlistRow {
        rank: 0,
        issuer: issuer.clone(),
        status: reasons.first().map_or(WatchStatus::Clear, |r| r.status),
        headroom: tightest.map(|(h, _, _)| h),
        covenant_id: tightest.map(|(_, id, _)| id.to_owned()),
        period: tightest.map(|(_, _, p)| p),
        filed_period: filed.map(|q| q.period),
        filing_age,
        reasons,
    })
}

/// Rank borrowers for follow-up at one review date.
///
/// The list puts breaches first, then missing evidence, headroom below the
/// caller's minimum, stale filings, escalated flags and finally clear
/// borrowers. Within a category the smallest headroom comes first, borrowers
/// without a numeric test come last, and the issuer ID breaks ties. The rank is
/// an order, not a score. Waived, inactive and untriggered tests do not count.
///
/// # Arguments
///
/// * `spec` - Review date, filing-age and headroom limits, flags to escalate,
///   and each borrower's review and covenant tests at that date.
///
/// # Returns
///
/// One row per borrower in rank order, with every reason behind its category.
///
/// # Errors
///
/// Returns a validation error for a negative filing age limit, a nonfinite or
/// negative headroom limit, repeated issuers, a review or covenant assessment
/// at another cutoff, or a filing published after the review date.
pub fn credit_watchlist(spec: &CreditWatchlistSpec) -> Result<Vec<WatchlistRow>> {
    if spec.maximum_filing_age < 0 {
        return Err(invalid("Maximum filing age must not be negative"));
    }
    if !spec.minimum_headroom.is_finite() || spec.minimum_headroom < 0.0 {
        return Err(invalid("Minimum headroom must be finite and nonnegative"));
    }
    let mut issuers = BTreeSet::new();
    for borrower in &spec.borrowers {
        if !issuers.insert(&borrower.review.issuer) {
            return Err(invalid(format!(
                "Borrower '{}' is listed twice",
                borrower.review.issuer
            )));
        }
    }
    let mut rows = spec
        .borrowers
        .iter()
        .map(|borrower| row(spec, borrower))
        .collect::<Result<Vec<_>>>()?;
    let headroom = |row: &WatchlistRow| row.headroom.unwrap_or(f64::INFINITY);
    rows.sort_by(|a, b| {
        a.status
            .cmp(&b.status)
            .then_with(|| headroom(a).total_cmp(&headroom(b)))
            .then_with(|| a.issuer.cmp(&b.issuer))
    });
    for (position, row) in rows.iter_mut().enumerate() {
        row.rank = position + 1;
    }
    Ok(rows)
}
