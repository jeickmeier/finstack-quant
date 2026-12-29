//! SA-CCR types and data structures.
//!
//! Defines the asset class taxonomy, trade representation, netting set
//! configuration, and EAD result per BCBS 279.

use crate::types::NettingSetId;
use finstack_quant_core::dates::Date;
use std::collections::BTreeMap;

/// SA-CCR asset class for add-on computation.
///
/// Each derivative trade is assigned to exactly one asset class.
/// The add-on formula and supervisory parameters differ by class.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SaCcrAssetClass {
    /// Interest rate derivatives.
    InterestRate,
    /// Foreign exchange derivatives.
    Fx,
    /// Credit derivatives.
    Credit,
    /// Equity derivatives.
    Equity,
    /// Commodity derivatives.
    Commodity,
}

impl SaCcrAssetClass {
    /// All asset classes in canonical order.
    pub const ALL: &'static [SaCcrAssetClass] = &[
        SaCcrAssetClass::InterestRate,
        SaCcrAssetClass::Fx,
        SaCcrAssetClass::Credit,
        SaCcrAssetClass::Equity,
        SaCcrAssetClass::Commodity,
    ];
}

impl std::fmt::Display for SaCcrAssetClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InterestRate => write!(f, "Interest Rate"),
            Self::Fx => write!(f, "Foreign Exchange"),
            Self::Credit => write!(f, "Credit"),
            Self::Equity => write!(f, "Equity"),
            Self::Commodity => write!(f, "Commodity"),
        }
    }
}

/// SA-CCR option type for delta computation.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SaCcrOptionType {
    /// Long call option.
    CallLong,
    /// Short call option.
    CallShort,
    /// Long put option.
    PutLong,
    /// Short put option.
    PutShort,
}

/// Supervisory classification required for credit, equity and commodity trades.
/// Parameters are prescribed by CRE52.72; this is independent of hedging-set identity.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SaCcrSupervisoryCategory {
    /// Single-name credit rated AAA or AA.
    CreditAa,
    /// Single-name credit rated A.
    CreditA,
    /// Single-name credit rated BBB.
    CreditBbb,
    /// Single-name credit rated BB.
    CreditBb,
    /// Single-name credit rated B.
    CreditB,
    /// Single-name credit rated CCC or lower.
    CreditCcc,
    /// Investment-grade credit index.
    CreditIndexIg,
    /// High-yield credit index.
    CreditIndexHy,
    /// Single-name equity.
    EquitySingleName,
    /// Equity index.
    EquityIndex,
    /// Electricity commodity.
    CommodityElectricity,
    /// Non-electricity commodity.
    CommodityOther,
}

impl SaCcrSupervisoryCategory {
    pub(crate) fn parameters(self) -> (SaCcrAssetClass, f64, f64) {
        use SaCcrAssetClass::{Commodity, Credit, Equity};
        match self {
            Self::CreditAa => (Credit, 0.0038, 0.5),
            Self::CreditA => (Credit, 0.0042, 0.5),
            Self::CreditBbb => (Credit, 0.0054, 0.5),
            Self::CreditBb => (Credit, 0.0106, 0.5),
            Self::CreditB => (Credit, 0.016, 0.5),
            Self::CreditCcc => (Credit, 0.06, 0.5),
            Self::CreditIndexIg => (Credit, 0.0038, 0.8),
            Self::CreditIndexHy => (Credit, 0.0106, 0.8),
            Self::EquitySingleName => (Equity, 0.32, 0.5),
            Self::EquityIndex => (Equity, 0.20, 0.8),
            Self::CommodityElectricity => (Commodity, 0.40, 0.4),
            Self::CommodityOther => (Commodity, 0.18, 0.4),
        }
    }
}

/// A single derivative trade for SA-CCR EAD computation.
///
/// Captures the trade-level attributes required by the SA-CCR formula:
/// notional, maturity dates, direction, underlier, and option characteristics.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaCcrTrade {
    /// Unique trade identifier.
    pub trade_id: String,
    /// Asset class assignment.
    pub asset_class: SaCcrAssetClass,
    /// Explicit supervisory category; required outside IR and FX.
    pub supervisory_category: Option<SaCcrSupervisoryCategory>,
    /// Option expiry for maturity-factor calculation, distinct from the
    /// underlying start/end dates used for supervisory duration.
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub option_maturity_date: Option<Date>,
    /// Notional in reporting currency before supervisory duration for IR/credit.
    /// FX, equity and commodity notionals must already use CRE52 adjusted notionals.
    pub notional: f64,
    /// Underlying start date used for IR/credit supervisory duration.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub start_date: Date,
    /// Underlying end date used for supervisory duration; linear trade maturity.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub end_date: Date,
    /// Underlier reference (e.g., currency pair, issuer, equity name, commodity).
    pub underlier: String,
    /// Hedging set identifier within the asset class.
    /// Trades with the same hedging set can partially offset.
    pub hedging_set: String,
    /// Long (+1.0) or short (-1.0) direction.
    pub direction: f64,
    /// Supervisory delta adjustment.
    /// For linear trades: +1 (long) or -1 (short).
    /// For options: delta from Black-Scholes or equivalent.
    pub supervisory_delta: f64,
    /// Current mark-to-market value.
    pub mtm: f64,
    /// Whether this trade is an option.
    pub is_option: bool,
    /// Option exercise type if applicable.
    pub option_type: Option<SaCcrOptionType>,
}

/// Netting set configuration for SA-CCR.
///
/// Captures the collateral terms that determine whether the margined
/// or unmargined RC/PFE formulas apply.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaCcrNettingSetConfig {
    /// Valuation date used for forward-start and remaining-maturity calculations.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub as_of: Date,
    /// Netting set identifier.
    pub netting_set_id: NettingSetId,
    /// Whether the netting set is subject to a margin agreement.
    pub is_margined: bool,
    /// Net variation margin held, excluding NICA (positive = bank holds
    /// collateral). Total recognized adjusted collateral `C` is
    /// `collateral + nica`, formed by the replacement-cost kernel, so NICA must
    /// not also be included here.
    pub collateral: f64,
    /// Threshold amount (TH) under the margin agreement.
    pub threshold: f64,
    /// Minimum transfer amount (MTA).
    pub mta: f64,
    /// Net independent collateral amount (NICA), held separately from
    /// `collateral` and added to it when forming `C`.
    pub nica: f64,
    /// Margin period of risk in business days (default: 10 for bilateral).
    pub mpor_days: u32,
}

impl SaCcrNettingSetConfig {
    /// Validate collateral and margin-agreement inputs.
    ///
    /// Collateral (variation margin, excluding NICA) and NICA are signed net
    /// amounts (positive means the bank holds collateral); threshold and MTA
    /// are non-negative agreement amounts.
    /// Margined sets require at least ten business days for bilateral exposures
    /// or five for cleared exposures. Supply any longer period required by the
    /// trade count, liquidity, disputes or remargining frequency. Unmargined
    /// sets may leave `mpor_days` at zero.
    ///
    /// # Errors
    ///
    /// Returns an error if collateral, threshold, MTA, or NICA is non-finite;
    /// threshold or MTA is negative; or MPOR is below the applicable floor.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        for (name, value) in [
            ("collateral", self.collateral),
            ("threshold", self.threshold),
            ("mta", self.mta),
            ("nica", self.nica),
        ] {
            if !value.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "SA-CCR netting set '{}': {name} must be finite, got {value}",
                    self.netting_set_id
                )));
            }
        }
        if self.threshold < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SA-CCR netting set '{}': threshold must be non-negative",
                self.netting_set_id
            )));
        }
        if self.mta < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SA-CCR netting set '{}': MTA must be non-negative",
                self.netting_set_id
            )));
        }
        if self.is_margined
            && self.mpor_days
                < if self.netting_set_id.is_cleared() {
                    5
                } else {
                    10
                }
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SA-CCR netting set '{}': margined MPOR must be at least 10 business days bilateral or 5 cleared",
                self.netting_set_id
            )));
        }
        Ok(())
    }

    /// Create an unmargined netting set configuration.
    ///
    /// Threshold, MTA and NICA are zero and `mpor_days` is the 10-business-day
    /// bilateral default, which only matters for the reporting maturity factor
    /// of an unmargined set.
    ///
    /// # Arguments
    ///
    /// * `netting_set_id` - Bilateral or cleared netting-set key.
    /// * `collateral` - Net variation margin held, excluding NICA, in the
    ///   reporting currency (positive = bank holds collateral).
    /// * `as_of` - Valuation date for forward-start and remaining-maturity
    ///   calculations.
    #[must_use]
    pub fn unmargined(netting_set_id: NettingSetId, collateral: f64, as_of: Date) -> Self {
        Self {
            as_of,
            netting_set_id,
            is_margined: false,
            collateral,
            threshold: 0.0,
            mta: 0.0,
            nica: 0.0,
            mpor_days: 10,
        }
    }

    /// Create a margined netting set configuration.
    ///
    /// # Arguments
    ///
    /// * `netting_set_id` - Bilateral or cleared netting-set key.
    /// * `collateral` - Net variation margin held, excluding NICA, in the
    ///   reporting currency (positive = bank holds collateral).
    /// * `threshold` - CSA threshold (TH), non-negative, reporting currency.
    /// * `mta` - Minimum transfer amount, non-negative, reporting currency.
    /// * `nica` - Net independent collateral amount, signed, reporting currency.
    /// * `mpor_days` - Margin period of risk in business days; must be
    ///   positive (10 for bilateral, 5 for cleared under BCBS 279).
    /// * `as_of` - Valuation date for forward-start and remaining-maturity
    ///   calculations.
    #[must_use]
    pub fn margined(
        netting_set_id: NettingSetId,
        collateral: f64,
        threshold: f64,
        mta: f64,
        nica: f64,
        mpor_days: u32,
        as_of: Date,
    ) -> Self {
        Self {
            as_of,
            netting_set_id,
            is_margined: true,
            collateral,
            threshold,
            mta,
            nica,
            mpor_days,
        }
    }
}

/// SA-CCR Exposure at Default result.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EadResult {
    /// Exposure at Default: `alpha * (RC + PFE)`, capped for margined sets
    /// at the same netting set calculated on an unmargined basis (excluding
    /// collected variation margin while retaining NICA and posted collateral).
    pub ead: f64,
    /// Replacement cost component (pre-cap for margined sets).
    pub rc: f64,
    /// Potential future exposure component (pre-cap for margined sets).
    pub pfe: f64,
    /// PFE multiplier (accounts for over-collateralization).
    pub multiplier: f64,
    /// Aggregate add-on before multiplier.
    pub add_on_aggregate: f64,
    /// Add-on by asset class.
    pub add_on_by_asset_class: BTreeMap<SaCcrAssetClass, f64>,
    /// Alpha multiplier (1.4 per regulation).
    pub alpha: f64,
    /// Maturity factor applied.
    pub maturity_factor: f64,
    /// Pre-cap Exposure at Default (`alpha * (RC + PFE)`), equal to `ead` for
    /// unmargined netting sets and before applying the unmargined cap for
    /// margined netting sets.
    pub pre_cap_ead: f64,
    /// Unmargined EAD cap for margined netting sets (computed without
    /// collected variation margin while retaining NICA and posted collateral
    /// per Basel CRE52.10/23), or `None` for unmargined netting sets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unmargined_cap: Option<f64>,
    /// Whether the unmargined EAD cap strictly reduced `ead` below
    /// `pre_cap_ead` (`unmargined_cap < pre_cap_ead`). Always `false` for
    /// unmargined netting sets.
    pub is_capped: bool,
    /// Policy metadata stamped by the computing layer: numeric mode, active
    /// rounding context, any applied FX policy, and the parallel-execution
    /// flag.
    #[serde(default)]
    pub meta: finstack_quant_core::config::ResultsMeta,
}

fn validate_finite_trade_value(
    id: &str,
    field: &str,
    value: f64,
) -> finstack_quant_core::Result<()> {
    if value.is_finite() {
        return Ok(());
    }
    Err(finstack_quant_core::Error::Validation(format!(
        "SA-CCR trade {id}: {field} must be finite (got {value})"
    )))
}

impl SaCcrTrade {
    /// Validate supervisory-delta / direction / option-type coherence.
    ///
    /// The add-on path in the validated engine uses
    /// `supervisory_delta * |notional|` as the adjusted notional — the
    /// sign of the entire contribution comes from `supervisory_delta`.
    /// If a caller misconfigures `supervisory_delta` (e.g. passes +1
    /// for a short linear trade, or the wrong-signed Black-Scholes
    /// delta for a put) the add-on would silently compute a reversed-
    /// direction contribution, producing a 10–20% IM miss on options
    /// without an obvious failure signal; this validator catches that
    /// class of caller bug up front.
    ///
    /// Checks performed per BCBS 279 ¶104–112 and CRE52.34:
    ///
    /// 1. `start_date` must be on or before `end_date` (same-day allowed).
    /// 2. All numeric fields (`notional`, `direction`, `supervisory_delta`,
    ///    `mtm`) must be finite.
    /// 3. `direction` must be strictly nonzero (treated as long > 0 / short < 0).
    /// 4. `supervisory_delta` ∈ [-1, +1].
    /// 5. **Linear trades** (`is_option = false`): `supervisory_delta` must be
    ///    ±1 (within 1e-6 tolerance) AND `sign(supervisory_delta) ==
    ///    sign(direction)` per BCBS 279 ¶111.
    /// 6. **Options**: `supervisory_delta` must be nonzero and sign-consistent
    ///    with `option_type` per BCBS 279 ¶112:
    ///       * `CallLong` / `PutShort` → positive
    ///       * `CallShort` / `PutLong` → negative
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] with a message naming the
    /// trade id and the specific invariant that failed.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        match self.supervisory_category {
            Some(category) if category.parameters().0 == self.asset_class => {}
            None if matches!(
                self.asset_class,
                SaCcrAssetClass::InterestRate | SaCcrAssetClass::Fx
            ) => {}
            _ => {
                return Err(finstack_quant_core::Error::Validation(
                    "SA-CCR requires a supervisory category consistent with the asset class".into(),
                ));
            }
        }
        if self.is_option != self.option_maturity_date.is_some()
            || self
                .option_maturity_date
                .is_some_and(|date| date > self.end_date)
        {
            return Err(finstack_quant_core::Error::Validation("SA-CCR options require an explicit expiry no later than the underlying end date; linear trades must omit expiry".into()));
        }

        let id = self.trade_id.as_str();

        if self.start_date > self.end_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SA-CCR trade {id}: start_date ({}) must be on or before end_date ({})",
                self.start_date, self.end_date
            )));
        }

        validate_finite_trade_value(id, "notional", self.notional)?;
        validate_finite_trade_value(id, "direction", self.direction)?;
        validate_finite_trade_value(id, "supervisory_delta", self.supervisory_delta)?;
        validate_finite_trade_value(id, "mtm", self.mtm)?;

        if self.direction == 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SA-CCR trade {id}: direction must be nonzero (long > 0, short < 0) per BCBS 279 ¶111"
            )));
        }

        if !(-1.0..=1.0).contains(&self.supervisory_delta) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "SA-CCR trade {id}: supervisory_delta {d} outside [-1, +1] (BCBS 279 ¶111–112)",
                d = self.supervisory_delta
            )));
        }

        if self.is_option {
            let opt = self.option_type.ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "SA-CCR trade {id}: is_option = true requires option_type"
                ))
            })?;
            if self.supervisory_delta == 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "SA-CCR trade {id}: option supervisory_delta must be nonzero"
                )));
            }
            // Sign convention per BCBS 279 ¶112:
            //   CallLong = +N(d1)   PutLong  = −N(−d1)
            //   CallShort = −N(d1)  PutShort = +N(−d1)
            let expected_positive =
                matches!(opt, SaCcrOptionType::CallLong | SaCcrOptionType::PutShort);
            let is_positive = self.supervisory_delta > 0.0;
            if expected_positive != is_positive {
                let opt_name = match opt {
                    SaCcrOptionType::CallLong => "CallLong (δ > 0)",
                    SaCcrOptionType::CallShort => "CallShort (δ < 0)",
                    SaCcrOptionType::PutLong => "PutLong (δ < 0)",
                    SaCcrOptionType::PutShort => "PutShort (δ > 0)",
                };
                return Err(finstack_quant_core::Error::Validation(format!(
                    "SA-CCR trade {id}: supervisory_delta {d} sign mismatches option_type {opt_name} per BCBS 279 ¶112",
                    d = self.supervisory_delta
                )));
            }
        } else {
            // Linear: δ must be ±1 (exact per BCBS 279 ¶111) and same sign as direction.
            if (self.supervisory_delta.abs() - 1.0).abs() > 1e-6 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "SA-CCR trade {id}: linear trade supervisory_delta must be ±1 per BCBS 279 ¶111 (got {d})",
                    d = self.supervisory_delta
                )));
            }
            if self.supervisory_delta * self.direction <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "SA-CCR trade {id}: supervisory_delta ({d}) and direction ({dir}) must agree in sign per BCBS 279 ¶111",
                    d = self.supervisory_delta,
                    dir = self.direction
                )));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod validate_tests {
    use super::*;
    use finstack_quant_core::dates::Date;

    fn d(y: i32, m: u8, day: u8) -> Date {
        Date::from_calendar_date(y, time::Month::try_from(m).expect("valid"), day).expect("valid")
    }

    /// Base linear IR trade: long 100M 5Y, direction and supervisory_delta both +1.
    fn linear_long() -> SaCcrTrade {
        SaCcrTrade {
            supervisory_category: None,
            option_maturity_date: None,
            trade_id: "LIN-LONG".into(),
            asset_class: SaCcrAssetClass::InterestRate,
            notional: 100_000_000.0,
            start_date: d(2025, 1, 15),
            end_date: d(2030, 1, 15),
            underlier: "USD".into(),
            hedging_set: "USD-IR".into(),
            direction: 1.0,
            supervisory_delta: 1.0,
            mtm: 0.0,
            is_option: false,
            option_type: None,
        }
    }

    fn option(opt: SaCcrOptionType, direction: f64, delta: f64) -> SaCcrTrade {
        SaCcrTrade {
            supervisory_category: Some(SaCcrSupervisoryCategory::EquityIndex),
            option_maturity_date: Some(d(2026, 1, 15)),
            trade_id: "OPT".into(),
            asset_class: SaCcrAssetClass::Equity,
            notional: 10_000_000.0,
            start_date: d(2025, 1, 15),
            end_date: d(2026, 1, 15),
            underlier: "SPX".into(),
            hedging_set: "SPX".into(),
            direction,
            supervisory_delta: delta,
            mtm: 0.0,
            is_option: true,
            option_type: Some(opt),
        }
    }

    // ---- Positive cases ----

    #[test]
    fn accepts_linear_long() {
        linear_long().validate().expect("linear long valid");
    }

    #[test]
    fn accepts_linear_short() {
        let mut t = linear_long();
        t.direction = -1.0;
        t.supervisory_delta = -1.0;
        t.validate().expect("linear short valid");
    }

    #[test]
    fn accepts_call_long_positive_delta() {
        option(SaCcrOptionType::CallLong, 1.0, 0.6)
            .validate()
            .expect("call long δ > 0 valid");
    }

    #[test]
    fn accepts_call_short_negative_delta() {
        option(SaCcrOptionType::CallShort, -1.0, -0.6)
            .validate()
            .expect("call short δ < 0 valid");
    }

    #[test]
    fn accepts_put_long_negative_delta() {
        option(SaCcrOptionType::PutLong, 1.0, -0.4)
            .validate()
            .expect("put long δ < 0 valid per BCBS 279 ¶112");
    }

    #[test]
    fn accepts_put_short_positive_delta() {
        option(SaCcrOptionType::PutShort, -1.0, 0.4)
            .validate()
            .expect("put short δ > 0 valid per BCBS 279 ¶112");
    }

    // ---- Negative cases ----

    #[test]
    fn rejects_linear_sign_mismatch() {
        // Linear long direction with short supervisory_delta. Silent 100% sign
        // inversion of the add-on contribution without this check.
        let mut t = linear_long();
        t.supervisory_delta = -1.0;
        let err = t.validate().expect_err("sign mismatch must be rejected");
        assert!(
            err.to_string().contains("agree in sign"),
            "expected sign-mismatch message: {err}"
        );
    }

    #[test]
    fn rejects_linear_non_unit_delta() {
        // Linear trade with |δ| ≠ 1 — the ±1 rule is exact per BCBS 279 ¶111.
        let mut t = linear_long();
        t.supervisory_delta = 0.5;
        let err = t
            .validate()
            .expect_err("non-unit linear δ must be rejected");
        assert!(err.to_string().contains("±1"), "expected ±1 message: {err}");
    }

    #[test]
    fn rejects_delta_greater_than_one() {
        let mut t = linear_long();
        t.supervisory_delta = 1.5;
        let err = t.validate().expect_err("|δ| > 1 must be rejected");
        assert!(
            err.to_string().contains("[-1, +1]"),
            "expected range message: {err}"
        );
    }

    #[test]
    fn rejects_zero_direction() {
        let mut t = linear_long();
        t.direction = 0.0;
        let err = t.validate().expect_err("zero direction must be rejected");
        assert!(
            err.to_string().contains("nonzero"),
            "expected nonzero-direction message: {err}"
        );
    }

    #[test]
    fn rejects_non_finite_notional() {
        let mut t = linear_long();
        t.notional = f64::NAN;
        let err = t.validate().expect_err("NaN notional must be rejected");
        assert!(
            err.to_string().contains("notional"),
            "expected notional message: {err}"
        );
    }

    #[test]
    fn rejects_call_long_negative_delta() {
        // BCBS 279 ¶112: CallLong δ must be +N(d1) (positive).
        let t = option(SaCcrOptionType::CallLong, 1.0, -0.5);
        let err = t
            .validate()
            .expect_err("CallLong with δ<0 must be rejected");
        assert!(
            err.to_string().contains("CallLong"),
            "expected option-type message: {err}"
        );
    }

    #[test]
    fn rejects_put_long_positive_delta() {
        // BCBS 279 ¶112: PutLong δ must be -N(-d1) (negative).
        let t = option(SaCcrOptionType::PutLong, 1.0, 0.3);
        let err = t.validate().expect_err("PutLong with δ>0 must be rejected");
        assert!(
            err.to_string().contains("PutLong"),
            "expected option-type message: {err}"
        );
    }

    #[test]
    fn rejects_option_without_option_type() {
        let mut t = linear_long();
        t.is_option = true;
        t.option_maturity_date = Some(t.end_date);
        t.option_type = None;
        let err = t
            .validate()
            .expect_err("is_option without option_type must be rejected");
        assert!(
            err.to_string().contains("option_type"),
            "expected option_type message: {err}"
        );
    }

    #[test]
    fn rejects_option_with_zero_delta() {
        let t = option(SaCcrOptionType::CallLong, 1.0, 0.0);
        let err = t.validate().expect_err("option with δ=0 must be rejected");
        assert!(
            err.to_string().contains("nonzero"),
            "expected nonzero message: {err}"
        );
    }

    #[test]
    fn strict_serde_rejects_unknown_trade_fields() {
        let mut value = serde_json::to_value(linear_long()).expect("serialize trade");
        value
            .as_object_mut()
            .expect("trade should serialize as object")
            .insert("supervisory_factor".to_string(), serde_json::json!(0.05));

        let err = serde_json::from_value::<SaCcrTrade>(value)
            .expect_err("unknown SA-CCR trade field must be rejected");
        assert!(
            err.to_string().contains("unknown field"),
            "expected unknown-field serde error: {err}"
        );
    }

    #[test]
    fn strict_serde_rejects_unknown_config_fields() {
        let config = SaCcrNettingSetConfig::unmargined(
            NettingSetId::bilateral("BANK_A", "CSA-001"),
            0.0,
            d(2025, 1, 15),
        );
        let mut value = serde_json::to_value(config).expect("serialize config");
        value
            .as_object_mut()
            .expect("config should serialize as object")
            .insert("collateral_typo".to_string(), serde_json::json!(1.0));

        let err = serde_json::from_value::<SaCcrNettingSetConfig>(value)
            .expect_err("unknown SA-CCR config field must be rejected");
        assert!(
            err.to_string().contains("unknown field"),
            "expected unknown-field serde error: {err}"
        );
    }

    #[test]
    fn rejects_reversed_start_and_end_dates() {
        let mut ir = linear_long();
        ir.start_date = d(2030, 1, 16);
        ir.end_date = d(2030, 1, 15);
        let err = ir
            .validate()
            .expect_err("IR start_date > end_date must be rejected");
        assert!(
            err.to_string().contains("start_date"),
            "expected start_date validation message: {err}"
        );

        let mut fx = linear_long();
        fx.trade_id = "FX-REV".into();
        fx.asset_class = SaCcrAssetClass::Fx;
        fx.start_date = d(2026, 6, 1);
        fx.end_date = d(2026, 1, 15);
        let fx_err = fx
            .validate()
            .expect_err("FX start_date > end_date must be rejected");
        assert!(
            fx_err.to_string().contains("FX-REV") && fx_err.to_string().contains("start_date"),
            "expected trade id and start_date message: {fx_err}"
        );
    }

    #[test]
    fn accepts_same_day_start_and_end_date() {
        let mut t = linear_long();
        t.start_date = d(2025, 1, 15);
        t.end_date = d(2025, 1, 15);
        t.validate().expect("same-day start and end date valid");
    }
}
