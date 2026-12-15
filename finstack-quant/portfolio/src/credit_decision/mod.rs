//! Constrained sizing of one funded credit ticket.

mod sizing;
#[cfg(test)]
mod tests;

pub use sizing::{
    CreditAction, CreditAllocation, CreditAllocationSpec, CreditBook, CreditContribution,
    CreditMandate, CreditOpportunity, CreditTicket, credit_allocation,
};
