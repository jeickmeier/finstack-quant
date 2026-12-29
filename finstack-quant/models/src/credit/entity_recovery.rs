//! Recovery on claims against a group of legal entities.
//!
//! Each entity pays its own creditors from its own assets. A lender recovers more
//! than another of the same rank when more entities, or better assets, owe it.
//! Guarantees, collateral, structural subordination and intercompany loans are
//! all inputs of one [`RecoveryStructure`].
//!
//! # Rules
//!
//! 1. A collateral pool pays its liens by rank. What is left belongs to the entity
//!    that owns the pool.
//! 2. An entity pays its administrative cost and then its claims by rank, pro rata
//!    within a rank. A claim counts in full at every obligor, less only what
//!    collateral of that same obligor paid.
//! 3. A creditor never receives more than it is owed. Its pools pay first and then
//!    its obligors, in the order the claim lists them.
//! 4. An entity's surplus goes to its owner, and what it pays on an intercompany
//!    claim goes to the lender, which pays its own creditors with it.
//!
//! Money can run in a circle, so rules 1 to 4 repeat, starting with no payments,
//! until nothing changes. Payments are then rounded once, together, so that every
//! claim, entity and total adds up to the minor unit.
//!
//! The caller decides which claims are valid, whether guarantees or liens can be
//! avoided, and whether entities are consolidated.
//!
//! # References
//!
//! - *Ivanhoe Building & Loan Ass'n v. Orr*, 295 U.S. 243 (1935): a creditor proves
//!   its full claim against an obligor, whatever another party's property paid.
//! - 11 U.S.C. § 506(a): an undersecured claim is unsecured for the deficiency.

use super::payment_rounding::{Payment, round_payments};
use crate::invalid_input;
use finstack_quant_core::config::RoundingMode;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::{Error, Result};
use rust_decimal::Decimal;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Rounds after which a structure that has not settled is an error.
const MAX_ROUNDS: u32 = 100_000;
/// Decimal places below the minor unit to which payments must settle.
const SETTLED_EXTRA_PLACES: u32 = 6;

/// A group of entities with everything they own and owe, in one currency.
///
/// Amounts are rounded to the currency's minor unit before use. Identifiers are
/// case-sensitive and unique within their list.
///
/// # Examples
///
/// ```
/// use finstack_quant_core::{currency::Currency, money::Money};
/// use finstack_quant_models::credit::entity_recovery::{
///     ClaimObligor, EntityClaim, RecoveryEntity, RecoveryStructure, entity_recovery,
/// };
///
/// let usd = |amount: i64| Money::from((amount, Currency::USD));
/// let owes = |entity: &str| ClaimObligor { entity: entity.into(), rank: 1, cap: None };
///
/// // The operating company owns the assets. Its own debt is paid before the
/// // surplus reaches the holding company's creditors.
/// let result = entity_recovery(&RecoveryStructure {
///     entities: vec![
///         RecoveryEntity { id: "HoldCo".into(), assets: usd(0), administrative_cost: None, owner: None },
///         RecoveryEntity {
///             id: "OpCo".into(),
///             assets: usd(100),
///             administrative_cost: None,
///             owner: Some("HoldCo".into()),
///         },
///     ],
///     pools: vec![],
///     claims: vec![
///         EntityClaim { id: "OpCo loan".into(), amount: usd(80), liens: vec![], obligors: vec![owes("OpCo")] },
///         EntityClaim { id: "HoldCo notes".into(), amount: usd(50), liens: vec![], obligors: vec![owes("HoldCo")] },
///     ],
///     intercompany: vec![],
/// })?;
/// assert_eq!(result.claims[0].recovered, usd(80));
/// assert_eq!(result.claims[1].recovered, usd(20));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryStructure {
    /// Legal entities of the group.
    #[schemars(length(min = 1))]
    pub entities: Vec<RecoveryEntity>,
    /// Collateral pledged to claims.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pools: Vec<CollateralPool>,
    /// Claims of creditors outside the group.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claims: Vec<EntityClaim>,
    /// Loans between entities of the group.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub intercompany: Vec<IntercompanyClaim>,
}

/// One legal entity.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryEntity {
    /// Identifier.
    pub id: String,
    /// Realizable value of what the entity itself owns, with its cash. Leave out
    /// its collateral pools, its shares in other entities and its intercompany
    /// loans: the engine adds them.
    pub assets: Money,
    /// Cost of the proceedings, paid before every claim on the entity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub administrative_cost: Option<Money>,
    /// Entity that holds the shares. Without one the surplus leaves the group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
}

/// Assets pledged to claims.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CollateralPool {
    /// Identifier.
    pub id: String,
    /// Entity that owns the assets.
    pub entity: String,
    /// Value before the haircut.
    pub value: Money,
    /// Fraction of the value lost on realization, from 0 to 1.
    #[serde(default)]
    #[schemars(with = "finstack_quant_core::wire::ClosedUnitIntervalF64Wire")]
    pub haircut: f64,
}

/// Claim of a creditor outside the group. It needs a lien or an obligor.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntityClaim {
    /// Identifier.
    pub id: String,
    /// Allowed amount: principal, accrued interest and fees.
    pub amount: Money,
    /// Pools pledged to the claim, in the order they pay it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub liens: Vec<ClaimLien>,
    /// Borrowers and guarantors, in the order they pay it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub obligors: Vec<ClaimObligor>,
}

/// Security of a claim over one pool.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClaimLien {
    /// Pool identifier.
    pub pool: String,
    /// Lien rank on the pool. The lowest is paid first and equal ranks share.
    pub rank: u32,
}

/// Liability of one entity for a claim.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClaimObligor {
    /// Entity identifier.
    pub entity: String,
    /// Rank at the entity. The lowest is paid first and equal ranks share.
    pub rank: u32,
    /// Most the entity owes on the claim, as under a capped guarantee. The claim
    /// also counts at no more than this against the entity's other creditors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap: Option<Money>,
}

/// Loan from one entity of the group to another.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IntercompanyClaim {
    /// Identifier.
    pub id: String,
    /// Entity that is owed the money.
    pub lender: String,
    /// Entity that owes it.
    pub borrower: String,
    /// Amount owed.
    pub amount: Money,
    /// Rank at the borrower, on the same scale as [`ClaimObligor::rank`].
    pub rank: u32,
}

/// Who gets what in a [`RecoveryStructure`].
///
/// `total_recovered`, `administrative_cost` of all entities and `outside_equity`
/// add up to `distributable_value` exactly, and each entity's payments to what it
/// has and receives.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntityRecovery {
    /// Assets of all entities plus pools after haircut.
    pub distributable_value: Money,
    /// Paid to all claims.
    pub total_recovered: Money,
    /// Surplus paid to owners outside the group.
    pub outside_equity: Money,
    /// One row per claim, in input order.
    pub claims: Vec<ClaimRecovery>,
    /// One row per entity, in input order.
    pub entities: Vec<EntityOutcome>,
    /// One row per intercompany claim, in input order.
    pub intercompany: Vec<IntercompanyRecovery>,
}

/// Recovery on one claim.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClaimRecovery {
    /// Claim identifier.
    pub id: String,
    /// Amount owed.
    pub amount: Money,
    /// Total paid.
    pub recovered: Money,
    /// `amount - recovered`.
    pub shortfall: Money,
    /// `recovered / amount`, absent for a zero claim.
    pub recovery_rate: Option<f64>,
    /// Payments by source. They add up to `recovered`.
    pub sources: Vec<RecoverySource>,
}

/// Payment on a claim by one pool or entity.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoverySource {
    /// Kind of source.
    pub kind: RecoverySourceKind,
    /// Pool or entity identifier.
    pub id: String,
    /// Amount paid.
    pub amount: Money,
}

/// Kind of a [`RecoverySource`].
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RecoverySourceKind {
    /// Pledged collateral.
    Collateral,
    /// An obligor's general assets.
    Obligor,
}

/// Cash of one entity. What it has and receives is exactly what it pays, the
/// surplus included.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EntityOutcome {
    /// Entity identifier.
    pub id: String,
    /// Its own assets plus what its pools did not need for liens.
    pub assets: Money,
    /// Received from subsidiaries and on intercompany claims.
    pub received: Money,
    /// Administrative cost paid. Below the input when the entity has too little.
    pub administrative_cost: Money,
    /// Paid from general assets to creditors outside the group.
    pub paid_to_creditors: Money,
    /// Paid on intercompany claims.
    pub paid_intercompany: Money,
    /// Surplus passed to the owner.
    pub surplus: Money,
}

/// Payment on one intercompany claim.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IntercompanyRecovery {
    /// Intercompany claim identifier.
    pub id: String,
    /// Amount owed.
    pub amount: Money,
    /// Amount paid.
    pub recovered: Money,
}

/// Distribute the value of a group across its creditors.
///
/// # Arguments
///
/// * `structure` - Entities, pools, claims and intercompany claims in one
///   currency.
///
/// # Errors
///
/// Returns a validation error naming the item for no entities, a blank or
/// repeated id, an unknown reference, amounts that are negative or in different
/// currencies, a haircut outside 0 to 1, a claim without a lien or obligor, an
/// intercompany claim on itself, or ownership that runs in a circle. Returns an
/// error if payments that run in a circle do not settle.
pub fn entity_recovery(structure: &RecoveryStructure) -> Result<EntityRecovery> {
    let network = Network::new(structure)?;
    let flows = network.in_minor_units(structure, &network.settle()?)?;
    network.report(structure, &flows)
}

/// A pool or an entity: something that holds value and pays claims.
struct Payer {
    /// Value it starts with.
    own: Decimal,
    /// Paid before every claim.
    first_cost: Decimal,
    /// Payer that receives the surplus.
    owner: Option<usize>,
    /// Claims on the payer by rank.
    ranks: BTreeMap<u32, Vec<Payable>>,
}

/// One claim on one payer.
struct Payable {
    target: Target,
    /// Most the payer owes.
    cap: Decimal,
}

/// The creditor behind a [`Payable`].
#[derive(Clone, Copy)]
enum Target {
    /// Position `place` among the payers of claim `claim`.
    Claim { claim: usize, place: usize },
    /// An intercompany claim.
    Loan(usize),
}

struct Claim {
    amount: Decimal,
    /// Payers in payment order: pools, then entities.
    payers: Vec<usize>,
}

struct Loan {
    lender: usize,
    borrower: usize,
    amount: Decimal,
}

/// The structure as numbers. Payers are the entities followed by the pools.
struct Network {
    currency: Currency,
    entity_count: usize,
    payers: Vec<Payer>,
    claims: Vec<Claim>,
    loans: Vec<Loan>,
}

/// Payments of one round.
#[derive(Clone, PartialEq)]
struct Flows {
    /// By claim, then by position among the claim's payers.
    claims: Vec<Vec<Decimal>>,
    loans: Vec<Decimal>,
    /// Cost paid and surplus, by payer.
    costs: Vec<Decimal>,
    surplus: Vec<Decimal>,
}

impl Network {
    fn new(structure: &RecoveryStructure) -> Result<Self> {
        let currency = structure
            .entities
            .first()
            .ok_or_else(|| invalid_input("recovery structure needs at least one entity"))?
            .assets
            .currency();
        let amount = |what: &str, id: &str, money: Money| -> Result<Decimal> {
            if money.currency() != currency {
                return Err(invalid_input(format!(
                    "{what} of '{id}' is in {}, but the structure is in {currency}",
                    money.currency()
                )));
            }
            if money.amount_decimal() < Decimal::ZERO {
                return Err(invalid_input(format!(
                    "{what} of '{id}' cannot be negative, got {money}"
                )));
            }
            Ok(money.round(RoundingMode::Bankers).amount_decimal())
        };

        let entity_index = index_ids("entity", structure.entities.iter().map(|e| &e.id))?;
        let pool_index = index_ids("pool", structure.pools.iter().map(|p| &p.id))?;
        index_ids("claim", structure.claims.iter().map(|c| &c.id))?;
        index_ids(
            "intercompany claim",
            structure.intercompany.iter().map(|c| &c.id),
        )?;
        let entity = |owner: &str, id: &str| {
            entity_index
                .get(id)
                .copied()
                .ok_or_else(|| invalid_input(format!("'{owner}' names an unknown entity '{id}'")))
        };

        let entity_count = structure.entities.len();
        let mut payers = Vec::with_capacity(entity_count + structure.pools.len());
        for item in &structure.entities {
            payers.push(Payer {
                own: amount("assets", &item.id, item.assets)?,
                first_cost: item.administrative_cost.map_or(Ok(Decimal::ZERO), |cost| {
                    amount("administrative_cost", &item.id, cost)
                })?,
                owner: item
                    .owner
                    .as_deref()
                    .map(|owner| entity(&item.id, owner))
                    .transpose()?,
                ranks: BTreeMap::new(),
            });
        }
        for (index, item) in structure.entities.iter().enumerate() {
            let mut above = payers[index].owner;
            for _ in 0..entity_count {
                match above {
                    Some(owner) if owner == index => {
                        return Err(invalid_input(format!(
                            "entity '{}' owns itself through its owners",
                            item.id
                        )));
                    }
                    Some(owner) => above = payers[owner].owner,
                    None => break,
                }
            }
        }
        for pool in &structure.pools {
            if !(0.0..=1.0).contains(&pool.haircut) {
                return Err(invalid_input(format!(
                    "haircut of pool '{}' must be between 0 and 1, got {}",
                    pool.id, pool.haircut
                )));
            }
            amount("value", &pool.id, pool.value)?;
            let net = pool.value.checked_mul_f64(1.0 - pool.haircut)?;
            payers.push(Payer {
                own: amount("value", &pool.id, net)?,
                first_cost: Decimal::ZERO,
                owner: Some(entity(&pool.id, &pool.entity)?),
                ranks: BTreeMap::new(),
            });
        }

        let mut claims = Vec::with_capacity(structure.claims.len());
        for (claim, item) in structure.claims.iter().enumerate() {
            let owed = amount("amount", &item.id, item.amount)?;
            if item.liens.is_empty() && item.obligors.is_empty() {
                return Err(invalid_input(format!(
                    "claim '{}' needs a lien or an obligor",
                    item.id
                )));
            }
            let mut sources = Vec::with_capacity(item.liens.len() + item.obligors.len());
            for lien in &item.liens {
                let pool = pool_index.get(lien.pool.as_str()).ok_or_else(|| {
                    invalid_input(format!(
                        "claim '{}' names an unknown pool '{}'",
                        item.id, lien.pool
                    ))
                })?;
                sources.push((entity_count + pool, lien.rank, owed));
            }
            for obligor in &item.obligors {
                let cap = obligor
                    .cap
                    .map_or(Ok(owed), |cap| amount("cap", &item.id, cap))?;
                sources.push((entity(&item.id, &obligor.entity)?, obligor.rank, cap));
            }
            let mut order = Vec::with_capacity(sources.len());
            for (place, (payer, rank, cap)) in sources.into_iter().enumerate() {
                if order.contains(&payer) {
                    return Err(invalid_input(format!(
                        "claim '{}' names the same pool or entity twice",
                        item.id
                    )));
                }
                order.push(payer);
                payers[payer].ranks.entry(rank).or_default().push(Payable {
                    target: Target::Claim { claim, place },
                    cap,
                });
            }
            claims.push(Claim {
                amount: owed,
                payers: order,
            });
        }

        let mut loans = Vec::with_capacity(structure.intercompany.len());
        for (loan, item) in structure.intercompany.iter().enumerate() {
            let lender = entity(&item.id, &item.lender)?;
            let borrower = entity(&item.id, &item.borrower)?;
            if lender == borrower {
                return Err(invalid_input(format!(
                    "intercompany claim '{}' has the same lender and borrower",
                    item.id
                )));
            }
            let owed = amount("amount", &item.id, item.amount)?;
            payers[borrower]
                .ranks
                .entry(item.rank)
                .or_default()
                .push(Payable {
                    target: Target::Loan(loan),
                    cap: owed,
                });
            loans.push(Loan {
                lender,
                borrower,
                amount: owed,
            });
        }
        Ok(Self {
            currency,
            entity_count,
            payers,
            claims,
            loans,
        })
    }

    /// Repeat rounds from no payments until none moves.
    fn settle(&self) -> Result<Flows> {
        let nothing = |count| vec![Decimal::ZERO; count];
        let mut flows = Flows {
            claims: self
                .claims
                .iter()
                .map(|claim| nothing(claim.payers.len()))
                .collect(),
            loans: nothing(self.loans.len()),
            costs: nothing(self.payers.len()),
            surplus: nothing(self.payers.len()),
        };
        let settled = Decimal::new(
            1,
            u32::from(self.currency.decimals()) + SETTLED_EXTRA_PLACES,
        );
        for _ in 0..MAX_ROUNDS {
            let next = self.round(&flows)?;
            let moved = next.largest_change(&flows);
            flows = next;
            if moved <= settled {
                return Ok(flows);
            }
        }
        Err(invalid_input(format!(
            "payments between the entities did not settle in {MAX_ROUNDS} rounds; check \
             intercompany claims that run in a circle and far exceed the entities' assets"
        )))
    }

    /// What each payer received in `flows` from the payers below it and on loans.
    fn received(&self, flows: &Flows) -> Result<Vec<Decimal>> {
        let mut received = vec![Decimal::ZERO; self.payers.len()];
        for (payer, surplus) in self.payers.iter().zip(&flows.surplus) {
            if let Some(owner) = payer.owner {
                received[owner] = add(received[owner], *surplus)?;
            }
        }
        for (loan, paid) in self.loans.iter().zip(&flows.loans) {
            received[loan.lender] = add(received[loan.lender], *paid)?;
        }
        Ok(received)
    }

    /// Every payer pays from its own value and what it received in `last`. All
    /// read the same last round, so the order of the inputs has no effect.
    fn round(&self, last: &Flows) -> Result<Flows> {
        let mut next = last.clone();
        let received = self.received(last)?;
        for (index, payer) in self.payers.iter().enumerate() {
            let mut cash = add(payer.own, received[index])?;
            let cost = cash.min(payer.first_cost);
            next.costs[index] = cost;
            cash -= cost;
            for payables in payer.ranks.values() {
                let mut shares = Vec::with_capacity(payables.len());
                for payable in payables {
                    shares.push(self.share(payable, index, last)?);
                }
                let paid = pay_rank(cash, &shares)?;
                for (payable, amount) in payables.iter().zip(paid) {
                    cash -= amount;
                    match payable.target {
                        Target::Claim { claim, place } => next.claims[claim][place] = amount,
                        Target::Loan(loan) => next.loans[loan] = amount,
                    }
                }
            }
            next.surplus[index] = cash.max(Decimal::ZERO);
        }
        Ok(next)
    }

    /// The amount that counts for the pro-rata share, and the most still payable.
    fn share(&self, payable: &Payable, payer: usize, last: &Flows) -> Result<(Decimal, Decimal)> {
        let Target::Claim { claim, place } = payable.target else {
            return Ok((payable.cap, payable.cap));
        };
        let Claim { amount, payers } = &self.claims[claim];
        let (mut earlier, mut own_collateral) = (Decimal::ZERO, Decimal::ZERO);
        for (source, paid) in payers[..place].iter().zip(&last.claims[claim]) {
            earlier = add(earlier, *paid)?;
            if *source >= self.entity_count && self.payers[*source].owner == Some(payer) {
                own_collateral = add(own_collateral, *paid)?;
            }
        }
        let counted = (*amount - own_collateral)
            .min(payable.cap)
            .max(Decimal::ZERO);
        let open = (*amount - earlier).min(counted).max(Decimal::ZERO);
        Ok((counted, open))
    }

    /// Round every payment to the minor unit so that all rows of the result add up.
    ///
    /// Costs come first, then claims, loans and surpluses, each by identifier, so
    /// the order of the inputs has no effect.
    fn in_minor_units(&self, structure: &RecoveryStructure, flows: &Flows) -> Result<Flows> {
        // Nodes: the outside world, then entities, pools and claims by identifier.
        const OUTSIDE: usize = 0;
        let mut nodes: Vec<(u8, &str)> = Vec::new();
        nodes.extend(structure.entities.iter().map(|item| (0, item.id.as_str())));
        nodes.extend(structure.pools.iter().map(|item| (1, item.id.as_str())));
        nodes.extend(structure.claims.iter().map(|item| (2, item.id.as_str())));
        let mut by_id: Vec<usize> = (0..nodes.len()).collect();
        by_id.sort_by_key(|&index| nodes[index]);
        let mut number = vec![OUTSIDE; nodes.len()];
        for (position, index) in by_id.into_iter().enumerate() {
            number[index] = position + 1;
        }
        let payer_node = |payer: usize| number[payer];
        let claim_node = |claim: usize| number[self.payers.len() + claim];

        let mut result = flows.clone();
        let mut payments = Vec::new();
        let costs = result.costs.iter_mut().zip(&mut result.surplus);
        for (index, ((cost, surplus), payer)) in costs.zip(&self.payers).enumerate() {
            let node = payer_node(index);
            let owner = payer.owner.map_or(OUTSIDE, payer_node);
            payments.push(((0, node, 0), node, OUTSIDE, cost));
            payments.push(((4, node, 0), node, owner, surplus));
        }
        let mut totals = Vec::with_capacity(self.claims.len());
        for paid in &result.claims {
            totals.push(paid.iter().try_fold(Decimal::ZERO, |sum, x| add(sum, *x))?);
        }
        for (index, total) in totals.iter_mut().enumerate() {
            let node = claim_node(index);
            payments.push(((1, node, 0), node, OUTSIDE, total));
        }
        for (index, paid) in result.claims.iter_mut().enumerate() {
            let node = claim_node(index);
            for (place, amount) in paid.iter_mut().enumerate() {
                let payer = self.claims[index].payers[place];
                payments.push(((2, node, place), payer_node(payer), node, amount));
            }
        }
        let mut loans: Vec<_> = structure
            .intercompany
            .iter()
            .zip(&self.loans)
            .zip(&mut result.loans)
            .collect();
        loans.sort_by_key(|((item, _), _)| item.id.as_str());
        for (place, ((_, loan), paid)) in loans.into_iter().enumerate() {
            let (from, to) = (payer_node(loan.borrower), payer_node(loan.lender));
            payments.push(((3, 0, place), from, to, paid));
        }
        payments.sort_by_key(|(order, ..)| *order);

        let mut moves: Vec<Payment> = payments
            .iter()
            .map(|(_, from, to, amount)| Payment {
                from: *from,
                to: *to,
                amount: **amount,
            })
            .collect();
        moves.extend(
            self.payers
                .iter()
                .enumerate()
                .map(|(index, payer)| Payment {
                    from: OUTSIDE,
                    to: payer_node(index),
                    amount: payer.own,
                }),
        );
        let rounded = round_payments(nodes.len() + 1, &moves, u32::from(self.currency.decimals()))?;
        for ((.., amount), rounded) in payments.into_iter().zip(rounded) {
            *amount = rounded;
        }
        Ok(result)
    }

    /// Rows of the result, from payments in whole minor units.
    fn report(&self, structure: &RecoveryStructure, flows: &Flows) -> Result<EntityRecovery> {
        let money = |amount: Decimal| Money::from_decimal(amount, self.currency);
        let mut distributable_value = Decimal::ZERO;
        for payer in &self.payers {
            distributable_value = add(distributable_value, payer.own)?;
        }

        let mut total_recovered = Decimal::ZERO;
        let mut claims = Vec::with_capacity(self.claims.len());
        for (index, item) in structure.claims.iter().enumerate() {
            let mut recovered = Decimal::ZERO;
            for paid in &flows.claims[index] {
                recovered = add(recovered, *paid)?;
            }
            total_recovered = add(total_recovered, recovered)?;
            let (amount, recovered) = (money(self.claims[index].amount), money(recovered));
            let names = item
                .liens
                .iter()
                .map(|lien| (RecoverySourceKind::Collateral, &lien.pool))
                .chain(
                    item.obligors
                        .iter()
                        .map(|obligor| (RecoverySourceKind::Obligor, &obligor.entity)),
                );
            claims.push(ClaimRecovery {
                id: item.id.clone(),
                amount,
                recovered,
                shortfall: amount.checked_sub(recovered)?,
                recovery_rate: (amount.amount() > 0.0)
                    .then(|| recovered.ratio(amount))
                    .transpose()?,
                sources: names
                    .zip(&flows.claims[index])
                    .map(|((kind, id), paid)| RecoverySource {
                        kind,
                        id: id.clone(),
                        amount: money(*paid),
                    })
                    .collect(),
            });
        }

        let received = self.received(flows)?;
        let mut from_pools = vec![Decimal::ZERO; self.entity_count];
        for (payer, surplus) in self
            .payers
            .iter()
            .zip(&flows.surplus)
            .skip(self.entity_count)
        {
            if let Some(owner) = payer.owner {
                from_pools[owner] = add(from_pools[owner], *surplus)?;
            }
        }
        let mut outside_equity = Decimal::ZERO;
        let mut entity_rows = Vec::with_capacity(self.entity_count);
        for (index, item) in structure.entities.iter().enumerate() {
            let (mut creditors, mut group) = (Decimal::ZERO, Decimal::ZERO);
            for payable in self.payers[index].ranks.values().flatten() {
                match payable.target {
                    Target::Claim { claim, place } => {
                        creditors = add(creditors, flows.claims[claim][place])?;
                    }
                    Target::Loan(loan) => group = add(group, flows.loans[loan])?,
                }
            }
            if self.payers[index].owner.is_none() {
                outside_equity = add(outside_equity, flows.surplus[index])?;
            }
            entity_rows.push(EntityOutcome {
                id: item.id.clone(),
                assets: money(add(self.payers[index].own, from_pools[index])?),
                received: money(received[index] - from_pools[index]),
                administrative_cost: money(flows.costs[index]),
                paid_to_creditors: money(creditors),
                paid_intercompany: money(group),
                surplus: money(flows.surplus[index]),
            });
        }
        Ok(EntityRecovery {
            distributable_value: money(distributable_value),
            total_recovered: money(total_recovered),
            outside_equity: money(outside_equity),
            claims,
            entities: entity_rows,
            intercompany: structure
                .intercompany
                .iter()
                .enumerate()
                .map(|(index, item)| IntercompanyRecovery {
                    id: item.id.clone(),
                    amount: money(self.loans[index].amount),
                    recovered: money(flows.loans[index]),
                })
                .collect(),
        })
    }
}

impl Flows {
    fn largest_change(&self, last: &Self) -> Decimal {
        let amounts = |flows: &Self| -> Vec<Decimal> {
            flows
                .claims
                .iter()
                .flatten()
                .chain(&flows.loans)
                .chain(&flows.costs)
                .chain(&flows.surplus)
                .copied()
                .collect()
        };
        amounts(self)
            .into_iter()
            .zip(amounts(last))
            .map(|(now, before)| (now - before).abs())
            .max()
            .unwrap_or_default()
    }
}

/// Pay one rank from `cash`. Each share is the amount that counts and the most
/// that is payable. Creditors share by the amounts that count, and what one cannot
/// take goes to the others.
fn pay_rank(cash: Decimal, shares: &[(Decimal, Decimal)]) -> Result<Vec<Decimal>> {
    let mut open_total = Decimal::ZERO;
    for (_, open) in shares {
        open_total = add(open_total, *open)?;
    }
    if open_total <= cash {
        return Ok(shares.iter().map(|(_, open)| *open).collect());
    }
    let mut paid = vec![Decimal::ZERO; shares.len()];
    let mut left = cash;
    let mut sharing: Vec<usize> = (0..shares.len())
        .filter(|&index| shares[index].1 > Decimal::ZERO)
        .collect();
    loop {
        let mut counted = Decimal::ZERO;
        for &index in &sharing {
            counted = add(counted, shares[index].0)?;
        }
        if counted.is_zero() {
            break;
        }
        let mut offers = Vec::with_capacity(sharing.len());
        for &index in &sharing {
            // The share first: a product of two large amounts could overflow.
            let offer = shares[index]
                .0
                .checked_div(counted)
                .and_then(|fraction| fraction.checked_mul(left))
                .ok_or_else(overflow)?;
            offers.push((index, offer));
        }
        let full: HashSet<usize> = offers
            .iter()
            .filter(|(index, offer)| shares[*index].1 <= *offer)
            .map(|(index, _)| *index)
            .collect();
        if full.is_empty() {
            for (index, offer) in offers {
                paid[index] = offer;
            }
            break;
        }
        for &index in &full {
            paid[index] = shares[index].1;
        }
        for &index in &full {
            left -= shares[index].1;
        }
        sharing.retain(|index| !full.contains(index));
    }
    Ok(paid)
}

pub(super) fn add(left: Decimal, right: Decimal) -> Result<Decimal> {
    left.checked_add(right).ok_or_else(overflow)
}

pub(super) fn overflow() -> Error {
    invalid_input("recovery amounts are too large")
}

fn index_ids<'a>(
    what: &str,
    ids: impl Iterator<Item = &'a String>,
) -> Result<HashMap<&'a str, usize>> {
    let mut index = HashMap::new();
    for (position, id) in ids.enumerate() {
        if id.trim().is_empty() {
            return Err(invalid_input(format!("{what} id must not be blank")));
        }
        if index.insert(id.as_str(), position).is_some() {
            return Err(invalid_input(format!("duplicate {what} id '{id}'")));
        }
    }
    Ok(index)
}
