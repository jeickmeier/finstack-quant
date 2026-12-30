//! Joint factor estimates for the pending macroeconomic quarters in borrower replay.
//!
//! A current fit must succeed to issue estimates. Each historical cutoff instead
//! records why it could not reproduce the current information set.

use super::{
    Archive, BridgeEstimate, NowcastFit, NowcastStatus, Slot, bridge::update,
    releases::latest_available,
};
use crate::{
    DynamicFactorSpec, FactorAggregation, FactorRelease, FactorSeries, check_names,
    factors::{quarter_block, quarter_updates},
};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Factor estimation settings for the quarterly replay's own release archive.
///
/// Within each vintage and training window, each series needs at least
/// `factors + 2` visible cells, counting only the latest release per cell.
/// Every quarterly driver also needs `min_history` observations strictly
/// before the final quarter. See [`crate::nowcast()`] for failure handling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NowcastFactors {
    /// Monthly indicator names plus each quarterly driver and its measurement rule.
    pub series: Vec<FactorSeries>,
    /// Positive number of factors below the monthly indicator count.
    pub factors: usize,
    /// Positive EM iteration budget for each vintage, including historical refits.
    pub max_iterations: usize,
    /// Relative likelihood tolerance strictly between zero and one.
    pub tolerance: f64,
}

fn month(period: i32, offset: i32) -> Result<i32> {
    i32::try_from(3 * i64::from(period) + i64::from(offset))
        .map_err(|_| Error::Validation("Quarter outside the monthly ordinal grid".into()))
}

impl NowcastFactors {
    pub(crate) fn validate(&self, targets: &[String]) -> Result<()> {
        let names: Vec<_> = self.series.iter().map(|s| s.name.clone()).collect();
        check_names(&names, false)?;
        let quarterly: Vec<_> = self
            .series
            .iter()
            .filter(|s| s.aggregation != FactorAggregation::Monthly)
            .collect();
        if quarterly.len() != targets.len()
            || quarterly.iter().any(|s| !targets.contains(&s.name))
            || self.factors == 0
            || self.factors >= names.len() - quarterly.len()
            || self.max_iterations == 0
            || !(0.0 < self.tolerance && self.tolerance < 1.0)
        {
            return Err(Error::Validation("Require every quarterly driver, more monthly indicators than factors and valid EM controls".into()));
        }
        Ok(())
    }

    fn vintage(&self, archive: &Archive<'_>, slot: Slot) -> Result<Option<DynamicFactorSpec>> {
        let start = archive.start(slot.last);
        let mut releases = Vec::new();
        for s in &self.series {
            let previous_len = releases.len();
            let mut history = 0usize;
            if s.aggregation == FactorAggregation::Monthly {
                for (&(_, p, m), versions) in archive
                    .monthly
                    .range((s.name.as_str(), start, 1)..=(s.name.as_str(), slot.last, 3))
                {
                    if let Some(row) = latest_available(versions, slot.cutoff, |r| r.available) {
                        releases.push(FactorRelease {
                            id: row.id.clone(),
                            name: s.name.clone(),
                            available: row.available,
                            value: row.value,
                            month: month(p, i32::from(m) - 1)?,
                        });
                    }
                }
            } else {
                for (&(_, p), versions) in archive
                    .quarterly
                    .range((s.name.as_str(), start)..=(s.name.as_str(), slot.last))
                {
                    if let Some(row) = latest_available(versions, slot.cutoff, |r| r.available) {
                        releases.push(FactorRelease {
                            id: row.id.clone(),
                            name: s.name.clone(),
                            available: row.available,
                            value: row.value,
                            month: month(p, 2)?,
                        });
                        history += usize::from(p < slot.last);
                    }
                }
                if history < archive.spec.min_history {
                    return Ok(None);
                }
            }
            if releases.len() - previous_len < self.factors + 2 {
                return Ok(None);
            }
        }
        let first_month = releases
            .iter()
            .map(|r| r.month)
            .min()
            .ok_or_else(|| Error::Validation("No released factor inputs".into()))?;
        Ok(Some(DynamicFactorSpec {
            series: self.series.clone(),
            releases,
            first_month,
            last_month: month(slot.last, 2)?,
            cutoff: slot.cutoff,
            factors: self.factors,
            max_iterations: self.max_iterations,
            tolerance: self.tolerance,
        }))
    }

    pub(super) fn refit(
        &self,
        archive: &Archive<'_>,
        current: Slot,
        past: Slot,
        quarters: usize,
        names: &[String],
    ) -> std::result::Result<Vec<f64>, (NowcastStatus, String)> {
        use NowcastStatus::{Convergence, InsufficientHistory, Lag, Mask, Numerical};
        // Require the same monthly mask and last released quarterly lag
        // over the pending block and its preceding quarter.
        for lag in 0..=quarters as u32 {
            let (Some(a), Some(b)) = (
                current.last.checked_sub_unsigned(lag),
                past.last.checked_sub_unsigned(lag),
            ) else {
                return Err((Lag, "Missing earlier quarter".into()));
            };
            for s in &self.series {
                if s.aggregation == FactorAggregation::Monthly {
                    if archive.months(&s.name, a, current).map(|x| x.is_some())
                        != archive.months(&s.name, b, past).map(|x| x.is_some())
                    {
                        return Err((
                            Mask,
                            format!("{} month availability differs in {b}", s.name),
                        ));
                    }
                } else if archive.outcome(&s.name, a, current.cutoff).is_some()
                    != archive.outcome(&s.name, b, past.cutoff).is_some()
                {
                    return Err((
                        Lag,
                        format!("{} quarterly availability differs in {b}", s.name),
                    ));
                }
            }
        }
        let model = self
            .vintage(archive, past)
            .map_err(|e| (Numerical, e.to_string()))?
            .ok_or_else(|| {
                (
                    InsufficientHistory,
                    "Insufficient released factor history".into(),
                )
            })?;
        let fit = quarter_block(&model, quarters, names)
            .map_err(|e| (Numerical, e.to_string()))?
            .ok_or_else(|| {
                (
                    Convergence,
                    format!("EM did not converge in {} iterations", self.max_iterations),
                )
            })?;
        Ok(fit.values)
    }

    fn explain(
        &self,
        archive: &Archive<'_>,
        current: &DynamicFactorSpec,
        previous: Slot,
        quarters: usize,
        names: &[String],
    ) -> Result<Vec<[f64; 3]>> {
        let mut prior = self.vintage(archive, previous)?.ok_or_else(|| {
            Error::Validation("Insufficient released history at previous factor cutoff".into())
        })?;
        // Include any leading empty cells introduced by backdated releases.
        prior.first_month = current.first_month;
        quarter_updates(current, &prior, quarters, names)
    }
}

pub(super) fn replay(
    settings: &NowcastFactors,
    archive: &Archive<'_>,
    slot: Slot,
    quarters: usize,
    names: &[String],
    previous_cutoff: Option<i32>,
) -> Result<NowcastFit> {
    settings.validate(names)?;
    let model = settings.vintage(archive, slot)?.ok_or_else(|| {
        Error::Validation("Insufficient released history for current factor vintage".into())
    })?;
    let block = quarter_block(&model, quarters, names)?.ok_or_else(|| {
        Error::Computation("Current dynamic factor EM exceeded its iteration budget".into())
    })?;
    let factor = block.report()?;
    let values = block.values;
    let updates = previous_cutoff
        .map(|cutoff| settings.explain(archive, &model, slot.at(cutoff), quarters, names));
    let first = slot
        .last
        .checked_sub_unsigned((quarters - 1) as u32)
        .ok_or_else(|| Error::Validation("Invalid pending quarters".into()))?;
    let mut rows = Vec::with_capacity(values.len());
    for period in first..=slot.last {
        for name in names {
            let value = values[rows.len()];
            let (change, reason) = match &updates {
                Some(Ok(steps)) => {
                    let [a, b, c] = steps[rows.len()];
                    let u = update(a, b, c, value);
                    let reason = u
                        .is_none()
                        .then(|| "Factor update exceeds finite range".into());
                    (u, reason)
                }
                Some(Err(e)) => (None, Some(format!("Factor attribution unavailable: {e}"))),
                None => (None, None),
            };
            rows.push(BridgeEstimate {
                period,
                target: name.clone(),
                value: Some(value),
                observed_id: archive
                    .outcome(name, period, slot.cutoff)
                    .map(|r| r.id.clone()),
                equations: Vec::new(),
                update: change,
                update_reason: reason,
                reason: None,
            });
        }
    }
    Ok(NowcastFit::new(rows, Some(factor)))
}
