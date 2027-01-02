//! What applying a scenario produced: the changes it made, the report that
//! describes them, their table projections and the JSON envelope.

pub(crate) mod actions;
pub(crate) mod application;
pub(crate) mod carry;
pub(crate) mod changes;
mod credit;
pub(crate) mod curves;
pub(crate) mod envelope;
mod prices;
mod standalone;
mod tables;

pub(crate) mod statements;
mod volatility;

pub(crate) mod invalidation;
