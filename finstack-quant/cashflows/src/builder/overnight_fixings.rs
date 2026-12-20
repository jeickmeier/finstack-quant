//! Day-by-day detail of one overnight-rate accrual period.

use finstack_quant_core::dates::{Date, calendar_by_id_strict};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::fixings::fixing_series_id;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};

use super::index_conventions::RatePublication;
use super::overnight::OvernightObservationSchedule;
use super::rate_helpers::{observed_published_fixing, project_overnight_rate};
use super::{
    FloatingRateParams, FloatingRateSpec, OvernightRateConstraints, overnight_day_count_basis,
};

/// One overnight fixing and what it adds to a coupon.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct OvernightFixing {
    /// Business date whose benchmark rate is used.
    pub observation_date: Date,
    /// Inclusive start of the days this fixing accrues over.
    pub weight_start: Date,
    /// Exclusive end of the days this fixing accrues over.
    pub weight_end: Date,
    /// Calendar days in `weight_start..weight_end`; three for a normal Friday.
    pub weight_days: u32,
    /// Annual rate that accrues, as a decimal, after any daily index floor or cap.
    pub rate: f64,
    /// Whether the rate is a published fixing (`true`) or a projection (`false`).
    pub published: bool,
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
    /// Export one row per fixing, with the [`OvernightFixing`] field names as columns.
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
                TableColumn::new("weight_start", dates(rows, |r| r.weight_start)),
                TableColumn::new("weight_end", dates(rows, |r| r.weight_end)),
                TableColumn::new(
                    "weight_days",
                    TableColumnData::UInt32(rows.iter().map(|r| r.weight_days).collect()),
                ),
                TableColumn::new("rate", numbers(rows, |r| r.rate)),
                TableColumn::new(
                    "published",
                    TableColumnData::Boolean(rows.iter().map(|r| r.published).collect()),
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
    /// One row for each fixing, in accrual order. Empty for a zero-length period.
    ///
    /// # Errors
    ///
    /// Returns an error if the spec is invalid or does not compound an overnight
    /// rate, `overnight_basis` or `fixing_calendar_id` is missing or unsupported,
    /// the dates are reversed, a published fixing is missing, or a later fixing
    /// needs a forward curve the market does not hold.
    pub fn overnight_fixings(
        &self,
        accrual_start: Date,
        accrual_end: Date,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<OvernightFixings> {
        self.validate()?;
        let method = self
            .compounding
            .filter(|method| method.is_overnight())
            .ok_or_else(|| {
                Error::Validation(format!(
                    "overnight_fixings requires overnight compounding on {}",
                    self.index_id
                ))
            })?;
        let basis = overnight_day_count_basis(self.overnight_basis.ok_or_else(|| {
            Error::Validation("overnight_fixings requires overnight_basis".into())
        })?)?;
        let calendar =
            calendar_by_id_strict(self.fixing_calendar_id.as_deref().ok_or_else(|| {
                Error::Validation("overnight_fixings requires fixing_calendar_id".into())
            })?)?;
        let params = FloatingRateParams::try_from(self)?;
        let daily = self.applies_daily_index_bounds();
        let constraints = OvernightRateConstraints {
            application: self.overnight_index_constraints,
            index_floor_bp: params.index_floor_bp.filter(|_| daily),
            index_cap_bp: params.index_cap_bp.filter(|_| daily),
        };

        let index_id = self.index_id.as_str();
        let publication = RatePublication::resolve(index_id)?;
        let published_today = market.get_fixing_published(index_id, as_of);
        let fixings = market.get_series(fixing_series_id(index_id)).ok();

        let schedule =
            OvernightObservationSchedule::compile(accrual_start, accrual_end, method, calendar)?;
        let rows = schedule.accrue_each(basis, constraints, |slice| {
            let observed = observed_published_fixing(
                slice.observation_date,
                publication.date(slice.observation_date)?,
                fixings,
                index_id,
                as_of,
                published_today,
            )?;
            if let Some(rate) = observed {
                return Ok((rate, true));
            }
            let curve = market.get_forward(self.forward_curve_id.as_str())?;
            project_overnight_rate(&curve, slice.observation_date, slice.observation_end, basis)
                .map(|rate| (rate, false))
        })?;
        Ok(OvernightFixings { rows })
    }
}
