//! Recoveries before and after a liability management exercise (LME).
//!
//! Each [`LmeStep`] turns one [`RecoveryStructure`] into another: assets leave the
//! lenders' reach, some lenders move ahead of others, or new debt joins. Both
//! structures are solved by [`entity_recovery`], and every claim is compared with
//! what its holders would have recovered without the exercise.
//!
//! The recoveries are nominal amounts in a default. A holder who weighs an offer
//! discounts them and passes the values to
//! [`analyze_exchange_offer`](super::liability_management::analyze_exchange_offer).
//! Whether the documents permit a step is for the caller to decide.

use super::entity_recovery::{
    ClaimLien, ClaimObligor, EntityClaim, EntityRecovery, IntercompanyClaim, RecoveryEntity,
    RecoveryStructure, entity_recovery,
};
use crate::invalid_input;
use finstack_quant_core::Result;
use finstack_quant_core::config::RoundingMode;
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;

/// One step of a liability management exercise. Steps apply in the order given.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LmeStep {
    /// Move assets to another entity, out of the lenders' reach.
    DropDown {
        /// Entity that gives the assets up.
        from: String,
        /// Entity that receives them. An unknown id adds an entity owned by `from`.
        to: String,
        /// Part of `from`'s own assets that moves.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        assets: Option<Money>,
        /// Collateral pools of `from` that move. Every lien on them is released.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pools: Vec<String>,
    },
    /// Exchange part of some claims into new claims that rank ahead of them.
    ///
    /// At every pool and entity that owes the old claims, the new ones share the
    /// best rank among those claims. Whatever had that rank or a lower one moves
    /// down by one, lenders outside the deal included.
    Uptier {
        /// Exchanges that share the new rank.
        #[schemars(length(min = 1))]
        exchanges: Vec<UptierExchange>,
    },
    /// Borrow from new lenders.
    NewDebt {
        /// The new claim with its liens, obligors and ranks.
        claim: EntityClaim,
        /// Entity that receives the loan.
        borrower: String,
        /// Part of the loan still among the borrower's assets in the default. What
        /// was spent is lost to creditors.
        cash_kept: Money,
    },
    /// Borrow through a finance entity that lends the money on, with a guarantee.
    ///
    /// The new lenders then reach the borrower twice: through the guarantee, and
    /// through the finance entity's loan to it.
    DoubleDip {
        /// Id of the new claim, and of the intercompany loan.
        claim: String,
        /// Amount borrowed and lent on.
        amount: Money,
        /// Id of the new finance entity.
        finance_entity: String,
        /// Entity that owns the finance entity, if it is in the group.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner: Option<String>,
        /// Entity that receives the intercompany loan.
        borrower: String,
        /// Rank of the intercompany loan at the borrower.
        loan_rank: u32,
        /// Guarantors of the new claim, after the finance entity.
        guarantors: Vec<ClaimObligor>,
        /// Part of the loan still among the borrower's assets in the default.
        cash_kept: Money,
    },
}

/// Part of one claim exchanged in an [`LmeStep::Uptier`].
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UptierExchange {
    /// Claim that the participating lenders give up.
    pub claim: String,
    /// Fraction of the claim that participates, above 0 and at most 1.
    pub participation: f64,
    /// New claim for each unit given up, above 0: `0.9` is a 10% discount.
    pub exchange_rate: f64,
    /// Id of the new claim. It keeps the old claim's liens and obligors, and its
    /// share of any guarantee cap.
    pub new_claim: String,
}

/// Recoveries with and without a liability management exercise.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LmeRecovery {
    /// Structure after every step.
    pub structure: RecoveryStructure,
    /// Recoveries in the original structure.
    pub before: EntityRecovery,
    /// Recoveries after every step.
    pub after: EntityRecovery,
    /// One row per claim of the new structure, in its order.
    pub claims: Vec<LmeClaimChange>,
}

/// What the exercise does to the holders of one claim.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LmeClaimChange {
    /// Claim identifier after the exercise.
    pub id: String,
    /// Original claim of these holders. Absent for new debt.
    pub original: Option<String>,
    /// Their share of the original claim, zero for new debt.
    pub amount_before: Money,
    /// Their claim after the exercise.
    pub amount_after: Money,
    /// Their recovery without the exercise, shared by original amount.
    pub recovered_before: Money,
    /// Their recovery after the exercise.
    pub recovered_after: Money,
    /// `recovered_after - recovered_before`.
    pub change: Money,
}

/// Compare every claim's recovery with and without a liability management exercise.
///
/// # Arguments
///
/// * `structure` - The group before the exercise, valued as in the default.
/// * `steps` - Steps of the exercise, applied in order.
///
/// # Errors
///
/// Returns a validation error for no steps, an unknown or repeated id, a pool that
/// the giving entity does not own, more assets moved than it has, a participation
/// or exchange rate out of range, or a structure that [`entity_recovery`] rejects,
/// before or after the steps.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::{currency::Currency, money::Money};
/// use finstack_quant_models::credit::entity_recovery::{
///     ClaimObligor, EntityClaim, RecoveryEntity, RecoveryStructure,
/// };
/// use finstack_quant_models::credit::lme_recovery::{LmeStep, UptierExchange, lme_recovery};
///
/// let usd = |amount: i64| Money::from((amount, Currency::USD));
/// let borrower = RecoveryStructure {
///     entities: vec![RecoveryEntity {
///         id: "Borrower".into(),
///         assets: usd(60),
///         administrative_cost: None,
///         owner: None,
///     }],
///     pools: vec![],
///     claims: vec![EntityClaim {
///         id: "loan".into(),
///         amount: usd(100),
///         liens: vec![],
///         obligors: vec![ClaimObligor { entity: "Borrower".into(), rank: 1, cap: None }],
///     }],
///     intercompany: vec![],
/// };
/// // 60% of the lenders move ahead of the rest and give up 10% of their claim.
/// let result = lme_recovery(
///     &borrower,
///     &[LmeStep::Uptier {
///         exchanges: vec![UptierExchange {
///             claim: "loan".into(),
///             participation: 0.6,
///             exchange_rate: 0.9,
///             new_claim: "first-out loan".into(),
///         }],
///     }],
/// )?;
/// // The other 40% drop from 24 to 6.
/// assert_eq!(result.claims[0].change, Money::from((-18_i64, Currency::USD)));
/// assert_eq!(result.claims[1].change, usd(18));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn lme_recovery(structure: &RecoveryStructure, steps: &[LmeStep]) -> Result<LmeRecovery> {
    if steps.is_empty() {
        return Err(invalid_input(
            "a liability management exercise needs at least one step",
        ));
    }
    let before = entity_recovery(structure)?;
    let mut original = structure.clone();
    for entity in &mut original.entities {
        entity.assets = in_minor_units(entity.assets);
    }
    for claim in &mut original.claims {
        round_claim(claim);
    }
    let mut exercise = Exercise {
        claim_ids: before.claims.iter().map(|claim| claim.id.clone()).collect(),
        holders: before
            .claims
            .iter()
            .map(|claim| Holder {
                claim: claim.id.clone(),
                original: claim.id.clone(),
                amount: claim.amount,
            })
            .collect(),
        structure: original,
    };
    for step in steps {
        exercise.apply(step)?;
    }
    let Exercise {
        structure, holders, ..
    } = exercise;
    let after = entity_recovery(&structure)?;

    let mut claims = Vec::with_capacity(after.claims.len());
    for row in &after.claims {
        let zero = Money::zero(row.amount.currency());
        let holder = holders.iter().find(|holder| holder.claim == row.id);
        let recovered_before = match holder {
            Some(holder) => share_before(&before, &holders, holder)?,
            None => zero,
        };
        claims.push(LmeClaimChange {
            id: row.id.clone(),
            original: holder.map(|holder| holder.original.clone()),
            amount_before: holder.map_or(zero, |holder| holder.amount),
            amount_after: row.amount,
            recovered_before,
            recovered_after: row.recovered,
            change: row.recovered.checked_sub(recovered_before)?,
        });
    }
    Ok(LmeRecovery {
        structure,
        before,
        after,
        claims,
    })
}

/// Lenders who hold one claim after the steps, and what they held at the start.
struct Holder {
    claim: String,
    original: String,
    /// Their part of the original claim.
    amount: Money,
}

/// `holder`'s part of what its original claim recovers in `before`.
fn share_before(before: &EntityRecovery, holders: &[Holder], holder: &Holder) -> Result<Money> {
    let zero = Money::zero(holder.amount.currency());
    let Some(original) = before.claims.iter().find(|row| row.id == holder.original) else {
        return Ok(zero);
    };
    if original.amount.amount_decimal().is_zero() {
        return Ok(zero);
    }
    let group: Vec<&Holder> = holders
        .iter()
        .filter(|other| other.original == holder.original)
        .collect();
    let mut parts = Vec::with_capacity(group.len());
    for other in &group {
        let fraction = other.amount.amount_decimal() / original.amount.amount_decimal();
        parts.push(original.recovered.checked_mul(fraction)?);
    }
    let shares = original.recovered.round_parts(&parts)?;
    Ok(group
        .iter()
        .zip(shares)
        .find(|(other, _)| other.claim == holder.claim)
        .map_or(zero, |(_, share)| share))
}

/// Round as [`entity_recovery`] does, so that an amount can be split and still add up.
fn in_minor_units(amount: Money) -> Money {
    amount.round(RoundingMode::Bankers)
}

fn round_claim(claim: &mut EntityClaim) {
    claim.amount = in_minor_units(claim.amount);
    for obligor in &mut claim.obligors {
        obligor.cap = obligor.cap.map(in_minor_units);
    }
}

struct Exercise {
    /// The group so far. Assets, claims and guarantee caps are in whole minor units.
    structure: RecoveryStructure,
    holders: Vec<Holder>,
    /// Every claim id used so far, those of claims exchanged in full included.
    claim_ids: Vec<String>,
}

impl Exercise {
    fn apply(&mut self, step: &LmeStep) -> Result<()> {
        match step {
            LmeStep::DropDown {
                from,
                to,
                assets,
                pools,
            } => self.drop_down(from, to, *assets, pools),
            LmeStep::Uptier { exchanges } => self.uptier(exchanges),
            LmeStep::NewDebt {
                claim,
                borrower,
                cash_kept,
            } => {
                self.keep_cash(borrower, *cash_kept, claim.amount)?;
                self.add_claim_id(&claim.id)?;
                let mut claim = claim.clone();
                round_claim(&mut claim);
                self.structure.claims.push(claim);
                Ok(())
            }
            LmeStep::DoubleDip {
                claim,
                amount,
                finance_entity,
                owner,
                borrower,
                loan_rank,
                guarantors,
                cash_kept,
            } => {
                self.keep_cash(borrower, *cash_kept, *amount)?;
                self.structure.entities.push(RecoveryEntity {
                    id: finance_entity.clone(),
                    assets: Money::zero(amount.currency()),
                    administrative_cost: None,
                    owner: owner.clone(),
                });
                let mut obligors = vec![ClaimObligor {
                    entity: finance_entity.clone(),
                    rank: 1,
                    cap: None,
                }];
                obligors.extend(guarantors.iter().cloned());
                self.add_claim_id(claim)?;
                let mut new = EntityClaim {
                    id: claim.clone(),
                    amount: *amount,
                    liens: Vec::new(),
                    obligors,
                };
                round_claim(&mut new);
                self.structure.claims.push(new);
                self.structure.intercompany.push(IntercompanyClaim {
                    id: claim.clone(),
                    lender: finance_entity.clone(),
                    borrower: borrower.clone(),
                    amount: *amount,
                    rank: *loan_rank,
                });
                Ok(())
            }
        }
    }

    fn entity(&mut self, id: &str) -> Result<&mut RecoveryEntity> {
        self.structure
            .entities
            .iter_mut()
            .find(|entity| entity.id == id)
            .ok_or_else(|| invalid_input(format!("the exercise names an unknown entity '{id}'")))
    }

    /// Take the id of a new claim, which no earlier claim may have had.
    fn add_claim_id(&mut self, id: &str) -> Result<()> {
        if self.claim_ids.iter().any(|used| used == id) {
            return Err(invalid_input(format!(
                "duplicate claim id '{id}': a new claim needs an id that no claim before it had"
            )));
        }
        self.claim_ids.push(id.to_string());
        Ok(())
    }

    /// Add the unspent part of a new loan to the borrower's assets.
    fn keep_cash(&mut self, borrower: &str, kept: Money, borrowed: Money) -> Result<()> {
        if kept.amount_decimal() < Decimal::ZERO
            || kept.checked_sub(borrowed)?.amount_decimal() > Decimal::ZERO
        {
            return Err(invalid_input(format!(
                "`cash_kept` by '{borrower}' must be between zero and the {borrowed} borrowed, \
                 got {kept}"
            )));
        }
        let entity = self.entity(borrower)?;
        entity.assets = entity.assets.checked_add(in_minor_units(kept))?;
        Ok(())
    }

    fn drop_down(
        &mut self,
        from: &str,
        to: &str,
        assets: Option<Money>,
        pools: &[String],
    ) -> Result<()> {
        if from == to {
            return Err(invalid_input(format!(
                "a drop-down from '{from}' to itself moves nothing"
            )));
        }
        let giver = self.entity(from)?;
        let asked = assets.unwrap_or_else(|| Money::zero(giver.assets.currency()));
        let moved = in_minor_units(asked);
        let left = giver.assets.checked_sub(moved)?;
        if asked.amount_decimal() < Decimal::ZERO || left.amount_decimal() < Decimal::ZERO {
            return Err(invalid_input(format!(
                "a drop-down can move between zero and the {} that '{from}' has, got {asked}",
                giver.assets
            )));
        }
        giver.assets = left;
        if self.structure.entities.iter().all(|entity| entity.id != to) {
            self.structure.entities.push(RecoveryEntity {
                id: to.to_string(),
                assets: Money::zero(moved.currency()),
                administrative_cost: None,
                owner: Some(from.to_string()),
            });
        }
        let receiver = self.entity(to)?;
        receiver.assets = receiver.assets.checked_add(moved)?;

        for id in pools {
            let pool = self
                .structure
                .pools
                .iter_mut()
                .find(|pool| pool.id == *id && pool.entity == from)
                .ok_or_else(|| {
                    invalid_input(format!(
                        "the drop-down names pool '{id}', which '{from}' does not own"
                    ))
                })?;
            pool.entity = to.to_string();
            for claim in &mut self.structure.claims {
                claim.liens.retain(|lien| lien.pool != *id);
            }
        }
        Ok(())
    }

    fn uptier(&mut self, exchanges: &[UptierExchange]) -> Result<()> {
        if exchanges.is_empty() {
            return Err(invalid_input("an uptier needs at least one exchange"));
        }
        let mut old = Vec::with_capacity(exchanges.len());
        for exchange in exchanges {
            for (name, value, most) in [
                ("participation", exchange.participation, 1.0),
                ("exchange_rate", exchange.exchange_rate, f64::MAX),
            ] {
                if !(value > 0.0 && value <= most) {
                    return Err(invalid_input(format!(
                        "`{name}` of the exchange of '{}' is out of range: {value}",
                        exchange.claim
                    )));
                }
            }
            let position = self
                .structure
                .claims
                .iter()
                .position(|claim| claim.id == exchange.claim)
                .ok_or_else(|| {
                    invalid_input(format!(
                        "the uptier names an unknown claim '{}'",
                        exchange.claim
                    ))
                })?;
            if old.contains(&position) {
                return Err(invalid_input(format!(
                    "the uptier exchanges '{}' twice",
                    exchange.claim
                )));
            }
            old.push(position);
            self.add_claim_id(&exchange.new_claim)?;
        }

        // Old claims and their ranks at each pool and entity, before anything moves.
        let given: Vec<EntityClaim> = old
            .iter()
            .map(|&position| self.structure.claims[position].clone())
            .collect();
        let best_lien = |pool: &str| {
            let liens = given.iter().flat_map(|claim| &claim.liens);
            liens
                .filter(|lien| lien.pool == pool)
                .map(|lien| lien.rank)
                .min()
        };
        let best_obligor = |entity: &str| {
            let obligors = given.iter().flat_map(|claim| &claim.obligors);
            obligors
                .filter(|obligor| obligor.entity == entity)
                .map(|obligor| obligor.rank)
                .min()
        };

        let mut new_claims = Vec::with_capacity(exchanges.len());
        for ((exchange, claim), &position) in exchanges.iter().zip(&given).zip(&old) {
            let part = |amount: Money| -> Result<Money> {
                Ok(in_minor_units(
                    amount.checked_mul_f64(exchange.participation)?,
                ))
            };
            let given_up = part(claim.amount)?;
            let mut new = claim.clone();
            new.id.clone_from(&exchange.new_claim);
            new.amount = in_minor_units(given_up.checked_mul_f64(exchange.exchange_rate)?);
            for lien in &mut new.liens {
                lien.rank = best_lien(&lien.pool).unwrap_or(lien.rank);
            }
            let stays = &mut self.structure.claims[position];
            stays.amount = claim.amount.checked_sub(given_up)?;
            for (new, stays) in new.obligors.iter_mut().zip(&mut stays.obligors) {
                new.rank = best_obligor(&new.entity).unwrap_or(new.rank);
                if let Some(cap) = new.cap {
                    let moved = part(cap)?;
                    new.cap = Some(moved);
                    stays.cap = Some(cap.checked_sub(moved)?);
                }
            }
            new_claims.push(new);
            self.split_holder(exchange)?;
        }

        let lower = |rank: &mut u32, best: Option<u32>| -> Result<()> {
            if best.is_some_and(|best| *rank >= best) {
                *rank = rank
                    .checked_add(1)
                    .ok_or_else(|| invalid_input("no rank is left below the uptier"))?;
            }
            Ok(())
        };
        for claim in &mut self.structure.claims {
            for ClaimLien { pool, rank } in &mut claim.liens {
                lower(rank, best_lien(pool))?;
            }
            for ClaimObligor { entity, rank, .. } in &mut claim.obligors {
                lower(rank, best_obligor(entity))?;
            }
        }
        for loan in &mut self.structure.intercompany {
            lower(&mut loan.rank, best_obligor(&loan.borrower))?;
        }

        // A claim that was exchanged in full is gone.
        for (exchange, claim) in exchanges.iter().zip(&given) {
            if exchange.participation >= 1.0 {
                self.structure.claims.retain(|other| other.id != claim.id);
                self.holders.retain(|holder| holder.claim != claim.id);
            }
        }
        self.structure.claims.extend(new_claims);
        Ok(())
    }

    /// Record who holds the new claim of `exchange`, if they held an original one.
    fn split_holder(&mut self, exchange: &UptierExchange) -> Result<()> {
        let Some(stays) = self
            .holders
            .iter_mut()
            .find(|holder| holder.claim == exchange.claim)
        else {
            return Ok(());
        };
        let moved = in_minor_units(stays.amount.checked_mul_f64(exchange.participation)?);
        stays.amount = stays.amount.checked_sub(moved)?;
        let original = stays.original.clone();
        self.holders.push(Holder {
            claim: exchange.new_claim.clone(),
            original,
            amount: moved,
        });
        Ok(())
    }
}
