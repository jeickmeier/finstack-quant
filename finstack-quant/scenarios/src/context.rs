//! Mutable market, statement and instrument state a scenario is applied to.

use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_valuations::instruments::Instrument;

/// Execution context for scenario application.
///
/// Pins the mutable state a scenario can touch — market data, optional
/// statement models and instruments — together with the valuation date.
///
/// # Examples
/// ```
/// use finstack_quant_scenarios::ExecutionContext;
/// use finstack_quant_core::market_data::context::MarketContext;
/// use finstack_quant_statements::types::FinancialModelSpec;
/// use time::macros::date;
///
/// let mut market = MarketContext::new();
/// let plan = finstack_quant_core::dates::build_periods("2025Q1..Q1", None).expect("valid periods");
/// let mut model = FinancialModelSpec::new("demo", plan);
/// let as_of = date!(2025 - 01 - 01);
/// let ctx = ExecutionContext {
///     market: &mut market,
///     model: Some(&mut model),
///     instruments: None,
///     calendar: None,
///     as_of,
/// };
///
/// assert_eq!(ctx.as_of, as_of);
/// ```
pub struct ExecutionContext<'a> {
    /// Market data context (curves, surfaces, FX, etc.).
    pub market: &'a mut finstack_quant_core::market_data::context::MarketContext,

    /// Optional financial statements model.
    ///
    /// Statement forecast operations and rate bindings require this to be
    /// `Some`; market-only scenarios can pass `None`.
    pub model: Option<&'a mut FinancialModelSpec>,

    /// Optional vector of instruments for price/spread shocks and carry calculations.
    pub instruments: Option<&'a mut Vec<Box<dyn Instrument>>>,

    /// Optional holiday calendar for calendar-aware tenor calculations.
    pub calendar: Option<&'a dyn finstack_quant_core::dates::HolidayCalendar>,

    /// Valuation date operations reference.
    pub as_of: finstack_quant_core::dates::Date,
}
