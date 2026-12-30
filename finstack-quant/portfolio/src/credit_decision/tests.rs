use super::*;
use finstack_quant_core::currency::Currency;
use time::macros::date;

fn study() -> CreditAllocationSpec {
    let as_of = date!(2026 - 12 - 14);
    let facility = |id: &str, funded: f64, max_funded: f64| CreditOpportunity {
        id: id.into(),
        parent: "group".into(),
        sector: "industrial".into(),
        rating: "BB".into(),
        as_of,
        funded,
        min_funded: funded,
        max_funded,
        minimum_ticket: 0.0,
        commitment_ratio: 1.0,
        duration: 2.0,
        return_before_loss: 0.08,
        expected_loss: 0.01,
        stress_loss: 0.10,
        trade_cost: 0.001,
    };
    CreditAllocationSpec {
        as_of,
        base_currency: Currency::USD,
        horizon_months: 12,
        capital: 100_000_000.0,
        cash_return: 0.02,
        limits: CreditMandate {
            cash_floor: 0.0,
            parent_cap: 0.1,
            sector_cap: 1.0,
            rating_cap: 1.0,
            turnover_cap: 1.0,
            loss_limit: 1_000_000.0,
            stress_limit: 950_000.0,
            committed_limit: 100_000_000.0,
            duration_limit: 10.0,
        },
        positions: vec![
            facility("A", 8_000_000.0, 8_000_000.0),
            facility("B", 0.0, 5_000_000.0),
        ],
    }
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-8, "{actual} != {expected}");
}

#[test]
fn incremental_stress_capacity_and_costs() {
    let spec = study();
    let result = credit_allocation(&spec).unwrap();
    assert_eq!(result.action, CreditAction::Buy);
    assert_eq!(result.position_id, "B");
    assert_eq!(result.binding_limits, ["stress_limit"]);
    close(result.amount, 1_500_000.0);
    close(result.before.net_return, 2_400_000.0);
    close(result.after.trade_cost, 1_500.0);
    close(result.incremental_return, 73_500.0);
    close(result.after.net_return, 2_473_500.0);
    close(result.after.cash, 90_500_000.0);
    close(result.after.expected_loss, 95_000.0);
    close(result.after.stress_loss, 950_000.0);
    close(result.after.positions[1].stress_loss, 150_000.0);
    close(result.after.positions[1].weight, 0.015);
    close(result.after.turnover, 0.015);
    close(result.after.duration, 0.19);
    close(result.after.positions[0].parent_room, 500_000.0);
    close(result.after.positions[1].parent_room, 500_000.0);
    let wire = serde_json::to_string(&result).unwrap();
    let restored: CreditAllocation = serde_json::from_str(&wire).unwrap();
    close(restored.amount, result.amount);

    use finstack_quant_core::table::TableColumnData;
    let tickets = result.to_ticket_table().unwrap();
    let column = |table: &finstack_quant_core::table::TableEnvelope, name: &str| {
        table.column(name).expect(name).data.clone()
    };
    assert_eq!(tickets.get_row_count(), 1 + result.alternatives.len());
    assert_eq!(
        column(&tickets, "position_id"),
        TableColumnData::String(
            std::iter::once(result.position_id.clone())
                .chain(result.alternatives.iter().map(|t| t.position_id.clone()))
                .collect()
        )
    );
    let TableColumnData::Boolean(selected) = column(&tickets, "selected") else {
        panic!("selected is boolean");
    };
    assert!(selected[0]);
    let TableColumnData::String(actions) = column(&tickets, "action") else {
        panic!("action is text");
    };
    assert_eq!(actions[0], "buy");
    let TableColumnData::String(limits) = column(&tickets, "binding_limits") else {
        panic!("binding_limits is text");
    };
    assert_eq!(limits[0], "stress_limit");

    let book = result.to_book_table().unwrap();
    assert_eq!(book.get_row_count(), 11);
    let TableColumnData::NullableFloat64(after) = column(&book, "after") else {
        panic!("after is numeric");
    };
    let TableColumnData::NullableFloat64(before) = column(&book, "before") else {
        panic!("before is numeric");
    };
    assert_eq!(after[0], Some(result.after.cash));
    assert_eq!(before[8], Some(result.before.net_return));
    assert_eq!(after[6], Some(result.after.stress_loss));

    let positions = result.to_position_table().unwrap();
    assert_eq!(
        positions.get_row_count(),
        result.before.positions.len() + result.after.positions.len()
    );
    let TableColumnData::Float64(room) = column(&positions, "parent_room") else {
        panic!("parent_room is numeric");
    };
    assert_eq!(room[3], result.after.positions[1].parent_room);
}

#[test]
fn pass_below_minimum_and_buy_at_exact_minimum() {
    let mut spec = study();
    spec.positions[1].minimum_ticket = 2_000_000.0;
    let pass = credit_allocation(&spec).unwrap();
    assert_eq!(pass.action, CreditAction::Pass);
    assert_eq!(pass.position_id, "B");
    close(pass.capacity, 1_500_000.0);
    close(pass.amount, 0.0);
    close(pass.before.net_return, pass.after.net_return);
    assert!(pass.binding_limits.contains(&"minimum_ticket".to_string()));
    spec.positions[1].minimum_ticket = 1_500_000.0;
    assert_eq!(credit_allocation(&spec).unwrap().action, CreditAction::Buy);
}

#[test]
fn rounded_stress_capacity_preserves_an_affordable_minimum_ticket() {
    let mut spec = study();
    spec.positions[1].stress_loss = 0.07;
    spec.positions[1].minimum_ticket = 1_000_000.0;
    spec.limits.stress_limit = 870_000.0;
    let buy = credit_allocation(&spec).unwrap();
    assert_eq!(buy.action, CreditAction::Buy);
    assert_eq!(buy.amount, spec.positions[1].minimum_ticket);
    assert_eq!(buy.capacity, buy.amount);
    assert_eq!(buy.binding_limits, ["stress_limit"]);
    close(buy.after.stress_loss, spec.limits.stress_limit);
    close(buy.after.cash, 91_000_000.0);

    // A one-cent shortfall in the loss allowance is economically real.
    spec.limits.stress_limit -= 0.01;
    let pass = credit_allocation(&spec).unwrap();
    assert_eq!(pass.action, CreditAction::Pass);
    assert!(pass.capacity < spec.positions[1].minimum_ticket);
    assert_eq!(pass.binding_limits, ["stress_limit", "minimum_ticket"]);
    close(pass.amount, 0.0);
    close(pass.after.stress_loss, pass.before.stress_loss);
}

#[test]
fn group_limits_aggregate_sibling_facilities_and_reject_duplicate_ids() {
    let mut spec = study();
    let mut second = spec.positions[0].clone();
    second.id = "C".into();
    second.funded = 1_000_000.0;
    second.min_funded = second.funded;
    second.max_funded = second.funded;
    spec.positions.push(second);
    spec.limits.stress_limit = 10_000_000.0;
    let buy = credit_allocation(&spec).unwrap();
    assert_eq!(buy.binding_limits, ["parent_cap"]);
    close(buy.amount, 1_000_000.0);
    spec.positions[2].id = "A".into();
    assert!(credit_allocation(&spec).is_err());
}

#[test]
fn capacity_respects_each_binding_limit() {
    let mut spec = study();
    let mut check = |limits: CreditMandate, key: &str| {
        spec.limits = limits;
        let result = credit_allocation(&spec).unwrap();
        assert_eq!(result.binding_limits, [key]);
        close(result.amount, 1_000_000.0);
    };
    check(
        CreditMandate {
            cash_floor: 91_000_000.0,
            ..study().limits
        },
        "cash_floor",
    );
    check(
        CreditMandate {
            sector_cap: 0.09,
            ..study().limits
        },
        "sector_cap",
    );
    check(
        CreditMandate {
            rating_cap: 0.09,
            ..study().limits
        },
        "rating_cap",
    );
    check(
        CreditMandate {
            turnover_cap: 0.01,
            ..study().limits
        },
        "turnover_cap",
    );
    check(
        CreditMandate {
            duration_limit: 0.18,
            ..study().limits
        },
        "duration_limit",
    );
    check(
        CreditMandate {
            loss_limit: 90_000.0,
            ..study().limits
        },
        "loss_limit",
    );
    check(
        CreditMandate {
            committed_limit: 9_000_000.0,
            ..study().limits
        },
        "committed_limit",
    );
}

#[test]
fn commitment_and_funded_economics_are_distinct() {
    let mut spec = study();
    spec.positions[1].commitment_ratio = 2.0;
    spec.limits.committed_limit = 10_000_000.0;
    let result = credit_allocation(&spec).unwrap();
    close(result.amount, 1_000_000.0);
    close(result.after.committed, 10_000_000.0);
    // USD 629k of income on USD 9m funded.
    close(result.after.funded_return.unwrap(), 0.06988888888888889);
    close(result.after.committed_return.unwrap(), 0.0629);
}

#[test]
fn trim_and_hold_compare_against_cash_after_costs() {
    let mut spec = study();
    spec.positions.truncate(1);
    let p = &mut spec.positions[0];
    p.return_before_loss = 0.01;
    p.min_funded = 0.0;
    let trim = credit_allocation(&spec).unwrap();
    assert_eq!(trim.action, CreditAction::Trim);
    close(trim.amount, 8_000_000.0);
    close(trim.after.cash, spec.capital);
    close(trim.incremental_return, 152_000.0);
    assert!(trim.after.funded_return.is_none());
    spec.positions[0].trade_cost = 0.025;
    assert_eq!(credit_allocation(&spec).unwrap().action, CreditAction::Hold);
}

#[test]
fn rank_mutually_exclusive_opportunities_and_resolve_ties_by_id() {
    let mut spec = study();
    let mut candidate = spec.positions[1].clone();
    candidate.id = "C".into();
    spec.positions.push(candidate);
    spec.positions.reverse();
    let tied = credit_allocation(&spec).unwrap();
    assert_eq!(tied.position_id, "B");
    assert_eq!(tied.alternatives[0].position_id, "C");
    close(tied.after.funded, 9_500_000.0);
    spec.positions[0].trade_cost = 0.0;
    let winner = credit_allocation(&spec).unwrap();
    assert_eq!(winner.position_id, "C");
    close(winner.alternatives[0].incremental_return, 73_500.0);
}

#[test]
fn cash_small_against_capital_still_meets_its_floor() {
    // One unit is left uninvested, exactly the floor.
    let mut spec = study();
    spec.capital = 1e15;
    spec.positions.truncate(1);
    let p = &mut spec.positions[0];
    p.funded = 999_999_999_999_999.0;
    p.min_funded = p.funded;
    p.max_funded = p.funded;
    let m = &mut spec.limits;
    m.cash_floor = 1.0;
    m.parent_cap = 1.0;
    m.loss_limit = 1e15;
    m.stress_limit = 1e15;
    m.committed_limit = 1e15;
    assert_eq!(credit_allocation(&spec).unwrap().before.cash, 1.0);
    spec.limits.cash_floor = 2.0;
    let error = credit_allocation(&spec).unwrap_err().to_string();
    assert!(error.contains("cash_floor"), "{error}");
}

#[test]
fn rounding_alone_cannot_create_room_or_expected_profit() {
    let mut spec = study();
    spec.positions[1].return_before_loss = 0.10;
    spec.positions[1].expected_loss = 0.08;
    spec.positions[1].trade_cost = 0.0;
    assert_eq!(credit_allocation(&spec).unwrap().action, CreditAction::Pass);

    let mut spec = study();
    spec.capital = 100.0;
    spec.positions[0].funded = 7.0;
    spec.positions[0].min_funded = 7.0;
    spec.positions[0].max_funded = 7.0;
    spec.limits.parent_cap = 0.07;
    let decision = credit_allocation(&spec).unwrap();
    assert_eq!(decision.action, CreditAction::Pass);
    close(decision.capacity, 0.0);
}

#[test]
fn no_stale_or_unclassified_positions_and_no_infeasible_start() {
    let mut spec = study();
    spec.positions[1].parent.clear();
    assert!(credit_allocation(&spec).is_err());
    let mut spec = study();
    spec.positions[1].as_of = date!(2026 - 12 - 13);
    assert!(credit_allocation(&spec).is_err());
    spec.positions[1].as_of = date!(2026 - 12 - 15);
    assert!(credit_allocation(&spec).is_err());
    let mut spec = study();
    spec.limits.stress_limit = 799_999.0;
    assert!(credit_allocation(&spec).is_err());
    let mut spec = study();
    spec.positions[0].stress_loss = f64::NAN;
    assert!(credit_allocation(&spec).is_err());
    let mut spec = study();
    spec.positions[1].max_funded = -1.0;
    assert!(credit_allocation(&spec).is_err());
    let mut spec = study();
    spec.positions.clear();
    assert!(credit_allocation(&spec).is_err());
}

fn policy(result: &CreditPolicies, policy: AllocationPolicy) -> &CreditPolicyResult {
    let mut rows = result.policies.iter();
    rows.find(|row| row.policy == policy).expect("policy row")
}

fn broken(row: &CreditPolicyResult) -> Vec<&str> {
    row.breaches.iter().map(|b| b.limit.as_str()).collect()
}

/// `study` with a second new facility at another parent.
fn policies() -> CreditPoliciesSpec {
    let mut allocation = study();
    let mut other = allocation.positions[1].clone();
    other.id = "C".into();
    other.parent = "other".into();
    other.stress_loss = 0.05;
    allocation.positions.push(other);
    CreditPoliciesSpec {
        allocation,
        incumbent: None,
        realized: None,
    }
}

#[test]
fn equal_amounts_shrink_together_and_the_recommended_book_is_unchanged() {
    let spec = policies();
    let result = credit_policies(&spec).unwrap();
    let choice = credit_allocation(&spec.allocation).unwrap();
    let order: Vec<_> = result.policies.iter().map(|row| row.policy).collect();
    use AllocationPolicy::{Equal, NoTrade, Recommended};
    assert_eq!(order, [NoTrade, Equal, Recommended]);
    let json = |book: &CreditBook| serde_json::to_value(book).unwrap();
    assert_eq!(json(&policy(&result, NoTrade).book), json(&choice.before));
    assert_eq!(
        json(&policy(&result, Recommended).book),
        json(&choice.after)
    );

    // 150k of stress room over losses of 10% and 5% gives 1m each.
    let equal = policy(&result, Equal);
    assert!(equal.feasible && equal.breaches.is_empty());
    close(equal.book.positions[1].funded, 1_000_000.0);
    close(equal.book.positions[2].funded, 1_000_000.0);
    close(equal.book.stress_loss, 950_000.0);
    // 10m at 7%, less 2k of costs, plus 2% on 90m of cash.
    close(equal.book.trade_cost, 2_000.0);
    close(equal.book.net_return, 2_498_000.0);
    assert_eq!(equal.realized_return, None);
}

#[test]
fn equal_amounts_reach_a_limit_shared_by_many_facilities() {
    // 950k of stress room over 1,000 new facilities at 10% gives 9.5k each.
    let mut spec = policies();
    let template = spec.allocation.positions[1].clone();
    spec.allocation.positions = (0..1_000)
        .map(|i| {
            let mut p = template.clone();
            p.id = format!("N{i}");
            p.parent = format!("parent {i}");
            p.minimum_ticket = 0.0;
            p.stress_loss = 0.1;
            p
        })
        .collect();
    let result = credit_policies(&spec).unwrap();
    let equal = policy(&result, AllocationPolicy::Equal);
    close(equal.book.positions[1].funded, 9_500.0);
    assert!(equal.feasible, "{:?}", equal.breaches);
}

#[test]
fn equal_amounts_respect_each_shared_limit() {
    // 2m of room at the parent, shared by two new facilities.
    let mut spec = policies();
    spec.allocation.limits.stress_limit = 100_000_000.0;
    spec.allocation.positions[2].parent = "group".into();
    let check = |spec: &CreditPoliciesSpec, amount: f64| {
        let result = credit_policies(spec).unwrap();
        let equal = policy(&result, AllocationPolicy::Equal);
        assert!(equal.feasible, "{:?}", equal.breaches);
        close(equal.book.positions[1].funded, amount);
        close(equal.book.positions[2].funded, amount);
    };
    check(&spec, 1_000_000.0);
    // 1m of cash above the floor, then the smaller facility maximum.
    spec.allocation.limits.cash_floor = 91_000_000.0;
    check(&spec, 500_000.0);
    spec.allocation.positions[2].max_funded = 400_000.0;
    check(&spec, 400_000.0);
}

#[test]
fn equal_amounts_below_a_minimum_ticket_are_infeasible() {
    let mut spec = policies();
    spec.allocation.positions[2].minimum_ticket = 1_000_000.0;
    let row = |spec: &CreditPoliciesSpec| {
        let result = credit_policies(spec).unwrap();
        policy(&result, AllocationPolicy::Equal).clone()
    };
    assert!(row(&spec).feasible);

    spec.allocation.positions[2].minimum_ticket = 1_000_001.0;
    let equal = row(&spec);
    assert!(!equal.feasible);
    assert_eq!(broken(&equal), ["minimum_ticket"]);
    assert_eq!(equal.breaches[0].key.as_deref(), Some("C"));
    close(equal.breaches[0].actual, 1_000_000.0);

    // No stress room at all funds nothing, which also misses the minimum.
    spec.allocation.limits.stress_limit = 800_000.0;
    let equal = row(&spec);
    assert_eq!(broken(&equal), ["minimum_ticket"]);
    close(equal.book.funded, 8_000_000.0);
}

#[test]
fn incumbent_reports_every_broken_limit_and_a_realized_loss() {
    let mut spec = policies();
    spec.allocation = study();
    spec.incumbent = Some([("B".to_owned(), 3_000_000.0)].into());
    spec.realized = Some([("A".to_owned(), 0.07), ("B".to_owned(), -0.4)].into());
    let result = credit_policies(&spec).unwrap();
    let incumbent = policy(&result, AllocationPolicy::Incumbent);
    assert!(!incumbent.feasible);
    assert_eq!(broken(incumbent), ["parent_cap", "stress_limit"]);
    let parent = &incumbent.breaches[0];
    assert_eq!(parent.key.as_deref(), Some("group"));
    close(parent.actual, 11_000_000.0);
    close(parent.allowed, 10_000_000.0);
    close(incumbent.book.positions[0].parent_room, -1_000_000.0);
    // 11m at 7%, less 3k of costs, plus 2% on 89m of cash.
    close(incumbent.book.net_return, 2_547_000.0);
    // 560k on A less 1.2m on B, less 3k of costs, plus 1.78m on cash.
    close(incumbent.realized_return.unwrap(), 1_137_000.0);

    // The 1.5m ticket loses 600k where no trade keeps its 2.4m.
    let no_trade = policy(&result, AllocationPolicy::NoTrade);
    close(no_trade.realized_return.unwrap(), 2_400_000.0);
    let recommended = policy(&result, AllocationPolicy::Recommended);
    close(recommended.realized_return.unwrap(), 1_768_500.0);

    // Without an outcome for B, only the book that leaves it out has a result.
    spec.realized = Some([("A".to_owned(), 0.07)].into());
    let result = credit_policies(&spec).unwrap();
    let known: Vec<_> = result
        .policies
        .iter()
        .map(|row| row.realized_return.is_some())
        .collect();
    assert_eq!(known, [true, false, false, false]);
}

#[test]
fn no_trade_wins_when_no_candidate_beats_cash() {
    let mut spec = policies();
    for p in &mut spec.allocation.positions[1..] {
        p.return_before_loss = 0.025;
    }
    let result = credit_policies(&spec).unwrap();
    let net = |name| policy(&result, name).book.net_return;
    close(net(AllocationPolicy::NoTrade), 2_400_000.0);
    close(net(AllocationPolicy::Recommended), 2_400_000.0);
    // 1m each at 1.5% less 2% cash and 0.1% cost.
    close(net(AllocationPolicy::Equal), 2_388_000.0);
}

#[test]
fn policies_reject_unknown_facilities_and_bad_amounts() {
    for (id, value) in [("Z", 1.0), ("B", -1.0), ("B", f64::NAN)] {
        let mut spec = policies();
        spec.incumbent = Some([(id.to_owned(), value)].into());
        assert!(credit_policies(&spec).is_err(), "{id} {value}");
    }
    for (id, value) in [("Z", 0.1), ("B", f64::INFINITY)] {
        let mut spec = policies();
        spec.realized = Some([(id.to_owned(), value)].into());
        assert!(credit_policies(&spec).is_err(), "{id} {value}");
    }
}
