//! Constrained sizing of one funded credit ticket, and simple policies to compare it with.

mod policies;
mod sizing;
#[cfg(test)]
mod tests;

pub use policies::{
    AllocationPolicy, CreditPolicies, CreditPoliciesSpec, CreditPolicyResult, credit_policies,
};
pub use sizing::{
    CreditAction, CreditAllocation, CreditAllocationSpec, CreditBook, CreditBreach,
    CreditContribution, CreditMandate, CreditOpportunity, CreditTicket, credit_allocation,
};
