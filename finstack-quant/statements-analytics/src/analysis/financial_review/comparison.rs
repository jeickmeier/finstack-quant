//! Date-aligned comparisons and descriptive peer evidence.
use super::{
    FinancialObservation, FinancialPlan, ReviewPeer, ReviewPeerExclusion, ReviewPeerReport,
    ReviewPeerScreen, ReviewPlanKind, ReviewVariance, SaleLine,
    review::{difference, invalid, ratio},
    sales::{sales_bridge, validate_sales},
};
use crate::analysis::peer_stats;
use finstack_quant_core::{
    Result,
    currency::Currency,
    dates::{Date, PeriodId},
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Baseline<'a> {
    period: PeriodId,
    available: Date,
    source: &'a str,
    revenue: Option<f64>,
    ebitda: Option<f64>,
    cash: Option<f64>,
    sales: &'a [SaleLine],
}

impl<'a> From<&'a FinancialObservation> for Baseline<'a> {
    fn from(row: &'a FinancialObservation) -> Self {
        Self {
            period: row.period,
            available: row.available,
            source: &row.source,
            revenue: row.revenue,
            ebitda: row.ebitda,
            cash: row.free_cash_flow,
            sales: &row.sales,
        }
    }
}

pub(super) fn plan(
    entries: &[FinancialPlan],
    period: PeriodId,
    released: Date,
    kind: ReviewPlanKind,
) -> Result<Option<Baseline<'_>>> {
    let mut available = BTreeMap::new();
    for item in entries
        .iter()
        .filter(|item| item.period == period && item.available < released && item.kind == kind)
    {
        if available.insert(item.available, item).is_some() {
            return Err(invalid("ambiguous plan dates for the same period and kind"));
        }
    }
    let selected = match kind {
        ReviewPlanKind::Budget => available.first_key_value(),
        ReviewPlanKind::Forecast => available.last_key_value(),
    };
    let Some((_, plan)) = selected else {
        return Ok(None);
    };
    if plan.source.trim().is_empty()
        || !plan.revenue.is_finite()
        || plan.ebitda.is_some_and(|v| !v.is_finite())
        || plan.free_cash_flow.is_some_and(|v| !v.is_finite())
    {
        return Err(invalid(
            "financial plans require a source and finite amounts",
        ));
    }
    validate_sales(&plan.sales)?;
    Ok(Some(Baseline {
        period: plan.period,
        available: plan.available,
        source: &plan.source,
        revenue: Some(plan.revenue),
        ebitda: plan.ebitda,
        cash: plan.free_cash_flow,
        sales: &plan.sales,
    }))
}

pub(super) fn compare(
    actual: &FinancialObservation,
    base: Option<Baseline<'_>>,
    currency: Currency,
) -> Result<Option<ReviewVariance>> {
    let Some(base) = base else { return Ok(None) };
    let growth = |a: Option<f64>, b: Option<f64>, delta| {
        ratio(delta, b.filter(|_| a.is_some_and(|x| x >= 0.0)))
    };
    let revenue_change = difference(actual.revenue, base.revenue, currency)?;
    let ebitda_change = difference(actual.ebitda, base.ebitda, currency)?;
    let bridge = match (base.revenue, actual.revenue) {
        (Some(before), Some(after)) if !base.sales.is_empty() && !actual.sales.is_empty() => Some(
            sales_bridge(base.sales, &actual.sales, before, after, currency)?,
        ),
        _ => None,
    };
    Ok(Some(ReviewVariance {
        period: base.period,
        available: base.available,
        source: base.source.into(),
        revenue_change,
        revenue_growth: growth(actual.revenue, base.revenue, revenue_change)?,
        ebitda_change,
        ebitda_growth: growth(actual.ebitda, base.ebitda, ebitda_change)?,
        free_cash_flow_change: difference(actual.free_cash_flow, base.cash, currency)?,
        sales_bridge: bridge,
    }))
}

pub(super) fn peers(
    screen: &ReviewPeerScreen,
    issuer: &str,
    actual: &FinancialObservation,
    as_of: Date,
) -> Result<ReviewPeerReport> {
    if screen.sector.trim().is_empty()
        || !screen.minimum_revenue.is_finite()
        || !screen.maximum_revenue.is_finite()
        || screen.minimum_revenue < 0.0
        || screen.maximum_revenue < screen.minimum_revenue
    {
        return Err(invalid(
            "peer screen requires a sector and ordered nonnegative revenue bounds",
        ));
    }
    let mut observations = BTreeMap::<&str, &ReviewPeer>::new();
    let mut known = BTreeSet::new();
    for peer in screen
        .peers
        .iter()
        .filter(|p| p.period == actual.period && p.available <= as_of)
    {
        if peer.issuer.trim().is_empty()
            || peer.source.trim().is_empty()
            || peer.sector.trim().is_empty()
            || peer.available < actual.period_end
            || !known.insert((&peer.issuer, peer.available))
            || peer.revenue.is_some_and(|v| !v.is_finite())
            || peer.ebitda.is_some_and(|v| !v.is_finite())
        {
            return Err(invalid("invalid, ambiguous or undated peer observation"));
        }
        let selected = observations.entry(&peer.issuer).or_insert(peer);
        if selected.available < peer.available {
            *selected = peer;
        }
    }
    let mut excluded = Vec::new();
    let mut included = Vec::new();
    let mut margins = Vec::new();
    for (key, peer) in observations {
        let reason = if key == issuer {
            "subject_issuer"
        } else if peer.sector != screen.sector {
            "sector"
        } else if peer
            .revenue
            .is_some_and(|x| x < screen.minimum_revenue || x > screen.maximum_revenue)
        {
            "size"
        } else if let Some(margin) = ratio(peer.ebitda, peer.revenue)? {
            margins.push(margin);
            included.push(peer.clone());
            continue;
        } else {
            "unavailable_margin"
        };
        excluded.push(ReviewPeerExclusion {
            issuer: key.into(),
            reason: reason.into(),
        });
    }
    let stats = peer_stats(&margins);
    if !margins.is_empty() && stats.is_none() {
        return Err(invalid("peer statistics are not representable"));
    }
    Ok(ReviewPeerReport {
        margins: stats,
        included,
        excluded,
    })
}
