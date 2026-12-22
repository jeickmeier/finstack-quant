//! Return metrics: MOIC and XIRR, each to-maturity and to-worst.
//!
//! The two measures answer different questions and use different bases:
//!
//! - **MOIC** is the lifetime money multiple of the original investment. The
//!   invested capital `V0` comes from the bond's issue price and notional, and
//!   every holder cashflow after the issue date counts, past ones included.
//! - **XIRR** is the annual return of buying the bond now. The purchase
//!   settles on the bond's settlement date at the invoice price, and only the
//!   cashflows that buyer receives count (Bloomberg yield convention).
//!
//! # Metrics
//!
//! - `moic::MoicCalculator` — money multiple if held to maturity.
//! - `moic::MoicToWorstCalculator` — minimum money multiple across **all**
//!   exits: every call/put candidate AND the held-to-maturity path.
//! - `xirr::XirrCalculator` — effective annual return (Act/365F) to maturity.
//! - `xirr::XirrToWorstCalculator` — minimum XIRR across **all** exits:
//!   every call/put candidate AND the held-to-maturity path.
//!
//! # Return floors
//!
//! A return floor is **call-protection only** and is defined from the issue
//! date and issue price: it bounds the return of an early redemption, NOT of
//! the held-to-maturity path. No metric here is bounded below by the floor
//! target: the `*ToWorst` minima include the unfloored maturity path, and the
//! XIRR metrics start from today's price instead of the issue price. The floor
//! guarantee (every early-call path meets the target) is verified by the dated
//! redemption tests in `bond/pricing/tests/return_floor.rs`
//! (`moic_floor_holds_on_every_early_call_path_across_rate_scenarios`,
//! `xirr_floor_holds_on_every_early_call_path`,
//! `moic_first_call_includes_one_day_of_accrual`).

pub(crate) mod moic;
pub(crate) mod xirr;
