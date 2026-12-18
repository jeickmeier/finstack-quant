//! Caller-side `Discounting` input fixture for negative tests.
//!
//! `Discounting` is a public trait, so a caller's own curve can return a
//! non-finite, zero or negative value that `DiscountCurve::builder` would
//! have rejected. This wrapper only supplies such an input: every query at
//! or before `valid_until` is answered by the wrapped production curve, and
//! later queries return the stated replacement verbatim. It performs no
//! discounting of its own.
//!
//! Shared by the library unit tests (`src/lib.rs`) and the integration
//! tests (`tests/models/main.rs`) through `#[path]`.

use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::types::CurveId;

/// A production curve whose answers are replaced after `valid_until`.
pub(crate) struct InvalidAfter<'a> {
    /// Production curve answering every query at or before `valid_until`.
    pub(crate) curve: &'a DiscountCurve,
    /// Last curve time, in years, answered by `curve`. Use
    /// `f64::NEG_INFINITY` to replace every query.
    pub(crate) valid_until: f64,
    /// Discount factor returned after `valid_until`; `None` keeps the curve's.
    pub(crate) df: Option<f64>,
    /// Instantaneous forward returned after `valid_until`; `None` keeps the
    /// curve's.
    pub(crate) forward: Option<f64>,
}

impl Discounting for InvalidAfter<'_> {
    fn id(&self) -> &CurveId {
        self.curve.id()
    }

    fn base_date(&self) -> Date {
        self.curve.base_date()
    }

    fn df(&self, t: f64) -> Result<f64> {
        match self.df {
            Some(value) if t > self.valid_until => Ok(value),
            _ => self.curve.df(t),
        }
    }

    fn instantaneous_forward(&self, t: f64) -> Result<f64> {
        match self.forward {
            Some(value) if t > self.valid_until => Ok(value),
            _ => self.curve.instantaneous_forward(t),
        }
    }
}
