//! Long-format detail-row projection of a [`PnlAttribution`].
//!
//! This module is the canonical definition of the "long" tabular view of an
//! attribution result: one row per populated detail entry, identified by a
//! dotted `kind` taxonomy (e.g. `"rates.by_curve"`, `"carry.coupon_income"`,
//! `"credit_factor.level.by_bucket"`). Host bindings (Python DataFrame
//! exports, future WASM tables) delegate here so the row schema and taxonomy
//! cannot drift per host.
//!
//! # Row schema
//!
//! | Column | Meaning |
//! |---|---|
//! | `kind` | Dotted path identifying the row's origin (closed taxonomy below) |
//! | `factor` | Parent factor family (`"rates"`, `"credit"`, `"fx"`, ...) |
//! | `sub` | `kind` with the `factor.` prefix removed (`"by_curve"`, `"coupon_income.rates"`, ...) |
//! | `key_a` | Primary identifier (curve id, pair label, level name, ...) |
//! | `key_b` | Secondary key when present (tenor, `to` currency, bucket path) |
//! | `level` | `"leaf"` or `"breakdown"` (see below) |
//! | `amount` | Signed P&L amount as `f64` |
//! | `currency` | ISO-4217 code of the row's own `Money` value |
//!
//! # Additivity
//!
//! A family's rows are not all additive: `rates.by_curve` and
//! `rates.by_tenor` decompose the same total twice, and `carry.total` is the
//! sum of its own components. Each family has exactly one additive partition,
//! marked `level = "leaf"`; for every factor the `leaf` rows sum to the
//! matching aggregate field (`rates` → `rates_curves_pnl`, `carry` → `carry`,
//! ...). Every other row is `"breakdown"`: a drill-down of a leaf, never to be
//! summed with it. `credit_factor.*` rows decompose `credit_curves_pnl` a
//! second time (by hierarchy level) and `credit_carry.*` rows split `carry`
//! into rates and credit (and credit by hierarchy level); both are all
//! `"breakdown"`.
//!
//! Each row's `currency` is taken from its own `Money` value. The long
//! projection preserves mixed-currency rows; call
//! [`PnlAttribution::validate_currencies`] before combining their amounts.
//!
//! # Kind taxonomy
//!
//! - `rates.by_curve`, `rates.by_tenor`, `rates.discount_total`,
//!   `rates.forward_total`
//! - `credit.by_curve`, `credit.by_tenor`
//! - `inflation.by_curve`, `inflation.by_tenor`
//! - `correlations.by_curve`
//! - `fx.by_pair`
//! - `vol.by_surface`
//! - `cross_factor.by_pair`
//! - `scalars.dividends`, `scalars.inflation`, `scalars.equity_prices`,
//!   `scalars.commodity_prices`
//! - `model_params.named`, `model_params.other`
//! - `carry.total`, `carry.coupon_income`, `carry.coupon_income.rates`,
//!   `carry.coupon_income.credit`, `carry.pull_to_par`, `carry.roll_down`,
//!   `carry.roll_down.rates`, `carry.roll_down.credit`, `carry.funding_cost`
//! - `credit_factor.generic`, `credit_factor.level`,
//!   `credit_factor.level.by_bucket`, `credit_factor.adder`,
//!   `credit_factor.curve_shape`, `credit_factor.adder_by_issuer`
//! - `credit_carry.rates_total`, `credit_carry.credit_total`,
//!   `credit_carry.generic`, `credit_carry.level`,
//!   `credit_carry.level.by_bucket`, `credit_carry.adder`,
//!   `credit_carry.adder_by_issuer`
//!
//! # Step rows
//!
//! The audit trail behind the factor buckets has its own flat projections:
//! [`pnl_attribution_waterfall_step_rows`] (one row per waterfall step, with
//! the running present value before and after) and
//! [`pnl_attribution_sensitivity_step_rows`] (one row per Taylor or
//! metrics-based factor, plus one row per key-rate bucket).
//!
//! # Quick Example
//!
//! The projection is published through [`PnlAttribution::to_long_table`].
//!
//! ```rust
//! use finstack_quant_attribution::{AttributionMethod, PnlAttribution};
//! use finstack_quant_core::{currency::Currency, dates::create_date, money::Money};
//! use time::Month;
//!
//! # fn main() -> finstack_quant_core::Result<()> {
//! let attribution = PnlAttribution::new(
//!     Money::from((500_i64, Currency::USD)),
//!     "AAPL",
//!     create_date(2025, Month::January, 15)?,
//!     create_date(2025, Month::January, 16)?,
//!     AttributionMethod::Parallel,
//! );
//! // No detail maps are populated on a bare result, so the projection is empty.
//! assert!(attribution.to_long_table()?.is_empty());
//! # Ok(())
//! # }
//! ```

use finstack_quant_core::Result;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use indexmap::IndexMap;
use serde::Serialize;

use crate::PnlAttribution;

/// One long-format detail row projected from a [`PnlAttribution`].
///
/// `kind` and `factor` come from the closed taxonomy documented at the
/// [module level](self); `key_a`/`key_b` identify the row within its kind.
/// `currency` is owned because `Currency::Display` allocates; rows are
/// typically serialized immediately after construction so the per-row
/// `String` is cheap.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LongDetailRow {
    /// Dotted-path row origin (e.g. `"rates.by_curve"`); closed taxonomy.
    pub kind: &'static str,
    /// Parent factor family (e.g. `"rates"`, `"carry"`, `"credit_factor"`).
    pub factor: &'static str,
    /// Sub-component of `kind` after the `factor` prefix (e.g. `"by_curve"`,
    /// `"coupon_income.rates"`, `"level.by_bucket"`).
    pub sub: &'static str,
    /// Primary identifier: curve id, pair label, level name, or component.
    pub key_a: String,
    /// Secondary key when present: tenor, `to` currency, or bucket path.
    pub key_b: Option<String>,
    /// `"leaf"` when the row belongs to its factor's additive partition (the
    /// leaf rows of a factor sum to its aggregate field), `"breakdown"` for a
    /// drill-down that must not be summed with the leaves.
    pub level: &'static str,
    /// Signed P&L amount.
    pub amount: f64,
    /// ISO-4217 currency code of this row's own `Money` value.
    pub currency: String,
}

impl LongDetailRow {
    /// Build a row from a `Money` value, stamping that value's own currency.
    /// `factor` and `sub` are the two halves of the dotted `kind`.
    fn new(
        kind: &'static str,
        key_a: impl Into<String>,
        key_b: Option<String>,
        money: &Money,
    ) -> Self {
        let (factor, sub) = kind.split_once('.').unwrap_or((kind, ""));
        Self {
            kind,
            factor,
            sub,
            key_a: key_a.into(),
            key_b,
            level: row_level(kind),
            amount: money.amount(),
            currency: money.currency().to_string(),
        }
    }
}

/// The additive partition of each factor family (see the module docs).
fn row_level(kind: &str) -> &'static str {
    match kind {
        "rates.by_curve"
        | "credit.by_curve"
        | "inflation.by_curve"
        | "correlations.by_curve"
        | "fx.by_pair"
        | "vol.by_surface"
        | "cross_factor.by_pair"
        | "scalars.dividends"
        | "scalars.inflation"
        | "scalars.equity_prices"
        | "scalars.commodity_prices"
        | "model_params.named"
        | "model_params.other"
        | "carry.total" => "leaf",
        _ => "breakdown",
    }
}

/// One row per entry of an id-keyed map.
fn push_by_id(rows: &mut Vec<LongDetailRow>, kind: &'static str, map: &IndexMap<CurveId, Money>) {
    for (id, money) in map {
        rows.push(LongDetailRow::new(kind, id.as_str(), None, money));
    }
}

/// One row per entry of a `(curve, tenor)`-keyed map.
fn push_by_tenor(
    rows: &mut Vec<LongDetailRow>,
    kind: &'static str,
    map: &IndexMap<(CurveId, String), Money>,
) {
    for ((curve_id, tenor), money) in map {
        rows.push(LongDetailRow::new(
            kind,
            curve_id.as_str(),
            Some(tenor.clone()),
            money,
        ));
    }
}

/// One wide (single-row) projection of a [`PnlAttribution`] aggregate fields.
///
/// Used by the typed wide table and host record exports. Every amount is taken
/// from its own `Money` value after validating all headline and nested currencies with
/// [`PnlAttribution::validate_currencies`] so the
/// single `currency` column labels comparable units.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PnlAttributionWideRow {
    /// Instrument identifier from attribution metadata.
    pub instrument_id: String,
    /// Canonical snake-case method name.
    pub method: String,
    /// Opening valuation date as `YYYY-MM-DD`.
    pub t0: String,
    /// Closing valuation date as `YYYY-MM-DD`.
    pub t1: String,
    /// ISO-4217 code of `total_pnl` (and every factor, after validation).
    pub currency: String,
    /// Total reported P&L amount.
    pub total_pnl: f64,
    /// Raw mark-to-market P&L when the method recorded it.
    pub mark_to_market_pnl: Option<f64>,
    /// Opening present value (T₀ date, T₀ market) when the method recorded it.
    pub pv_t0: Option<f64>,
    /// Closing present value (T₁ date, T₁ market) when the method recorded it.
    pub pv_t1: Option<f64>,
    /// Carry P&L amount.
    pub carry: f64,
    /// Rates-curves P&L amount.
    pub rates_curves_pnl: f64,
    /// Credit-curves P&L amount.
    pub credit_curves_pnl: f64,
    /// Inflation-curves P&L amount.
    pub inflation_curves_pnl: f64,
    /// Correlations P&L amount.
    pub correlations_pnl: f64,
    /// Pricing-impact FX P&L amount.
    pub fx_pnl: f64,
    /// Reporting-currency FX translation P&L amount.
    pub fx_translation_pnl: f64,
    /// Volatility P&L amount.
    pub vol_pnl: f64,
    /// Cross-factor interaction P&L amount.
    pub cross_factor_pnl: f64,
    /// Model-parameter P&L amount.
    pub model_params_pnl: f64,
    /// Market-scalars P&L amount.
    pub market_scalars_pnl: f64,
    /// Residual P&L amount.
    pub residual: f64,
    /// Residual as a percentage of total P&L.
    pub residual_pct: Option<f64>,
    /// Number of repricings performed.
    pub num_repricings: usize,
    /// True when residual or a factor is non-finite.
    pub result_invalid: bool,
}

/// Project aggregate attribution fields into one wide row.
///
/// # Arguments
///
/// * `attribution` - Attribution result whose aggregate Money fields are
///   flattened. Currencies must already agree or the call fails.
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] when any headline,
/// residual, or nested detail currency differs from `total_pnl`.
pub fn pnl_attribution_wide_row(attribution: &PnlAttribution) -> Result<PnlAttributionWideRow> {
    attribution.validate_currencies()?;
    Ok(PnlAttributionWideRow {
        instrument_id: attribution.meta.instrument_id.clone(),
        method: attribution.meta.method.as_str().to_owned(),
        t0: attribution.meta.t0.to_string(),
        t1: attribution.meta.t1.to_string(),
        currency: attribution.total_pnl.currency().to_string(),
        total_pnl: attribution.total_pnl.amount(),
        mark_to_market_pnl: attribution.mark_to_market_pnl.map(|m| m.amount()),
        pv_t0: attribution.pv_t0.map(|m| m.amount()),
        pv_t1: attribution.pv_t1.map(|m| m.amount()),
        carry: attribution.carry.amount(),
        rates_curves_pnl: attribution.rates_curves_pnl.amount(),
        credit_curves_pnl: attribution.credit_curves_pnl.amount(),
        inflation_curves_pnl: attribution.inflation_curves_pnl.amount(),
        correlations_pnl: attribution.correlations_pnl.amount(),
        fx_pnl: attribution.fx_pnl.amount(),
        fx_translation_pnl: attribution.fx_translation_pnl.amount(),
        vol_pnl: attribution.vol_pnl.amount(),
        cross_factor_pnl: attribution.cross_factor_pnl.amount(),
        model_params_pnl: attribution.model_params_pnl.amount(),
        market_scalars_pnl: attribution.market_scalars_pnl.amount(),
        residual: attribution.residual.amount(),
        residual_pct: attribution.meta.residual_pct,
        num_repricings: attribution.meta.num_repricings,
        result_invalid: attribution.result_invalid,
    })
}

/// Project every populated detail breakdown of `attribution` into long rows.
///
/// The output concatenates, in order: rates, credit, inflation, correlations,
/// FX, vol, cross-factor, scalars, and model-params detail rows, followed by
/// the carry rows ([`pnl_attribution_carry_rows`]), the credit-factor
/// hierarchy rows ([`pnl_attribution_credit_factor_rows`]) and the carry's
/// rates/credit split (`credit_carry.*` rows). Detail maps keep their stored
/// (deterministic) iteration order.
///
/// # Arguments
///
/// * `attribution` - Attribution result whose detail maps are projected.
///
/// # Returns
///
/// One [`LongDetailRow`] per populated detail entry; empty when no detail
/// breakdown was populated.
pub fn pnl_attribution_long_rows(attribution: &PnlAttribution) -> Vec<LongDetailRow> {
    let mut rows = Vec::new();

    if let Some(detail) = &attribution.rates_detail {
        push_by_id(&mut rows, "rates.by_curve", &detail.by_curve);
        push_by_tenor(&mut rows, "rates.by_tenor", &detail.by_tenor);
        rows.push(LongDetailRow::new(
            "rates.discount_total",
            "",
            None,
            &detail.discount_total,
        ));
        rows.push(LongDetailRow::new(
            "rates.forward_total",
            "",
            None,
            &detail.forward_total,
        ));
    }

    if let Some(detail) = &attribution.credit_detail {
        push_by_id(&mut rows, "credit.by_curve", &detail.by_curve);
        push_by_tenor(&mut rows, "credit.by_tenor", &detail.by_tenor);
    }

    if let Some(detail) = &attribution.inflation_detail {
        push_by_id(&mut rows, "inflation.by_curve", &detail.by_curve);
        if let Some(by_tenor) = &detail.by_tenor {
            push_by_tenor(&mut rows, "inflation.by_tenor", by_tenor);
        }
    }

    if let Some(detail) = &attribution.correlations_detail {
        push_by_id(&mut rows, "correlations.by_curve", &detail.by_curve);
    }

    if let Some(detail) = &attribution.fx_detail {
        for ((from, to), money) in &detail.by_pair {
            rows.push(LongDetailRow::new(
                "fx.by_pair",
                from.to_string(),
                Some(to.to_string()),
                money,
            ));
        }
    }

    if let Some(detail) = &attribution.vol_detail {
        push_by_id(&mut rows, "vol.by_surface", &detail.by_surface);
    }

    if let Some(detail) = &attribution.cross_factor_detail {
        for (pair_label, money) in &detail.by_pair {
            rows.push(LongDetailRow::new(
                "cross_factor.by_pair",
                pair_label.as_str(),
                None,
                money,
            ));
        }
    }

    if let Some(detail) = &attribution.scalars_detail {
        push_by_id(&mut rows, "scalars.dividends", &detail.dividends);
        push_by_id(&mut rows, "scalars.inflation", &detail.inflation);
        push_by_id(&mut rows, "scalars.equity_prices", &detail.equity_prices);
        push_by_id(
            &mut rows,
            "scalars.commodity_prices",
            &detail.commodity_prices,
        );
    }

    if let Some(detail) = &attribution.model_params_detail {
        for (key, money) in [
            ("prepayment", &detail.prepayment),
            ("default_rate", &detail.default_rate),
            ("recovery_rate", &detail.recovery_rate),
            ("conversion_ratio", &detail.conversion_ratio),
        ] {
            if let Some(money) = money {
                rows.push(LongDetailRow::new("model_params.named", key, None, money));
            }
        }
        for (key, money) in &detail.other {
            rows.push(LongDetailRow::new(
                "model_params.other",
                key.as_str(),
                None,
                money,
            ));
        }
    }

    // Carry detail folded into the long view alongside the typed accessor.
    rows.extend(pnl_attribution_carry_rows(attribution));

    // Credit-factor hierarchy folded into the long view alongside the typed
    // accessor. Per-bucket rows go through the same dotted-key convention as
    // the typed accessor for symmetry.
    rows.extend(pnl_attribution_credit_factor_rows(attribution));

    // The carry's rates/credit split under the credit-factor model.
    rows.extend(credit_carry_rows(attribution));

    rows
}

/// Project `credit_carry_decomposition` into long rows: the rates and credit
/// carry totals (`credit_carry.rates_total`, `credit_carry.credit_total`)
/// and the credit carry's factor split (`credit_carry.generic`, one
/// `credit_carry.level` per hierarchy level with its
/// `credit_carry.level.by_bucket` rows, `credit_carry.adder` and the
/// optional `credit_carry.adder_by_issuer` rows). All are breakdowns of the
/// `carry.total` leaf. Empty when no credit-factor model split the carry.
fn credit_carry_rows(attribution: &PnlAttribution) -> Vec<LongDetailRow> {
    let mut rows = Vec::new();
    let Some(carry) = &attribution.credit_carry_decomposition else {
        return rows;
    };
    let mut push = |kind: &'static str, key_a: &str, key_b: Option<String>, money: &Money| {
        rows.push(LongDetailRow::new(kind, key_a, key_b, money));
    };
    push(
        "credit_carry.rates_total",
        "rates",
        None,
        &carry.rates_carry_total,
    );
    push(
        "credit_carry.credit_total",
        "credit",
        None,
        &carry.credit_carry_total,
    );
    let by_level = &carry.credit_by_level;
    push("credit_carry.generic", "generic", None, &by_level.generic);
    for level in &by_level.levels {
        push("credit_carry.level", &level.level_name, None, &level.total);
        for (bucket, money) in &level.by_bucket {
            push(
                "credit_carry.level.by_bucket",
                &level.level_name,
                Some(bucket.clone()),
                money,
            );
        }
    }
    push("credit_carry.adder", "adder", None, &by_level.adder_total);
    if let Some(by_issuer) = &by_level.adder_by_issuer {
        for (issuer_id, money) in by_issuer {
            push(
                "credit_carry.adder_by_issuer",
                "adder",
                Some(issuer_id.as_str().to_string()),
                money,
            );
        }
    }
    rows
}

/// Project the carry decomposition of `attribution` into long rows.
///
/// Emits `carry.total` plus one row per populated sub-line (`coupon_income`,
/// `pull_to_par`, `roll_down`, `funding_cost`), with `.rates` / `.credit`
/// split rows when a `CreditFactorModel` drove a typed split.
///
/// # Arguments
///
/// * `attribution` - Attribution result whose `carry_detail` is projected.
///
/// # Returns
///
/// Carry rows in partition order; empty when `carry_detail` is not populated.
pub fn pnl_attribution_carry_rows(attribution: &PnlAttribution) -> Vec<LongDetailRow> {
    let mut rows = Vec::new();
    let Some(detail) = &attribution.carry_detail else {
        return rows;
    };

    let mut push = |kind: &'static str, key_a: &str, money: &Money| {
        rows.push(LongDetailRow::new(kind, key_a, None, money));
    };

    push("carry.total", "total", &detail.total);
    if let Some(ci) = &detail.coupon_income {
        push("carry.coupon_income", "total", &ci.total);
        if let Some(r) = &ci.rates_part {
            push("carry.coupon_income.rates", "rates_part", r);
        }
        if let Some(c) = &ci.credit_part {
            push("carry.coupon_income.credit", "credit_part", c);
        }
    }
    if let Some(ptp) = &detail.pull_to_par {
        push("carry.pull_to_par", "pull_to_par", ptp);
    }
    if let Some(rd) = &detail.roll_down {
        push("carry.roll_down", "total", &rd.total);
        if let Some(r) = &rd.rates_part {
            push("carry.roll_down.rates", "rates_part", r);
        }
        if let Some(c) = &rd.credit_part {
            push("carry.roll_down.credit", "credit_part", c);
        }
    }
    if let Some(fc) = &detail.funding_cost {
        push("carry.funding_cost", "funding_cost", fc);
    }

    rows
}

/// Project the credit-factor hierarchy decomposition of `attribution` into
/// long rows.
///
/// Emits `credit_factor.generic`, one `credit_factor.level` row per hierarchy
/// level (plus `credit_factor.level.by_bucket` rows when the per-bucket
/// breakdown is enabled), `credit_factor.adder`, `credit_factor.curve_shape`,
/// and `credit_factor.adder_by_issuer` rows when the per-issuer breakdown is
/// enabled.
///
/// # Arguments
///
/// * `attribution` - Attribution result whose `credit_factor_detail` is
///   projected.
///
/// # Returns
///
/// Credit-factor rows; empty when `credit_factor_detail` is not populated
/// (no `credit_factor_model` was supplied, or the instrument has no
/// resolvable issuer).
pub fn pnl_attribution_credit_factor_rows(attribution: &PnlAttribution) -> Vec<LongDetailRow> {
    let mut rows = Vec::new();
    let Some(detail) = &attribution.credit_factor_detail else {
        return rows;
    };

    let mut push = |kind: &'static str, key_a: &str, key_b: Option<String>, money: &Money| {
        rows.push(LongDetailRow::new(kind, key_a, key_b, money));
    };

    push(
        "credit_factor.generic",
        "generic",
        None,
        &detail.generic_pnl,
    );
    for level in &detail.levels {
        push("credit_factor.level", &level.level_name, None, &level.total);
        for (bucket, money) in &level.by_bucket {
            push(
                "credit_factor.level.by_bucket",
                &level.level_name,
                Some(bucket.clone()),
                money,
            );
        }
    }
    push(
        "credit_factor.adder",
        "adder",
        None,
        &detail.adder_pnl_total,
    );
    push(
        "credit_factor.curve_shape",
        "curve_shape",
        None,
        &detail.curve_shape_pnl,
    );
    if let Some(by_issuer) = &detail.adder_pnl_by_issuer {
        for (issuer_id, money) in by_issuer {
            push(
                "credit_factor.adder_by_issuer",
                "adder",
                Some(issuer_id.as_str().to_string()),
                money,
            );
        }
    }

    rows
}

/// One flat row of [`PnlAttribution::waterfall_steps`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WaterfallStepRow {
    /// Zero-based position of the step in the applied factor order.
    pub step_index: usize,
    /// Canonical snake-case factor name (e.g. `"rates_curves"`).
    pub factor: &'static str,
    /// Running present value before the step.
    pub pv_before: f64,
    /// Running present value after the step.
    pub pv_after: f64,
    /// Step P&L, `pv_after − pv_before`.
    pub step_pnl: f64,
    /// ISO-4217 currency code of the step amounts.
    pub currency: String,
}

/// Project the waterfall step chain into flat rows, in applied order.
///
/// # Arguments
///
/// * `attribution` - Attribution result whose `waterfall_steps` are
///   flattened; amounts keep the currency they are stored in.
///
/// # Returns
///
/// One [`WaterfallStepRow`] per step; empty unless the waterfall method
/// produced the result.
pub fn pnl_attribution_waterfall_step_rows(attribution: &PnlAttribution) -> Vec<WaterfallStepRow> {
    attribution
        .waterfall_steps
        .iter()
        .map(|step| WaterfallStepRow {
            step_index: step.step_index,
            factor: step.factor.as_str(),
            pv_before: step.pv_before.amount(),
            pv_after: step.pv_after.amount(),
            step_pnl: step.step_pnl.amount(),
            currency: step.step_pnl.currency().to_string(),
        })
        .collect()
}

/// One flat row of [`PnlAttribution::sensitivity_steps`].
///
/// A factor contributes one factor-level row (`tenor_years` empty) carrying
/// its P&L, followed by one row per key-rate bucket (`tenor_years` set)
/// carrying only that bucket's sensitivity and move. P&L columns are empty on
/// bucket rows, so summing `explained_pnl` or `gamma_pnl` never double counts.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SensitivityStepRow {
    /// Zero-based position of the factor in the computed order.
    pub step_index: usize,
    /// Factor label (e.g. `"Rates:USD-OIS"`, `"Vol:SPX"`, `"Theta"`).
    pub factor: String,
    /// Bucket tenor in years; empty on factor-level rows.
    pub tenor_years: Option<f64>,
    /// Unit of `market_move` (`"basis_point"`, `"vol_point"`, `"percent"`,
    /// `"price_unit"`); empty for repriced factors.
    pub move_unit: Option<&'static str>,
    /// Sensitivity in currency per one `move_unit`; empty for key-rate
    /// factor-level rows, second-order-only rows and repriced factors.
    pub sensitivity: Option<f64>,
    /// Observed market move in `move_unit`; empty for key-rate factor-level
    /// rows and repriced factors.
    pub market_move: Option<f64>,
    /// First-order (or fully repriced) factor P&L; empty on bucket rows.
    pub explained_pnl: Option<f64>,
    /// Second-order factor P&L when computed; empty on bucket rows.
    pub gamma_pnl: Option<f64>,
    /// Repriced present value for factors isolated by a reprice.
    pub repriced_pv: Option<f64>,
    /// ISO-4217 currency code of the row's amounts.
    pub currency: String,
}

/// Project the sensitivity factor rows into flat rows, in computed order.
///
/// # Arguments
///
/// * `attribution` - Attribution result whose `sensitivity_steps` are
///   flattened; amounts keep the currency they are stored in.
///
/// # Returns
///
/// One factor-level [`SensitivityStepRow`] per step plus one row per key-rate
/// bucket; empty unless a Taylor or metrics-based method produced the result.
pub fn pnl_attribution_sensitivity_step_rows(
    attribution: &PnlAttribution,
) -> Vec<SensitivityStepRow> {
    let mut rows = Vec::new();
    for (step_index, step) in attribution.sensitivity_steps.iter().enumerate() {
        let move_unit = step.move_unit.map(|unit| unit.as_str());
        let currency = step.explained_pnl.currency().to_string();
        rows.push(SensitivityStepRow {
            step_index,
            factor: step.factor.clone(),
            tenor_years: None,
            move_unit,
            sensitivity: step.sensitivity.map(|m| m.amount()),
            market_move: step.market_move,
            explained_pnl: Some(step.explained_pnl.amount()),
            gamma_pnl: step.gamma_pnl.map(|m| m.amount()),
            repriced_pv: step.repriced_pv.map(|m| m.amount()),
            currency: currency.clone(),
        });
        for bucket in &step.buckets {
            rows.push(SensitivityStepRow {
                step_index,
                factor: step.factor.clone(),
                tenor_years: Some(bucket.tenor_years),
                move_unit,
                sensitivity: Some(bucket.sensitivity.amount()),
                market_move: Some(bucket.market_move),
                explained_pnl: None,
                gamma_pnl: None,
                repriced_pv: None,
                currency: currency.clone(),
            });
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AttributionMethod;
    use crate::{
        CarryDetail, CreditFactorAttribution, LevelPnl, RatesCurvesAttribution, SourceLine,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::create_date;
    use time::Month;

    fn usd(amount: f64) -> Money {
        Money::new(amount, Currency::USD).expect("valid money fixture")
    }

    fn base_attribution() -> PnlAttribution {
        PnlAttribution::new(
            usd(500.0),
            "TEST-BOND",
            create_date(2025, Month::January, 1).expect("valid test date"),
            create_date(2025, Month::January, 2).expect("valid test date"),
            AttributionMethod::Parallel,
        )
    }

    #[test]
    fn step_rows_flatten_factors_and_buckets_without_double_counting() {
        use crate::{
            AttributionFactor, MoveUnit, SensitivityBucket, SensitivityStep, WaterfallStep,
        };

        let mut attribution = base_attribution();
        attribution.waterfall_steps = vec![WaterfallStep {
            step_index: 0,
            factor: AttributionFactor::RatesCurves,
            pv_before: usd(1000.0),
            pv_after: usd(1120.0),
            step_pnl: usd(120.0),
        }];
        attribution.sensitivity_steps = vec![SensitivityStep {
            factor: "Rates:USD-OIS".to_string(),
            move_unit: Some(MoveUnit::BasisPoint),
            sensitivity: None,
            market_move: None,
            buckets: vec![
                SensitivityBucket {
                    tenor_years: 2.0,
                    sensitivity: usd(-4.0),
                    market_move: 10.0,
                },
                SensitivityBucket {
                    tenor_years: 5.0,
                    sensitivity: usd(-8.0),
                    market_move: -20.0,
                },
            ],
            repriced_pv: None,
            explained_pnl: usd(120.0),
            gamma_pnl: Some(usd(1.5)),
        }];

        let waterfall = pnl_attribution_waterfall_step_rows(&attribution);
        assert_eq!(
            waterfall,
            vec![WaterfallStepRow {
                step_index: 0,
                factor: "rates_curves",
                pv_before: 1000.0,
                pv_after: 1120.0,
                step_pnl: 120.0,
                currency: "USD".to_string(),
            }]
        );

        let rows = pnl_attribution_sensitivity_step_rows(&attribution);
        assert_eq!(rows.len(), 3, "one factor row plus one row per bucket");
        assert_eq!(rows[0].tenor_years, None);
        assert_eq!(rows[0].explained_pnl, Some(120.0));
        assert_eq!(rows[0].gamma_pnl, Some(1.5));
        assert_eq!(rows[0].move_unit, Some("basis_point"));
        let explained: f64 = rows.iter().filter_map(|row| row.explained_pnl).sum();
        assert_eq!(explained, 120.0, "bucket rows carry no P&L");
        let rebuilt: f64 = rows
            .iter()
            .filter(|row| row.tenor_years.is_some())
            .filter_map(|row| Some(row.sensitivity? * row.market_move?))
            .sum();
        assert_eq!(rebuilt, 120.0, "bucket rows rebuild the factor P&L");
    }

    /// Audit O1 (S16): the carry's rates/credit split reaches the long view
    /// as breakdown rows of the `carry.total` leaf.
    #[test]
    fn credit_carry_decomposition_projects_breakdown_rows() {
        use crate::{CreditCarryByLevel, CreditCarryDecomposition, LevelCarry};
        let mut attribution = base_attribution();
        attribution.credit_carry_decomposition = Some(CreditCarryDecomposition {
            model_id: "model/0".into(),
            rates_carry_total: usd(70.0),
            credit_carry_total: usd(30.0),
            credit_by_level: CreditCarryByLevel {
                generic: usd(12.0),
                levels: vec![LevelCarry {
                    level_name: "rating".into(),
                    total: usd(10.0),
                    by_bucket: [("IG".to_string(), usd(10.0))].into_iter().collect(),
                }],
                adder_total: usd(8.0),
                adder_by_issuer: None,
            },
        });
        let rows: Vec<_> = pnl_attribution_long_rows(&attribution)
            .into_iter()
            .filter(|row| row.kind.starts_with("credit_carry."))
            .map(|row| (row.kind, row.key_a, row.key_b, row.level, row.amount))
            .collect();
        assert_eq!(
            rows,
            vec![
                (
                    "credit_carry.rates_total",
                    "rates".into(),
                    None,
                    "breakdown",
                    70.0
                ),
                (
                    "credit_carry.credit_total",
                    "credit".into(),
                    None,
                    "breakdown",
                    30.0
                ),
                (
                    "credit_carry.generic",
                    "generic".into(),
                    None,
                    "breakdown",
                    12.0
                ),
                (
                    "credit_carry.level",
                    "rating".into(),
                    None,
                    "breakdown",
                    10.0
                ),
                (
                    "credit_carry.level.by_bucket",
                    "rating".into(),
                    Some("IG".into()),
                    "breakdown",
                    10.0
                ),
                ("credit_carry.adder", "adder".into(), None, "breakdown", 8.0),
            ]
        );
    }

    #[test]
    fn empty_attribution_projects_no_rows() {
        let attribution = base_attribution();
        assert!(pnl_attribution_waterfall_step_rows(&attribution).is_empty());
        assert!(pnl_attribution_sensitivity_step_rows(&attribution).is_empty());
        assert!(pnl_attribution_long_rows(&attribution).is_empty());
        assert!(pnl_attribution_carry_rows(&attribution).is_empty());
        assert!(pnl_attribution_credit_factor_rows(&attribution).is_empty());
    }

    #[test]
    fn representative_details_project_expected_rows() {
        let mut attribution = base_attribution();

        let mut by_curve = IndexMap::new();
        by_curve.insert(CurveId::new("USD-OIS"), usd(120.0));
        let mut by_tenor = IndexMap::new();
        by_tenor.insert((CurveId::new("USD-OIS"), "5Y".to_string()), usd(80.0));
        attribution.rates_detail = Some(RatesCurvesAttribution {
            by_curve,
            by_tenor,
            discount_total: usd(100.0),
            forward_total: usd(20.0),
        });

        attribution.carry_detail = Some(CarryDetail {
            total: usd(50.0),
            coupon_income: Some(SourceLine::split(usd(40.0), usd(30.0), usd(10.0))),
            pull_to_par: Some(usd(5.0)),
            roll_down: Some(SourceLine::scalar(usd(5.0))),
            funding_cost: None,
        });

        attribution.credit_factor_detail = Some(CreditFactorAttribution {
            model_id: "2025-01-01/0000000000000000".to_string(),
            generic_pnl: usd(60.0),
            levels: vec![LevelPnl {
                level_name: "rating".to_string(),
                total: usd(25.0),
                by_bucket: [("IG".to_string(), usd(25.0))].into_iter().collect(),
            }],
            adder_pnl_total: usd(10.0),
            curve_shape_pnl: usd(5.0),
            adder_pnl_by_issuer: None,
            adder_magnitude: None,
        });

        let rows = pnl_attribution_long_rows(&attribution);
        let expected = vec![
            LongDetailRow {
                kind: "rates.by_curve",
                level: row_level("rates.by_curve"),
                factor: "rates",
                sub: "by_curve",
                key_a: "USD-OIS".to_string(),
                key_b: None,
                amount: 120.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "rates.by_tenor",
                level: row_level("rates.by_tenor"),
                factor: "rates",
                sub: "by_tenor",
                key_a: "USD-OIS".to_string(),
                key_b: Some("5Y".to_string()),
                amount: 80.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "rates.discount_total",
                level: row_level("rates.discount_total"),
                factor: "rates",
                sub: "discount_total",
                key_a: String::new(),
                key_b: None,
                amount: 100.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "rates.forward_total",
                level: row_level("rates.forward_total"),
                factor: "rates",
                sub: "forward_total",
                key_a: String::new(),
                key_b: None,
                amount: 20.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "carry.total",
                level: row_level("carry.total"),
                factor: "carry",
                sub: "total",
                key_a: "total".to_string(),
                key_b: None,
                amount: 50.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "carry.coupon_income",
                level: row_level("carry.coupon_income"),
                factor: "carry",
                sub: "coupon_income",
                key_a: "total".to_string(),
                key_b: None,
                amount: 40.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "carry.coupon_income.rates",
                level: row_level("carry.coupon_income.rates"),
                factor: "carry",
                sub: "coupon_income.rates",
                key_a: "rates_part".to_string(),
                key_b: None,
                amount: 30.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "carry.coupon_income.credit",
                level: row_level("carry.coupon_income.credit"),
                factor: "carry",
                sub: "coupon_income.credit",
                key_a: "credit_part".to_string(),
                key_b: None,
                amount: 10.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "carry.pull_to_par",
                level: row_level("carry.pull_to_par"),
                factor: "carry",
                sub: "pull_to_par",
                key_a: "pull_to_par".to_string(),
                key_b: None,
                amount: 5.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "carry.roll_down",
                level: row_level("carry.roll_down"),
                factor: "carry",
                sub: "roll_down",
                key_a: "total".to_string(),
                key_b: None,
                amount: 5.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "credit_factor.generic",
                level: row_level("credit_factor.generic"),
                factor: "credit_factor",
                sub: "generic",
                key_a: "generic".to_string(),
                key_b: None,
                amount: 60.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "credit_factor.level",
                level: row_level("credit_factor.level"),
                factor: "credit_factor",
                sub: "level",
                key_a: "rating".to_string(),
                key_b: None,
                amount: 25.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "credit_factor.level.by_bucket",
                level: row_level("credit_factor.level.by_bucket"),
                factor: "credit_factor",
                sub: "level.by_bucket",
                key_a: "rating".to_string(),
                key_b: Some("IG".to_string()),
                amount: 25.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "credit_factor.adder",
                level: row_level("credit_factor.adder"),
                factor: "credit_factor",
                sub: "adder",
                key_a: "adder".to_string(),
                key_b: None,
                amount: 10.0,
                currency: "USD".to_string(),
            },
            LongDetailRow {
                kind: "credit_factor.curve_shape",
                level: row_level("credit_factor.curve_shape"),
                factor: "credit_factor",
                sub: "curve_shape",
                key_a: "curve_shape".to_string(),
                key_b: None,
                amount: 5.0,
                currency: "USD".to_string(),
            },
        ];
        assert_eq!(rows, expected);
    }

    #[test]
    fn rows_serialize_with_stable_field_names() {
        let row = LongDetailRow::new("rates.by_curve", "USD-OIS", None, &usd(1.5));
        let value = serde_json::to_value(&row).expect("row must serialize");
        assert_eq!(
            value,
            serde_json::json!({
                "kind": "rates.by_curve",
                "factor": "rates",
                "sub": "by_curve",
                "key_a": "USD-OIS",
                "level": "leaf",
                "key_b": null,
                "amount": 1.5,
                "currency": "USD",
            })
        );
    }
}
