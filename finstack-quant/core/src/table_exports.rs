//! Canonical [`TableEnvelope`] exports for core dates and market-data primitives.

use crate::Result;
use crate::currency::Currency;
use crate::dates::{Date, PeriodPlan, Schedule};
use crate::market_data::context::ConvertedMoney;
use crate::market_data::scalars::{InflationIndex, ScalarTimeSeries};
use crate::market_data::surfaces::{
    FxDeltaVolSurface, SabrParameterData, VolCube, VolCubeExpirySlice, VolSurface,
};
use crate::market_data::term_structures::{
    BaseCorrelationCurve, DiscountCurve, ForwardCurve, HazardCurve, InflationCurve, PriceCurve,
};
use crate::math::Compounding;
use crate::money::fx::{FxConversionPolicy, FxMatrix, FxRateResult};
use crate::table::{TableColumn, TableColumnData, TableEnvelope};

fn f64_table<'a>(columns: impl IntoIterator<Item = (&'a str, Vec<f64>)>) -> Result<TableEnvelope> {
    let columns = columns
        .into_iter()
        .map(|(name, values)| TableColumn::new(name, TableColumnData::Float64(values)))
        .collect();
    TableEnvelope::new(columns, Default::default())
}

fn pair_quotes_table(rows: &[(Currency, Currency, f64)]) -> Result<TableEnvelope> {
    TableEnvelope::new(
        vec![
            TableColumn::new(
                "base",
                TableColumnData::String(rows.iter().map(|q| q.0.to_string()).collect()),
            ),
            TableColumn::new(
                "quote",
                TableColumnData::String(rows.iter().map(|q| q.1.to_string()).collect()),
            ),
            TableColumn::new(
                "rate",
                TableColumnData::Float64(rows.iter().map(|q| q.2).collect()),
            ),
        ],
        Default::default(),
    )
}

fn pinned_quotes_table(
    rows: &[(Currency, Currency, Date, FxConversionPolicy, f64)],
) -> Result<TableEnvelope> {
    TableEnvelope::new(
        vec![
            TableColumn::new(
                "base",
                TableColumnData::String(rows.iter().map(|q| q.0.to_string()).collect()),
            ),
            TableColumn::new(
                "quote",
                TableColumnData::String(rows.iter().map(|q| q.1.to_string()).collect()),
            ),
            TableColumn::new(
                "date",
                TableColumnData::Date(rows.iter().map(|q| q.2).collect()),
            ),
            TableColumn::new(
                "policy",
                TableColumnData::String(rows.iter().map(|q| q.3.to_string()).collect()),
            ),
            TableColumn::new(
                "rate",
                TableColumnData::Float64(rows.iter().map(|q| q.4).collect()),
            ),
        ],
        Default::default(),
    )
}

impl Schedule {
    /// Export schedule periods as a table (`period_start`, `period_end`, `payment_date`, `fixing_date`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if schedule column lengths are inconsistent.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let dates = self.get_dates();
        let (starts, ends) = match (dates.split_last(), dates.split_first()) {
            (Some((_, starts)), Some((_, ends))) => (starts.to_vec(), ends.to_vec()),
            _ => (Vec::new(), Vec::new()),
        };
        let n = starts.len();
        let fixing_dates = if self.get_fixing_dates().is_empty() {
            vec![None; n]
        } else {
            self.get_fixing_dates().iter().copied().map(Some).collect()
        };
        TableEnvelope::new(
            vec![
                TableColumn::new("period_start", TableColumnData::Date(starts)),
                TableColumn::new("period_end", TableColumnData::Date(ends)),
                TableColumn::new(
                    "payment_date",
                    TableColumnData::Date(self.get_payment_dates().to_vec()),
                ),
                TableColumn::new("fixing_date", TableColumnData::NullableDate(fixing_dates)),
            ],
            Default::default(),
        )
    }
}

impl PeriodPlan {
    /// Export reporting periods as a table (`id`, `start`, `end`, `is_actual`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "id",
                    TableColumnData::String(self.iter().map(|p| p.get_id().to_string()).collect()),
                ),
                TableColumn::new(
                    "start",
                    TableColumnData::Date(self.iter().map(|p| p.get_start()).collect()),
                ),
                TableColumn::new(
                    "end",
                    TableColumnData::Date(self.iter().map(|p| p.get_end()).collect()),
                ),
                TableColumn::new(
                    "is_actual",
                    TableColumnData::Boolean(self.iter().map(|p| p.is_actual()).collect()),
                ),
            ],
            Default::default(),
        )
    }
}

impl ScalarTimeSeries {
    /// Export dated scalar observations as a two-column table (`date`, `value`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let observations = self.observations();
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "date",
                    TableColumnData::Date(observations.iter().map(|(date, _)| *date).collect()),
                ),
                TableColumn::new(
                    "value",
                    TableColumnData::Float64(
                        observations.iter().map(|(_, value)| *value).collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

impl InflationIndex {
    /// Export inflation index observations as a table (`reference_month`, `value`, `available_on`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let observations = self.observations();
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "reference_month",
                    TableColumnData::Date(
                        observations.iter().map(|obs| obs.reference_month).collect(),
                    ),
                ),
                TableColumn::new(
                    "value",
                    TableColumnData::Float64(observations.iter().map(|obs| obs.value).collect()),
                ),
                TableColumn::new(
                    "available_on",
                    TableColumnData::Date(
                        observations.iter().map(|obs| obs.available_on).collect(),
                    ),
                ),
            ],
            Default::default(),
        )
    }
}

impl FxRateResult {
    /// Export the FX rate and triangulation flag as a single-row table (`rate`, `triangulated`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new("rate", TableColumnData::Float64(vec![self.rate])),
                TableColumn::new(
                    "triangulated",
                    TableColumnData::Boolean(vec![self.triangulated]),
                ),
            ],
            Default::default(),
        )
    }
}

impl FxMatrix {
    /// Export pair-global explicit FX quotes as a table (`base`, `quote`, `rate`).
    ///
    /// # Errors
    ///
    /// Returns an error if matrix state cannot be read or table construction fails.
    pub fn quotes_table(&self) -> Result<TableEnvelope> {
        let state = self.get_serializable_state()?;
        pair_quotes_table(&state.quotes)
    }

    /// Export pair-global provider FX quotes as a table (`base`, `quote`, `rate`).
    ///
    /// # Errors
    ///
    /// Returns an error if matrix state cannot be read or table construction fails.
    pub fn provider_quotes_table(&self) -> Result<TableEnvelope> {
        let state = self.get_serializable_state()?;
        pair_quotes_table(&state.provider_quotes)
    }

    /// Export date-and-policy pinned explicit FX quotes as a table (`base`, `quote`, `date`, `policy`, `rate`).
    ///
    /// # Errors
    ///
    /// Returns an error if matrix state cannot be read or table construction fails.
    pub fn pinned_quotes_table(&self) -> Result<TableEnvelope> {
        let state = self.get_serializable_state()?;
        pinned_quotes_table(&state.pinned_quotes)
    }

    /// Export date-and-policy pinned provider FX quotes as a table (`base`, `quote`, `date`, `policy`, `rate`).
    ///
    /// # Errors
    ///
    /// Returns an error if matrix state cannot be read or table construction fails.
    pub fn provider_pinned_quotes_table(&self) -> Result<TableEnvelope> {
        let state = self.get_serializable_state()?;
        pinned_quotes_table(&state.provider_pinned_quotes)
    }
}

impl ConvertedMoney {
    /// Export the converted amount, currency, optional FX rate, and triangulation flag as a single-row table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "amount",
                    TableColumnData::Float64(vec![self.amount.amount()]),
                ),
                TableColumn::new(
                    "currency",
                    TableColumnData::String(vec![self.amount.currency().to_string()]),
                ),
                TableColumn::new(
                    "rate",
                    TableColumnData::NullableFloat64(vec![self.rate.as_ref().map(|r| r.rate)]),
                ),
                TableColumn::new(
                    "triangulated",
                    TableColumnData::NullableBoolean(vec![
                        self.rate.as_ref().map(|r| r.triangulated),
                    ]),
                ),
            ],
            Default::default(),
        )
    }
}

impl VolCube {
    /// Export SABR volatility cube nodes as a table (`expiry`, `tenor`, `alpha`, `beta`, `rho`, `nu`, `shift`, `forward`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        type Node<'a> = (f64, f64, &'a SabrParameterData, f64);
        let nodes: Vec<Node<'_>> = self.nodes().collect();
        let column = |f: &dyn Fn(&Node<'_>) -> f64| -> Vec<f64> { nodes.iter().map(f).collect() };
        TableEnvelope::new(
            vec![
                TableColumn::new("expiry", TableColumnData::Float64(column(&|n| n.0))),
                TableColumn::new("tenor", TableColumnData::Float64(column(&|n| n.1))),
                TableColumn::new("alpha", TableColumnData::Float64(column(&|n| n.2.alpha()))),
                TableColumn::new("beta", TableColumnData::Float64(column(&|n| n.2.beta()))),
                TableColumn::new("rho", TableColumnData::Float64(column(&|n| n.2.rho()))),
                TableColumn::new("nu", TableColumnData::Float64(column(&|n| n.2.nu()))),
                TableColumn::new(
                    "shift",
                    TableColumnData::NullableFloat64(nodes.iter().map(|n| n.2.shift()).collect()),
                ),
                TableColumn::new("forward", TableColumnData::Float64(column(&|n| n.3))),
            ],
            Default::default(),
        )
    }
}

impl DiscountCurve {
    /// Export discount curve knots as a two-column table (`t`, `df`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        f64_table([("t", self.knots().to_vec()), ("df", self.dfs().to_vec())])
    }

    /// Tabulate discount factors, zero rates and the forwards between maturities.
    ///
    /// # Arguments
    ///
    /// * `times` - Strictly increasing, positive maturities in years on the
    ///   curve's own day count.
    /// * `compounding` - Convention in which `zero_rate` is quoted.
    ///
    /// # Returns
    ///
    /// One row per maturity with columns `t`, `df`, `zero_rate` and
    /// `forward_rate`. Rates are annual decimals. `forward_rate` is
    /// continuously compounded from the previous row, or from the base date in
    /// the first row.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a maturity is not finite, positive and
    /// later than the one before it, or if the curve cannot be evaluated there.
    pub fn rate_table(&self, times: &[f64], compounding: Compounding) -> Result<TableEnvelope> {
        let starts = std::iter::once(0.0).chain(times.iter().copied());
        let forwards = starts
            .zip(times)
            .map(|(start, &end)| self.forward(start, end))
            .collect::<Result<_>>()?;
        let dfs = times.iter().map(|&t| self.df(t)).collect::<Result<_>>()?;
        let zeros = times
            .iter()
            .map(|&t| self.zero_rate(t, compounding))
            .collect::<Result<_>>()?;
        f64_table([
            ("t", times.to_vec()),
            ("df", dfs),
            ("zero_rate", zeros),
            ("forward_rate", forwards),
        ])
    }

    /// Tabulate how far `moved` sits from this curve, in basis points.
    ///
    /// Each maturity is measured from each curve's own base date, so a curve
    /// fitted a day later is compared at the same remaining maturity. The
    /// rates are those of [`Self::rate_table`].
    ///
    /// # Arguments
    ///
    /// * `moved` - The curve to compare against this one, for example a refit
    ///   after a quote change or the next day's curve.
    /// * `times` - Strictly increasing, positive maturities in years, on each
    ///   curve's own day count.
    /// * `compounding` - Convention in which the zero rates are quoted.
    ///
    /// # Returns
    ///
    /// One row per maturity with columns `t`, `zero_rate_change_bp` and
    /// `forward_rate_change_bp`: `moved` less this curve, in basis points
    /// (0.0001). Forwards run from the previous row, or from the base date in
    /// the first row, continuously compounded.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a maturity is not finite, positive and
    /// later than the one before it, or if either curve cannot be evaluated.
    pub fn rate_change_table(
        &self,
        moved: &DiscountCurve,
        times: &[f64],
        compounding: Compounding,
    ) -> Result<TableEnvelope> {
        let rates = |curve: &DiscountCurve| -> Result<(Vec<f64>, Vec<f64>)> {
            let starts = std::iter::once(0.0).chain(times.iter().copied());
            let forwards = starts
                .zip(times)
                .map(|(start, &end)| curve.forward(start, end))
                .collect::<Result<_>>()?;
            let zeros = times
                .iter()
                .map(|&t| curve.zero_rate(t, compounding))
                .collect::<Result<_>>()?;
            Ok((zeros, forwards))
        };
        let (zeros, forwards) = rates(self)?;
        let (moved_zeros, moved_forwards) = rates(moved)?;
        let change = |after: Vec<f64>, before: Vec<f64>| -> Vec<f64> {
            after
                .into_iter()
                .zip(before)
                .map(|(after, before)| (after - before) * 1e4)
                .collect()
        };
        f64_table([
            ("t", times.to_vec()),
            ("zero_rate_change_bp", change(moved_zeros, zeros)),
            ("forward_rate_change_bp", change(moved_forwards, forwards)),
        ])
    }
}

impl ForwardCurve {
    /// Export forward curve knots as a two-column table (`t`, `factor`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        f64_table([
            ("t", self.knots().to_vec()),
            ("factor", self.factors().to_vec()),
        ])
    }

    /// Tabulate the simple forward rates of this curve and `moved` over the
    /// same date periods, and how far `moved` sits from this curve.
    ///
    /// Both curves use [`Self::rate_between_dates`] with the same accrual
    /// year fraction, so the change is the basis between the two projections
    /// over each period, for example an index curve against the rates
    /// implied by the discount curve.
    ///
    /// # Arguments
    ///
    /// * `moved` - The curve to compare against this one, for example an
    ///   index projection curve or a refit after a quote change.
    /// * `periods` - `(start, end)` date pairs with `end` after `start`, in
    ///   the order the rows should appear.
    /// * `day_count` - Contractual accrual convention of the index; each
    ///   period's year fraction is computed with it and a default context.
    ///
    /// # Returns
    ///
    /// One row per period with columns `start`, `end`, `rate` (this curve),
    /// `moved_rate` (simple annual decimal rates) and `rate_change_bp`:
    /// `moved_rate` less `rate`, in basis points (0.0001).
    ///
    /// # Errors
    ///
    /// Returns a validation error if a period does not end after it starts,
    /// its year fraction cannot be computed, or either curve cannot project it.
    pub fn rate_change_table(
        &self,
        moved: &ForwardCurve,
        periods: &[(Date, Date)],
        day_count: crate::dates::DayCount,
    ) -> Result<TableEnvelope> {
        let mut rates = Vec::with_capacity(periods.len());
        let mut moved_rates = Vec::with_capacity(periods.len());
        for &(start, end) in periods {
            let accrual = day_count.year_fraction(start, end, Default::default())?;
            rates.push(self.rate_between_dates(start, end, accrual)?);
            moved_rates.push(moved.rate_between_dates(start, end, accrual)?);
        }
        let changes = moved_rates
            .iter()
            .zip(&rates)
            .map(|(after, before)| (after - before) * 1e4)
            .collect();
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "start",
                    TableColumnData::Date(periods.iter().map(|p| p.0).collect()),
                ),
                TableColumn::new(
                    "end",
                    TableColumnData::Date(periods.iter().map(|p| p.1).collect()),
                ),
                TableColumn::new("rate", TableColumnData::Float64(rates)),
                TableColumn::new("moved_rate", TableColumnData::Float64(moved_rates)),
                TableColumn::new("rate_change_bp", TableColumnData::Float64(changes)),
            ],
            Default::default(),
        )
    }
}

impl HazardCurve {
    /// Export hazard curve knots as a two-column table (`t`, `hazard_rate`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        f64_table([
            ("t", self.knots().to_vec()),
            ("hazard_rate", self.hazard_rates().to_vec()),
        ])
    }

    /// Tabulate how far `moved`'s hazard rates sit from this curve's, in basis points.
    ///
    /// Each time is measured from each curve's own base date. The hazard rate
    /// is the instantaneous default intensity of [`Self::hazard_rate`]; it
    /// steps at the curve knots, so two curves whose knots differ compare
    /// rates on either side of a step.
    ///
    /// # Arguments
    ///
    /// * `moved` - The curve to compare against this one, for example a refit
    ///   after a spread change or the next day's curve.
    /// * `times` - Strictly increasing, non-negative times in years, on each
    ///   curve's own day count.
    ///
    /// # Returns
    ///
    /// One row per time with columns `t` and `hazard_rate_change_bp`: `moved`
    /// less this curve, in basis points (0.0001) of annual intensity.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a time is not finite, non-negative and
    /// later than the one before it, or if either curve cannot be evaluated.
    pub fn rate_change_table(&self, moved: &HazardCurve, times: &[f64]) -> Result<TableEnvelope> {
        if times.iter().any(|t| !t.is_finite() || *t < 0.0)
            || times.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(crate::Error::Validation(
                "rate_change_table times must be finite, non-negative and strictly increasing"
                    .into(),
            ));
        }
        let changes = times
            .iter()
            .map(|&t| Ok((moved.hazard_rate(t)? - self.hazard_rate(t)?) * 1e4))
            .collect::<Result<_>>()?;
        f64_table([("t", times.to_vec()), ("hazard_rate_change_bp", changes)])
    }
}

impl InflationCurve {
    /// Export inflation curve knots as a two-column table (`t`, `cpi`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        f64_table([
            ("t", self.knots().to_vec()),
            ("cpi", self.cpi_levels().to_vec()),
        ])
    }
}

impl BaseCorrelationCurve {
    /// Export base correlation curve knots as a two-column table (`detachment_pct`, `correlation`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        f64_table([
            ("detachment_pct", self.detachment_points().to_vec()),
            ("correlation", self.correlations().to_vec()),
        ])
    }
}

impl PriceCurve {
    /// Export forward price curve knots as a two-column table (`t`, `price`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        f64_table([
            ("t", self.knots().to_vec()),
            ("price", self.prices().to_vec()),
        ])
    }
}

impl VolSurface {
    /// Export volatility surface grid points as a table (`expiry`, `secondary_value`, `vol`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let (expiry, (secondary_value, vol)): (Vec<f64>, (Vec<f64>, Vec<f64>)) = self
            .grid_points()
            .map(|(expiry, secondary_value, vol)| (expiry, (secondary_value, vol)))
            .unzip();
        f64_table([
            ("expiry", expiry),
            ("secondary_value", secondary_value),
            ("vol", vol),
        ])
    }
}

impl FxDeltaVolSurface {
    /// Export FX delta volatility surface pillars (`expiry`, `atm_vol`, `rr_25d`, `bf_25d`, and optional 10d columns).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let mut columns = vec![
            ("expiry", self.expiries().to_vec()),
            ("atm_vol", self.atm_vols().to_vec()),
            ("rr_25d", self.rr_25d().to_vec()),
            ("bf_25d", self.bf_25d().to_vec()),
        ];
        if let (Some(rr), Some(bf)) = (self.rr_10d(), self.bf_10d()) {
            columns.push(("rr_10d", rr.to_vec()));
            columns.push(("bf_10d", bf.to_vec()));
        }
        f64_table(columns)
    }
}

impl VolCubeExpirySlice {
    /// Export volatility cube expiry slice grid points (`expiry`, `tenor`, `strike`, `vol`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let (tenor, (strike, vol)): (Vec<f64>, (Vec<f64>, Vec<f64>)) = self
            .grid_points()
            .map(|(tenor, strike, vol)| (tenor, (strike, vol)))
            .unzip();
        f64_table([
            ("expiry", vec![self.expiry(); vol.len()]),
            ("tenor", tenor),
            ("strike", strike),
            ("vol", vol),
        ])
    }
}
