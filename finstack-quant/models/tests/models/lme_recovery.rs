//! Liability management exercises, compared with amounts worked out by hand.

use finstack_quant_core::{currency::Currency, money::Money};
use finstack_quant_models::credit::entity_recovery::{
    ClaimLien, ClaimObligor, CollateralPool, EntityClaim, IntercompanyClaim, RecoveryEntity,
    RecoveryStructure,
};
use finstack_quant_models::credit::lme_recovery::{
    LmeRecovery, LmeStep, UptierExchange, lme_recovery,
};

fn usd(amount: i64) -> Money {
    Money::from((amount, Currency::USD))
}

fn owes(entity: &str, rank: u32) -> ClaimObligor {
    ClaimObligor {
        entity: entity.into(),
        rank,
        cap: None,
    }
}

fn claim(id: &str, amount: i64, obligors: Vec<ClaimObligor>) -> EntityClaim {
    EntityClaim {
        id: id.into(),
        amount: usd(amount),
        liens: vec![],
        obligors,
    }
}

fn entity(id: &str, assets: i64) -> RecoveryEntity {
    RecoveryEntity {
        id: id.into(),
        assets: usd(assets),
        administrative_cost: None,
        owner: None,
    }
}

/// A 100 loan secured by a brand worth 50, 100 of notes, and 30 of other assets.
fn secured_borrower() -> RecoveryStructure {
    let mut loan = claim("loan", 100, vec![owes("OpCo", 1)]);
    loan.liens = vec![ClaimLien {
        pool: "brand".into(),
        rank: 1,
    }];
    RecoveryStructure {
        entities: vec![entity("OpCo", 30)],
        pools: vec![CollateralPool {
            id: "brand".into(),
            entity: "OpCo".into(),
            value: usd(50),
            haircut: 0.0,
        }],
        claims: vec![loan, claim("notes", 100, vec![owes("OpCo", 1)])],
        intercompany: vec![],
    }
}

fn exchange(claim: &str, participation: f64, rate: f64, new_claim: &str) -> UptierExchange {
    UptierExchange {
        claim: claim.into(),
        participation,
        exchange_rate: rate,
        new_claim: new_claim.into(),
    }
}

/// Id, recovery before and recovery after of every claim.
fn rows(result: &LmeRecovery) -> Vec<(&str, Money, Money)> {
    result
        .claims
        .iter()
        .map(|row| (row.id.as_str(), row.recovered_before, row.recovered_after))
        .collect()
}

/// Before: the brand pays 50 and the other 30 are shared by a deficiency of 50 and
/// the notes, 10 and 20. After: the new lenders take 20 of the brand's 50, the rest
/// reaches OpCo as equity, and two equal claims share 60.
#[test]
fn a_drop_down_releases_the_lien_and_ranks_new_lenders_ahead() {
    let result = lme_recovery(
        &secured_borrower(),
        &[
            LmeStep::DropDown {
                from: "OpCo".into(),
                to: "Unrestricted".into(),
                assets: None,
                pools: vec!["brand".into()],
            },
            LmeStep::NewDebt {
                claim: claim("new loan", 20, vec![owes("Unrestricted", 1)]),
                borrower: "Unrestricted".into(),
                cash_kept: usd(0),
            },
        ],
    )
    .expect("drop-down");
    assert_eq!(
        rows(&result),
        [
            ("loan", usd(60), usd(30)),
            ("notes", usd(20), usd(30)),
            ("new loan", usd(0), usd(20)),
        ]
    );
    let added = &result.structure.entities[1];
    assert_eq!(added.owner.as_deref(), Some("OpCo"));
    assert_eq!(result.claims[2].original, None);
    assert_eq!(
        result.claims[0].change,
        Money::from((-30_i64, Currency::USD))
    );
}

/// 15 of OpCo's own 30 move to a company outside its ownership with 40 of debt. The
/// other 15 are shared by the deficiency of 50 and the notes, 5 and 10.
#[test]
fn a_drop_down_can_move_part_of_the_other_assets() {
    let mut borrower = secured_borrower();
    borrower.entities.push(entity("Sister", 0));
    borrower
        .claims
        .push(claim("sister debt", 40, vec![owes("Sister", 1)]));
    let result = lme_recovery(
        &borrower,
        &[LmeStep::DropDown {
            from: "OpCo".into(),
            to: "Sister".into(),
            assets: Some(usd(15)),
            pools: vec![],
        }],
    )
    .expect("drop-down");
    assert_eq!(
        rows(&result),
        [
            ("loan", usd(60), usd(55)),
            ("notes", usd(20), usd(10)),
            ("sister debt", usd(0), usd(15)),
        ]
    );
}

/// 60 of assets, a 100 loan and a 50 intercompany loan of the same rank from a
/// company without creditors: the loan recovers 40. After 60% exchange at 90%, the
/// new 54 come first and the other 6 are shared by 40 and 50.
#[test]
fn an_uptier_moves_everyone_else_down() {
    let mut borrower = secured_borrower();
    borrower.pools.clear();
    borrower.entities[0].assets = usd(60);
    borrower.entities.push(entity("Lender", 0));
    borrower.claims = vec![claim("loan", 100, vec![owes("OpCo", 1)])];
    borrower.intercompany = vec![IntercompanyClaim {
        id: "loan to OpCo".into(),
        lender: "Lender".into(),
        borrower: "OpCo".into(),
        amount: usd(50),
        rank: 1,
    }];
    let result = lme_recovery(
        &borrower,
        &[LmeStep::Uptier {
            exchanges: vec![exchange("loan", 0.6, 0.9, "first-out loan")],
        }],
    )
    .expect("uptier");
    let holdouts = Money::from_decimal_str("2.67", Currency::USD).expect("money");
    assert_eq!(
        rows(&result),
        [
            ("loan", usd(16), holdouts),
            ("first-out loan", usd(24), usd(54)),
        ]
    );
    let first_out = &result.claims[1];
    assert_eq!(first_out.original.as_deref(), Some("loan"));
    assert_eq!(first_out.amount_before, usd(60));
    assert_eq!(first_out.amount_after, usd(54));
    assert_eq!(result.structure.intercompany[0].rank, 2);
}

/// Loans of rank 1 and 2 exchange into claims that share rank 1. All of the junior
/// loan takes part, so it disappears.
#[test]
fn exchanges_of_one_uptier_share_the_new_rank() {
    let mut borrower = secured_borrower();
    borrower.pools.clear();
    borrower.entities[0].assets = usd(90);
    borrower.claims = vec![
        claim("senior", 100, vec![owes("OpCo", 1)]),
        claim("junior", 100, vec![owes("OpCo", 2)]),
    ];
    let result = lme_recovery(
        &borrower,
        &[LmeStep::Uptier {
            exchanges: vec![
                exchange("senior", 0.5, 1.0, "new A"),
                exchange("junior", 1.0, 0.5, "new B"),
            ],
        }],
    )
    .expect("uptier");
    assert_eq!(
        rows(&result),
        [
            ("senior", usd(45), usd(0)),
            ("new A", usd(45), usd(45)),
            ("new B", usd(0), usd(45)),
        ]
    );
}

/// 600 of assets and 800 of old debt. The new 200 are spent before the default: with
/// 1,200 of claims each pays 50%, and the new lenders collect twice.
#[test]
fn a_double_dip_reaches_the_borrower_twice() {
    let borrower = RecoveryStructure {
        entities: vec![entity("Company", 600)],
        pools: vec![],
        claims: vec![claim("old", 800, vec![owes("Company", 1)])],
        intercompany: vec![],
    };
    let double_dip = |cash_kept: i64| LmeStep::DoubleDip {
        claim: "new".into(),
        amount: usd(200),
        finance_entity: "Finance".into(),
        owner: Some("Company".into()),
        borrower: "Company".into(),
        loan_rank: 1,
        guarantors: vec![owes("Company", 1)],
        cash_kept: usd(cash_kept),
    };
    let spent = lme_recovery(&borrower, &[double_dip(0)]).expect("double dip");
    assert_eq!(
        rows(&spent),
        [("old", usd(600), usd(400)), ("new", usd(0), usd(200))]
    );
    // With the cash still there, the loan pays 75%, the guarantee the last 50 and
    // the old debt is no worse off.
    let kept = lme_recovery(&borrower, &[double_dip(200)]).expect("double dip");
    assert_eq!(
        rows(&kept),
        [("old", usd(600), usd(600)), ("new", usd(0), usd(200))]
    );
}

/// 0.016 counts as 0.02, as it does without an exercise, and 99% of that is 0.02.
#[test]
fn a_claim_below_a_cent_is_rounded_before_it_is_split() {
    let money = |amount: &str| Money::from_decimal_str(amount, Currency::USD).expect("money");
    let mut borrower = secured_borrower();
    borrower.claims[0].amount = money("0.016");
    borrower.claims[0].obligors[0].cap = Some(money("0.016"));
    let result = lme_recovery(
        &borrower,
        &[LmeStep::Uptier {
            exchanges: vec![exchange("loan", 0.99, 1.0, "new")],
        }],
    )
    .expect("uptier");
    assert_eq!(result.claims[0].amount_after, usd(0));
    assert_eq!(result.claims[2].amount_before, money("0.02"));
    assert_eq!(result.claims[2].amount_after, money("0.02"));
    assert_eq!(result.claims[2].change, usd(0));
}

#[test]
fn a_guarantee_cap_is_shared_by_the_exchanged_part() {
    let mut borrower = secured_borrower();
    borrower.claims[0].obligors[0].cap = Some(usd(80));
    let result = lme_recovery(
        &borrower,
        &[LmeStep::Uptier {
            exchanges: vec![exchange("loan", 0.25, 1.0, "new")],
        }],
    )
    .expect("uptier");
    let caps: Vec<_> = result
        .structure
        .claims
        .iter()
        .map(|claim| claim.obligors[0].cap)
        .collect();
    assert_eq!(caps, [Some(usd(60)), None, Some(usd(20))]);
}

#[test]
fn steps_that_do_not_fit_the_group_are_rejected() {
    let uptier = |exchanges| LmeStep::Uptier { exchanges };
    let drop_down = |to: &str, assets: i64, pools: &[&str]| LmeStep::DropDown {
        from: "OpCo".into(),
        to: to.into(),
        assets: Some(usd(assets)),
        pools: pools.iter().map(ToString::to_string).collect(),
    };
    let new_debt = |borrower: &str, kept: i64| LmeStep::NewDebt {
        claim: claim("new", 10, vec![owes("OpCo", 1)]),
        borrower: borrower.into(),
        cash_kept: usd(kept),
    };
    for (steps, expected) in [
        (vec![], "at least one step"),
        (vec![uptier(vec![])], "at least one exchange"),
        (
            vec![uptier(vec![exchange("other", 0.5, 1.0, "new")])],
            "'other'",
        ),
        (
            vec![uptier(vec![exchange("loan", 0.0, 1.0, "new")])],
            "participation",
        ),
        (
            vec![uptier(vec![exchange("loan", 1.1, 1.0, "new")])],
            "participation",
        ),
        (
            vec![uptier(vec![exchange("loan", 0.5, f64::NAN, "new")])],
            "exchange_rate",
        ),
        (
            vec![uptier(vec![exchange("loan", 0.5, 1.0, "notes")])],
            "duplicate claim",
        ),
        (
            vec![uptier(vec![
                exchange("loan", 0.5, 1.0, "a"),
                exchange("loan", 0.5, 1.0, "b"),
            ])],
            "twice",
        ),
        (
            vec![uptier(vec![exchange("loan", 1.0, 1.0, "loan")])],
            "duplicate claim",
        ),
        (
            vec![uptier(vec![
                exchange("loan", 1.0, 1.0, "new"),
                exchange("notes", 1.0, 1.0, "new"),
            ])],
            "duplicate claim",
        ),
        (
            vec![
                uptier(vec![exchange("loan", 1.0, 1.0, "new loan")]),
                uptier(vec![exchange("notes", 1.0, 1.0, "loan")]),
            ],
            "duplicate claim",
        ),
        (vec![drop_down("OpCo", 1, &[])], "itself"),
        (vec![drop_down("New", 31, &[])], "between zero"),
        (vec![drop_down("New", 0, &["plant"])], "'plant'"),
        (vec![new_debt("Other", 0)], "'Other'"),
        (vec![new_debt("OpCo", 11)], "cash_kept"),
    ] {
        let error = lme_recovery(&secured_borrower(), &steps)
            .expect_err(expected)
            .to_string();
        assert!(error.contains(expected), "{expected}: {error}");
    }
}
