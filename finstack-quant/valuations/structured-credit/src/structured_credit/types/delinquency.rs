//! Delinquency, servicer advancing and loan-modification model for asset and
//! rep-line pools (auto/consumer ABS, non-agency RMBS).
//!
//! Without a model, a defaulting balance leaves the pool the period the
//! default rate says it does. With a [`DelinquencyModel`] the default model
//! instead feeds the first delinquency bucket, balances roll bucket to
//! bucket (30 → 60 → 90 days) or cure, and only the roll out of the last
//! bucket is a charge-off. Delinquent balances stay in the pool's par (they
//! count for OC tests and step-down metrics) but pay no interest or
//! scheduled principal until they cure; a servicer may advance the missed
//! amounts and is reimbursed from recovery proceeds ahead of the waterfall.
//!
//! A rate-based default model (CDR, SDA, vector) is read as the entry rate,
//! so most of it cures. A cumulative-loss or timing curve instead states the
//! charge-offs: the entries are grossed up by the probability that an entry
//! charges off ([`DelinquencyModel`] stays delay it, cures and modifications
//! end it), so the curve still fixes lifetime losses and the buckets only
//! move their timing.

use serde::{Deserialize, Serialize};

/// Roll-rate delinquency model with optional servicer advancing and loan
/// modification.
///
/// `roll_rates[b]` and `cure_rates[b]` are monthly transition probabilities
/// for the balance in bucket `b` (bucket 0 = 30 days past due). The balance
/// that neither rolls nor cures stays in its bucket. The roll out of the last
/// bucket is the charge-off, so a 30/60/90 model with charge-off at 120 days
/// has three entries.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_valuations_structured_credit::structured_credit::{
///     AdvancingPolicy, DelinquencyModel,
/// };
///
/// let model = DelinquencyModel {
///     advancing: AdvancingPolicy::PrincipalAndInterest {
///         recoverability_cap_pct: 100.0,
///         reimburse_from_collections: false,
///     },
///     ..DelinquencyModel::new(vec![0.6, 0.7, 0.9], vec![0.3, 0.2, 0.05])
/// };
/// assert_eq!(model.buckets(), 3);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DelinquencyModel {
    /// Monthly probability, per bucket, that the bucket's balance rolls to
    /// the next bucket; the last entry rolls to charge-off. Decimals in
    /// `[0, 1]`; the length is the number of buckets.
    pub roll_rates: Vec<f64>,
    /// Monthly probability, per bucket, that the bucket's balance returns to
    /// current. Decimals in `[0, 1]`, same length as `roll_rates`, with
    /// `roll + cure ≤ 1` for every bucket.
    pub cure_rates: Vec<f64>,
    /// Explicit monthly probability that a current loan enters the first
    /// delinquency bucket, separate from the deal's default model (Record 04
    /// item 1). When `None`, the conditional monthly default rate drives
    /// bucket entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_rate: Option<f64>,
    /// Servicer advancing of the interest and scheduled principal that
    /// delinquent balances miss. Defaults to no advancing.
    #[serde(default)]
    pub advancing: AdvancingPolicy,
    /// Loan modification program applied to delinquent balances every
    /// month; `None` for no modifications.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modification: Option<ModificationSpec>,
}

/// Servicer advancing policy for missed principal and interest.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "policy", rename_all = "snake_case", deny_unknown_fields)]
pub enum AdvancingPolicy {
    /// The servicer advances nothing; delinquent balances simply stop paying.
    #[default]
    None,
    /// The servicer advances the interest and scheduled principal that
    /// delinquent balances miss, as long as the advances outstanding on the
    /// loan stay within `recoverability_cap_pct` percent of its delinquent
    /// balance. Advances are reimbursed from the loan's own collections
    /// first: the arrears a curing balance repays, then the liquidation
    /// proceeds of a charge-off. What a charge-off's proceeds do not cover
    /// is non-recoverable.
    PrincipalAndInterest {
        /// Cap on advances outstanding as a percent of the delinquent
        /// balance (`100.0` = advance up to the full delinquent balance).
        recoverability_cap_pct: f64,
        /// `true` reimburses non-recoverable advances from all pool
        /// collections at the top of the waterfall (the trust bears the
        /// shortfall); `false` (default) leaves them with the servicer.
        #[serde(default)]
        reimburse_from_collections: bool,
    },
}

/// Loan modification program: every month a share of each delinquency
/// bucket is modified back to current with a lower coupon and, for
/// level-pay collateral, a recast payment over an extended term.
///
/// On a rep line the modified share blends into the line's coupon and level
/// payment; the line's maturity is unchanged, so principal the extended term
/// pushes past it is paid as a balloon on that date.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModificationSpec {
    /// Coupon reduction granted to modified balances, in basis points.
    pub rate_reduction_bp: f64,
    /// Term extension granted to modified level-pay balances, in months.
    pub term_extension_months: u32,
    /// Share of each bucket's balance modified per month, as a decimal in
    /// `[0, 1]`.
    pub share_of_delinquent: f64,
}

impl DelinquencyModel {
    /// Build a model from its monthly roll and cure rates with no advancing
    /// and no modification.
    ///
    /// # Arguments
    ///
    /// * `roll_rates` - Monthly roll probability per bucket as decimals; the
    ///   last entry rolls to charge-off.
    /// * `cure_rates` - Monthly cure probability per bucket as decimals,
    ///   same length as `roll_rates`.
    ///
    /// # Returns
    ///
    /// The model; call [`validate`](Self::validate) or price the deal to
    /// check the rates.
    pub fn new(roll_rates: Vec<f64>, cure_rates: Vec<f64>) -> Self {
        Self {
            roll_rates,
            cure_rates,
            entry_rate: None,
            advancing: AdvancingPolicy::None,
            modification: None,
        }
    }

    /// Number of delinquency buckets before charge-off.
    #[must_use]
    pub fn buckets(&self) -> usize {
        self.roll_rates.len()
    }

    /// Probability that a balance entering the first bucket is eventually
    /// charged off rather than cured or modified.
    ///
    /// Each month a bucket's balance is first modified with probability `m`
    /// (the modification share), and the rest rolls with probability `r`,
    /// cures with `c` or stays with `1 − r − c`. A stay only delays the
    /// outcome, so the chance of leaving bucket `b` by rolling is
    /// `(1 − m)·r / (1 − (1 − m)·(1 − r − c))`, and the charge-off probability
    /// is the product over the buckets. Without stays or modification this is
    /// the product of the roll rates.
    pub(crate) fn charge_off_probability(&self) -> f64 {
        let keep = 1.0 - self.modification.map_or(0.0, |m| m.share_of_delinquent);
        self.roll_rates
            .iter()
            .zip(&self.cure_rates)
            .map(|(roll, cure)| {
                let leave = 1.0 - keep * (1.0 - roll - cure).max(0.0);
                if leave > 0.0 {
                    keep * roll / leave
                } else {
                    0.0
                }
            })
            .product()
    }

    /// Validate the transition probabilities, the advancing cap and the
    /// modification terms.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when the model has no buckets, the roll
    /// and cure vectors differ in length, any rate is outside `[0, 1]`, a
    /// bucket's `roll + cure` exceeds 1, the advancing cap is negative or
    /// non-finite, or the modification share, reduction or extension is
    /// invalid.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        let invalid = |msg: String| finstack_quant_core::Error::Validation(msg);
        if self.roll_rates.is_empty() {
            return Err(invalid(
                "delinquency model needs at least one bucket (roll_rates is empty)".to_string(),
            ));
        }
        if self.roll_rates.len() != self.cure_rates.len() {
            return Err(invalid(format!(
                "delinquency roll_rates ({}) and cure_rates ({}) must have the same length",
                self.roll_rates.len(),
                self.cure_rates.len()
            )));
        }
        for (bucket, (roll, cure)) in self.roll_rates.iter().zip(&self.cure_rates).enumerate() {
            let unit = |value: f64| value.is_finite() && (0.0..=1.0).contains(&value);
            if !unit(*roll) || !unit(*cure) {
                return Err(invalid(format!(
                    "delinquency bucket {bucket}: roll ({roll}) and cure ({cure}) must be decimals in [0, 1]"
                )));
            }
            if roll + cure > 1.0 + 1e-12 {
                return Err(invalid(format!(
                    "delinquency bucket {bucket}: roll + cure ({}) exceeds 1",
                    roll + cure
                )));
            }
        }
        if let Some(entry_rate) = self.entry_rate
            && (!entry_rate.is_finite() || !(0.0..=1.0).contains(&entry_rate))
        {
            return Err(invalid(format!(
                "delinquency entry_rate ({entry_rate}) must be a decimal in [0, 1]"
            )));
        }
        if let AdvancingPolicy::PrincipalAndInterest {
            recoverability_cap_pct,
            ..
        } = self.advancing
            && (!recoverability_cap_pct.is_finite() || recoverability_cap_pct < 0.0)
        {
            return Err(invalid(format!(
                "advancing recoverability_cap_pct ({recoverability_cap_pct}) must be a finite non-negative percent"
            )));
        }
        if let Some(modification) = self.modification {
            if !modification.rate_reduction_bp.is_finite() || modification.rate_reduction_bp < 0.0 {
                return Err(invalid(format!(
                    "modification rate_reduction_bp ({}) must be finite and non-negative",
                    modification.rate_reduction_bp
                )));
            }
            if !modification.share_of_delinquent.is_finite()
                || !(0.0..=1.0).contains(&modification.share_of_delinquent)
            {
                return Err(invalid(format!(
                    "modification share_of_delinquent ({}) must be a decimal in [0, 1]",
                    modification.share_of_delinquent
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{DelinquencyModel, ModificationSpec};

    /// Notebook roll rates [0.6, 0.7, 1.0] with cures [0.3, 0.15, 0]: a stay
    /// only delays the outcome, so bucket 0 rolls with 0.6 / 0.9 = 2/3,
    /// bucket 1 with 0.7 / 0.85 = 14/17 and bucket 2 always: 28/51, not the
    /// 0.42 product of the roll rates.
    #[test]
    fn charge_off_probability_counts_stays_as_delays() {
        let model = DelinquencyModel::new(vec![0.6, 0.7, 1.0], vec![0.3, 0.15, 0.0]);
        assert!((model.charge_off_probability() - 28.0 / 51.0).abs() < 1e-15);
    }

    /// A 20% monthly modification share ahead of roll 0.5 / cure 0.25:
    /// rolling 0.8 · 0.5 = 0.4 of the balance a month against leaving at
    /// 1 − 0.8 · 0.25 = 0.8 gives 1/2 a bucket, 1/4 over two buckets.
    #[test]
    fn charge_off_probability_counts_modification_as_an_exit() {
        let model = DelinquencyModel {
            modification: Some(ModificationSpec {
                rate_reduction_bp: 100.0,
                term_extension_months: 0,
                share_of_delinquent: 0.2,
            }),
            ..DelinquencyModel::new(vec![0.5, 0.5], vec![0.25, 0.25])
        };
        assert!((model.charge_off_probability() - 0.25).abs() < 1e-15);
    }
}
