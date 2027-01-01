//! Price, delta, parity, premium and regime of a convertible at a ladder of share prices.
//!
//! Each row reprices the bond on the market with only the share price moved, so
//! volatility (read at the contractual conversion strike), rates, dividends and
//! credit stay as supplied, and the issuer's credit does not respond to the
//! share price. Price, delta, parity, conversion value, premium and floor are
//! the same definitions as the metrics of those names.

use crate::ConversionPolicy;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::instruments::{GreekBumps, Instrument};
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use serde::{Deserialize, Serialize};

use super::engine::{
    ConvertibleModel, prepare_for_pricing, price_bond_floor, price_convertible_bond_with_model,
    spot_bump_prices,
};
use crate::convertible::ConvertibleBond;
use finstack_quant_valuations_core::pricer::ModelKey;

/// Maximum number of spot scenarios admitted in one spot ladder (Rec 03 §9).
const MAX_SPOT_LADDER_POINTS: usize = 10_000;

/// Hedge ratio below which a convertible is [`ConvertibleRegime::Busted`].
const BUSTED_BELOW: f64 = 0.40;

/// Hedge ratio above which a convertible is [`ConvertibleRegime::EquitySensitive`].
const EQUITY_SENSITIVE_ABOVE: f64 = 0.80;

/// Which of bond or stock drives a convertible's value at a share price.
///
/// Classified by [`ConvertibleSpotRow::hedge_ratio`] on the market bands of 40 and
/// 80 delta. Managers do not agree on the cutoffs: these are the bands Putnam and
/// Lord Abbett publish, and MSCI uses thirds. See
/// `docs/REFERENCES.md#convertible-delta-bands`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConvertibleRegime {
    /// Hedge ratio below 0.40: value follows the bond floor and the issuer's credit.
    Busted,
    /// Hedge ratio from 0.40 to 0.80 inclusive: value responds to both bond and stock.
    Balanced,
    /// Hedge ratio above 0.80: value follows the shares.
    EquitySensitive,
}

impl ConvertibleRegime {
    /// Wire name of the regime (`busted`, `balanced` or `equity_sensitive`), the serde spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Busted => "busted",
            Self::Balanced => "balanced",
            Self::EquitySensitive => "equity_sensitive",
        }
    }

    /// Classify a finite hedge ratio in `[0, 1]` into a presentation regime.
    ///
    /// Returns `None` for non-finite values or ratios outside `[0, 1]` (Rec 03 §9).
    ///
    /// # Arguments
    ///
    /// * `hedge_ratio` - Convertible delta divided by deliverable fixed shares.
    #[must_use]
    pub fn from_hedge_ratio(hedge_ratio: f64) -> Option<Self> {
        if !hedge_ratio.is_finite() || !(0.0..=1.0).contains(&hedge_ratio) {
            return None;
        }
        if hedge_ratio < BUSTED_BELOW {
            Some(Self::Busted)
        } else if hedge_ratio > EQUITY_SENSITIVE_ABOVE {
            Some(Self::EquitySensitive)
        } else {
            Some(Self::Balanced)
        }
    }
}

/// A convertible at one share price: a row of a [`ConvertibleSpotLadder`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConvertibleSpotRow {
    /// Share price of this row, in the bond's currency.
    pub spot: f64,
    /// Whether [`spot`](Self::spot) is the share price the market holds.
    pub is_market_spot: bool,
    /// Tree value of the whole position in [`currency`](ConvertibleSpotLadder::currency),
    /// the PV of the bond priced on this share price.
    pub price: f64,
    /// Change in [`price`](Self::price) per unit of share price, by central difference
    /// with the bond's spot bump, the `delta` metric's definition. `null` if not finite.
    pub delta: Option<f64>,
    /// [`delta`](Self::delta) as a share of the effective conversion ratio, the decimal
    /// the regime bands read. `null` on a mandatory-variable bond, whose share count
    /// moves with the stock, if the ratio is not positive, or if the delta is `null`.
    pub hedge_ratio: Option<f64>,
    /// Regime of this row; `null` where [`hedge_ratio`](Self::hedge_ratio) is.
    pub regime: Option<ConvertibleRegime>,
    /// Immediate conversion value of the position in currency, the `conversion_value` metric.
    pub conversion_value: f64,
    /// Conversion value over notional, the `parity` metric (`1.0` is par, not one dollar).
    pub parity: f64,
    /// [`price`](Self::price) over conversion value, less one, as a decimal; the
    /// `conversion_premium` metric. `null` when conversion value is not positive or the
    /// ratio is not finite.
    pub conversion_premium: Option<f64>,
    /// Value of the coupons and principal with no conversion or exercise rights, the
    /// `bond_floor` metric in currency. It does not depend on the share price, so every
    /// row holds the same number.
    pub bond_floor: f64,
    /// Change in [`price`](Self::price) from the price at the market share price,
    /// in currency: the convertible's gain or loss if the stock moves from
    /// [`market_spot`](ConvertibleSpotLadder::market_spot) to this row's spot with
    /// everything else held. Zero on the market row.
    pub pnl: f64,
    /// Gain or loss, in currency, of a short of the market-spot delta in shares
    /// over the same move: `-delta(market_spot) * (spot - market_spot)`. `null`
    /// when the market-spot delta is.
    pub hedge_pnl: Option<f64>,
    /// [`pnl`](Self::pnl) plus [`hedge_pnl`](Self::hedge_pnl): the delta-hedged
    /// position's gain or loss over the move, what gamma earns. `null` when the
    /// market-spot delta is.
    pub hedged_pnl: Option<f64>,
}

/// A convertible at a ladder of share prices. Returned by [`convertible_spot_ladder`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConvertibleSpotLadder {
    /// Identifier of the bond.
    pub instrument_id: String,
    /// Valuation date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Currency of the bond, which every money field is in.
    pub currency: Currency,
    /// Share price the market holds.
    pub market_spot: f64,
    /// One row per share price, in ascending order.
    pub rows: Vec<ConvertibleSpotRow>,
}

impl ConvertibleSpotLadder {
    /// Export one row per share price, in ladder order, as a [`TableEnvelope`].
    ///
    /// Columns: `spot` (float), `is_market_spot` (bool), `price` (float),
    /// `delta` and `hedge_ratio` (nullable float), `regime` (nullable string:
    /// `busted`, `balanced` or `equity_sensitive`), `conversion_value` and
    /// `parity` (float), `conversion_premium` (nullable float) and
    /// `bond_floor` (float); money columns are in [`currency`](Self::currency).
    /// `pnl` (float), `hedge_pnl` and `hedged_pnl` (nullable float).
    /// The columns remain when there are no rows.
    ///
    /// # Errors
    ///
    /// Returns a validation error if column names or row counts are inconsistent.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.rows;
        let float = |f: fn(&ConvertibleSpotRow) -> f64| {
            TableColumnData::Float64(rows.iter().map(f).collect())
        };
        let nullable = |f: fn(&ConvertibleSpotRow) -> Option<f64>| {
            TableColumnData::NullableFloat64(rows.iter().map(f).collect())
        };
        TableEnvelope::new(
            vec![
                TableColumn::new("spot", float(|r| r.spot)),
                TableColumn::new(
                    "is_market_spot",
                    TableColumnData::Boolean(rows.iter().map(|r| r.is_market_spot).collect()),
                ),
                TableColumn::new("price", float(|r| r.price)),
                TableColumn::new("delta", nullable(|r| r.delta)),
                TableColumn::new("hedge_ratio", nullable(|r| r.hedge_ratio)),
                TableColumn::new(
                    "regime",
                    TableColumnData::NullableString(
                        rows.iter()
                            .map(|r| r.regime.map(|regime| regime.as_str().to_string()))
                            .collect(),
                    ),
                ),
                TableColumn::new("conversion_value", float(|r| r.conversion_value)),
                TableColumn::new("parity", float(|r| r.parity)),
                TableColumn::new("conversion_premium", nullable(|r| r.conversion_premium)),
                TableColumn::new("bond_floor", float(|r| r.bond_floor)),
                TableColumn::new("pnl", float(|r| r.pnl)),
                TableColumn::new("hedge_pnl", nullable(|r| r.hedge_pnl)),
                TableColumn::new("hedged_pnl", nullable(|r| r.hedged_pnl)),
            ],
            Default::default(),
        )
    }

    /// Row-by-row change from `base` to this ladder, as a [`TableEnvelope`].
    ///
    /// Answers what a market change (wider credit, higher volatility, a new
    /// rate curve) does to the convertible at each share price: both ladders
    /// value the same bond on the same share prices, `base` before the change
    /// and `self` after it.
    ///
    /// Columns: `spot` (float), `price_change` (float), `delta_change`
    /// (nullable float, `null` where either delta is), `bond_floor_change`
    /// (float) and `conversion_value_change` (float), each this ladder's value
    /// less `base`'s, money columns in [`currency`](Self::currency).
    ///
    /// # Arguments
    ///
    /// * `base` - Ladder of the same bond before the change, on the same share
    ///   prices (same rows in the same order) and in the same currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error when the two ladders are of different bonds,
    /// in different currencies or on different share prices.
    pub fn change_from(&self, base: &Self) -> Result<TableEnvelope> {
        if self.instrument_id != base.instrument_id || self.currency != base.currency {
            return Err(Error::Validation(format!(
                "convertible ladder change needs ladders of one bond in one currency, got \
                 '{}' in {} against '{}' in {}",
                self.instrument_id, self.currency, base.instrument_id, base.currency
            )));
        }
        let same_spots = self.rows.len() == base.rows.len()
            && self
                .rows
                .iter()
                .zip(&base.rows)
                .all(|(row, before)| row.spot.to_bits() == before.spot.to_bits());
        if !same_spots {
            return Err(Error::Validation(
                "convertible ladder change needs ladders on the same share prices".into(),
            ));
        }
        let pairs: Vec<_> = self.rows.iter().zip(&base.rows).collect();
        let change = |f: fn(&ConvertibleSpotRow) -> f64| {
            TableColumnData::Float64(pairs.iter().map(|(a, b)| f(a) - f(b)).collect())
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "spot",
                    TableColumnData::Float64(pairs.iter().map(|(a, _)| a.spot).collect()),
                ),
                TableColumn::new("price_change", change(|r| r.price)),
                TableColumn::new(
                    "delta_change",
                    TableColumnData::NullableFloat64(
                        pairs
                            .iter()
                            .map(|(a, b)| a.delta.zip(b.delta).map(|(a, b)| a - b))
                            .collect(),
                    ),
                ),
                TableColumn::new("bond_floor_change", change(|r| r.bond_floor)),
                TableColumn::new("conversion_value_change", change(|r| r.conversion_value)),
            ],
            Default::default(),
        )
    }
}

/// Value a convertible at a ladder of share prices.
///
/// Answers how price, delta, parity, conversion premium and regime move with the
/// stock, with the bond floor to read them against, and what a delta hedge set at
/// the market share price earns on each move (`pnl`, `hedge_pnl`, `hedged_pnl`).
/// Prices on the lattice `model` selects with at least `model_config.tree_steps` steps. Each
/// row runs the lattice three times, so the cost is linear in the rows; when the
/// market share price is not among `spots` it is valued once more for the hedge.
///
/// # Arguments
///
/// * `bond` - Convertible to value. Its `metric_pricing_overrides.bump_config`
///   sets the spot bump behind delta (default 1% of each row's share price).
/// * `market` - Holds the bond's discount curve, share price, volatility and any
///   dividend yield, hazard curve and floating index. Only the share price moves
///   between rows; volatility stays at its conversion-strike value and the hazard
///   curve is unchanged.
/// * `as_of` - Valuation date and origin of the tree's ACT/365F clock.
/// * `spots` - Explicit non-empty, bounded list of finite positive share prices
///   in the bond's currency (sorted ascending; exact duplicates and `None` are
///   rejected per Rec 03 §9 — no implicit default multiples).
/// * `model` - Credit lattice every price, delta and the bond floor use:
///   `ModelKey::Tree` (`None` default) models a jump to zero with recovery
///   of principal; `ModelKey::TsiveriotisFernandes` applies the issuer spread
///   only to cash, with no default event. Without credit the two coincide.
///
/// # Returns
///
/// A row per share price and the market's share price. Fields that can be undefined
/// are `None`, as each documents, and no field is ever infinite or NaN.
///
/// # Errors
///
/// Returns a validation error when `spots` is empty or holds a value that is not
/// finite and positive, when the market's share price is not positive and `spots`
/// is `None`, when `model` is not a convertible lattice, when the grid has no step
/// for a coupon after an earlier exercise expiry, or when the bond fails validation.
/// Market data the bond needs and the
/// market lacks is a not-found error, a share price in another currency a currency
/// mismatch, and a share price or value too large for `Money` a conversion error.
///
/// # References
///
/// - Delta bands: `docs/REFERENCES.md#convertible-delta-bands`
/// - Defaultable equity: `docs/REFERENCES.md#ayache-forsyth-vetzal-2003`
/// - Split discounting: `docs/REFERENCES.md#tsiveriotis-fernandes-1998`
pub fn convertible_spot_ladder(
    bond: &ConvertibleBond,
    market: &MarketContext,
    as_of: Date,
    spots: Option<&[f64]>,
    model: Option<ModelKey>,
) -> Result<ConvertibleSpotLadder> {
    let model = ConvertibleModel::from_model_key(model)?;
    bond.validate_for_pricing()?;
    let market_spot = bond.spot_value(market.get_price(&bond.spot_id)?)?;
    let spots = ladder_spots(spots)?;
    let bumps = GreekBumps::from(&bump_config::from_context_or_default(
        &FinstackConfig::default(),
        Some(&bond.metric_pricing_overrides),
    )?);
    let inputs = prepare_for_pricing(bond, market, as_of)?;
    let bond_floor = price_bond_floor(bond, market, as_of, model)?;
    // A mandatory-variable bond delivers a share count that moves with the stock, so
    // no one ratio is the share exposure the delta bands read.
    let fixed_ratio = match bond.conversion.policy {
        ConversionPolicy::MandatoryVariable { .. } => None,
        _ => bond
            .effective_conversion_ratio_as_of(as_of)
            .filter(|ratio| *ratio > 0.0),
    };

    let value_at = |spot: f64| -> Result<(MarketContext, f64, Option<f64>)> {
        let moved = inputs.market_at_spot(market, spot)?;
        let price = price_convertible_bond_with_model(bond, &moved, as_of, model)?.amount();
        let delta = spot_bump_prices(
            bond,
            &moved,
            &inputs,
            spot,
            bumps.spot_bump_decimal,
            as_of,
            model,
        )?
        .map(|bump| bump.delta())
        .filter(|delta| delta.is_finite());
        Ok((moved, price, delta))
    };
    let values = spots
        .into_iter()
        .map(|spot| value_at(spot).map(|value| (spot, value)))
        .collect::<Result<Vec<_>>>()?;
    let (base_price, base_delta) = match values
        .iter()
        .find(|(spot, _)| spot.to_bits() == market_spot.to_bits())
    {
        Some((_, (_, price, delta))) => (*price, *delta),
        None => {
            let (_, price, delta) = value_at(market_spot)?;
            (price, delta)
        }
    };

    let rows = values
        .into_iter()
        .map(|(spot, (moved, price, delta))| {
            let hedge_ratio = delta
                .zip(fixed_ratio)
                .map(|(delta, ratio)| delta / ratio)
                .filter(|hedge_ratio| hedge_ratio.is_finite());
            let hedge_pnl = base_delta.map(|delta| delta * (market_spot - spot));
            let conversion_value =
                super::engine::compute_conversion_value_as_of(bond, spot, as_of)?;
            let conversion_premium = if conversion_value > 0.0 {
                Some(bond.conversion_premium_as_of(&moved, price, as_of)?)
                    .filter(|value| value.is_finite())
            } else {
                None
            };
            Ok(ConvertibleSpotRow {
                spot,
                is_market_spot: spot.to_bits() == market_spot.to_bits(),
                price,
                delta,
                hedge_ratio,
                regime: hedge_ratio.and_then(ConvertibleRegime::from_hedge_ratio),
                conversion_value,
                parity: bond.parity_as_of(&moved, as_of)?,
                conversion_premium,
                bond_floor,
                pnl: price - base_price,
                hedge_pnl,
                hedged_pnl: hedge_pnl.map(|hedge| price - base_price + hedge),
            })
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(ConvertibleSpotLadder {
        instrument_id: bond.id.to_string(),
        as_of,
        currency: bond.notional.currency(),
        market_spot,
        rows,
    })
}

/// Validate explicit scenario share prices: non-empty, bounded, finite,
/// strictly positive, sorted ascending, with exact duplicates rejected (Rec 03 §9).
fn ladder_spots(spots: Option<&[f64]>) -> Result<Vec<f64>> {
    let spots = spots.ok_or_else(|| {
        Error::Validation(
            "convertible spot ladder requires an explicit non-empty list of positive finite \
             share prices (implicit default multiples are removed; Rec 03 §9)"
                .into(),
        )
    })?;
    if spots.is_empty() {
        return Err(Error::Validation(
            "convertible spot ladder needs at least one share price".into(),
        ));
    }
    if spots.len() > MAX_SPOT_LADDER_POINTS {
        return Err(Error::Validation(format!(
            "convertible spot ladder length {} exceeds maximum allowed scenarios ({MAX_SPOT_LADDER_POINTS})",
            spots.len()
        )));
    }
    if let Some(bad) = spots.iter().find(|spot| !spot.is_finite() || **spot <= 0.0) {
        return Err(Error::Validation(format!(
            "convertible spot ladder share prices must be finite and positive, got {bad}"
        )));
    }
    let mut sorted = spots.to_vec();
    sorted.sort_by(f64::total_cmp);
    if let Some(pair) = sorted
        .windows(2)
        .find(|pair| pair[0].to_bits() == pair[1].to_bits())
    {
        return Err(Error::Validation(format!(
            "convertible spot ladder contains duplicate share price {} (Rec 03 §9)",
            pair[0]
        )));
    }
    Ok(sorted)
}

#[cfg(test)]
mod tests {
    use super::super::engine::price_convertible_bond;
    use super::*;
    use crate::bond::CashflowSpec;
    use crate::{AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment};
    use finstack_quant_cashflows::builder::{CouponType, FixedCouponSpec, ScheduleParams};
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use time::macros::date;

    const AS_OF: Date = date!(2025 - 01 - 01);
    const RATE: f64 = 0.04;
    const VOL: f64 = 0.30;
    const NOTIONAL: f64 = 1_000_000.0;
    const RATIO: f64 = 10_000.0;

    /// Zero-coupon convertible of 1,825 days (5.0 years on ACT/365F), strike 100, no
    /// dividends and no credit: never
    /// converted early, so its value is `notional * DF + ratio * BlackScholesCall`.
    fn bond() -> ConvertibleBond {
        ConvertibleBond::builder()
            .id("LADDER".into())
            .notional(Money::new(NOTIONAL, Currency::USD).expect("notional"))
            .issue_date(AS_OF)
            .maturity(date!(2029 - 12 - 31))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .conversion(ConversionSpec {
                ratio: Some(RATIO),
                price: None,
                policy: ConversionPolicy::Voluntary,
                anti_dilution: AntiDilutionPolicy::None,
                dividend_adjustment: DividendAdjustment::None,
                dilution_events: Vec::new(),
            })
            .spot_id("STOCK".into())
            .vol_surface_id("STOCK-VOL".into())
            .cashflow_spec(CashflowSpec::Fixed(FixedCouponSpec {
                coupon_type: CouponType::Cash,
                rate: rust_decimal::Decimal::ZERO,
                schedule: ScheduleParams::new(
                    finstack_quant_cashflows::builder::ScheduleParamsInput {
                        frequency: Tenor::semi_annual(),
                        day_count: DayCount::Act365F,
                        business_day_convention: BusinessDayConvention::Following,
                        calendar_id: Some("weekends_only".into()),
                        stub: StubKind::ShortFront,
                        grid: finstack_quant_core::dates::GridMode::Natural,
                        payment_lag_days: 0,
                        adjust_accrual_dates: false,
                    },
                )
                .expect("valid schedule conventions"),
            }))
            .attributes(Default::default())
            .build()
            .expect("bond")
    }

    fn market() -> MarketContext {
        MarketContext::new()
            .insert(
                DiscountCurve::flat(
                    "USD-OIS",
                    AS_OF,
                    RATE,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("curve"),
            )
            .expect("insert market curve")
            .insert_price(
                "STOCK",
                MarketScalar::price(Money::new(100.0, Currency::USD).expect("spot")),
            )
            .insert_price(
                "STOCK-VOL",
                MarketScalar::unitless(VOL).expect("valid scalar"),
            )
    }

    /// Hand-checked by the closed form above at r 4%, vol 30%, T 5 and K 100:
    /// the floor is 1,000,000 * exp(-0.2) = 818,730.75, and `hedge_ratio` is N(d1).
    ///
    /// | spot | N(d1)  | price        | parity | premium | regime           |
    /// |   25 | 0.0759 |   823,223.86 |   0.25 |  2.2929 | busted           |
    /// |   50 | 0.3447 |   874,657.70 |   0.50 |  0.7493 | busted           |
    /// |  100 | 0.7368 | 1,158,348.78 |   1.00 |  0.1583 | balanced         |
    /// |  150 | 0.8921 | 1,571,793.63 |   1.50 |  0.0479 | equity_sensitive |
    /// |  300 | 0.9884 | 3,010,129.09 |   3.00 |  0.0034 | equity_sensitive |
    #[test]
    fn rows_match_the_closed_form_in_every_regime() {
        use ConvertibleRegime::{Balanced, Busted, EquitySensitive};
        let cases = [
            (
                25.0, 0.0759, 823_223.86, 2.2929, Busted, 250_000.0, 0.25, 759.0, false,
            ),
            (
                50.0, 0.3447, 874_657.70, 0.7493, Busted, 500_000.0, 0.50, 3447.0, false,
            ),
            (
                100.0,
                0.7368,
                1_158_348.78,
                0.1583,
                Balanced,
                1_000_000.0,
                1.00,
                7368.0,
                true,
            ),
            (
                150.0,
                0.8921,
                1_571_793.63,
                0.0479,
                EquitySensitive,
                1_500_000.0,
                1.50,
                8921.0,
                false,
            ),
            (
                300.0,
                0.9884,
                3_010_129.09,
                0.0034,
                EquitySensitive,
                3_000_000.0,
                3.00,
                9884.0,
                false,
            ),
        ];
        let spots: Vec<f64> = cases.iter().map(|case| case.0).collect();
        let ladder =
            convertible_spot_ladder(&bond(), &market(), AS_OF, Some(&spots), None).expect("ladder");
        assert_eq!(ladder.currency, Currency::USD);
        assert_eq!(ladder.market_spot, 100.0);
        assert_eq!(ladder.rows.len(), cases.len());
        for (row, (spot, n_d1, price, premium, regime, conversion, parity, delta, market_spot)) in
            ladder.rows.iter().zip(cases)
        {
            assert_eq!(row.spot, spot);
            assert_eq!(row.is_market_spot, market_spot);
            assert_eq!(row.conversion_value, conversion);
            assert_eq!(row.parity, parity);
            // The lattice is within 0.1% of the closed form at 200 steps.
            assert!((row.price - price).abs() < 1e-3 * price, "{row:?}");
            let hedge_ratio = row.hedge_ratio.expect("hedge ratio");
            // A 1% bump spans few lattice nodes: delta is 0.3347 against N(d1) 0.3447
            // at spot 50, where the price itself is within 2 of 874,657.70.
            assert!((hedge_ratio - n_d1).abs() < 0.015, "{row:?}");
            assert!((row.delta.expect("delta") - delta).abs() < 150.0, "{row:?}");
            let row_premium = row.conversion_premium.expect("premium");
            assert!((row_premium - premium).abs() < 2e-3, "{row:?}");
            assert_eq!(row.regime, Some(regime));
            assert!((row.bond_floor - 818_730.753_077_982).abs() < 1e-6);
        }
    }

    #[test]
    fn market_row_is_what_the_greeks_and_terms_report() {
        let (bond, market) = (bond(), market());
        let ladder = convertible_spot_ladder(
            &bond,
            &market,
            AS_OF,
            Some(&[25.0, 50.0, 75.0, 100.0, 125.0, 150.0, 200.0, 300.0]),
            None,
        )
        .expect("ladder");
        let row = ladder
            .rows
            .iter()
            .find(|row| row.is_market_spot)
            .expect("the ladder holds the market spot");
        let greeks = bond.greeks(&market, AS_OF).expect("greeks");
        // Independent 200-step NumPy CRR grid for five years, with
        // smoothing at the conversion threshold and a 1% spot bump.
        let pv = price_convertible_bond(&bond, &market, AS_OF).expect("pv");
        assert!((row.price - 1_158_423.005_214_733).abs() < 1e-6, "{row:?}");
        assert!((pv.amount() - 1_158_423.005_214_733).abs() < 1e-6, "{pv:?}");
        assert!(
            (row.delta.expect("delta") - 7_352.861_289_727).abs() < 1e-6,
            "{row:?}"
        );
        assert!(
            (greeks.delta - 7_352.861_289_727).abs() < 1e-6,
            "{greeks:?}"
        );
        assert_eq!(row.parity, 1.0);
        assert_eq!(bond.parity(&market).expect("parity"), 1.0);
        let premium = bond
            .conversion_premium(&market, 1_158_423.005_214_733)
            .expect("premium");
        assert!((row.conversion_premium.expect("premium") - 0.158_423_005_214_733).abs() < 1e-12);
        assert!((premium - 0.158_423_005_214_733).abs() < 1e-12);
        assert!((row.bond_floor - 818_730.753_077_982).abs() < 1e-6);
    }

    /// The floor every row carries is the floor of the bond at that row's share price.
    #[test]
    fn floor_does_not_move_with_the_share_price() {
        let (bond, market) = (bond(), market());
        let moved = market.clone().insert_price(
            "STOCK",
            MarketScalar::price(Money::new(300.0, Currency::USD).expect("spot")),
        );
        for scenario in [&market, &moved] {
            let floor =
                price_bond_floor(&bond, scenario, AS_OF, ConvertibleModel::DefaultableEquity)
                    .expect("floor");
            assert!((floor - 818_730.753_077_982).abs() < 1e-6, "{floor}");
        }
    }

    #[test]
    fn absent_spots_and_duplicates_are_rejected() {
        let err = convertible_spot_ladder(&bond(), &market(), AS_OF, None, None)
            .expect_err("implicit default multiples must be rejected (Rec 03 §9)");
        assert!(matches!(err, Error::Validation(_)), "{err}");

        let dup_err =
            convertible_spot_ladder(&bond(), &market(), AS_OF, Some(&[150.0, 50.0, 150.0]), None)
                .expect_err("exact duplicate spots must be rejected (Rec 03 §9)");
        assert!(
            matches!(dup_err, Error::Validation(_)) && dup_err.to_string().contains("duplicate"),
            "{dup_err}"
        );
    }

    #[test]
    fn supplied_spots_sort_ascending() {
        let ladder = convertible_spot_ladder(&bond(), &market(), AS_OF, Some(&[150.0, 50.0]), None)
            .expect("ladder");
        let spots: Vec<f64> = ladder.rows.iter().map(|row| row.spot).collect();
        assert_eq!(spots, [50.0, 150.0]);
        assert!(ladder.rows.iter().all(|row| !row.is_market_spot));
    }

    #[test]
    fn rejects_spots_the_tree_cannot_value() {
        for spots in [&[][..], &[0.0], &[-1.0], &[f64::NAN], &[f64::INFINITY]] {
            let error = convertible_spot_ladder(&bond(), &market(), AS_OF, Some(spots), None)
                .expect_err("rejected");
            assert!(matches!(error, Error::Validation(_)), "{spots:?}: {error}");
        }
    }

    /// A price too large for `Money` errors, so no row carries a non-finite number.
    #[test]
    fn share_price_with_no_representable_value_is_an_error() {
        assert!(convertible_spot_ladder(&bond(), &market(), AS_OF, Some(&[1e300]), None).is_err());
    }

    /// The hedge columns read against the market row: no move, no P&L, and a
    /// convex convertible hedged with its market delta gains on both moves.
    #[test]
    fn hedge_pnl_is_measured_from_the_market_spot() {
        let (bond, market) = (bond(), market());
        let ladder =
            convertible_spot_ladder(&bond, &market, AS_OF, Some(&[90.0, 100.0, 110.0]), None)
                .expect("ladder");
        let base = &ladder.rows[1];
        assert!(base.is_market_spot);
        assert_eq!(
            (base.pnl, base.hedge_pnl, base.hedged_pnl),
            (0.0, Some(0.0), Some(0.0))
        );
        let delta = base.delta.expect("market delta");
        for row in [&ladder.rows[0], &ladder.rows[2]] {
            assert_eq!(row.pnl, row.price - base.price);
            assert_eq!(row.hedge_pnl, Some(-delta * (row.spot - 100.0)));
            assert_eq!(row.hedged_pnl, Some(row.pnl - delta * (row.spot - 100.0)));
            assert!(row.hedged_pnl.expect("hedged") > 0.0, "{row:?}");
        }
        // Without the market spot among the rows the hedge is still set there.
        let off = convertible_spot_ladder(&bond, &market, AS_OF, Some(&[90.0, 110.0]), None)
            .expect("ladder");
        assert_eq!(off.rows[0], ladder.rows[0]);
        assert_eq!(off.rows[1], ladder.rows[2]);
    }

    /// A volatility rise moves the price and not the floor or conversion value
    /// of a bond without credit; the change table is the row-by-row difference.
    #[test]
    fn change_from_subtracts_the_base_ladder_row_by_row() {
        let bond = bond();
        let spots = [50.0, 100.0, 150.0];
        let before =
            convertible_spot_ladder(&bond, &market(), AS_OF, Some(&spots), None).expect("before");
        let higher_vol = market().insert_price(
            "STOCK-VOL",
            MarketScalar::unitless(0.40).expect("valid scalar"),
        );
        let after =
            convertible_spot_ladder(&bond, &higher_vol, AS_OF, Some(&spots), None).expect("after");
        let table = after.change_from(&before).expect("change");
        assert_eq!(table.get_row_count(), 3);
        let column = |name: &str| match &table
            .get_columns()
            .iter()
            .find(|c| c.name == name)
            .expect(name)
            .data
        {
            TableColumnData::Float64(values) => values.clone(),
            other => panic!("{name}: {other:?}"),
        };
        assert_eq!(column("spot"), spots);
        let expected: Vec<f64> = after
            .rows
            .iter()
            .zip(&before.rows)
            .map(|(a, b)| a.price - b.price)
            .collect();
        assert_eq!(column("price_change"), expected);
        assert!(column("price_change").iter().all(|change| *change > 0.0));
        assert_eq!(column("bond_floor_change"), [0.0; 3]);
        assert_eq!(column("conversion_value_change"), [0.0; 3]);

        let other_spots = convertible_spot_ladder(&bond, &market(), AS_OF, Some(&[100.0]), None)
            .expect("one row");
        assert!(matches!(
            after.change_from(&other_spots),
            Err(Error::Validation(_))
        ));
    }

    #[test]
    fn regime_bands_include_their_balanced_edges_and_reject_out_of_range() {
        use ConvertibleRegime::{Balanced, Busted, EquitySensitive};
        assert_eq!(ConvertibleRegime::from_hedge_ratio(0.0), Some(Busted));
        assert_eq!(ConvertibleRegime::from_hedge_ratio(0.399), Some(Busted));
        assert_eq!(ConvertibleRegime::from_hedge_ratio(0.40), Some(Balanced));
        assert_eq!(ConvertibleRegime::from_hedge_ratio(0.80), Some(Balanced));
        assert_eq!(
            ConvertibleRegime::from_hedge_ratio(0.801),
            Some(EquitySensitive)
        );
        assert_eq!(
            ConvertibleRegime::from_hedge_ratio(1.0),
            Some(EquitySensitive)
        );
        assert_eq!(ConvertibleRegime::from_hedge_ratio(-0.01), None);
        assert_eq!(ConvertibleRegime::from_hedge_ratio(1.01), None);
        assert_eq!(ConvertibleRegime::from_hedge_ratio(f64::NAN), None);
        assert_eq!(ConvertibleRegime::from_hedge_ratio(f64::INFINITY), None);
    }

    #[test]
    fn mandatory_variable_terms_give_no_regime() {
        let mut bond = bond();
        bond.conversion.policy = ConversionPolicy::MandatoryVariable {
            conversion_date: bond.maturity,
            lower_conversion_price: 80.0,
            upper_conversion_price: 120.0,
        };
        let ladder =
            convertible_spot_ladder(&bond, &market(), AS_OF, Some(&[100.0]), None).expect("ladder");
        let row = &ladder.rows[0];
        assert_eq!(row.hedge_ratio, None);
        assert_eq!(row.regime, None);
        assert_eq!(row.conversion_value, NOTIONAL);
        assert_eq!(row.parity, 1.0);
        assert!(row.delta.is_some());
    }

    #[test]
    fn ladder_round_trips_and_refuses_unknown_fields() {
        let ladder = convertible_spot_ladder(&bond(), &market(), AS_OF, Some(&[100.0]), None)
            .expect("ladder");
        let json = serde_json::to_string(&ladder).expect("json");
        assert_eq!(
            serde_json::from_str::<ConvertibleSpotLadder>(&json).expect("parse"),
            ladder
        );
        let extra = json.replacen('{', "{\"extra\":1,", 1);
        assert!(serde_json::from_str::<ConvertibleSpotLadder>(&extra).is_err());
    }

    /// With a credit curve the two lattices differ, and every row follows the
    /// selected one.
    #[test]
    fn rows_follow_the_selected_model() {
        use finstack_quant_core::market_data::term_structures::HazardCurve;
        let mut bond = bond();
        bond.credit_curve_id = Some("CREDIT".into());
        bond.recovery_rate = Some(0.4);
        let market = market()
            .insert(
                HazardCurve::flat(
                    "CREDIT",
                    AS_OF,
                    0.03,
                    0.4,
                    finstack_quant_core::dates::DayCount::Act365F,
                )
                .expect("hazard curve"),
            )
            .expect("insert market curve");
        let ladder = |model| {
            convertible_spot_ladder(&bond, &market, AS_OF, Some(&[100.0]), model).expect("ladder")
        };
        let tree = ladder(Some(ModelKey::Tree)).rows[0].clone();
        assert_eq!(tree, ladder(None).rows[0]);

        let tf = ladder(Some(ModelKey::TsiveriotisFernandes)).rows[0].clone();
        assert_eq!(
            tf.price,
            price_convertible_bond_with_model(
                &bond,
                &market,
                AS_OF,
                ConvertibleModel::TsiveriotisFernandes
            )
            .expect("pv")
            .amount()
        );
        assert_eq!(
            tf.bond_floor,
            price_bond_floor(
                &bond,
                &market,
                AS_OF,
                ConvertibleModel::TsiveriotisFernandes
            )
            .expect("floor")
        );
        assert!((tf.price - tree.price).abs() > 1e-6 * tree.price);
        assert!(tf.delta.expect("delta").is_finite());

        assert!(
            convertible_spot_ladder(&bond, &market, AS_OF, None, Some(ModelKey::HullWhite1F))
                .is_err()
        );
    }
}
