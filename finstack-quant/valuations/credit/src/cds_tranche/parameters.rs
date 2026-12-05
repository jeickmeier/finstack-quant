//! CDS Tranche specific parameters.

use finstack_quant_core::{Error, Result, dates::Date, money::Money};

/// CDS Tranche specific parameters.
///
/// Groups parameters specific to CDS tranches.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct CdsTrancheParams {
    /// Index name (e.g., "CDX.NA.IG", "iTraxx Europe")
    pub index_name: String,
    /// Index series
    pub series: u16,
    /// Published version of this index series, starting at one.
    pub index_version: u16,
    /// Attachment point as percentage
    pub attach_pct: f64,
    /// Detachment point as percentage
    pub detach_pct: f64,
    /// Notional amount
    pub notional: Money,
    /// Maturity date
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub maturity: Date,
    /// Running coupon in basis points
    pub coupon_bp: f64,
    /// Dated loss and recovered principal on the original pool basis. An empty vector means pristine.
    pub credit_events: Vec<super::TrancheCreditEvent>,
    /// Explicit copula election for valuation and all risk measures.
    pub copula: super::TrancheCopula,
}

impl serde::Serialize for CdsTrancheParams {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for CdsTrancheParams {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let params = Self::deserialize(deserializer)?;
        params.validate().map_err(serde::de::Error::custom)?;
        Ok(params)
    }
}

impl CdsTrancheParams {
    /// Create validated CDS tranche parameters with zero realized loss.
    ///
    /// # Arguments
    ///
    /// * `index_name` - Underlying credit index label, such as `CDX.NA.IG`.
    /// * `series` - Published series number of the underlying index.
    /// * `attach_pct` - First portfolio loss borne by the tranche, in percent points.
    /// * `detach_pct` - Portfolio loss that fully exhausts the tranche, in percent points.
    /// * `notional` - Positive face amount in the tranche currency.
    /// * `maturity` - Scheduled maturity date of the tranche.
    /// * `coupon_bp` - Finite running coupon in basis points.
    ///
    /// # Errors
    ///
    /// Returns a validation error for nonpositive notional, non-finite coupon,
    /// or attachment and detachment outside `0 <= attach_pct < detach_pct <= 100`.
    pub fn gaussian(
        index_name: impl Into<String>,
        series: u16,
        attach_pct: f64,
        detach_pct: f64,
        notional: Money,
        maturity: Date,
        coupon_bp: f64,
    ) -> Result<Self> {
        let params = Self {
            index_name: index_name.into(),
            series,
            index_version: 1,
            attach_pct,
            detach_pct,
            notional,
            maturity,
            coupon_bp,
            credit_events: Vec::new(),
            copula: super::TrancheCopula::gaussian(),
        };
        params.validate()?;
        Ok(params)
    }

    /// Bind the dated history of recognized loss and recovered principal.
    ///
    /// # Arguments
    ///
    /// * `credit_events` - Increasing recognition dates, with nonnegative incremental original-pool fractions.
    pub fn with_credit_events(
        mut self,
        credit_events: Vec<super::TrancheCreditEvent>,
    ) -> Result<Self> {
        self.credit_events = credit_events;
        self.validate()?;
        Ok(self)
    }

    /// Choose the dependence law used in valuation, cashflows and risk.
    ///
    /// # Arguments
    ///
    /// * `copula` - Literal copula or a reference to a dated Student-t fit.
    pub fn with_copula(mut self, copula: super::TrancheCopula) -> Result<Self> {
        self.copula = copula;
        self.validate()?;
        Ok(self)
    }

    /// Validate the tranche parameters.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid index version, tranche bounds,
    /// coupon, notional, copula selection, or credit-event history.
    pub fn validate(&self) -> Result<()> {
        if self.index_version == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "Index version must be positive".into(),
            ));
        }
        if !self.attach_pct.is_finite()
            || !self.detach_pct.is_finite()
            || self.attach_pct < 0.0
            || self.attach_pct >= self.detach_pct
            || self.detach_pct > 100.0
        {
            return Err(Error::Validation(format!(
                "attach_pct ({}) and detach_pct ({}) must be finite with 0 <= attach_pct < detach_pct <= 100",
                self.attach_pct, self.detach_pct
            )));
        }
        if !self.coupon_bp.is_finite() {
            return Err(Error::Validation(format!(
                "coupon_bp must be finite, got {}",
                self.coupon_bp
            )));
        }
        finstack_quant_core::validation::validate_money_gt(
            self.notional,
            0.0,
            "CDS tranche notional",
        )?;
        super::basis::validate_events(&self.credit_events)?;
        self.copula.validate()?;
        Ok(())
    }

    /// Create validated equity tranche parameters with 0% attachment and 3% detachment.
    ///
    /// # Arguments
    ///
    /// * `index_name` - Underlying credit index label, such as `CDX.NA.IG`.
    /// * `series` - Published series number of the underlying index.
    /// * `notional` - Positive face amount in the tranche currency.
    /// * `maturity` - Scheduled maturity date of the tranche.
    /// * `coupon_bp` - Finite running coupon in basis points.
    ///
    /// # Errors
    ///
    /// Returns a validation error for nonpositive notional or a non-finite coupon.
    pub fn gaussian_equity_tranche(
        index_name: impl Into<String>,
        series: u16,
        notional: Money,
        maturity: Date,
        coupon_bp: f64,
    ) -> Result<Self> {
        Self::gaussian(index_name, series, 0.0, 3.0, notional, maturity, coupon_bp)
    }

    /// Create validated mezzanine tranche parameters with 3% attachment and 7% detachment.
    ///
    /// # Arguments
    ///
    /// * `index_name` - Underlying credit index label, such as `CDX.NA.IG`.
    /// * `series` - Published series number of the underlying index.
    /// * `notional` - Positive face amount in the tranche currency.
    /// * `maturity` - Scheduled maturity date of the tranche.
    /// * `coupon_bp` - Finite running coupon in basis points.
    ///
    /// # Errors
    ///
    /// Returns a validation error for nonpositive notional or a non-finite coupon.
    pub fn gaussian_mezzanine_tranche(
        index_name: impl Into<String>,
        series: u16,
        notional: Money,
        maturity: Date,
        coupon_bp: f64,
    ) -> Result<Self> {
        Self::gaussian(index_name, series, 3.0, 7.0, notional, maturity, coupon_bp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    #[test]
    fn params_round_trip_through_json() {
        let params = CdsTrancheParams::gaussian_mezzanine_tranche(
            "CDX.NA.IG",
            42,
            Money::from((1_000_000_i64, Currency::USD)),
            date!(2029 - 12 - 20),
            100.0,
        )
        .expect("valid parameters")
        .with_credit_events(vec![super::super::TrancheCreditEvent {
            exited_issuers: Vec::new(),
            date: time::macros::date!(2000 - 01 - 01),
            loss: 0.01,
            recovered: 0.0,
        }])
        .expect("valid loss");
        let json = serde_json::to_string(&params).expect("serialize");
        assert!(json.contains(r#""maturity":"2029-12-20""#), "{json}");
        let back: CdsTrancheParams = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, params);
        let unknown = json.replace(r#""series""#, r#""serie""#);
        assert!(serde_json::from_str::<CdsTrancheParams>(&unknown).is_err());
    }

    #[test]
    fn test_tranche_helper_units_are_percent_points() {
        let params = CdsTrancheParams::gaussian_equity_tranche(
            "CDX.NA.IG",
            42,
            Money::from((1_000_000_i64, Currency::USD)),
            date!(2029 - 12 - 20),
            100.0,
        )
        .expect("valid equity parameters");
        assert!((params.attach_pct - 0.0).abs() < 1e-12);
        assert!((params.detach_pct - 3.0).abs() < 1e-12);

        let mezz = CdsTrancheParams::gaussian_mezzanine_tranche(
            "CDX.NA.IG",
            42,
            Money::from((1_000_000_i64, Currency::USD)),
            date!(2029 - 12 - 20),
            100.0,
        )
        .expect("valid mezzanine parameters");
        assert!((mezz.attach_pct - 3.0).abs() < 1e-12);
        assert!((mezz.detach_pct - 7.0).abs() < 1e-12);
    }

    #[test]
    fn constructor_rejects_nonincreasing_attachment_points() {
        for (attach_pct, detach_pct) in [(5.0, 5.0), (7.0, 3.0)] {
            let params = CdsTrancheParams::gaussian(
                "CDX.NA.IG",
                42,
                attach_pct,
                detach_pct,
                Money::from((1_000_000_i64, Currency::USD)),
                date!(2029 - 12 - 20),
                100.0,
            );
            assert!(matches!(params, Err(Error::Validation(_))));
        }
    }
}
