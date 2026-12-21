//! Quote measurements and capacity scenarios.

use super::invalid_input;
use finstack_quant_core::Result;
use finstack_quant_core::math::stats::exact::{rational, rational_to_f64};
use finstack_quant_core::validation::validate_f64_non_negative;
use serde::{Deserialize, Serialize};

// The public variants can be built directly in Rust. Enforce their schema
// on output as well, before a JSON serializer can turn NaN into null.
fn serialize_nonnegative<S: serde::Serializer>(
    value: &f64,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    validate_f64_non_negative(*value, "liquidity quantity").map_err(serde::ser::Error::custom)?;
    serializer.serialize_f64(*value)
}

fn deserialize_spread<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<f64, D::Error> {
    let value = f64::deserialize(deserializer)?;
    validate_f64_non_negative(value, "spread_volatility").map_err(serde::de::Error::custom)?;
    Ok(value)
}

/// Observed standard deviation of the **full** spread, including its scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum SpreadVolatility {
    /// Decimal relative spread standard deviation.
    Relative(
        #[serde(
            serialize_with = "serialize_nonnegative",
            deserialize_with = "deserialize_spread"
        )]
        #[schemars(range(min = 0.0))]
        f64,
    ),
    /// Absolute spread standard deviation in currency per traded unit.
    Absolute(
        #[serde(
            serialize_with = "serialize_nonnegative",
            deserialize_with = "deserialize_spread"
        )]
        #[schemars(range(min = 0.0))]
        f64,
    ),
}

/// Validated quote and historical statistics for one instrument.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawProfile")]
#[schemars(!try_from,deny_unknown_fields,extend("required"=["instrument_id","bid","ask","avg_daily_volume","observation_days","spread_volatility"]))]
pub struct LiquidityProfile {
    /// Trimmed case-sensitive instrument identifier.
    instrument_id: String,
    /// Quoted bid in currency per unit.
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    bid: f64,
    /// Quoted ask in currency per unit.
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    ask: f64,
    /// Average daily volume in units per trading day.
    #[schemars(range(min = 0.0))]
    avg_daily_volume: f64,
    /// Observation window in trading days.
    #[schemars(range(min = 1))]
    observation_days: u32,
    /// Full-spread standard deviation, null if unavailable.
    spread_volatility: Option<SpreadVolatility>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProfile {
    instrument_id: String,
    bid: f64,
    ask: f64,
    avg_daily_volume: f64,
    observation_days: u32,
    #[serde(deserialize_with = "serde::Deserialize::deserialize")]
    spread_volatility: Option<SpreadVolatility>,
}

impl TryFrom<RawProfile> for LiquidityProfile {
    type Error = finstack_quant_core::Error;
    fn try_from(raw: RawProfile) -> Result<Self> {
        Self::new(
            raw.instrument_id,
            raw.bid,
            raw.ask,
            raw.avg_daily_volume,
            raw.observation_days,
            raw.spread_volatility,
        )
    }
}

impl LiquidityProfile {
    /// Validate a quote and the selected historical window.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Case-sensitive nonempty identifier without surrounding whitespace.
    /// * `bid` - Positive finite bid in currency per traded unit.
    /// * `ask` - Finite ask at or above bid in the same unit.
    /// * `avg_daily_volume` - Nonnegative average units traded per trading day.
    /// * `observation_days` - Positive trading-day count for the historical inputs.
    /// * `spread_volatility` - Optional nonnegative full-spread SD with explicit units.
    pub fn new(
        instrument_id: impl Into<String>,
        bid: f64,
        ask: f64,
        avg_daily_volume: f64,
        observation_days: u32,
        spread_volatility: Option<SpreadVolatility>,
    ) -> Result<Self> {
        let instrument_id = instrument_id.into();
        if instrument_id.is_empty() || instrument_id.trim() != instrument_id {
            return Err(invalid_input(
                "instrument_id must be nonempty and already trimmed",
            ));
        }
        if !bid.is_finite() || !ask.is_finite() || bid <= 0.0 || bid > ask {
            return Err(invalid_input("quotes must be finite with 0 < bid <= ask"));
        }
        if !avg_daily_volume.is_finite() || avg_daily_volume < 0.0 || observation_days == 0 {
            return Err(invalid_input(
                "avg_daily_volume must be finite and nonnegative and observation_days positive",
            ));
        }
        if let Some(SpreadVolatility::Absolute(sd) | SpreadVolatility::Relative(sd)) =
            spread_volatility
        {
            validate_f64_non_negative(sd, "spread_volatility")?;
        }
        Ok(Self {
            instrument_id,
            bid,
            ask,
            avg_daily_volume,
            observation_days,
            spread_volatility,
        })
    }

    /// Case-sensitive instrument identifier.
    pub fn instrument_id(&self) -> &str {
        &self.instrument_id
    }
    /// Bid price in currency per unit.
    pub fn bid(&self) -> f64 {
        self.bid
    }
    /// Ask price in currency per unit.
    pub fn ask(&self) -> f64 {
        self.ask
    }
    /// Average traded units per trading day.
    pub fn avg_daily_volume(&self) -> f64 {
        self.avg_daily_volume
    }
    /// Historical observation window in trading days.
    pub fn observation_days(&self) -> u32 {
        self.observation_days
    }
    /// Optional tagged full-spread standard deviation as observed.
    pub fn spread_volatility(&self) -> Option<SpreadVolatility> {
        self.spread_volatility
    }
    /// Arithmetic quote midpoint in currency per unit.
    pub fn mid(&self) -> f64 {
        self.bid.midpoint(self.ask)
    }
    /// Full bid-ask spread in currency per unit.
    pub fn spread(&self) -> f64 {
        self.ask - self.bid
    }
    /// Half the full spread in currency per unit. Rejects nonzero underflow.
    pub fn half_spread(&self) -> Result<f64> {
        rational_to_f64(&((rational(self.ask)? - rational(self.bid)?) / rational(2.0)?))
    }
    /// Full spread as a fraction of the unrounded arithmetic midpoint.
    pub fn relative_spread(&self) -> Result<f64> {
        let (bid, ask) = (rational(self.bid)?, rational(self.ask)?);
        rational_to_f64(&((&ask - &bid) * rational(2.0)? / (ask + bid)))
    }
    /// Relative full-spread SD. Divides absolute SD by a fixed quote midpoint,
    /// which can differ from the historical SD of varying relative spreads.
    pub fn relative_spread_volatility(&self) -> Result<Option<f64>> {
        match self.spread_volatility {
            None => Ok(None),
            Some(SpreadVolatility::Relative(sd)) => Ok(Some(sd)),
            Some(SpreadVolatility::Absolute(sd)) => rational_to_f64(
                &(rational(sd)? * rational(2.0)? / (rational(self.ask)? + rational(self.bid)?)),
            )
            .map(Some),
        }
    }
}

/// Modelled unwind time for known capacity.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LiquidationHorizon {
    /// A finite horizon including the zero quantity case.
    Finite {
        /// Fractional trading days.
        #[serde(serialize_with = "serialize_nonnegative")]
        #[schemars(range(min = 0.0))]
        days: f64,
    },
    /// A nonzero quantity cannot trade at the given ADV and participation.
    NoCapacity,
}

impl LiquidationHorizon {
    /// Fractional trading days of a finite horizon; `None` when the position
    /// cannot trade at the given capacity.
    #[must_use]
    pub fn days(&self) -> Option<f64> {
        match self {
            Self::Finite { days } => Some(*days),
            Self::NoCapacity => None,
        }
    }
}

/// Estimate unwind time using a constant fraction of average daily volume.
///
/// # Arguments
///
/// * `position_quantity` - Finite signed shares or contracts. Zero needs zero days.
/// * `adv` - Finite nonnegative average daily volume in the same units.
/// * `participation_rate` - Fraction of each day's ADV available, in [0, 1].
pub fn days_to_liquidate(
    position_quantity: f64,
    adv: f64,
    participation_rate: f64,
) -> Result<LiquidationHorizon> {
    if !position_quantity.is_finite()
        || !adv.is_finite()
        || adv < 0.0
        || !(0.0..=1.0).contains(&participation_rate)
    {
        return Err(invalid_input(
            "quantity must be finite, ADV finite and nonnegative, participation_rate in [0,1]",
        ));
    }
    if position_quantity == 0.0 {
        return Ok(LiquidationHorizon::Finite { days: 0.0 });
    }
    if adv == 0.0 || participation_rate == 0.0 {
        return Ok(LiquidationHorizon::NoCapacity);
    }
    let days = rational_to_f64(
        &(rational(position_quantity.abs())? / (rational(adv)? * rational(participation_rate)?)),
    )?;
    Ok(LiquidationHorizon::Finite { days })
}

/// Liquidity tiers under four caller-selected trading-day cutoffs.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LiquidityTier {
    /// Below the first cutoff.
    Tier1,
    /// At or above the first cutoff and below the second.
    Tier2,
    /// At or above the second cutoff and below the third.
    Tier3,
    /// At or above the third cutoff and below the fourth.
    Tier4,
    /// At or above the fourth cutoff.
    Tier5,
}

impl std::fmt::Display for LiquidityTier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Tier1 => write!(f, "Tier1"),
            Self::Tier2 => write!(f, "Tier2"),
            Self::Tier3 => write!(f, "Tier3"),
            Self::Tier4 => write!(f, "Tier4"),
            Self::Tier5 => write!(f, "Tier5"),
        }
    }
}

fn validate_tier_thresholds(tier_thresholds: [f64; 4]) -> Result<[f64; 4]> {
    let mut prev = 0.0;
    for (idx, threshold) in tier_thresholds.iter().copied().enumerate() {
        if !(threshold.is_finite() && threshold > 0.0) {
            return Err(invalid_input(format!(
                "liquidity tier_thresholds[{idx}] must be finite and positive, got {threshold}"
            )));
        }
        if threshold <= prev {
            return Err(invalid_input(format!(
                "liquidity tier_thresholds[{idx}] ({threshold}) must be greater than the \
                 prior threshold ({prev})"
            )));
        }
        prev = threshold;
    }
    Ok(tier_thresholds)
}

/// Classify a finite unwind horizon. Equality enters the next tier.
///
/// # Arguments
///
/// * `days_to_liquidate` - Finite nonnegative fractional trading days.
/// * `thresholds` - Four strictly increasing finite positive trading-day cutoffs.
pub fn liquidity_tier(days_to_liquidate: f64, thresholds: [f64; 4]) -> Result<LiquidityTier> {
    if !days_to_liquidate.is_finite() || days_to_liquidate < 0.0 {
        return Err(invalid_input(
            "days_to_liquidate must be finite and nonnegative",
        ));
    }
    let [t1, t2, t3, t4] = validate_tier_thresholds(thresholds)?;
    let tier = if days_to_liquidate < t1 {
        LiquidityTier::Tier1
    } else if days_to_liquidate < t2 {
        LiquidityTier::Tier2
    } else if days_to_liquidate < t3 {
        LiquidityTier::Tier3
    } else if days_to_liquidate < t4 {
        LiquidityTier::Tier4
    } else {
        LiquidityTier::Tier5
    };
    Ok(tier)
}

/// Tabulate days to exit and liquidity tier for several positions.
///
/// Applies [`days_to_liquidate`] and, for a finite horizon, [`liquidity_tier`]
/// to each position in input order.
///
/// # Arguments
///
/// * `position_ids` - Row labels, one per position.
/// * `quantities` - Finite signed quantities held, aligned with
///   `position_ids`, each in the same unit as its daily volume (face,
///   notional, shares or contracts).
/// * `daily_volumes` - Finite nonnegative volumes that trade on a typical
///   day, aligned with `position_ids`.
/// * `participation_rate` - Fraction of each day's volume the desk may trade,
///   in `[0, 1]`.
/// * `tier_thresholds` - Four strictly increasing finite positive trading-day
///   cutoffs; equality enters the next tier.
///
/// # Returns
///
/// Columns `position_id`, `quantity`, `daily_volume`, `days_to_exit`
/// (fractional trading days, null when the position cannot trade at the given
/// capacity) and `tier` (`tier1` ... `tier5`, null with no capacity).
///
/// # Errors
///
/// Rejects inputs of different lengths and the inputs [`days_to_liquidate`]
/// and [`liquidity_tier`] reject.
pub fn liquidation_table(
    position_ids: &[String],
    quantities: &[f64],
    daily_volumes: &[f64],
    participation_rate: f64,
    tier_thresholds: [f64; 4],
) -> Result<finstack_quant_core::table::TableEnvelope> {
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
    if quantities.len() != position_ids.len() || daily_volumes.len() != position_ids.len() {
        return Err(invalid_input(
            "position_ids, quantities and daily_volumes must have the same length",
        ));
    }
    validate_tier_thresholds(tier_thresholds)?;
    let mut days = Vec::with_capacity(position_ids.len());
    let mut tiers = Vec::with_capacity(position_ids.len());
    for (&quantity, &volume) in quantities.iter().zip(daily_volumes) {
        let horizon = days_to_liquidate(quantity, volume, participation_rate)?.days();
        let tier = horizon
            .map(|d| liquidity_tier(d, tier_thresholds))
            .transpose()?
            .map(|tier| finstack_quant_core::wire::serde_label(&tier))
            .transpose()?;
        days.push(horizon);
        tiers.push(tier);
    }
    TableEnvelope::new(
        vec![
            TableColumn::new(
                "position_id",
                TableColumnData::String(position_ids.to_vec()),
            ),
            TableColumn::new("quantity", TableColumnData::Float64(quantities.to_vec())),
            TableColumn::new(
                "daily_volume",
                TableColumnData::Float64(daily_volumes.to_vec()),
            ),
            TableColumn::new("days_to_exit", TableColumnData::NullableFloat64(days)),
            TableColumn::new("tier", TableColumnData::NullableString(tiers)),
        ],
        Default::default(),
    )
}
