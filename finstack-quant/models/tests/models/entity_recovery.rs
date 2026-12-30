//! Recoveries on claims against groups of legal entities.
//!
//! Expected amounts in the named cases are worked by hand in the comments.
//! `entity_recovery.json` comes from
//! `goldens/generators/academic/entity_recovery_reference.py`.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_models::credit::entity_recovery::{
    ClaimLien, ClaimObligor, CollateralPool, EntityClaim, EntityRecovery, IntercompanyClaim,
    RecoveryEntity, RecoverySourceKind, RecoveryStructure, entity_recovery,
};

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("amount")
}

fn entity(id: &str, assets: f64, owner: Option<&str>) -> RecoveryEntity {
    RecoveryEntity {
        id: id.into(),
        assets: usd(assets),
        administrative_cost: None,
        owner: owner.map(Into::into),
    }
}

fn owes(entity: &str, rank: u32) -> ClaimObligor {
    ClaimObligor {
        entity: entity.into(),
        rank,
        cap: None,
    }
}

fn claim(id: &str, amount: f64, obligors: Vec<ClaimObligor>) -> EntityClaim {
    EntityClaim {
        id: id.into(),
        amount: usd(amount),
        liens: vec![],
        obligors,
    }
}

fn loan(id: &str, lender: &str, borrower: &str, amount: f64) -> IntercompanyClaim {
    IntercompanyClaim {
        id: id.into(),
        lender: lender.into(),
        borrower: borrower.into(),
        amount: usd(amount),
        rank: 1,
    }
}

fn group(entities: Vec<RecoveryEntity>, claims: Vec<EntityClaim>) -> RecoveryStructure {
    RecoveryStructure {
        entities,
        pools: vec![],
        claims,
        intercompany: vec![],
    }
}

fn solve(structure: &RecoveryStructure) -> EntityRecovery {
    entity_recovery(structure).expect("recoveries")
}

fn recovered(result: &EntityRecovery) -> Vec<f64> {
    result
        .claims
        .iter()
        .map(|row| row.recovered.amount())
        .collect()
}

fn sources(result: &EntityRecovery, claim: usize) -> Vec<f64> {
    result.claims[claim]
        .sources
        .iter()
        .map(|source| source.amount.amount())
        .collect()
}

#[test]
fn holding_company_creditors_wait_for_the_operating_company() {
    // OpCo pays its own 80 loan from 100. Its surplus of 20 joins HoldCo's 10.
    let result = solve(&group(
        vec![
            entity("HoldCo", 10.0, None),
            entity("OpCo", 100.0, Some("HoldCo")),
        ],
        vec![
            claim("loan", 80.0, vec![owes("OpCo", 1)]),
            claim("notes", 50.0, vec![owes("HoldCo", 1)]),
        ],
    ));
    assert_eq!(recovered(&result), [80.0, 30.0]);
    assert_eq!(result.claims[1].recovery_rate, Some(0.6));
    assert_eq!(result.claims[1].shortfall, usd(20.0));
    assert_eq!(result.total_recovered, usd(110.0));
    assert_eq!(result.outside_equity, usd(0.0));
    assert_eq!(result.entities[0].received, usd(20.0));
    assert_eq!(result.entities[1].surplus, usd(20.0));
}

#[test]
fn a_guaranteed_claim_counts_in_full_at_each_obligor() {
    // A splits 100 between two claims of 100. The guaranteed claim still counts
    // at 100 at B, so it shares B's 90 equally and collects 95 in total.
    let mut structure = group(
        vec![entity("A", 100.0, None), entity("B", 90.0, None)],
        vec![
            claim("guaranteed", 100.0, vec![owes("A", 1), owes("B", 1)]),
            claim("at A", 100.0, vec![owes("A", 1)]),
            claim("at B", 100.0, vec![owes("B", 1)]),
        ],
    );
    let result = solve(&structure);
    assert_eq!(recovered(&result), [95.0, 50.0, 45.0]);
    assert_eq!(sources(&result, 0), [50.0, 45.0]);

    // Capped at 20, the guarantee takes 20 of 120: 15 of B's 90.
    structure.claims[0].obligors[1].cap = Some(usd(20.0));
    let result = solve(&structure);
    assert_eq!(recovered(&result), [65.0, 50.0, 75.0]);
}

#[test]
fn a_secured_claim_is_unsecured_for_its_deficiency_at_the_pledging_entity_only() {
    // The pool nets 40 after a 20% haircut. A has 100 less 10 of cost for the
    // deficiency of 60 and a claim of 90, which take 36 and 54. B never pledged
    // anything, so there the claim counts at 100, but only 24 is still owed.
    let mut structure = group(
        vec![entity("A", 100.0, None), entity("B", 60.0, None)],
        vec![
            claim("secured", 100.0, vec![owes("A", 1), owes("B", 1)]),
            claim("at A", 90.0, vec![owes("A", 1)]),
            claim("at B", 100.0, vec![owes("B", 1)]),
        ],
    );
    structure.entities[0].administrative_cost = Some(usd(10.0));
    structure.pools.push(CollateralPool {
        id: "plant".into(),
        entity: "A".into(),
        value: usd(50.0),
        haircut: 0.2,
    });
    structure.claims[0].liens.push(ClaimLien {
        pool: "plant".into(),
        rank: 1,
    });
    let result = solve(&structure);
    assert_eq!(recovered(&result), [100.0, 54.0, 36.0]);
    assert_eq!(sources(&result, 0), [40.0, 36.0, 24.0]);
    assert_eq!(
        result.claims[0].sources[0].kind,
        RecoverySourceKind::Collateral
    );
    assert_eq!(result.entities[0].administrative_cost, usd(10.0));
    assert_eq!(result.distributable_value, usd(200.0));
}

#[test]
fn liens_rank_on_a_pool_and_its_surplus_goes_to_the_entity_that_owns_it() {
    // First lien 50, second lien 30 and 20 of surplus for the entity's own claim.
    let mut structure = group(
        vec![entity("A", 0.0, None)],
        vec![
            claim("second", 30.0, vec![]),
            claim("unsecured", 60.0, vec![owes("A", 1)]),
            claim("first", 50.0, vec![]),
        ],
    );
    structure.pools.push(CollateralPool {
        id: "plant".into(),
        entity: "A".into(),
        value: usd(100.0),
        haircut: 0.0,
    });
    for (index, rank) in [(0, 2), (2, 1)] {
        structure.claims[index].liens.push(ClaimLien {
            pool: "plant".into(),
            rank,
        });
    }
    let result = solve(&structure);
    assert_eq!(recovered(&result), [30.0, 20.0, 50.0]);
    assert_eq!(result.entities[0].assets, usd(20.0));
}

#[test]
fn a_double_dip_doubles_the_new_lenders_claim() {
    // One company with 600m of assets, 800m of old debt and 200m of new debt pays
    // 60% to both.
    let single = solve(&group(
        vec![entity("Company", 600e6, None)],
        vec![
            claim("old", 800e6, vec![owes("Company", 1)]),
            claim("new", 200e6, vec![owes("Company", 1)]),
        ],
    ));
    assert_eq!(recovered(&single), [480e6, 120e6]);

    // The new debt is issued by a finance subsidiary, which lends the 200m on to
    // the company, and the company guarantees it. 1,200m of claims now share
    // 600m: 50% each. The new lenders collect 100m on both dips.
    let mut structure = group(
        vec![
            entity("Company", 600e6, None),
            entity("Finance", 0.0, Some("Company")),
        ],
        vec![
            claim("old", 800e6, vec![owes("Company", 1)]),
            claim("new", 200e6, vec![owes("Finance", 1), owes("Company", 1)]),
        ],
    );
    structure
        .intercompany
        .push(loan("proceeds", "Finance", "Company", 200e6));
    let double = solve(&structure);
    assert_eq!(recovered(&double), [400e6, 200e6]);
    assert_eq!(sources(&double, 1), [100e6, 100e6]);
    assert_eq!(double.intercompany[0].recovered, usd(100e6));
}

#[test]
fn intercompany_loans_may_run_in_a_circle() {
    // With x paid by B to A and y by A to B: y = (100 + x) * 60/160 and
    // x = (50 + y) / 2, so x = 700/13 = 53.846 and y = 750/13 = 57.692.
    let mut structure = group(
        vec![entity("A", 100.0, None), entity("B", 50.0, None)],
        vec![
            claim("at A", 100.0, vec![owes("A", 1)]),
            claim("at B", 100.0, vec![owes("B", 1)]),
        ],
    );
    structure.intercompany = vec![
        loan("A lent", "A", "B", 100.0),
        loan("B lent", "B", "A", 60.0),
    ];
    let result = solve(&structure);
    assert_eq!(recovered(&result), [96.15, 53.85]);
    // A has 100 + x and pays y + 96.15. To the cent that needs y - x = 3.85, and the
    // closest pair is 53.84 and 57.69: 53.85 would not balance.
    assert_eq!(result.intercompany[0].recovered, usd(53.84));
    assert_eq!(result.intercompany[1].recovered, usd(57.69));
    assert_balanced(&result, "circle");
}

#[test]
fn one_entity_pays_by_rank_and_keeps_every_cent() {
    // 100 shared equally by three claims leaves one cent over. It goes to the
    // first id in alphabetical order.
    let thirds = solve(&group(
        vec![entity("A", 100.0, None)],
        ["c", "a", "b"]
            .map(|id| claim(id, 50.0, vec![owes("A", 1)]))
            .into(),
    ));
    assert_eq!(recovered(&thirds), [33.33, 33.34, 33.33]);

    // A surplus is equity, and a zero claim has no recovery rate.
    let surplus = solve(&group(
        vec![entity("A", 75.0, None)],
        vec![
            claim("senior", 20.0, vec![owes("A", 1)]),
            claim("junior", 30.0, vec![owes("A", 2)]),
            claim("nothing", 0.0, vec![owes("A", 2)]),
        ],
    ));
    assert_eq!(recovered(&surplus), [20.0, 30.0, 0.0]);
    assert_eq!(surplus.outside_equity, usd(25.0));
    assert_eq!(surplus.claims[2].recovery_rate, None);
}

/// Every claim's sources, every entity's cash and the group total add up exactly.
fn assert_balanced(result: &EntityRecovery, what: &str) {
    let sum = |amounts: Vec<Money>| usd(0.0).checked_sum_exact(amounts).expect("sum");
    for row in &result.claims {
        let paid = sum(row.sources.iter().map(|source| source.amount).collect());
        assert_eq!(paid, row.recovered, "{what}: claim {}", row.id);
    }
    for row in &result.entities {
        let uses = sum(vec![
            row.administrative_cost,
            row.paid_to_creditors,
            row.paid_intercompany,
            row.surplus,
        ]);
        let has = sum(vec![row.assets, row.received]);
        assert_eq!(has, uses, "{what}: entity {}", row.id);
    }
}

/// Two entities with one cent each. Half cents from both must not become a whole
/// cent twice at one of them.
#[test]
fn no_entity_pays_a_cent_it_does_not_have() {
    let cents = || vec![entity("A", 0.01, None), entity("B", 0.01, None)];
    let both = solve(&group(
        cents(),
        ["one", "two"]
            .map(|id| claim(id, 0.01, vec![owes("A", 1), owes("B", 1)]))
            .into(),
    ));
    assert_eq!(recovered(&both), [0.01, 0.01]);
    assert_balanced(&both, "shared obligors");

    // Thirds of a cent: one claim on each entity gets it, and it is the first.
    let thirds = solve(&group(
        cents(),
        [
            ("a", "A"),
            ("b", "A"),
            ("c", "A"),
            ("d", "B"),
            ("e", "B"),
            ("f", "B"),
        ]
        .map(|(id, obligor)| claim(id, 1.0, vec![owes(obligor, 1)]))
        .into(),
    ));
    assert_eq!(recovered(&thirds), [0.01, 0.0, 0.0, 0.01, 0.0, 0.0]);
    assert_balanced(&thirds, "separate obligors");
}

#[derive(serde::Deserialize)]
struct ReferenceCase {
    group: ReferenceGroup,
    expected: Expected,
}

#[derive(serde::Deserialize)]
struct Expected {
    claims: Vec<String>,
    intercompany: Vec<String>,
    outside_equity: String,
    costs: String,
}

#[derive(serde::Deserialize)]
struct ReferenceGroup {
    entities: Vec<ReferenceEntity>,
    pools: Vec<ReferencePool>,
    claims: Vec<ReferenceClaim>,
    intercompany: Vec<ReferenceLoan>,
}

#[derive(serde::Deserialize)]
struct ReferenceEntity {
    id: String,
    assets: f64,
    cost: f64,
    owner: Option<String>,
}

#[derive(serde::Deserialize)]
struct ReferencePool {
    id: String,
    entity: String,
    value: f64,
}

#[derive(serde::Deserialize)]
struct ReferenceClaim {
    id: String,
    amount: f64,
    liens: Vec<ClaimLien>,
    obligors: Vec<ReferenceObligor>,
}

#[derive(serde::Deserialize)]
struct ReferenceObligor {
    entity: String,
    rank: u32,
    cap: Option<f64>,
}

#[derive(serde::Deserialize)]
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

fn references() -> Vec<ReferenceCase> {
    serde_json::from_str(include_str!("../fixtures/entity_recovery.json")).expect("references")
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
    for (index, case) in references().into_iter().enumerate() {
        let structure = case.group.structure();
        let result = solve(&structure);
        for (row, expected) in result.claims.iter().zip(&case.expected.claims) {
            near(row.recovered, expected, format!("group {index} {}", row.id));
            assert!(row.recovered.amount_decimal() <= row.amount.amount_decimal());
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
        assert_balanced(&result, &format!("group {index}"));
        // Nothing is lost to rounding.
        assert_eq!(
            result
                .total_recovered
                .checked_sum_exact([costs, result.outside_equity])
                .expect("total"),
            result.distributable_value
        );
    }
}

#[test]
fn the_order_of_the_inputs_changes_nothing() {
    for case in references() {
        let structure = case.group.structure();
        let mut reversed = structure.clone();
        reversed.entities.reverse();
        reversed.pools.reverse();
        reversed.claims.reverse();
        reversed.intercompany.reverse();
        let forward = solve(&structure);
        let mut backward = solve(&reversed);
        backward.entities.reverse();
        backward.claims.reverse();
        backward.intercompany.reverse();
        assert_eq!(forward, backward);
    }
}

#[test]
fn invalid_structures_name_the_item() {
    let valid = || {
        group(
            vec![entity("A", 100.0, None), entity("B", 10.0, Some("A"))],
            vec![claim("notes", 50.0, vec![owes("A", 1)])],
        )
    };
    let rejects = |edit: &dyn Fn(&mut RecoveryStructure), message: &str| {
        let mut structure = valid();
        edit(&mut structure);
        let error = entity_recovery(&structure)
            .expect_err("invalid structure")
            .to_string();
        assert!(error.contains(message), "{error}");
    };
    rejects(&|s| s.entities.clear(), "at least one entity");
    rejects(
        &|s| s.entities[1].id = " ".into(),
        "entity id must not be blank",
    );
    rejects(
        &|s| s.entities[1].id = "A".into(),
        "duplicate entity id 'A'",
    );
    rejects(
        &|s| s.entities[0].owner = Some("B".into()),
        "'A' owns itself",
    );
    rejects(
        &|s| s.entities[1].owner = Some("C".into()),
        "unknown entity 'C'",
    );
    rejects(
        &|s| s.entities[1].assets = usd(-1.0),
        "assets of 'B' cannot be negative",
    );
    rejects(
        &|s| s.claims[0].amount = Money::from((1_i64, Currency::EUR)),
        "amount of 'notes' is in EUR",
    );
    rejects(
        &|s| s.claims[0].obligors.clear(),
        "'notes' needs a lien or an obligor",
    );
    rejects(
        &|s| s.claims[0].obligors.push(owes("A", 2)),
        "'notes' names the same pool or entity twice",
    );
    rejects(
        &|s| {
            s.claims[0].liens.push(ClaimLien {
                pool: "plant".into(),
                rank: 1,
            });
        },
        "unknown pool 'plant'",
    );
    rejects(
        &|s| {
            s.pools.push(CollateralPool {
                id: "plant".into(),
                entity: "A".into(),
                value: usd(1.0),
                haircut: 1.1,
            });
        },
        "haircut of pool 'plant'",
    );
    rejects(
        &|s| s.intercompany.push(loan("self", "A", "A", 1.0)),
        "'self' has the same lender and borrower",
    );
}
