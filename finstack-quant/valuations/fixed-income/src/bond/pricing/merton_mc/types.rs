/// Monte Carlo sampling settings for one Merton PIK simulation.
///
/// These are the per-instrument Monte Carlo controls, resolved from the bond's
/// `instrument_pricing_overrides.model_config` by [`MertonMcRun::resolve`]; the
/// wire [`MertonMcConfig`](crate::MertonMcConfig) carries only the model and grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MertonMcRun {
    /// Optional physical-path selection and reporting currency for scalar engine inputs.
    /// Bond pricing derives the currency from its notional. Calibration always omits capture.
    pub capture: Option<(
        finstack_quant_models::capture::PathRequest,
        finstack_quant_core::currency::Currency,
    )>,
    /// Number of independent estimators; antithetic sampling simulates two
    /// paths per estimator.
    pub num_paths: usize,
    /// Root RNG seed; estimator `p` draws from stream
    /// [`path_stream(p)`](finstack_quant_core::math::random::path_stream) of it.
    pub seed: u64,
    /// Whether each estimator pairs its path with the sign-flipped mirror.
    pub antithetic: bool,
}

impl MertonMcRun {
    /// Resolve sampling settings from an instrument's explicit model configuration.
    ///
    /// Requires explicit `mc_paths` (in `2..=10_000_000`), `mc_antithetic`, and
    /// non-empty `mc_seed_scenario` on `model_config` (VALUATIONS-BONDS-08 §7:
    /// no embedded defaults).
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Instrument identifier hashed into the seed.
    /// * `model_config` - The instrument's
    ///   `instrument_pricing_overrides.model_config` (`mc_paths`,
    ///   `mc_antithetic`, `mc_seed_scenario`).
    ///
    /// # Errors
    ///
    /// Returns a validation error when `mc_paths`, `mc_antithetic`, or
    /// `mc_seed_scenario` is omitted or out of range.
    pub fn resolve(
        instrument_id: &finstack_quant_core::types::InstrumentId,
        model_config: &finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig,
    ) -> finstack_quant_core::Result<Self> {
        const MAX_MERTON_PATHS: usize = 10_000_000;
        let num_paths = model_config.mc_paths.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "Bond '{}' Merton MC requires explicit instrument_pricing_overrides.model_config.mc_paths",
                instrument_id.as_str()
            ))
        })?;
        if !(2..=MAX_MERTON_PATHS).contains(&num_paths) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Bond '{}' Merton MC mc_paths must be in 2..={MAX_MERTON_PATHS} (got {num_paths})",
                instrument_id.as_str()
            )));
        }
        let antithetic = model_config.mc_antithetic.ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "Bond '{}' Merton MC requires explicit instrument_pricing_overrides.model_config.mc_antithetic",
                instrument_id.as_str()
            ))
        })?;
        let seed_label = model_config
            .mc_seed_scenario
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "Bond '{}' Merton MC requires explicit non-empty instrument_pricing_overrides.model_config.mc_seed_scenario",
                    instrument_id.as_str()
                ))
            })?;
        Ok(Self {
            capture: None,
            num_paths,
            seed: model_config.mc_seed(instrument_id, seed_label),
            antithetic,
        })
    }
}

finstack_quant_core::wire_fields! {
    /// Result from Monte Carlo PIK pricing.
    #[derive(Debug, Clone, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct MertonMcResult {
        /// Requested physical-path diagnostics. PVs are dirty amounts in bond currency.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub capture: Option<finstack_quant_models::capture::PricingCapture>,
        /// Clean price as percentage of par when a qualified same-day
        /// settlement quote bridge applies (`settlement_date == as_of`), or
        /// `None` when valuing a holder claim without a qualified settlement
        /// clean/accrued bridge (VALUATIONS-BONDS-08 §8).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub clean_price_pct: Option<f64>,
        /// Dirty price as percentage of par: the mean simulated present value at
        /// the valuation date, including the full next coupon.
        pub dirty_price_pct: f64,
        /// Signed relative PV shortfall, `1 - mean(PV) / benchmark_PV`, as a
        /// decimal fraction. Null without a positive no-default benchmark PV.
        pub expected_loss: Option<f64>,
        /// Physical-leg PV sample standard deviation (L−1) divided by initial face.
        pub path_pv_dispersion_fraction: f64,
        /// Mean signed loss `(benchmark_PV - PV) / initial_face` over the worst
        /// 5% of physical legs by exact mass. A decimal fraction, negative for
        /// gains and null without a positive no-default benchmark PV.
        pub expected_shortfall_95: Option<f64>,
        /// Average PIK fraction across all coupon dates and paths.
        pub average_pik_fraction: f64,
        /// Effective spread in basis points against the same no-default payments,
        /// in the bond's `quote_compounding`.
        /// Null when the benchmark is unavailable.
        pub effective_spread_bp: Option<f64>,
        /// Path-level statistics.
        pub path_statistics: PathStatistics,
        /// Number of independent estimators used (antithetic pairs count once).
        pub num_paths: usize,
        /// Number of physical trajectories, including a reflected leg for each antithetic pair.
        #[schemars(with = "u32")]
        #[serde(with = "finstack_quant_core::wire::count")]
        pub num_simulated_paths: usize,
        /// Standard error of the dirty price estimate (percentage of par).
        pub standard_error: f64,
    }

    #[serde(remote = "MertonMcResult", deny_unknown_fields)]
    struct MertonMcResultWire;
}

impl serde::Serialize for MertonMcResult {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate_owner().map_err(serde::ser::Error::custom)?;
        MertonMcResultWire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for MertonMcResult {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let result = MertonMcResultWire::deserialize(deserializer)?;
        result.validate_owner().map_err(serde::de::Error::custom)?;
        Ok(result)
    }
}

/// Path-level statistics from the Monte Carlo simulation.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PathStatistics {
    /// Fraction of physical paths that defaulted.
    pub default_rate: f64,
    /// Number of physical paths that defaulted (denominator of `avg_default_time` and `avg_recovery_rate`).
    #[schemars(with = "u32")]
    #[serde(with = "finstack_quant_core::wire::count")]
    pub defaulted_paths: usize,
    /// Number of physical paths that survived to maturity (denominator of `avg_terminal_notional`).
    #[schemars(with = "u32")]
    #[serde(with = "finstack_quant_core::wire::count")]
    pub surviving_paths: usize,
    /// Average default time (in years) among defaulted paths, or `None` when no path defaulted.
    pub avg_default_time: Option<f64>,
    /// Average terminal notional (reflects PIK accrual) among surviving paths, or `None` when none survived.
    pub avg_terminal_notional: Option<f64>,
    /// Average recovery rate (decimal fraction) among defaulted paths, or `None` when no path defaulted.
    pub avg_recovery_rate: Option<f64>,
    /// Fraction of eligible coupon-parent events where positive PIK capitalization occurred.
    pub pik_exercise_rate: f64,
    /// Number of eligible coupon-parent events with positive PIK capitalization.
    #[schemars(with = "u32")]
    #[serde(with = "finstack_quant_core::wire::count")]
    pub pik_event_count: usize,
    /// Total eligible coupon-parent events reached prior to default across all physical paths.
    #[schemars(with = "u32")]
    #[serde(with = "finstack_quant_core::wire::count")]
    pub eligible_coupon_event_count: usize,
}

impl MertonMcResult {
    fn validate_owner(&self) -> finstack_quant_core::Result<()> {
        let paired = self.num_paths != self.num_simulated_paths;
        if self.num_paths < 2
            || (paired && self.num_paths.checked_mul(2) != Some(self.num_simulated_paths))
            || self.capture.as_ref().is_some_and(|capture| {
                capture.error.is_none()
                    && (capture.path_count() != Some(self.num_simulated_paths)
                        || capture.paths.as_ref().is_some_and(|data| {
                            data.model != "merton_pik"
                                || data.run.as_ref().is_none_or(|run| run.antithetic != paired)
                                || data
                                    .paths
                                    .iter()
                                    .any(|path| path.antithetic.is_some() != paired)
                        }))
            })
        {
            return Err(finstack_quant_core::Error::Validation(
                "Merton physical paths conflict with the estimator count or sampling design".into(),
            ));
        }
        Ok(())
    }

    /// Export one row with prices per 100 face, decimal loss fractions,
    /// spread in basis points and nulls for unavailable benchmark diagnostics.
    ///
    /// Estimator and physical counts are signed 64-bit columns. Counts beyond
    /// that range return an error. Path statistics retain their original units.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let mut columns = vec![
            TableColumn::new(
                "clean_price_pct",
                TableColumnData::NullableFloat64(vec![self.clean_price_pct]),
            ),
            TableColumn::new(
                "dirty_price_pct",
                TableColumnData::Float64(vec![self.dirty_price_pct]),
            ),
            TableColumn::new(
                "expected_loss",
                TableColumnData::NullableFloat64(vec![self.expected_loss]),
            ),
            TableColumn::new(
                "path_pv_dispersion_fraction",
                TableColumnData::Float64(vec![self.path_pv_dispersion_fraction]),
            ),
            TableColumn::new(
                "expected_shortfall_95",
                TableColumnData::NullableFloat64(vec![self.expected_shortfall_95]),
            ),
            TableColumn::new(
                "average_pik_fraction",
                TableColumnData::Float64(vec![self.average_pik_fraction]),
            ),
            TableColumn::new(
                "effective_spread_bp",
                TableColumnData::NullableFloat64(vec![self.effective_spread_bp]),
            ),
        ];
        for (name, count) in [
            ("num_paths", self.num_paths),
            ("num_simulated_paths", self.num_simulated_paths),
        ] {
            columns.push(TableColumn::new(
                name,
                TableColumnData::Int64(vec![i64::try_from(count).map_err(|_| {
                    finstack_quant_core::Error::Validation(format!("{name} exceeds i64"))
                })?]),
            ));
        }
        columns.push(TableColumn::new(
            "standard_error",
            TableColumnData::Float64(vec![self.standard_error]),
        ));
        columns.push(TableColumn::new(
            "default_rate",
            TableColumnData::Float64(vec![self.path_statistics.default_rate]),
        ));
        for (name, count) in [
            ("defaulted_paths", self.path_statistics.defaulted_paths),
            ("surviving_paths", self.path_statistics.surviving_paths),
        ] {
            columns.push(TableColumn::new(
                name,
                TableColumnData::Int64(vec![i64::try_from(count).map_err(|_| {
                    finstack_quant_core::Error::Validation(format!("{name} exceeds i64"))
                })?]),
            ));
        }
        columns.push(TableColumn::new(
            "avg_default_time",
            TableColumnData::NullableFloat64(vec![self.path_statistics.avg_default_time]),
        ));
        columns.push(TableColumn::new(
            "avg_terminal_notional",
            TableColumnData::NullableFloat64(vec![self.path_statistics.avg_terminal_notional]),
        ));
        columns.push(TableColumn::new(
            "avg_recovery_rate",
            TableColumnData::NullableFloat64(vec![self.path_statistics.avg_recovery_rate]),
        ));
        columns.push(TableColumn::new(
            "pik_exercise_rate",
            TableColumnData::Float64(vec![self.path_statistics.pik_exercise_rate]),
        ));
        for (name, count) in [
            ("pik_event_count", self.path_statistics.pik_event_count),
            (
                "eligible_coupon_event_count",
                self.path_statistics.eligible_coupon_event_count,
            ),
        ] {
            columns.push(TableColumn::new(
                name,
                TableColumnData::Int64(vec![i64::try_from(count).map_err(|_| {
                    finstack_quant_core::Error::Validation(format!("{name} exceeds i64"))
                })?]),
            ));
        }
        TableEnvelope::new(columns, Default::default())
    }
}
