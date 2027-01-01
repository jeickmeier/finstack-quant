//! Peak heap and allocation counts of the large cashflow cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-cashflows
//! ```

#[path = "support/common.rs"]
mod common;
#[path = "support/fixing_portfolio.rs"]
mod fixing_portfolio;
#[path = "support/fixings.rs"]
mod fixings;
#[path = "support/floating_rates.rs"]
mod floating_rates;
#[path = "support/merge_legs.rs"]
mod merge_legs;
// `merge_legs` finds the loans under the name `schedules`.
#[path = "support/loans.rs"]
mod schedules;
#[path = "support/sculpting.rs"]
mod sculpting;

use common::base_date;
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, FloatingLegCompounding, PrincipalExchange, merge_cashflow_schedules,
};
use finstack_quant_cashflows::fixings::roll_fixings;
use finstack_quant_cashflows::sculpting::sculpt_debt;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_test_utils::memory;
use std::cell::Cell;
use time::Month;

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "cashflow_build_floating/overnight_lookback5_30y_q_curve25",
        || schedules::overnight_market(base_date()),
        |market| {
            let method = FloatingLegCompounding::CompoundedInArrears { lookback_days: 5 };
            schedules::overnight_schedule(base_date(), 30, method, market)
        },
    );
    memory::report(
        "cashflow_json_bridge/validate_30y_q",
        || {
            let schedule = schedules::fixed_schedule(base_date(), 30, Tenor::quarterly());
            schedules::require_rows(&schedule, 122);
            serde_json::to_string(&schedule).expect("serialize fixture schedule")
        },
        |schedule_json| {
            let parsed: CashFlowSchedule =
                serde_json::from_str(schedule_json).expect("valid JSON schedule");
            serde_json::to_string(&parsed).expect("serialize validated schedule")
        },
    );
    memory::report(
        "cashflow_merge_schedules_heterogeneous/500",
        // The merge consumes its input.
        || {
            Cell::new(merge_legs::heterogeneous_multicurrency_schedules(
                base_date(),
                500,
            ))
        },
        |batch| merge_cashflow_schedules(batch.take()).expect("valid heterogeneous merge"),
    );
    memory::report(
        "scaling_to_table_and_from_rows/to_table_with_outstanding/720",
        || schedules::amortizing_monthly_schedule(base_date(), 360, PrincipalExchange::None, 0),
        |schedule| {
            schedule
                .to_table(true)
                .expect("valid table export with outstanding")
        },
    );
    memory::report(
        "sculpting/floating_30y_q_fee_grace_balloon_curve25",
        || {
            (
                common::forward_market(base_date()),
                sculpting::floating_request(base_date(), 30),
            )
        },
        |(market, request)| sculpt_debt(request, Some(market)).expect("valid floating sculpting"),
    );
    memory::report(
        "fixings/materialize_500_schedules/extra_2500",
        || {
            let market = fixing_portfolio::make_fixings_market(2_500, None);
            let schedules = fixing_portfolio::make_fixings_portfolio(&market, base_date(), 500);
            (market, schedules)
        },
        |(market, schedules)| {
            let new_date =
                Date::from_calendar_date(2025, Month::April, 15).expect("valid new_date");
            roll_fixings(
                market,
                schedules
                    .iter()
                    .flat_map(|s| &s.get_meta().projected_fixings),
                base_date(),
                new_date,
            )
            .expect("valid roll_fixings")
        },
    );
}
