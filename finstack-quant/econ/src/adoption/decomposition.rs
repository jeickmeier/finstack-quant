//! Goodman-Bacon decomposition on a balanced binary panel.
//!
//! Pair shares partition the coefficient by timing comparison. Row weights
//! instead allocate treatment effects and can be negative even with positive
//! pair shares. The two decompositions have different indexing.

use super::estimation::*;

/// Static difference-in-differences decomposition input.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BaconSpec {
    /// Consecutive balanced panel keys. The level is validated but no intervals are fitted.
    pub panel: DidSpec,
    /// Finite outcomes in common units in input row order.
    pub outcomes: Vec<f64>,
    /// Exposure status by row, absorbing after onset.
    pub treated: Vec<bool>,
}

/// One two-by-two comparison in the static coefficient.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BaconPair {
    /// Calendar period in which the focal units first enter.
    pub treated: i32,
    /// Entry period of comparison units, absent for never-treated.
    pub control: Option<i32>,
    /// True for a late entrant compared with already exposed units.
    pub already_treated: bool,
    /// Nonnegative weight in the static coefficient, normalized across comparison pairs.
    pub share: f64,
    /// Difference in differences in outcome units.
    pub effect: f64,
}

/// Contribution weight on the treatment effect of one exposed row.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BaconWeight {
    /// Zero-based exposed observation index before sorting by unit and period.
    pub row: usize,
    /// Signed residualized exposure divided by the total over exposed rows.
    pub weight: f64,
}

/// Decomposition and signed treatment-effect weights.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BaconFit {
    /// Static two-way fixed-effects coefficient in outcome units.
    pub effect: f64,
    /// Comparisons ordered by earlier then later adoption date.
    pub pairs: Vec<BaconPair>,
    /// Signed weights in entity and calendar order.
    pub weights: Vec<BaconWeight>,
    /// Sum of all strictly negative weights, zero if none.
    pub negative_weight: f64,
}

/// Decompose the static two-way fixed-effects coefficient for absorbing exposure.
///
/// # Arguments
///
/// * `spec` - Supply [`crate::BaconSpec`] with aligned finite outcomes and absorbing
///   exposure flags, one pair per unit and period on a balanced consecutive calendar.
///   All units start unexposed. Include at least two distinct onset timings, counting
///   never-treated units as one timing. The panel coverage is validated but does not
///   affect the decomposition.
///
/// # Returns
///
/// The static coefficient, normalized shares for two-by-two comparisons,
/// and signed weights for exposed observations. Check the negative-weight
/// sum before interpreting the coefficient as an average effect. For
/// event-time estimates see [`crate::adoption()`].
///
/// # Errors
///
/// Rejects invalid panels, reversing exposure and unidentified coefficients.
///
/// # References
///
/// Goodman-Bacon (2018), [Difference-in-Differences with Variation in
/// Treatment Timing](https://www.nber.org/papers/w25018) describes the
/// two-by-two comparison decomposition. The signed row weights here give
/// a separate view of the same static coefficient.
pub fn bacon(spec: &BaconSpec) -> Result<BaconFit> {
    let p = Panel::new(
        &spec.panel,
        &spec.outcomes,
        &spec.treated,
        ExposureRule::Absorbing,
    )?;
    let periods = p.dates.len();
    let mut groups = BTreeMap::new();
    for (u, &g) in p.first.iter().enumerate() {
        groups
            .entry(g.unwrap_or(periods))
            .or_insert_with(Vec::new)
            .push(u);
    }
    if groups.len() < 2 {
        return Err(invalid("Bacon decomposition needs two exposure timings"));
    }
    check_workspace(groups.len().saturating_pow(2).saturating_mul(16))?;
    check_work(
        groups.len().saturating_pow(2).saturating_mul(periods),
        "Bacon contrasts",
    )?;
    let mut means = BTreeMap::new();
    for (&g, units) in &groups {
        let row = (0..periods)
            .map(|t| neumaier_sum(units.iter().map(|&u| p.outcome(u, t) / units.len() as f64)))
            .collect::<Result<Vec<_>>>()?;
        means.insert(g, row);
    }
    // The two-by-two exposure cross-difference is nonzero for pre × middle
    // and middle × post date pairs. Each such pair has the same raw mass.
    let mut pairs = vec![];
    for (&g, early) in &groups {
        for (&l, late) in groups.range(g + 1..) {
            let gap = |a: usize, b: usize| {
                neumaier_sum((a..b).map(|t| (means[&g][t] - means[&l][t]) / (b - a) as f64))
            };
            let middle = gap(g, l)?;
            let scale = early.len() as f64 * late.len() as f64 * (l - g) as f64;
            pairs.push(BaconPair {
                treated: p.dates[g],
                control: p.dates.get(l).copied(),
                already_treated: false,
                share: scale * g as f64,
                effect: finite(middle - gap(0, g)?)?,
            });
            if l < periods {
                pairs.push(BaconPair {
                    treated: p.dates[l],
                    control: Some(p.dates[g]),
                    already_treated: true,
                    share: scale * (periods - l) as f64,
                    effect: finite(middle - gap(l, periods)?)?,
                });
            }
        }
    }
    let mass = neumaier_sum(pairs.iter().map(|a| a.share))?;
    for pair in &mut pairs {
        pair.share /= mass;
    }
    let effect = neumaier_sum(pairs.iter().map(|x| x.effect * x.share))?;
    let mut counts = vec![0; periods];
    let mut total = 0;
    for &row in &p.rows {
        if p.d[row] {
            total += 1;
        }
    }
    let mut weights = vec![];
    for (u, &first) in p.first.iter().enumerate() {
        if let Some(g) = first {
            for c in &mut counts[g..] {
                *c += 1;
            }
            for t in g..periods {
                weights.push(BaconWeight {
                    row: p.row(u, t),
                    weight: 0.,
                });
            }
        }
    }
    // Compute integer residual numerators to preserve exact zero signs.
    let mut cursor = 0;
    for &g in p.first.iter().flatten() {
        for &count in &counts[g..] {
            weights[cursor].weight =
                (g * p.units()) as f64 + total as f64 - count as f64 * periods as f64;
            cursor += 1;
        }
    }
    let sum = neumaier_sum(weights.iter().map(|x| x.weight))?;
    for w in &mut weights {
        w.weight /= sum;
    }
    let negative_weight = neumaier_sum(weights.iter().map(|w| w.weight.min(0.)))?;
    Ok(BaconFit {
        effect,
        pairs,
        weights,
        negative_weight,
    })
}
