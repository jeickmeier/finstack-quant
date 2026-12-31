//! Select and charge economic observations before growing the path buffers.

use super::super::traits::PathState;
use crate::capture::{
    CaptureBudget, CapturedCashflow, CapturedPath, PathRequest, PricingEvent, charge_capacity,
    over_budget,
};
use finstack_quant_core::{Result, money::Money};
use std::sync::atomic::AtomicUsize;

// Payoffs share the same optional grid declaration. Keep the owner-facing
// setter on each concrete type rather than requiring another trait import.
macro_rules! observation_calendar {
    () => {
        /// Attach the contractual dates supplied for a simulated path.
        ///
        /// # Arguments
        ///
        /// * `dates` - One entry per pricing knot including the origin. Use
        ///   `None` for numerical substeps without a known date, or pass
        ///   an empty vector to retain only the model clock.
        #[must_use]
        pub fn with_observation_dates(mut self, dates: Vec<Option<time::Date>>) -> Self {
            self.calendar = (!dates.is_empty()).then(|| dates.into());
            self
        }
    };
}

// The `Payoff` methods every payoff with an observation calendar repeats. With
// a component name, the settlement is one undated payment under that name.
macro_rules! observation_methods {
    () => {
        fn observation_dates(&self) -> &[Option<time::Date>] {
            self.calendar.as_deref().unwrap_or_default()
        }
    };
    ($component:literal) => {
        observation_methods!();

        fn capture_settlement(
            &self,
            step: usize,
            time: f64,
            amount: finstack_quant_core::money::Money,
            path: &mut crate::monte_carlo::traits::PayoffCapture<'_>,
        ) -> finstack_quant_core::Result<()> {
            super::record_settlement(path, step, time, None, amount, $component)
        }
    };
}

/// Economic observations for one selected pricing leg. The engine owns the
/// trajectory and shares the remaining storage limit across active recorders.
pub struct PayoffCapture<'a> {
    path: &'a mut CapturedPath,
    request: &'a PathRequest,
    budget: &'a AtomicUsize,
    discount_factor: Option<f64>,
}

impl<'a> PayoffCapture<'a> {
    pub(crate) fn new(
        path: &'a mut CapturedPath,
        request: &'a PathRequest,
        budget: &'a AtomicUsize,
        discount_factor: Option<f64>,
    ) -> Self {
        Self {
            path,
            request,
            budget,
            discount_factor,
        }
    }

    /// Enabled payloads for this trajectory. Check before any expensive projection.
    pub fn request(&self) -> &PathRequest {
        self.request
    }

    /// Discount multiplier applied by the pricing engine to settlement units.
    pub fn discount_factor(&self) -> Option<f64> {
        self.discount_factor
    }

    /// Record the final payment amount before discounting.
    ///
    /// # Arguments
    ///
    /// * `value` - Signed settlement in major units of the pricing currency.
    pub fn set_settlement(&mut self, value: Money) {
        self.path.settlement = Some(value);
    }

    /// Record one named economic outcome independently of the event selection.
    ///
    /// # Arguments
    ///
    /// * `key` - Stable column name identifying this product-specific quantity.
    /// * `value` - Finite realized outcome in the units specified by the payoff.
    pub fn outcome(&mut self, key: &str, value: f64) -> Result<()> {
        if let Some(old) = self.path.outcomes.get_mut(key) {
            *old = value;
            return Ok(());
        }
        let count = self.path.outcomes.len();
        let additional = CaptureBudget::outcome_bytes(count + 1, key.len())
            - CaptureBudget::outcome_bytes(count, 0);
        charge_capacity(self.budget, additional)?;
        self.path.outcomes.insert(key.to_owned(), value);
        Ok(())
    }

    /// Append an observation or decision when event capture is enabled.
    ///
    /// # Arguments
    ///
    /// * `kind` - Event name, copied only after checking the remaining budget.
    /// * `event` - Observation at the actual model knot. Leave the kind field
    ///   empty, as the recorder sets it from the supplied name.
    pub fn event(&mut self, kind: &str, mut event: PricingEvent) -> Result<()> {
        if self.request.events {
            event.kind = reserve_row(&mut self.path.events, kind, self.budget)?;
            self.path.events.push(event);
        }
        Ok(())
    }

    /// Append a payment when cashflow capture is enabled.
    ///
    /// # Arguments
    ///
    /// * `component` - Payment category, copied after checking the storage budget.
    /// * `flow` - Actual signed cash amount, emission and payment clocks and the
    ///   applied discount factor. Leave the component field empty.
    pub fn cashflow(&mut self, component: &str, mut flow: CapturedCashflow) -> Result<()> {
        if self.request.cashflows {
            flow.component = reserve_row(&mut self.path.cashflows, component, self.budget)?;
            self.path.cashflows.push(flow);
        }
        Ok(())
    }
}

// Grow geometrically to avoid a reallocation on each fixing. Charge the
// spare capacity too, so the worker never allocates an unbudgeted header.
fn reserve_row<T>(rows: &mut Vec<T>, label: &str, budget: &AtomicUsize) -> Result<String> {
    let extra = if rows.len() == rows.capacity() {
        rows.capacity().max(1)
    } else {
        0
    };
    let bytes = extra
        .checked_mul(size_of::<T>())
        .and_then(|n| n.checked_add(label.len()))
        .ok_or_else(over_budget)?;
    charge_capacity(budget, bytes)?;
    rows.try_reserve_exact(extra).map_err(|_| over_budget())?;
    let mut owned = String::new();
    owned
        .try_reserve_exact(label.len())
        .map_err(|_| over_budget())?;
    owned.push_str(label);
    Ok(owned)
}

/// Store an observed payoff decision at its actual engine knot.
pub(super) fn record_event(
    path: &mut PayoffCapture<'_>,
    state: &PathState,
    kind: &str,
    value: f64,
) -> Result<()> {
    path.event(
        kind,
        PricingEvent {
            step: state.step,
            time: state.time,
            value: Some(value),
            ..Default::default()
        },
    )
}

/// Record an amount in settlement units, preserving the applied multiplier.
pub(super) fn record_settlement(
    path: &mut PayoffCapture<'_>,
    step: usize,
    time: f64,
    payment_time: Option<f64>,
    amount: Money,
    component: &str,
) -> Result<()> {
    path.cashflow(
        component,
        CapturedCashflow {
            step,
            time,
            payment_time,
            payment_date: None,
            discount_factor: path.discount_factor(),
            amount,
            component: String::new(),
        },
    )
}
