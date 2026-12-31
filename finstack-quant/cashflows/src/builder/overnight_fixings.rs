//! Day-by-day detail of one overnight-rate accrual period.

use finstack_quant_core::dates::{Date, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::ProjectedFixing;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};

use super::index_conventions::overnight_index_basis;
use super::overnight::{OvernightIndexRates, OvernightObservationSchedule};
use super::{FloatingRateSpec, OvernightRateConstraints, RateControls};

/// One overnight fixing and what it adds to a coupon.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OvernightFixing {
    /// Business date whose benchmark rate is used.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub observation_date: Date,
    /// Exclusive end of the actual benchmark loan, independent of coupon clipping.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub observation_end: Date,
    /// Inclusive start of the days that supply this fixing's weight. Under
    /// observation shift these are the shifted days, not the coupon days.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub weight_start: Date,
    /// Exclusive end of the days that supply this fixing's weight.
    #[serde(deserialize_with = "finstack_quant_core::wire::DateWire::deserialize_date")]
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub weight_end: Date,
    /// Calendar days in `weight_start..weight_end`; three for a normal Friday.
    pub weight_days: u32,
    /// Decimal annual quote before daily index controls.
    pub raw_rate: f64,
    /// Cumulative raw return before daily index controls.
    pub raw_growth: f64,
    /// Annual rate that accrues, as a decimal, after any daily index floor or cap.
    pub rate: f64,
    /// Whether this quote was actually published, excluding materialized model history.
    pub published: bool,
    /// Original projection of a model fixing materialized on an earlier roll.
    pub model: Option<ProjectedFixing>,
    /// Simple growth over this fixing's days: `1 + rate * weight_days / basis`.
    pub growth_factor: f64,
    /// Index return from the start of the period through this fixing, as a decimal.
    pub accrued_return: f64,
}

/// Every overnight fixing of one accrual period, in accrual order.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(transparent)]
pub struct OvernightFixings {
    /// Fixings in ascending `weight_start` order.
    pub rows: Vec<OvernightFixing>,
}

impl OvernightFixings {
    /// Export one row per fixing, marking retained model quotes as materialized.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        fn dates(rows: &[OvernightFixing], pick: fn(&OvernightFixing) -> Date) -> TableColumnData {
            TableColumnData::Date(rows.iter().map(pick).collect())
        }
        fn numbers(rows: &[OvernightFixing], pick: fn(&OvernightFixing) -> f64) -> TableColumnData {
            TableColumnData::Float64(rows.iter().map(pick).collect())
        }
        let rows = &self.rows;
        TableEnvelope::new(
            vec![
                TableColumn::new("observation_date", dates(rows, |r| r.observation_date)),
                TableColumn::new("observation_end", dates(rows, |r| r.observation_end)),
                TableColumn::new("weight_start", dates(rows, |r| r.weight_start)),
                TableColumn::new("weight_end", dates(rows, |r| r.weight_end)),
                TableColumn::new(
                    "weight_days",
                    TableColumnData::UInt32(rows.iter().map(|r| r.weight_days).collect()),
                ),
                TableColumn::new("raw_rate", numbers(rows, |r| r.raw_rate)),
                TableColumn::new("raw_growth", numbers(rows, |r| r.raw_growth)),
                TableColumn::new("rate", numbers(rows, |r| r.rate)),
                TableColumn::new(
                    "published",
                    TableColumnData::Boolean(rows.iter().map(|r| r.published).collect()),
                ),
                TableColumn::new(
                    "materialized",
                    TableColumnData::Boolean(rows.iter().map(|r| r.model.is_some()).collect()),
                ),
                TableColumn::new("growth_factor", numbers(rows, |r| r.growth_factor)),
                TableColumn::new("accrued_return", numbers(rows, |r| r.accrued_return)),
            ],
            Default::default(),
        )
    }
}

impl FloatingRateSpec {
    /// List the overnight fixings behind one accrual period and how they compound.
    ///
    /// Uses the observation calendar, lookback, observation shift, lockout and
    /// daily index bounds that the cashflow builder applies. The last
    /// `accrued_return` is the index part of the coupon return: spread, gearing,
    /// all-in bounds and period-level index bounds are not included.
    ///
    /// # Arguments
    ///
    /// * `accrual_start` - Inclusive start of the coupon accrual period.
    /// * `accrual_end` - Exclusive end of the coupon accrual period.
    /// * `market` - Supplies `FIXING:{index_id}` for published dates and the
    ///   spec's forward curve for later ones.
    /// * `as_of` - Valuation date separating published from projected fixings.
    ///
    /// # Returns
    ///
    /// One row for each fixing, in accrual order.
    ///
    /// # Errors
    ///
    /// Returns an error if the spec is invalid or does not compound an overnight
    /// rate, `fixing_calendar_id` is unknown, `overnight_basis` is unsupported,
    /// contradicts a registered index or is missing for an unregistered one,
    /// the accrual period is nonpositive, a published fixing is missing, or a later fixing
    /// needs a forward curve the market does not hold.
    pub fn overnight_fixings(
        &self,
        accrual_start: Date,
        accrual_end: Date,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<OvernightFixings> {
        let (schedule, basis, constraints) = compile(self, accrual_start, accrual_end)?;
        let mut rates = OvernightIndexRates::new(self, market, as_of)?;
        let (rows, _) = schedule.accrue_each(basis, constraints, |slice| {
            rates.resolve(slice, basis, None)
        })?;
        Ok(OvernightFixings { rows })
    }
}

fn compile(
    spec: &FloatingRateSpec,
    start: Date,
    end: Date,
) -> Result<(OvernightObservationSchedule, f64, OvernightRateConstraints)> {
    let params = RateControls::try_from(spec)?;
    let constraints = OvernightRateConstraints {
        application: spec.overnight_index_constraints.ok_or_else(|| {
            Error::Validation(format!(
                "overnight_fixings requires overnight compounding on {}",
                spec.index_id
            ))
        })?,
        index_floor_bp: params.index_floor_bp,
        index_cap_bp: params.index_cap_bp,
    };
    let basis = overnight_index_basis(spec.index_id.as_str(), spec.overnight_basis)?;
    let calendar = calendar_by_id_strict(spec.get_fixing_calendar_id()?)?;
    Ok((
        OvernightObservationSchedule::compile(start, end, spec.compounding, calendar)?,
        basis,
        constraints,
    ))
}

impl super::OvernightCoupon {
    /// Validate the original period and reproduce each observation from the frozen quotes.
    pub fn validate(&self) -> Result<()> {
        self.accrual.validate()?;
        self.spec.coupon_type.validate()?;
        self.spec.rate_spec.validate_currency(self.currency)?;
        let (schedule, basis, constraints) = compile(
            &self.spec.rate_spec,
            self.accrual.get_start(),
            self.accrual.get_end(),
        )?;
        let mut unique = self
            .observations
            .chunk_by(|a, b| a.observation_date == b.observation_date);
        let invalid = || {
            Error::Validation(
                "overnight coupon observations disagree with its schedule or growth".into(),
            )
        };
        let (replay, full) = schedule.accrue_each(basis, constraints, |_| {
            let row = unique
                .next()
                .and_then(|chunk| chunk.first())
                .ok_or_else(invalid)?;
            if let Some(model) = &row.model
                && (row.published
                    || model.index_id() != self.spec.rate_spec.index_id.as_str()
                    || model.date() != row.observation_date
                    || model.value().to_bits() != row.raw_rate.to_bits())
            {
                return Err(invalid());
            }
            Ok((row.raw_rate, row.published, row.model.clone()))
        })?;
        full.get_monetary_growth()?;
        if replay != self.observations {
            return Err(invalid());
        }
        Ok(())
    }
}
