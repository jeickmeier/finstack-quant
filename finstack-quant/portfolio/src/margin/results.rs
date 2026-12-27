//! Margin calculation result types.

use std::collections::BTreeMap;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::{FxHashMap, FxHashSet};
use finstack_quant_margin::types::{
    ImCollateralResult, ImMethodology, NettingSetId, SimmSensitivities,
};
use rust_decimal::Decimal;

use crate::types::PositionId;

/// Margin results for a single netting set.
#[derive(Debug, Clone, schemars::JsonSchema)]
#[schemars(with = "super::wire::NettingSetMarginWire")]
pub struct NettingSetMargin {
    /// Netting set identifier
    pub netting_set_id: NettingSetId,
    /// Contractual CSA ID used for one-time IM terms, absent without an OTC CSA.
    pub csa_id: Option<String>,
    /// Calculation date
    pub as_of: Date,
    /// Gross model initial margin before CSA collateral terms.
    pub initial_margin: Money,
    /// Signed desk VM outflow: positive posts, negative collections.
    pub variation_margin: Money,
    /// Total margin (IM + positive VM)
    pub total_margin: Money,
    /// Number of positions in the netting set
    pub position_count: usize,
    /// IM methodology used
    pub im_methodology: ImMethodology,
    /// Whether IM uses an approximate model, including historical SIMM or the CCP proxy.
    pub is_approximate: bool,
    /// Aggregated sensitivities (for SIMM breakdown)
    pub sensitivities: Option<SimmSensitivities>,
    /// Breakdown by risk class (for SIMM)
    pub im_breakdown: BTreeMap<String, Money>,
    /// Positions of this netting set whose sensitivities, VM valuation or IM
    /// model failed, in portfolio order. When non-empty the set's IM and VM
    /// cover the remaining positions only, which can raise or lower IM (a
    /// failed hedge removes its offset), so the row is partial.
    pub degraded_position_ids: Vec<PositionId>,
}

impl NettingSetMargin {
    /// Create a new netting set margin result.
    ///
    /// # Arguments
    ///
    /// * `netting_set_id` - Contractual bilateral or cleared netting-set identifier.
    /// * `as_of` - Margin calculation date.
    /// * `initial_margin` - Gross model initial margin in the netting-set currency.
    /// * `variation_margin` - Signed VM outflow in the same currency; positive posts, negative collections.
    /// * `position_count` - Number of successfully aggregated positions.
    /// * `im_methodology` - Model used to calculate gross initial margin.
    ///
    /// # Errors
    ///
    /// Returns a validation error for different currencies or an unrepresentable total.
    ///
    /// # Returns
    ///
    /// Netting-set margin result with total margin computed as
    /// `initial_margin + max(variation_margin, 0)`.
    pub fn new(
        netting_set_id: NettingSetId,
        as_of: Date,
        initial_margin: Money,
        variation_margin: Money,
        position_count: usize,
        im_methodology: ImMethodology,
    ) -> finstack_quant_core::Result<Self> {
        let currency = initial_margin.currency();
        if variation_margin.currency() != currency {
            return Err(finstack_quant_core::Error::Validation(
                "initial and variation margin currencies must match".to_string(),
            ));
        }
        let positive_vm = if variation_margin.amount_decimal() > Decimal::ZERO {
            variation_margin
        } else {
            Money::zero(currency)
        };
        let total = initial_margin.checked_add(positive_vm)?;
        Ok(Self {
            netting_set_id,
            csa_id: None,
            as_of,
            initial_margin,
            variation_margin,
            total_margin: total,
            position_count,
            im_methodology,
            is_approximate: false,
            sensitivities: None,
            im_breakdown: BTreeMap::new(),
            degraded_position_ids: Vec::new(),
        })
    }

    /// Add SIMM breakdown information.
    ///
    /// # Arguments
    ///
    /// * `sensitivities` - Aggregated SIMM sensitivities for the netting set in the calculation currency.
    /// * `breakdown` - Per-risk-class initial margin breakdown keyed by risk-class label.
    ///
    /// # Returns
    ///
    /// The updated result for fluent chaining.
    pub fn with_simm_breakdown(
        mut self,
        sensitivities: SimmSensitivities,
        breakdown: BTreeMap<String, Money>,
    ) -> Self {
        self.sensitivities = Some(sensitivities);
        self.im_breakdown = breakdown;
        self
    }

    /// Check if this is a cleared netting set.
    ///
    /// # Returns
    ///
    /// `true` when the netting set identifier represents a cleared venue.
    #[must_use]
    pub fn is_cleared(&self) -> bool {
        self.netting_set_id.is_cleared()
    }

    /// Whether any position of this netting set failed, so its figures cover
    /// only the remaining positions.
    ///
    /// # Returns
    ///
    /// `true` when [`Self::degraded_position_ids`] is non-empty.
    #[must_use]
    pub fn is_partial(&self) -> bool {
        !self.degraded_position_ids.is_empty()
    }
}

/// Portfolio-wide margin calculation results.
#[derive(Debug, Clone, schemars::JsonSchema)]
#[schemars(with = "super::wire::PortfolioMarginResultWire")]
pub struct PortfolioMarginResult {
    /// Calculation date
    pub as_of: Date,
    /// Base currency for aggregated figures
    pub base_currency: Currency,
    /// Gross model initial margin across all netting sets before CSA terms
    pub total_initial_margin: Money,
    /// Signed desk VM outflow across all netting sets; collections are negative.
    pub total_variation_margin: Money,
    /// Gross IM plus positive VM by netting set; this is not a collateral transfer
    pub total_margin: Money,
    /// One-way IM accounts keyed by contractual CSA ID, in each CSA's currency.
    pub by_csa: BTreeMap<String, ImCollateralResult>,
    /// Sum of target IM account balances, converted to the reporting currency.
    pub total_required_im_collateral: Money,
    /// Signed IM transfers across CSAs in reporting currency; positive posts.
    pub total_im_transfer: Money,
    /// Required IM held in segregated custody, in reporting currency.
    pub total_segregated_im: Money,
    /// Results by netting set
    pub by_netting_set: FxHashMap<NettingSetId, NettingSetMargin>,
    /// Number of positions whose MTM was successfully included in a netting set.
    /// Sensitivity or collateral-model failures can still mark them degraded.
    pub total_positions: usize,
    /// Number of distinct portfolio positions that are not marginable or
    /// are listed in [`Self::degraded_positions`]. A position failing several
    /// calculations is counted once.
    pub positions_without_margin: usize,
    /// Positions whose sensitivity, VM valuation, or IM model failed during
    /// aggregation, each paired with the first originating error message. Each
    /// failing position is recorded at most once (first failure wins) and
    /// counted once in [`Self::positions_without_margin`].
    pub degraded_positions: Vec<(PositionId, String)>,
    /// Informational notes on positions whose margin *is* included, such as a
    /// netting set with no margin spec reporting unadjusted VM. Unlike
    /// [`Self::degraded_positions`], these do not count toward
    /// [`Self::positions_without_margin`].
    pub notes: Vec<(PositionId, String)>,
}

impl PortfolioMarginResult {
    /// Netting sets in canonical deterministic order: ascending identifier
    /// string, with ties broken by cleared flag, counterparty identifier, and
    /// CSA identifier.
    ///
    /// # Returns
    ///
    /// Borrowed netting-set results, ordered as the serialized result lists them.
    pub fn netting_sets_sorted(&self) -> Vec<&NettingSetMargin> {
        let mut netting_sets: Vec<&NettingSetMargin> = self.by_netting_set.values().collect();
        netting_sets.sort_by_cached_key(|margin| {
            (
                margin.netting_set_id.to_string(),
                margin.netting_set_id.is_cleared(),
                margin.netting_set_id.counterparty_id(),
                margin.netting_set_id.csa_id(),
            )
        });
        netting_sets
    }

    /// Create a new portfolio margin result.
    ///
    /// # Returns
    ///
    /// Empty portfolio margin report initialized in the supplied base currency.
    #[must_use]
    pub(crate) fn new(as_of: Date, base_currency: Currency) -> Self {
        Self {
            as_of,
            base_currency,
            total_initial_margin: Money::zero(base_currency),
            total_variation_margin: Money::zero(base_currency),
            total_margin: Money::zero(base_currency),
            by_netting_set: FxHashMap::default(),
            by_csa: BTreeMap::new(),
            total_required_im_collateral: Money::zero(base_currency),
            total_im_transfer: Money::zero(base_currency),
            total_segregated_im: Money::zero(base_currency),
            total_positions: 0,
            positions_without_margin: 0,
            degraded_positions: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Add a batch of netting-set margin results already expressed in the base currency.
    ///
    /// Validates currency agreement, duplicate identifiers, and checked totals
    /// atomically before mutating `self`.
    ///
    /// # Arguments
    ///
    /// * `netting_sets` - Completed netting-set results in `self.base_currency`;
    ///   the aggregator converts every netting set before calling this.
    pub(crate) fn add_netting_sets(
        &mut self,
        netting_sets: impl IntoIterator<Item = NettingSetMargin>,
    ) -> finstack_quant_core::Result<()> {
        let incoming: Vec<NettingSetMargin> = netting_sets.into_iter().collect();
        if incoming.is_empty() {
            return Ok(());
        }

        {
            let mut seen: FxHashSet<&NettingSetId> =
                FxHashSet::with_capacity_and_hasher(incoming.len(), Default::default());
            for margin in &incoming {
                if self.by_netting_set.contains_key(&margin.netting_set_id)
                    || !seen.insert(&margin.netting_set_id)
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "duplicate netting-set identifier '{}'",
                        margin.netting_set_id
                    )));
                }
                for money in [
                    margin.initial_margin,
                    margin.variation_margin,
                    margin.total_margin,
                ] {
                    if money.currency() != self.base_currency {
                        return Err(finstack_quant_core::Error::CurrencyMismatch {
                            expected: self.base_currency,
                            actual: money.currency(),
                        });
                    }
                }
            }
        }

        let total_initial_margin = Money::zero(self.base_currency).checked_sum(
            self.by_netting_set
                .values()
                .chain(incoming.iter())
                .map(|m| m.initial_margin),
        )?;
        let total_variation_margin = Money::zero(self.base_currency).checked_sum(
            self.by_netting_set
                .values()
                .chain(incoming.iter())
                .map(|m| m.variation_margin),
        )?;
        let total_margin = Money::zero(self.base_currency).checked_sum(
            self.by_netting_set
                .values()
                .chain(incoming.iter())
                .map(|m| m.total_margin),
        )?;
        let total_positions = incoming
            .iter()
            .try_fold(self.total_positions, |acc, m| {
                acc.checked_add(m.position_count)
            })
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "total position count overflowed usize".to_string(),
                )
            })?;

        self.total_initial_margin = total_initial_margin;
        self.total_variation_margin = total_variation_margin;
        self.total_margin = total_margin;
        self.total_positions = total_positions;
        for margin in incoming {
            self.by_netting_set
                .insert(margin.netting_set_id.clone(), margin);
        }
        Ok(())
    }

    /// Record a degraded position with the corresponding error message.
    ///
    /// # Arguments
    ///
    /// * `position_id` - Position whose margin calculation degraded.
    /// * `message` - Human-readable reason for the degradation.
    pub(crate) fn add_degraded_position(
        &mut self,
        position_id: PositionId,
        message: impl Into<String>,
    ) {
        if self
            .degraded_positions
            .iter()
            .any(|(existing, _)| existing == &position_id)
        {
            return;
        }
        self.degraded_positions.push((position_id, message.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    fn test_date() -> Date {
        Date::from_calendar_date(2024, Month::June, 15).expect("valid date")
    }

    #[test]
    fn test_netting_set_margin_creation() {
        let id = NettingSetId::bilateral("BANK_A", "CSA_001");
        let result = NettingSetMargin::new(
            id,
            test_date(),
            Money::from((5_000_000_i64, Currency::USD)),
            Money::from((1_000_000_i64, Currency::USD)),
            10,
            ImMethodology::Simm,
        )
        .expect("valid new fixture");

        assert_eq!(result.initial_margin.amount(), 5_000_000.0);
        assert_eq!(result.variation_margin.amount(), 1_000_000.0);
        assert_eq!(result.total_margin.amount(), 6_000_000.0);
        assert!(!result.is_cleared());
    }

    #[test]
    fn test_portfolio_margin_aggregation() {
        let mut portfolio_result = PortfolioMarginResult::new(test_date(), Currency::USD);

        let bilateral = NettingSetMargin::new(
            NettingSetId::bilateral("BANK_A", "CSA_001"),
            test_date(),
            Money::from((5_000_000_i64, Currency::USD)),
            Money::from((1_000_000_i64, Currency::USD)),
            10,
            ImMethodology::Simm,
        )
        .expect("valid new fixture");
        portfolio_result
            .add_netting_sets([bilateral])
            .expect("valid add_netting_sets fixture");

        let cleared = NettingSetMargin::new(
            NettingSetId::cleared("LCH"),
            test_date(),
            Money::from((3_000_000_i64, Currency::USD)),
            Money::from((500_000_i64, Currency::USD)),
            5,
            ImMethodology::ClearingHouse,
        )
        .expect("valid new fixture");
        portfolio_result
            .add_netting_sets([cleared])
            .expect("valid add_netting_sets fixture");

        assert_eq!(portfolio_result.by_netting_set.len(), 2);
        assert_eq!(portfolio_result.total_initial_margin.amount(), 8_000_000.0);
        assert_eq!(
            portfolio_result.total_variation_margin.amount(),
            1_500_000.0
        );
        assert_eq!(portfolio_result.total_positions, 15);
        assert_eq!(portfolio_result.total_margin.amount(), 9_500_000.0);
    }

    #[test]
    fn netting_set_margin_new_preserves_sub_ulp_precision_without_f64_clamping() {
        let im = Money::from_decimal_str("10000000000000000", Currency::USD).expect("exact im");
        let pos_vm = Money::from_decimal_str("0.01", Currency::USD).expect("exact vm");
        let neg_vm = Money::from_decimal_str("-0.01", Currency::USD).expect("exact neg vm");

        let positive = NettingSetMargin::new(
            NettingSetId::bilateral("BANK_A", "CSA_001"),
            test_date(),
            im,
            pos_vm,
            1,
            ImMethodology::Simm,
        )
        .expect("exact positive VM");
        assert_eq!(
            positive.total_margin,
            Money::from_decimal_str("10000000000000000.01", Currency::USD).expect("exact total")
        );

        let negative = NettingSetMargin::new(
            NettingSetId::bilateral("BANK_A", "CSA_001"),
            test_date(),
            im,
            neg_vm,
            1,
            ImMethodology::Simm,
        )
        .expect("exact negative VM");
        assert_eq!(negative.total_margin, im);
    }

    #[test]
    fn add_netting_sets_rejects_currency_mismatch_and_duplicates_atomically() {
        let mut portfolio_result = PortfolioMarginResult::new(test_date(), Currency::USD);
        let usd_ns = NettingSetMargin::new(
            NettingSetId::bilateral("BANK_A", "CSA_USD"),
            test_date(),
            Money::from((100_i64, Currency::USD)),
            Money::from((25_i64, Currency::USD)),
            2,
            ImMethodology::Simm,
        )
        .expect("valid USD netting set");
        portfolio_result
            .add_netting_sets([usd_ns.clone()])
            .expect("initial USD insert");

        let eur_ns = NettingSetMargin::new(
            NettingSetId::bilateral("BANK_B", "CSA_EUR"),
            test_date(),
            Money::from((50_i64, Currency::EUR)),
            Money::from((10_i64, Currency::EUR)),
            1,
            ImMethodology::Simm,
        )
        .expect("valid EUR netting set");
        let err = portfolio_result
            .add_netting_sets([eur_ns])
            .expect_err("EUR netting set must fail against USD portfolio");
        assert!(matches!(
            err,
            finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::USD,
                actual: Currency::EUR,
            }
        ));

        let mut bad_vm = NettingSetMargin::new(
            NettingSetId::bilateral("BANK_C", "CSA_BAD"),
            test_date(),
            Money::from((50_i64, Currency::USD)),
            Money::from((10_i64, Currency::USD)),
            1,
            ImMethodology::Simm,
        )
        .expect("base netting set");
        bad_vm.variation_margin = Money::from((10_i64, Currency::EUR));
        let vm_err = portfolio_result
            .add_netting_sets([bad_vm])
            .expect_err("mismatched variation_margin currency must fail");
        assert!(matches!(
            vm_err,
            finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::USD,
                actual: Currency::EUR,
            }
        ));

        let mut bad_total = NettingSetMargin::new(
            NettingSetId::bilateral("BANK_C", "CSA_BAD_TOTAL"),
            test_date(),
            Money::from((50_i64, Currency::USD)),
            Money::from((10_i64, Currency::USD)),
            1,
            ImMethodology::Simm,
        )
        .expect("base netting set");
        bad_total.total_margin = Money::from((60_i64, Currency::EUR));
        let total_err = portfolio_result
            .add_netting_sets([bad_total])
            .expect_err("mismatched total_margin currency must fail");
        assert!(matches!(
            total_err,
            finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::USD,
                actual: Currency::EUR,
            }
        ));

        let dup_err = portfolio_result
            .add_netting_sets([usd_ns])
            .expect_err("duplicate netting-set ID must fail");
        assert!(
            matches!(dup_err, finstack_quant_core::Error::Validation(_))
                && dup_err.to_string().contains("duplicate netting-set"),
            "unexpected error: {dup_err}"
        );

        let batch_dup_ns = NettingSetMargin::new(
            NettingSetId::bilateral("BANK_D", "CSA_BATCH_DUP"),
            test_date(),
            Money::from((40_i64, Currency::USD)),
            Money::from((5_i64, Currency::USD)),
            3,
            ImMethodology::Simm,
        )
        .expect("valid batch netting set");
        let in_batch_dup_err = portfolio_result
            .add_netting_sets([batch_dup_ns.clone(), batch_dup_ns])
            .expect_err("in-batch duplicate netting-set ID must fail");
        assert!(
            matches!(in_batch_dup_err, finstack_quant_core::Error::Validation(_))
                && in_batch_dup_err
                    .to_string()
                    .contains("duplicate netting-set"),
            "unexpected error: {in_batch_dup_err}"
        );

        // State must remain completely untouched after every failed attempt.
        assert_eq!(portfolio_result.by_netting_set.len(), 1);
        assert_eq!(portfolio_result.total_positions, 2);
        assert_eq!(
            portfolio_result.total_initial_margin,
            Money::from((100_i64, Currency::USD))
        );
        assert_eq!(
            portfolio_result.total_variation_margin,
            Money::from((25_i64, Currency::USD))
        );
        assert_eq!(
            portfolio_result.total_margin,
            Money::from((125_i64, Currency::USD))
        );
    }

    #[test]
    fn add_netting_sets_uses_multi_term_checked_sum_for_offsetting_large_vm() {
        let large_pos = Money::from_decimal_str("50000000000000000000000000000", Currency::USD)
            .expect("5e28 USD");
        let large_neg = Money::from_decimal_str("-50000000000000000000000000000", Currency::USD)
            .expect("-5e28 USD");
        let make = |name: &str, vm: Money| {
            NettingSetMargin::new(
                NettingSetId::bilateral("BANK", name),
                test_date(),
                Money::zero(Currency::USD),
                vm,
                1,
                ImMethodology::Simm,
            )
            .expect("valid netting set")
        };

        // (-5e28) + (-5e28) + (+5e28) = -5e28 overflows naive pairwise fold at -1e29
        // (> Decimal::MAX), while total_margin = 0 + 0 + 5e28 = 5e28 stays in range.
        let mut portfolio_result = PortfolioMarginResult::new(test_date(), Currency::USD);
        portfolio_result
            .add_netting_sets([
                make("NS-1", large_neg),
                make("NS-2", large_neg),
                make("NS-3", large_pos),
            ])
            .expect("multi-term checked_sum handles offsetting large VMs");
        assert_eq!(portfolio_result.total_variation_margin, large_neg);
        assert_eq!(portfolio_result.total_margin, large_pos);
        assert_eq!(portfolio_result.by_netting_set.len(), 3);
    }

    #[test]
    fn netting_sets_sorted_breaks_display_collisions_deterministically() {
        let bilateral_id = NettingSetId::bilateral("CCP", "LCH");
        let cleared_id = NettingSetId::cleared("LCH");
        assert_eq!(
            bilateral_id.to_string(),
            cleared_id.to_string(),
            "test relies on identical Display strings"
        );

        let bilateral = NettingSetMargin::new(
            bilateral_id.clone(),
            test_date(),
            Money::from((100_i64, Currency::USD)),
            Money::zero(Currency::USD),
            1,
            ImMethodology::Simm,
        )
        .expect("bilateral");
        let cleared = NettingSetMargin::new(
            cleared_id.clone(),
            test_date(),
            Money::from((200_i64, Currency::USD)),
            Money::zero(Currency::USD),
            1,
            ImMethodology::ClearingHouse,
        )
        .expect("cleared");

        let mut forward = PortfolioMarginResult::new(test_date(), Currency::USD);
        forward
            .add_netting_sets([bilateral.clone(), cleared.clone()])
            .expect("forward insert");
        let mut reverse = PortfolioMarginResult::new(test_date(), Currency::USD);
        reverse
            .add_netting_sets([cleared, bilateral])
            .expect("reverse insert");

        let forward_ids: Vec<&NettingSetId> = forward
            .netting_sets_sorted()
            .into_iter()
            .map(|m| &m.netting_set_id)
            .collect();
        let reverse_ids: Vec<&NettingSetId> = reverse
            .netting_sets_sorted()
            .into_iter()
            .map(|m| &m.netting_set_id)
            .collect();
        assert_eq!(forward_ids, vec![&bilateral_id, &cleared_id]);
        assert_eq!(forward_ids, reverse_ids);
        assert_eq!(
            serde_json::to_vec(&forward).expect("forward json"),
            serde_json::to_vec(&reverse).expect("reverse json")
        );
    }

    #[test]
    fn add_degraded_position_keeps_first_failure_message() {
        let mut portfolio_result = PortfolioMarginResult::new(test_date(), Currency::USD);
        portfolio_result.add_degraded_position(PositionId::new("POS-1"), "first failure");
        portfolio_result.add_degraded_position(PositionId::new("POS-1"), "second failure");

        assert_eq!(
            portfolio_result.degraded_positions,
            vec![(PositionId::new("POS-1"), "first failure".to_string())]
        );
    }
}
