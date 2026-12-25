//! Shared serde default helpers for instrument structs.

use finstack_quant_core::dates::{BusinessDayConvention, DayCount};

use crate::instruments::SettlementType;

/// Default business day convention (`ModifiedFollowing`).
pub fn bdc_modified_following() -> BusinessDayConvention {
    BusinessDayConvention::ModifiedFollowing
}

/// Default day count convention for option instruments (ACT/365F).
pub fn day_count_act365f() -> DayCount {
    DayCount::Act365F
}

/// Default settlement type for option instruments (cash).
pub fn settlement_cash() -> SettlementType {
    SettlementType::Cash
}
