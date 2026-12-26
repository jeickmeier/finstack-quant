//! Recorded observations held at their opening levels over a roll.

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;

/// Record the observations a roll crosses at the level the opening market implies.
///
/// A contract that averages, resets or compares levels stores its history as
/// `(date, level)` pairs. A roll from `as_of` holds the opening market, so each
/// crossed observation takes its opening level. That includes a date after
/// `as_of` whose observed level the instrument already records: the opening
/// valuation does not know it. A record dated on or before `as_of` is history
/// and keeps its level.
///
/// # Arguments
///
/// * `records` - Observed `(date, level)` pairs, sorted by date on return when changed.
/// * `crossed` - Contractual observation dates the roll passes.
/// * `as_of` - Valuation date the roll starts from.
/// * `level` - Opening level for one crossed date, in the units of `records`.
///
/// # Returns
///
/// Whether any record was added or replaced.
///
/// # Errors
///
/// Propagates a failure of `level`.
pub fn hold_observations(
    records: &mut Vec<(Date, f64)>,
    crossed: impl IntoIterator<Item = Date>,
    as_of: Date,
    mut level: impl FnMut(Date) -> Result<f64>,
) -> Result<bool> {
    let mut changed = false;
    for date in crossed {
        let recorded = records.iter_mut().find(|(fixed, _)| *fixed == date);
        match recorded {
            Some(_) if date <= as_of => {}
            Some((_, value)) => {
                *value = level(date)?;
                changed = true;
            }
            None => {
                records.push((date, level(date)?));
                changed = true;
            }
        }
    }
    if changed {
        records.sort_by_key(|(date, _)| *date);
    }
    Ok(changed)
}
