//! Snowball / Inverse Floater structured note instrument definition.

use crate::exotics::hw1f_note::{
    ObservedCouponFixing, PendingNoteCoupon, RateNotePeriod, build_floating_coupon_flow,
    build_principal_redemption_flow, checked_decimal_mul, period_accrual_fraction,
    resolve_rate_note_periods, signed_money, validate_rate_note_periods,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::decimal::{decimal_to_f64_nearest, f64_to_decimal};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_core::{Error, Result, validation};
use finstack_quant_valuations_core::impl_instrument_base;
use finstack_quant_valuations_core::instruments::{PaymentDisposition, Position};
use rust_decimal::Decimal;
use std::collections::BTreeSet;

/// Snowball or inverse-floater variant carrying only its variant-specific terms.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SnowballVariant {
    /// Path-dependent snowball: `c_i = clamp(c_{i-1} + fixed_rate - floating_rate, floor, cap)`.
    Snowball {
        /// Non-negative initial annual decimal coupon rate (`c_0`) seeding the first reset.
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        initial_coupon: Decimal,
    },
    /// Inverse floater: `c_i = clamp(fixed_rate - gearing * floating_rate, floor, cap)`.
    InverseFloater {
        /// Positive annual decimal multiplier applied to the floating index fixing.
        #[serde(with = "finstack_quant_core::wire::decimal")]
        #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
        gearing: Decimal,
    },
}

/// Authorized historical state for a seasoned snowball or inverse-floater note.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SnowballState {
    /// Ordered prefix of authorized index fixings covering elapsed periods.
    FixingPrefix {
        /// Ordered fixings covering the exact elapsed prefix of the schedule.
        fixings: Vec<ObservedCouponFixing>,
    },
    /// Validated point-in-time snapshot summarizing the processed prefix.
    Snapshot {
        /// Number of leading coupon periods already fixed and processed.
        processed_periods: usize,
        /// Last applied annual decimal coupon rate after `processed_periods`
        /// (required for `SnowballVariant::Snowball`, omitted for `InverseFloater`).
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "finstack_quant_core::wire::optional_decimal"
        )]
        #[schemars(with = "Option<finstack_quant_core::wire::DecimalWire>")]
        last_applied_coupon: Option<Decimal>,
        /// Fixed coupons from the processed prefix that remain unpaid as of valuation.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pending_coupons: Vec<PendingNoteCoupon>,
    },
}

/// Snowball structured note.
///
/// The coupon in each period depends on the previous period's coupon,
/// creating a path-dependent "snowball" accumulation:
///
/// ```text
/// c_i = clamp(c_{i-1} + fixed_rate - L_i, coupon_floor, coupon_cap)
/// ```
///
/// where `L_i` is the floating rate and `c_0 = initial_coupon`.
///
/// # Variants
///
/// - **Snowball**: Path-dependent recursion with unit gearing and `initial_coupon`.
/// - **Inverse Floater**: `clamp(fixed_rate - gearing * L_i, coupon_floor, coupon_cap)`
///   with positive `gearing` and no prior-coupon state.
///
/// # References
///
/// - Brigo, D., & Mercurio, F. (2006). *Interest Rate Models*. Chapter 14. `docs/REFERENCES.md#brigo-mercurio-2006-interest-rate-models`
#[derive(
    finstack_quant_valuations_macros::FinancialBuilder,
    PartialEq,
    Clone,
    Debug,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct Snowball {
    /// Unique instrument identifier.
    pub id: InstrumentId,
    /// Holder position direction (`long` receives coupons and par; `short` pays).
    pub position: Position,
    /// Snowball or inverse floater variant with variant-specific parameters.
    pub variant: SnowballVariant,
    /// Fixed rate component as a decimal annual rate (`0.05` = 5%).
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub fixed_rate: Decimal,
    /// Non-negative floor on each period annual coupon rate (typically `0`).
    #[serde(with = "finstack_quant_core::wire::decimal")]
    #[schemars(with = "finstack_quant_core::wire::DecimalWire")]
    pub coupon_floor: Decimal,
    /// Optional cap on each period annual coupon rate (strictly above `coupon_floor`).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "finstack_quant_core::wire::optional_decimal"
    )]
    #[schemars(with = "Option<finstack_quant_core::wire::DecimalWire>")]
    pub coupon_cap: Option<Decimal>,
    /// Notional face amount in the note currency.
    pub notional: Money,
    /// Accrual start of the first coupon period (and first fixing date when `periods` is omitted).
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// Coupon payment dates, one per period, strictly ascending and after
    /// `start_date`. When `periods` is omitted, period `i` accrues from the
    /// previous payment date (or `start_date`) to `payment_dates[i]` and fixes
    /// in advance at its start.
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub payment_dates: Vec<Date>,
    /// Optional explicit per-period schedule separating fixing, index start/end,
    /// accrual start/end, and payment dates (including overlapping reset/payment dates).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub periods: Option<Vec<RateNotePeriod>>,
    /// Authorized historical fixing prefix or validated snapshot for seasoned notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seasoned_state: Option<SnowballState>,
    /// Recorded settlement disposition of maturity principal once due.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal_status: Option<PaymentDisposition>,
    /// Rates forward curve that projects the floating index (also the fixing-series key).
    pub forward_curve_id: CurveId,
    /// Contractual tenor of the observed floating index (must match the forward curve tenor).
    pub index_tenor: Tenor,
    /// Discount curve ID.
    pub discount_curve_id: CurveId,
    /// Day count convention for coupon accrual (and default index day count).
    pub day_count: DayCount,
    /// Instrument-owned pricing inputs.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub instrument_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides,
    /// Metric-time pricing configuration.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub metric_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::MetricPricingOverrides,
    /// Scenario-only pricing adjustments.
    #[serde(
        default,
        skip_serializing_if = "finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides::is_empty"
    )]
    #[builder(default)]
    pub scenario_pricing_overrides:
        finstack_quant_valuations_core::instruments::pricing_overrides::ScenarioPricingOverrides,
    /// Attributes.
    #[builder(default)]
    #[serde(default)]
    pub attributes: Attributes,
}

finstack_quant_valuations_core::validate_on_deserialize!(Snowball);

/// One resolved fixed coupon from a seasoned snowball prefix or snapshot.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedFixedSnowballCoupon {
    pub(crate) period_index: usize,
    pub(crate) period: RateNotePeriod,
    pub(crate) accrual_fraction: f64,
    pub(crate) coupon_rate: Decimal,
    pub(crate) observed_fixing: Option<Decimal>,
    pub(crate) amount: Money,
}

/// Output of validating and replaying `Snowball::seasoned_state` as of `as_of`.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedSnowballPrefix {
    pub(crate) processed_periods: usize,
    pub(crate) prev_coupon: Decimal,
    pub(crate) payable_coupons: Vec<ResolvedFixedSnowballCoupon>,
}

impl Snowball {
    /// Resolve the effective per-period schedule (explicit `periods` or consecutive boundaries).
    pub(crate) fn resolved_periods(&self) -> Result<Vec<RateNotePeriod>> {
        resolve_rate_note_periods(
            self.start_date,
            &self.payment_dates,
            self.index_tenor,
            self.periods.as_deref(),
        )
    }

    /// Validate the snowball parameters and any explicit schedule or seasoned state.
    pub fn validate(&self) -> Result<()> {
        validation::require_with(!self.payment_dates.is_empty(), || {
            "Snowball requires at least one payment date".to_string()
        })?;

        if let Some(periods) = &self.periods {
            validate_rate_note_periods("Snowball", self.start_date, &self.payment_dates, periods)?;
        } else {
            validation::validate_sorted_strict(
                &self.period_boundaries(),
                "Snowball start_date followed by payment_dates",
            )?;
        }

        validation::validate_f64_positive(self.notional.amount(), "Snowball notional")?;

        validation::require_with(self.coupon_floor >= Decimal::ZERO, || {
            format!(
                "Snowball coupon_floor ({}) must be non-negative",
                self.coupon_floor
            )
        })?;

        if let Some(cap) = self.coupon_cap {
            validation::require_with(cap > self.coupon_floor, || {
                format!(
                    "Snowball coupon_cap ({cap}) must be strictly greater than coupon_floor ({})",
                    self.coupon_floor
                )
            })?;
        }

        match self.variant {
            SnowballVariant::Snowball { initial_coupon } => {
                validation::require_with(initial_coupon >= Decimal::ZERO, || {
                    format!("Snowball initial_coupon ({initial_coupon}) must be non-negative")
                })?;
            }
            SnowballVariant::InverseFloater { gearing } => {
                validation::require_with(gearing > Decimal::ZERO, || {
                    format!("Snowball InverseFloater gearing ({gearing}) must be positive")
                })?;
            }
        }

        if let Some(state) = &self.seasoned_state {
            let periods = self.resolved_periods()?;
            match state {
                SnowballState::FixingPrefix { fixings } => {
                    validation::require_with(fixings.len() <= periods.len(), || {
                        format!(
                            "Snowball '{}' seasoned fixing prefix length ({}) exceeds schedule length ({})",
                            self.id,
                            fixings.len(),
                            periods.len()
                        )
                    })?;
                    for (idx, (obs, period)) in fixings.iter().zip(&periods).enumerate() {
                        validation::require_with(obs.fixing_date == period.fixing_date, || {
                            format!(
                                "Snowball '{}' fixing[{idx}] date ({}) does not match period fixing_date ({})",
                                self.id, obs.fixing_date, period.fixing_date
                            )
                        })?;
                    }
                }
                SnowballState::Snapshot {
                    processed_periods,
                    last_applied_coupon,
                    pending_coupons,
                } => {
                    validation::require_with(*processed_periods <= periods.len(), || {
                        format!(
                            "Snowball '{}' snapshot processed_periods ({processed_periods}) exceeds schedule length ({})",
                            self.id,
                            periods.len()
                        )
                    })?;
                    match self.variant {
                        SnowballVariant::Snowball { .. } => {
                            let applied = last_applied_coupon.ok_or_else(|| {
                                Error::Validation(format!(
                                    "Snowball '{}' snapshot requires last_applied_coupon for Snowball variant",
                                    self.id
                                ))
                            })?;
                            validation::require_with(applied >= Decimal::ZERO, || {
                                format!(
                                    "Snowball '{}' snapshot last_applied_coupon ({applied}) must be non-negative",
                                    self.id
                                )
                            })?;
                            if *processed_periods > 0 {
                                validation::require_with(applied >= self.coupon_floor, || {
                                    format!(
                                        "Snowball '{}' snapshot last_applied_coupon ({applied}) is below coupon_floor ({})",
                                        self.id, self.coupon_floor
                                    )
                                })?;
                                if let Some(cap) = self.coupon_cap {
                                    validation::require_with(applied <= cap, || {
                                        format!(
                                            "Snowball '{}' snapshot last_applied_coupon ({applied}) exceeds coupon_cap ({cap})",
                                            self.id
                                        )
                                    })?;
                                }
                            }
                        }
                        SnowballVariant::InverseFloater { .. } => {
                            validation::require_with(last_applied_coupon.is_none(), || {
                                format!(
                                    "Snowball '{}' InverseFloater snapshot must not set last_applied_coupon",
                                    self.id
                                )
                            })?;
                        }
                    }
                    let mut seen = BTreeSet::new();
                    for pending in pending_coupons {
                        validation::require_with(
                            pending.period_index < *processed_periods,
                            || {
                                format!(
                                    "Snowball '{}' pending coupon period_index ({}) must be < processed_periods ({processed_periods})",
                                    self.id, pending.period_index
                                )
                            },
                        )?;
                        validation::require_with(seen.insert(pending.period_index), || {
                            format!(
                                "Snowball '{}' duplicate pending coupon for period_index {}",
                                self.id, pending.period_index
                            )
                        })?;
                        let period = &periods[pending.period_index];
                        validation::require_with(
                            pending.payment_date == period.payment_date,
                            || {
                                format!(
                                    "Snowball '{}' pending coupon payment_date ({}) does not match period {} payment_date ({})",
                                    self.id,
                                    pending.payment_date,
                                    pending.period_index,
                                    period.payment_date
                                )
                            },
                        )?;
                        validation::require_with(
                            pending.amount.currency() == self.notional.currency(),
                            || {
                                format!(
                                    "Snowball '{}' pending coupon currency ({}) must match note currency ({})",
                                    self.id,
                                    pending.amount.currency(),
                                    self.notional.currency()
                                )
                            },
                        )?;
                        validation::require_with(
                            pending.amount.amount_decimal() >= Decimal::ZERO,
                            || {
                                format!(
                                    "Snowball '{}' pending coupon amount must be non-negative",
                                    self.id
                                )
                            },
                        )?;
                        validation::require_with(pending.coupon_rate >= Decimal::ZERO, || {
                            format!(
                                "Snowball '{}' pending coupon_rate must be non-negative",
                                self.id
                            )
                        })?;
                    }
                }
            }
        }

        Ok(())
    }

    /// Resolve and validate seasoned prefix state against `as_of` and `market.get_information_date`.
    pub(crate) fn resolve_seasoned_prefix(
        &self,
        periods: &[RateNotePeriod],
        market: &MarketContext,
        as_of: Date,
    ) -> Result<ResolvedSnowballPrefix> {
        let known_date = market.get_information_date(as_of);
        let strictly_elapsed = periods.iter().take_while(|p| p.fixing_date < as_of).count();
        let seed_coupon = match self.variant {
            SnowballVariant::Snowball { initial_coupon } => initial_coupon,
            SnowballVariant::InverseFloater { .. } => Decimal::ZERO,
        };

        match &self.seasoned_state {
            None => {
                if strictly_elapsed > 0 {
                    return Err(Error::Validation(format!(
                        "Seasoned Snowball '{}' has {strictly_elapsed} elapsed fixing(s) before {as_of} and requires seasoned_state (fixing_prefix or snapshot)",
                        self.id
                    )));
                }
                Ok(ResolvedSnowballPrefix {
                    processed_periods: 0,
                    prev_coupon: seed_coupon,
                    payable_coupons: Vec::new(),
                })
            }
            Some(SnowballState::FixingPrefix { fixings }) => {
                if fixings.len() < strictly_elapsed {
                    return Err(Error::Validation(format!(
                        "Seasoned Snowball '{}' fixing prefix covers {} period(s) but {strictly_elapsed} fixing(s) elapsed before {as_of}",
                        self.id,
                        fixings.len()
                    )));
                }
                let mut prev_coupon = seed_coupon;
                let mut payable_coupons = Vec::new();
                for (idx, (obs, period)) in fixings.iter().zip(periods).enumerate() {
                    if obs.fixing_date > known_date {
                        return Err(Error::Validation(format!(
                            "Snowball '{}' cannot supply observed fixing for future fixing date {} (information date {known_date})",
                            self.id, obs.fixing_date
                        )));
                    }
                    let coupon_rate = self.compute_coupon_decimal(obs.rate, prev_coupon)?;
                    let accrual_fraction =
                        period_accrual_fraction("Snowball", &self.id, self.day_count, period)?;
                    let accrual_dec = f64_to_decimal(accrual_fraction)?;
                    let period_fraction = checked_decimal_mul(coupon_rate, accrual_dec)?;
                    let amount = self.notional.checked_mul(period_fraction)?;
                    prev_coupon = coupon_rate;

                    if PaymentDisposition::payable(obs.coupon_status, period.payment_date, as_of)? {
                        payable_coupons.push(ResolvedFixedSnowballCoupon {
                            period_index: idx,
                            period: *period,
                            accrual_fraction,
                            coupon_rate,
                            observed_fixing: Some(obs.rate),
                            amount,
                        });
                    }
                }
                Ok(ResolvedSnowballPrefix {
                    processed_periods: fixings.len(),
                    prev_coupon,
                    payable_coupons,
                })
            }
            Some(SnowballState::Snapshot {
                processed_periods,
                last_applied_coupon,
                pending_coupons,
            }) => {
                if *processed_periods < strictly_elapsed {
                    return Err(Error::Validation(format!(
                        "Seasoned Snowball '{}' snapshot covers {processed_periods} period(s) but {strictly_elapsed} fixing(s) elapsed before {as_of}",
                        self.id
                    )));
                }
                for (idx, period) in periods.iter().take(*processed_periods).enumerate() {
                    if period.fixing_date > known_date {
                        return Err(Error::Validation(format!(
                            "Snowball '{}' snapshot covers future period {idx} fixing date {} (information date {known_date})",
                            self.id, period.fixing_date
                        )));
                    }
                }
                let prev_coupon = match self.variant {
                    SnowballVariant::Snowball { .. } => last_applied_coupon.ok_or_else(|| {
                        Error::Validation(format!(
                            "Snowball '{}' snapshot missing last_applied_coupon",
                            self.id
                        ))
                    })?,
                    SnowballVariant::InverseFloater { .. } => Decimal::ZERO,
                };
                let mut payable_coupons = Vec::new();
                for pending in pending_coupons {
                    let period = periods[pending.period_index];
                    if PaymentDisposition::payable(
                        pending.coupon_status,
                        pending.payment_date,
                        as_of,
                    )? {
                        let accrual_fraction =
                            period_accrual_fraction("Snowball", &self.id, self.day_count, &period)?;
                        payable_coupons.push(ResolvedFixedSnowballCoupon {
                            period_index: pending.period_index,
                            period,
                            accrual_fraction,
                            coupon_rate: pending.coupon_rate,
                            observed_fixing: None,
                            amount: pending.amount,
                        });
                    }
                }
                payable_coupons.sort_by_key(|c| c.period_index);
                Ok(ResolvedSnowballPrefix {
                    processed_periods: *processed_periods,
                    prev_coupon,
                    payable_coupons,
                })
            }
        }
    }

    /// Create a canonical example snowball for testing.
    pub fn example() -> Result<Self> {
        use finstack_quant_core::currency::Currency;

        let start_date = time::macros::date!(2026 - 06 - 30);
        let payment_dates = vec![
            time::macros::date!(2026 - 12 - 31),
            time::macros::date!(2027 - 06 - 30),
            time::macros::date!(2027 - 12 - 31),
            time::macros::date!(2028 - 06 - 30),
            time::macros::date!(2028 - 12 - 31),
        ];

        Ok(Snowball {
            id: InstrumentId::new("SNOWBALL-USD-3Y"),
            position: Position::Long,
            variant: SnowballVariant::Snowball {
                initial_coupon: Decimal::new(3, 2),
            },
            fixed_rate: Decimal::new(5, 2),
            coupon_floor: Decimal::ZERO,
            coupon_cap: None,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            start_date,
            payment_dates,
            periods: None,
            seasoned_state: None,
            principal_status: None,
            forward_curve_id: CurveId::new("USD-SOFR-6M"),
            index_tenor: Tenor::semi_annual(),
            discount_curve_id: CurveId::new("USD-OIS"),
            day_count: DayCount::Act360,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        })
    }

    /// Create a canonical example inverse floater for testing.
    #[cfg(test)]
    pub(crate) fn example_inverse_floater() -> Result<Self> {
        use finstack_quant_core::currency::Currency;

        let start_date = time::macros::date!(2026 - 03 - 31);
        let payment_dates = vec![
            time::macros::date!(2026 - 06 - 30),
            time::macros::date!(2026 - 09 - 30),
            time::macros::date!(2026 - 12 - 31),
        ];

        Ok(Snowball {
            id: InstrumentId::new("INV-FLOATER-USD-1Y"),
            position: Position::Long,
            variant: SnowballVariant::InverseFloater {
                gearing: Decimal::new(15, 1),
            },
            fixed_rate: Decimal::new(8, 2),
            coupon_floor: Decimal::ZERO,
            coupon_cap: Some(Decimal::new(10, 2)),
            notional: Money::from((500_000_i64, Currency::USD)),
            start_date,
            payment_dates,
            periods: None,
            seasoned_state: None,
            principal_status: None,
            forward_curve_id: CurveId::new("USD-SOFR-3M"),
            index_tenor: Tenor::quarterly(),
            discount_curve_id: CurveId::new("USD-OIS"),
            day_count: DayCount::Act360,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Attributes::new(),
        })
    }

    /// Coupon period boundaries: `start_date` followed by every payment date.
    ///
    /// Period `i` accrues over `[boundaries[i], boundaries[i + 1]]`, fixes in
    /// advance at `boundaries[i]` and pays at `boundaries[i + 1]`.
    pub(crate) fn period_boundaries(&self) -> Vec<Date> {
        crate::exotics::hw1f_note::period_boundaries(self.start_date, &self.payment_dates)
    }

    /// Compute the period annual coupon rate in exact [`Decimal`] arithmetic.
    ///
    /// For `Snowball`: `clamp(prev_coupon + fixed_rate - floating_rate, floor, cap)`.
    /// For `InverseFloater`: `clamp(fixed_rate - gearing * floating_rate, floor, cap)`.
    ///
    /// # Arguments
    ///
    /// * `floating_rate` - Period floating index rate as an exact annual decimal.
    /// * `prev_coupon` - Previous period's applied annual decimal coupon rate
    ///   (used for `SnowballVariant::Snowball`, ignored for `InverseFloater`).
    pub fn compute_coupon_decimal(
        &self,
        floating_rate: Decimal,
        prev_coupon: Decimal,
    ) -> Result<Decimal> {
        let raw = match self.variant {
            SnowballVariant::Snowball { .. } => prev_coupon
                .checked_add(self.fixed_rate)
                .and_then(|s| s.checked_sub(floating_rate))
                .ok_or_else(|| Error::Validation("Snowball coupon Decimal overflow".into()))?,
            SnowballVariant::InverseFloater { gearing } => {
                let geared = checked_decimal_mul(gearing, floating_rate)?;
                self.fixed_rate.checked_sub(geared).ok_or_else(|| {
                    Error::Validation("InverseFloater coupon Decimal overflow".into())
                })?
            }
        };
        let floored = raw.max(self.coupon_floor);
        Ok(self.coupon_cap.map_or(floored, |cap| floored.min(cap)))
    }

    /// Compute the coupon for a given period based on the variant in `f64`.
    ///
    /// For snowball: `max(prev_coupon + fixed_rate - floating, floor)` (unit gearing).
    /// For inverse floater: `max(fixed_rate - gearing * floating, floor)`.
    /// Applies optional cap after floor.
    ///
    /// # Arguments
    ///
    /// * `floating_rate` - Period floating rate in decimal (e.g. `0.03` for 3%) observed
    ///   for this coupon period.
    /// * `prev_coupon` - Previous period's coupon in decimal; used as `c_{i-1}` for the
    ///   snowball variant and ignored for inverse floater.
    pub fn compute_coupon(&self, floating_rate: f64, prev_coupon: f64) -> f64 {
        SnowballCouponSpec::from_instrument(self).compute_coupon(floating_rate, prev_coupon)
    }
}

/// Coupon parameters converted once before a pricing event loop.
#[derive(Debug, Clone, Copy)]
pub(super) struct SnowballCouponSpec {
    is_snowball: bool,
    fixed_rate: f64,
    gearing: f64,
    coupon_floor: f64,
    coupon_cap: Option<f64>,
}

impl SnowballCouponSpec {
    pub(super) fn from_instrument(inst: &Snowball) -> Self {
        let (is_snowball, gearing) = match inst.variant {
            SnowballVariant::Snowball { .. } => (true, 1.0),
            SnowballVariant::InverseFloater { gearing } => (false, decimal_to_f64_nearest(gearing)),
        };
        Self {
            is_snowball,
            fixed_rate: decimal_to_f64_nearest(inst.fixed_rate),
            gearing,
            coupon_floor: decimal_to_f64_nearest(inst.coupon_floor),
            coupon_cap: inst.coupon_cap.map(decimal_to_f64_nearest),
        }
    }

    pub(super) fn compute_coupon(&self, floating_rate: f64, prev_coupon: f64) -> f64 {
        let raw = if self.is_snowball {
            prev_coupon + self.fixed_rate - floating_rate
        } else {
            self.fixed_rate - self.gearing * floating_rate
        };
        let floored = raw.max(self.coupon_floor);
        self.coupon_cap.map_or(floored, |cap| floored.min(cap))
    }
}

impl finstack_quant_valuations_core::instruments::Instrument for Snowball {
    fn cashflow_discount_curve(&self) -> Option<&CurveId> {
        Some(&self.discount_curve_id)
    }

    fn includes_valuation_date_cashflows(&self) -> bool {
        if self.principal_status == Some(PaymentDisposition::Pending) {
            return true;
        }
        match &self.seasoned_state {
            Some(SnowballState::FixingPrefix { fixings }) => fixings
                .iter()
                .any(|f| f.coupon_status == Some(PaymentDisposition::Pending)),
            Some(SnowballState::Snapshot {
                pending_coupons, ..
            }) => pending_coupons
                .iter()
                .any(|c| c.coupon_status == Some(PaymentDisposition::Pending)),
            None => false,
        }
    }
    impl_instrument_base!(
        finstack_quant_valuations_core::pricer::InstrumentType::Snowball,
        crate::EXOTICS
    );

    fn validate_invariants(&self) -> Result<()> {
        Snowball::validate(self)
    }

    fn default_model(&self) -> finstack_quant_valuations_core::pricer::ModelKey {
        finstack_quant_valuations_core::pricer::ModelKey::MonteCarloHullWhite1F
    }

    fn market_dependencies(
        &self,
    ) -> Result<finstack_quant_valuations_core::instruments::MarketDependencies> {
        let mut deps = finstack_quant_valuations_core::instruments::MarketDependencies::new();
        deps.add_discount_curve(self.discount_curve_id.clone());
        deps.add_forward_curve(self.forward_curve_id.clone());
        Ok(deps)
    }

    fn base_value(&self, _market: &MarketContext, _as_of: Date) -> Result<Money> {
        self.validate()?;
        Err(Error::Validation(
            "Snowball/InverseFloater pricing requires Monte Carlo simulation \
             for the snowball variant, or forward curve projection for inverse floater."
                .to_string(),
        ))
    }

    fn period_cash_override(
        &self,
        _market: &MarketContext,
        start_date: Date,
        end_date: Date,
        base_currency: finstack_quant_core::currency::Currency,
    ) -> Result<Option<finstack_quant_valuations_core::metrics::PeriodCash>> {
        crate::exotics::hw1f_note::no_coupon_cash(
            &self.id,
            &self.payment_dates,
            (start_date, end_date),
            base_currency,
        )
        .map(Some)
    }

    finstack_quant_valuations_core::impl_focused_pricing_overrides!();
}

impl finstack_quant_cashflows::CashflowScheduleSource for Snowball {
    fn raw_cashflow_schedule(
        &self,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<finstack_quant_cashflows::builder::CashFlowSchedule> {
        use finstack_quant_cashflows::builder::{
            CashFlowMeta, CashFlowSchedule, CashflowRepresentation,
        };

        self.validate()?;
        let periods = self.resolved_periods()?;
        let prefix = self.resolve_seasoned_prefix(&periods, market, as_of)?;
        if prefix.processed_periods < periods.len() {
            return Err(Error::Validation(
                "Snowball complete contractual cashflow schedule is unavailable while future coupons are contingent"
                    .into(),
            ));
        }

        let final_due = periods
            .last()
            .ok_or_else(|| Error::Validation("Snowball requires payment dates".into()))?
            .payment_date;
        let principal_payable =
            PaymentDisposition::payable(self.principal_status, final_due, as_of)?;

        let mut flows =
            Vec::with_capacity(prefix.payable_coupons.len() + usize::from(principal_payable));
        for coupon in &prefix.payable_coupons {
            flows.push(build_floating_coupon_flow(
                &coupon.period,
                self.day_count,
                coupon.accrual_fraction,
                decimal_to_f64_nearest(coupon.coupon_rate),
                coupon.observed_fixing.map(decimal_to_f64_nearest),
                signed_money(coupon.amount, self.position),
            )?);
        }
        if principal_payable {
            flows.push(build_principal_redemption_flow(
                final_due,
                final_due,
                signed_money(self.notional, self.position),
                self.notional,
                CFKind::Notional,
            )?);
        }
        let repr = if flows.is_empty() {
            CashflowRepresentation::NoResidual
        } else {
            CashflowRepresentation::Contractual
        };
        CashFlowSchedule::from_flows(flows, None, CashFlowMeta::new(repr))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_snowball_validates() {
        let s = Snowball::example().expect("example");
        assert!(s.validate().is_ok());
    }

    #[test]
    // schema-rejection-test
    fn retired_call_provision_and_top_level_gearing_keys_are_rejected() {
        for (key, value) in [
            ("call_provision", serde_json::Value::Null),
            ("gearing", serde_json::json!(1.0)),
            ("initial_coupon", serde_json::json!(0.03)),
        ] {
            let mut json =
                serde_json::to_value(Snowball::example().expect("example")).expect("json");
            let obj = json.as_object_mut().expect("object");
            obj.insert(key.to_string(), value);
            let err =
                serde_json::from_value::<Snowball>(json).expect_err("retired key must be rejected");
            assert!(err.to_string().contains(key), "{key}: {err}");
        }
    }

    #[test]
    fn example_inverse_floater_validates() {
        let s = Snowball::example_inverse_floater().expect("example");
        assert!(s.validate().is_ok());
    }

    #[test]
    fn coupon_kernel_preserves_operation_and_floor_cap_order() {
        let mut s = Snowball::example().expect("example");
        s.fixed_rate = Decimal::ONE;
        s.coupon_cap = None;
        // Left-associated (previous + fixed) - floating rounds away the unit.
        assert_eq!(s.compute_coupon(1e16, 1e16), 0.0);

        s.variant = SnowballVariant::InverseFloater {
            gearing: Decimal::new(12_345_678_901_234_567, 16),
        };
        s.fixed_rate = Decimal::new(8_123_456_789_012_345_678, 20);
        let floating = 0.031_234_567_890_123_45;
        // Inverse coupon from the stated decimal fixed rate and gearing,
        // with each binary64 operation rounded separately.
        assert_eq!(s.compute_coupon(floating, 0.0), 0.042_673_373_311_095_88);

        // This pure helper can be called before instrument validation. Keep
        // its floor-before-cap order even for inconsistent caller parameters.
        s.coupon_floor = Decimal::new(10, 2);
        s.coupon_cap = Some(Decimal::new(5, 2));
        assert_eq!(s.compute_coupon(floating, 0.0), 0.05);
    }

    #[test]
    fn snowball_coupon_accumulation() {
        let s = Snowball::example().expect("example");
        // c_0 = 0.03, fixed = 0.05, floating = 0.02 -> c_1 = 0.06
        let c1 = s
            .compute_coupon_decimal(Decimal::new(2, 2), Decimal::new(3, 2))
            .expect("c1");
        assert_eq!(c1, Decimal::new(6, 2));

        // c_2 = 0.06 + 0.05 - 0.03 = 0.08
        let c2 = s
            .compute_coupon_decimal(Decimal::new(3, 2), c1)
            .expect("c2");
        assert_eq!(c2, Decimal::new(8, 2));

        // c_3 = 0.08 + 0.05 - 0.06 = 0.07
        let c3 = s
            .compute_coupon_decimal(Decimal::new(6, 2), c2)
            .expect("c3");
        assert_eq!(c3, Decimal::new(7, 2));
    }

    #[test]
    fn inverse_floater_defaults_to_mc_to_capture_floor_optionality() {
        use finstack_quant_valuations_core::instruments::Instrument;
        use finstack_quant_valuations_core::pricer::ModelKey;
        let inv = Snowball::example_inverse_floater().expect("example");
        assert_eq!(inv.coupon_floor, Decimal::ZERO);
        assert!(inv.coupon_cap.is_some());
        assert_eq!(inv.default_model(), ModelKey::MonteCarloHullWhite1F);
    }

    #[test]
    fn snowball_coupon_floors_at_zero() {
        let s = Snowball::example().expect("example");
        let c = s
            .compute_coupon_decimal(Decimal::new(20, 2), Decimal::new(1, 2))
            .expect("floored");
        assert_eq!(c, Decimal::ZERO);
    }

    #[test]
    fn inverse_floater_coupon_floor_and_cap() {
        let s = Snowball::example_inverse_floater().expect("example");
        // fixed = 0.08, gearing = 1.5, floating = 0.03 -> 0.035
        assert_eq!(
            s.compute_coupon_decimal(Decimal::new(3, 2), Decimal::ZERO)
                .expect("mid"),
            Decimal::new(35, 3)
        );
        // floating = 0.0 -> 0.08 (below cap 0.10)
        assert_eq!(
            s.compute_coupon_decimal(Decimal::ZERO, Decimal::ZERO)
                .expect("below cap"),
            Decimal::new(8, 2)
        );
        // floating = 0.10 -> floored at 0
        assert_eq!(
            s.compute_coupon_decimal(Decimal::new(10, 2), Decimal::ZERO)
                .expect("floor"),
            Decimal::ZERO
        );
    }

    #[test]
    fn snowball_negative_initial_coupon_and_nonpositive_gearing_fail() {
        let mut s = Snowball::example().expect("example");
        s.variant = SnowballVariant::Snowball {
            initial_coupon: Decimal::new(-1, 2),
        };
        assert!(s.validate().is_err());

        let mut inv = Snowball::example_inverse_floater().expect("example");
        inv.variant = SnowballVariant::InverseFloater {
            gearing: Decimal::ZERO,
        };
        assert!(inv.validate().is_err());
    }

    #[test]
    fn snowball_cap_below_floor_fails() {
        let mut s = Snowball::example().expect("example");
        s.coupon_cap = Some(Decimal::ZERO);
        s.coupon_floor = Decimal::new(1, 2);
        assert!(s.validate().is_err());
    }

    #[test]
    fn snowball_instrument_trait() {
        use finstack_quant_valuations_core::instruments::Instrument;
        let s = Snowball::example().expect("example");
        assert_eq!(s.id(), "SNOWBALL-USD-3Y");
        assert_eq!(
            s.key(),
            finstack_quant_valuations_core::pricer::InstrumentType::Snowball
        );
    }

    #[test]
    fn snowball_serde_roundtrip() {
        let s = Snowball::example().expect("example");
        let json = serde_json::to_string(&s).expect("serialize");
        let deser: Snowball = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(deser, s);
    }

    #[test]
    fn value_requires_explicit_pricer() {
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_valuations_core::instruments::Instrument;
        use time::macros::date;

        let snowball = Snowball::example().expect("example");
        let market = MarketContext::default();
        let as_of = date!(2025 - 01 - 01);
        let err = snowball
            .value(&market, as_of)
            .expect_err("value must require Monte Carlo pricer");
        let msg = err.to_string();
        assert!(
            msg.contains("Monte Carlo"),
            "expected Monte Carlo pricer in error message, got: {msg}"
        );
        assert!(
            msg.contains("inverse floater"),
            "expected inverse floater explicit path in error message, got: {msg}"
        );
    }
}
