//! Recoveries of random groups of legal entities against an independent
//! calculation, `goldens/generators/academic/entity_recovery_reference.py`.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_models::credit::entity_recovery::{
    ClaimLien, ClaimObligor, CollateralPool, EntityClaim, IntercompanyClaim, RecoveryEntity,
    RecoveryStructure, entity_recovery,
};
use serde::Deserialize;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("amount")
}

#[derive(Deserialize)]
struct ReferenceCase {
    group: ReferenceGroup,
    expected: Expected,
}

#[derive(Deserialize)]
struct Expected {
    claims: Vec<String>,
    intercompany: Vec<String>,
    outside_equity: String,
    costs: String,
}

#[derive(Deserialize)]
struct ReferenceGroup {
    entities: Vec<ReferenceEntity>,
    pools: Vec<ReferencePool>,
    claims: Vec<ReferenceClaim>,
    intercompany: Vec<ReferenceLoan>,
}

#[derive(Deserialize)]
struct ReferenceEntity {
    id: String,
    assets: f64,
    cost: f64,
    owner: Option<String>,
}

#[derive(Deserialize)]
struct ReferencePool {
    id: String,
    entity: String,
    value: f64,
}

#[derive(Deserialize)]
struct ReferenceClaim {
    id: String,
    amount: f64,
    liens: Vec<ClaimLien>,
    obligors: Vec<ReferenceObligor>,
}

#[derive(Deserialize)]
struct ReferenceObligor {
    entity: String,
    rank: u32,
    cap: Option<f64>,
}

#[derive(Deserialize)]
struct ReferenceLoan {
    id: String,
    lender: String,
    borrower: String,
    amount: f64,
    rank: u32,
}

impl ReferenceGroup {
    fn structure(self) -> RecoveryStructure {
        RecoveryStructure {
            entities: self
                .entities
                .into_iter()
                .map(|item| RecoveryEntity {
                    id: item.id,
                    assets: usd(item.assets),
                    administrative_cost: Some(usd(item.cost)),
                    owner: item.owner,
                })
                .collect(),
            pools: self
                .pools
                .into_iter()
                .map(|item| CollateralPool {
                    id: item.id,
                    entity: item.entity,
                    value: usd(item.value),
                    haircut: 0.0,
                })
                .collect(),
            claims: self
                .claims
                .into_iter()
                .map(|item| EntityClaim {
                    id: item.id,
                    amount: usd(item.amount),
                    liens: item.liens,
                    obligors: item
                        .obligors
                        .into_iter()
                        .map(|obligor| ClaimObligor {
                            entity: obligor.entity,
                            rank: obligor.rank,
                            cap: obligor.cap.map(usd),
                        })
                        .collect(),
                })
                .collect(),
            intercompany: self
                .intercompany
                .into_iter()
                .map(|item| IntercompanyClaim {
                    id: item.id,
                    lender: item.lender,
                    borrower: item.borrower,
                    amount: usd(item.amount),
                    rank: item.rank,
                })
                .collect(),
        }
    }
}

#[test]
fn random_groups_match_the_independent_references() {
    // Within two cents: a claim sums payments that are each rounded to a cent.
    let near = |actual: Money, expected: &str, what: String| {
        let expected: f64 = expected.parse().expect("number");
        assert!(
            (actual.amount() - expected).abs() <= 0.02,
            "{what}: {actual} against {expected}"
        );
    };
    let references: Vec<ReferenceCase> =
        serde_json::from_str(include_str!("../../../data/models/entity_recovery.json"))
            .expect("references");
    for (index, case) in references.into_iter().enumerate() {
        let structure = case.group.structure();
        let result = entity_recovery(&structure).expect("recoveries");
        for (row, expected) in result.claims.iter().zip(&case.expected.claims) {
            near(row.recovered, expected, format!("group {index} {}", row.id));
        }
        for (row, expected) in result.intercompany.iter().zip(&case.expected.intercompany) {
            near(row.recovered, expected, format!("group {index} {}", row.id));
        }
        near(
            result.outside_equity,
            &case.expected.outside_equity,
            format!("group {index} equity"),
        );
        let costs = usd(0.0)
            .checked_sum_exact(result.entities.iter().map(|row| row.administrative_cost))
            .expect("costs");
        near(costs, &case.expected.costs, format!("group {index} costs"));
    }
}
