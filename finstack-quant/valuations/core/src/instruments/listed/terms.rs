//! Shared listed-future position and lifecycle terms.

use crate::instruments::Position;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;

/// Final settlement mode for a listed future.
#[derive(
    Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ListedFutureSettlement {
    /// Cash settlement of final variation margin.
    #[default]
    Cash,
    /// Delivery of a standardized quantity of an identified asset.
    Physical {
        /// Deliverable asset, grade, location, or basket identifier.
        asset: String,
        /// Physical units delivered per exchange contract.
        quantity_per_contract: f64,
    },
}

/// Standardized position, multiplier, and lifecycle terms for a listed future.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListedFutureTerms {
    /// Number of exchange contracts. Fractional values are permitted for
    /// portfolio aggregation but must be finite and strictly positive.
    pub contracts: f64,
    /// Settlement-currency value of one full price point per contract.
    pub multiplier: f64,
    /// Currency in which variation margin is paid.
    pub currency: Currency,
    /// Trade fill price in the same price-point units as the market mark.
    pub entry_price: f64,
    /// Optional live exchange mark, in price points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted_price: Option<f64>,
    /// Optional official final settlement price, in price points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settlement_price: Option<f64>,
    /// Final date on which the contract trades.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub last_trading_date: Date,
    /// Date on which final cash settlement is completed.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub settlement_date: Date,
    /// Long or short position direction.
    pub position: Position,
    /// Cash or physical final settlement convention.
    pub settlement: ListedFutureSettlement,
}

impl ListedFutureTerms {
    /// Construct required listed-future terms.
    ///
    /// # Arguments
    ///
    /// * `contracts` - Positive finite number of exchange contracts.
    /// * `multiplier` - Positive finite settlement-currency value per price point.
    /// * `currency` - Variation-margin and P&L currency.
    /// * `entry_price` - Finite trade fill in contract price points.
    /// * `last_trading_date` - Final exchange trading date.
    /// * `settlement_date` - Final settlement date, on or after the last trading date.
    /// * `position` - Long or short direction.
    pub fn new(
        contracts: f64,
        multiplier: f64,
        currency: Currency,
        entry_price: f64,
        last_trading_date: Date,
        settlement_date: Date,
        position: Position,
    ) -> finstack_quant_core::Result<Self> {
        let terms = Self {
            contracts,
            multiplier,
            currency,
            entry_price,
            quoted_price: None,
            settlement_price: None,
            last_trading_date,
            settlement_date,
            position,
            settlement: ListedFutureSettlement::Cash,
        };
        terms.validate()?;
        Ok(terms)
    }

    /// Return an independent position with an updated quantity.
    ///
    /// # Arguments
    /// * `contracts` - Positive finite contract count. Fractional values are allowed.
    ///
    /// # Errors
    /// Rejects nonpositive or nonfinite counts and invalid lifecycle terms.
    pub fn with_contracts(&self, contracts: f64) -> finstack_quant_core::Result<Self> {
        let terms = Self {
            contracts,
            ..self.clone()
        };
        terms.validate()?;
        Ok(terms)
    }

    /// Return a copy with the supplied live and official exchange marks.
    ///
    /// # Arguments
    /// * `quoted_price` - Optional live mark in the contract's price-point units.
    /// * `settlement_price` - Optional official final mark in the same units.
    ///
    /// # Errors
    /// Rejects nonfinite marks and invalid underlying lifecycle terms.
    pub fn with_marks(
        &self,
        quoted_price: Option<f64>,
        settlement_price: Option<f64>,
    ) -> finstack_quant_core::Result<Self> {
        let terms = Self {
            quoted_price,
            settlement_price,
            ..self.clone()
        };
        terms.validate()?;
        Ok(terms)
    }

    /// Return a copy with an explicitly selected final settlement convention.
    ///
    /// # Arguments
    /// * `settlement` - Cash or physical delivery terms and quantity per contract.
    ///
    /// # Errors
    /// Rejects invalid physical delivery terms and invalid underlying lifecycle terms.
    pub fn with_settlement(
        &self,
        settlement: ListedFutureSettlement,
    ) -> finstack_quant_core::Result<Self> {
        let terms = Self {
            settlement,
            ..self.clone()
        };
        terms.validate()?;
        Ok(terms)
    }

    /// Validate position, price, and lifecycle invariants.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if !self.contracts.is_finite() || self.contracts <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "listed future contracts must be finite and positive".to_string(),
            ));
        }
        if !self.multiplier.is_finite() || self.multiplier <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "listed future multiplier must be finite and positive".to_string(),
            ));
        }
        for (name, value) in [
            ("entry_price", Some(self.entry_price)),
            ("quoted_price", self.quoted_price),
            ("settlement_price", self.settlement_price),
        ] {
            if value.is_some_and(|price| !price.is_finite()) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "listed future {name} must be finite"
                )));
            }
        }
        if self.last_trading_date > self.settlement_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "listed future last_trading_date {} must not be after settlement_date {}",
                self.last_trading_date, self.settlement_date
            )));
        }
        if let ListedFutureSettlement::Physical {
            asset,
            quantity_per_contract,
        } = &self.settlement
            && (asset.trim().is_empty()
                || !quantity_per_contract.is_finite()
                || *quantity_per_contract <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                    "physically settled future requires a non-empty asset and positive finite quantity_per_contract"
                        .to_string(),
                ));
        }
        Ok(())
    }

    /// Return P&L for a supplied futures mark with no discounting.
    ///
    /// Futures are variation-margined, so the value is
    /// `sign × contracts × multiplier × (mark − entry_price)`.
    ///
    /// # Arguments
    ///
    /// * `mark` - Finite current or final exchange price in contract price points.
    pub fn mark_to_market(&self, mark: f64) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        if !mark.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "listed future mark must be finite".to_string(),
            ));
        }
        Ok(self.position.sign() * self.contracts * self.multiplier * (mark - self.entry_price))
    }

    /// Resolve a supplied live quote or official final futures mark.
    ///
    /// Live contracts return `quoted_price` when supplied and `None` when a
    /// theoretical mark must be calculated. After trading ends, the official
    /// `settlement_price` is required; an earlier live quote is never reused.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Identifier included in missing-settlement diagnostics.
    /// * `as_of` - Valuation date used to separate live and post-trading states.
    ///   The contract remains live on `last_trading_date` itself.
    ///
    /// # Returns
    ///
    /// A finite observed mark in contract price points, or `None` only when
    /// the contract is live and has no supplied quote. This lookup does not
    /// calculate a model mark or require its market inputs.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid terms or a missing official
    /// settlement price after `last_trading_date`, including after settlement.
    pub fn get_observed_mark(
        &self,
        instrument_id: &str,
        as_of: Date,
    ) -> finstack_quant_core::Result<Option<f64>> {
        self.validate()?;
        if as_of > self.last_trading_date {
            self.settlement_price.map(Some).ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "listed future '{instrument_id}' requires settlement_price after last_trading_date {}",
                    self.last_trading_date
                ))
            })
        } else {
            Ok(self.quoted_price)
        }
    }

    /// Resolve the lifecycle-appropriate futures mark.
    ///
    /// Live contracts use `quoted_price` when supplied and otherwise evaluate
    /// the model callback. Once trading has ended, only the official
    /// `settlement_price` is accepted.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Identifier included in missing-settlement diagnostics.
    /// * `as_of` - Valuation date used to separate live and post-trading states.
    /// * `model_mark` - Lazy calculation of the live theoretical mark.
    pub fn resolve_mark<F>(
        &self,
        instrument_id: &str,
        as_of: Date,
        model_mark: F,
    ) -> finstack_quant_core::Result<f64>
    where
        F: FnOnce() -> finstack_quant_core::Result<f64>,
    {
        self.get_observed_mark(instrument_id, as_of)?
            .map_or_else(model_mark, Ok)
    }

    /// Variation-margin P&L for the lifecycle-appropriate mark.
    ///
    /// Resolves the mark via [`Self::resolve_mark`] (live quote or model mark
    /// through `last_trading_date`; required official `settlement_price` after
    /// `last_trading_date` without invoking `model_mark`) and applies
    /// [`Self::mark_to_market`]. Does not return a date-only zero past
    /// `settlement_date`.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Identifier included in missing-settlement diagnostics.
    /// * `as_of` - Valuation date controlling the contract lifecycle.
    /// * `model_mark` - Lazy calculation of the live theoretical mark.
    pub fn npv_from_model_price<F>(
        &self,
        instrument_id: &str,
        as_of: Date,
        model_mark: F,
    ) -> finstack_quant_core::Result<f64>
    where
        F: FnOnce() -> finstack_quant_core::Result<f64>,
    {
        self.validate()?;
        self.mark_to_market(self.resolve_mark(instrument_id, as_of, model_mark)?)
    }

    /// P&L sensitivity to a one-point increase in the futures price.
    pub fn point_delta(&self) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        Ok(self.position.sign() * self.contracts * self.multiplier)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn mark_resolution_switches_from_live_quote_to_official_settlement() {
        let mut terms = ListedFutureTerms::new(
            1.0,
            10.0,
            Currency::USD,
            90.0,
            date!(2026 - 06 - 28),
            date!(2026 - 06 - 30),
            Position::Long,
        )
        .expect("terms");
        terms.quoted_price = Some(91.0);
        terms.settlement_price = Some(92.0);

        assert_eq!(
            terms
                .resolve_mark("TEST", date!(2026 - 06 - 28), || Ok(100.0))
                .expect("live quote"),
            91.0
        );
        assert_eq!(
            terms
                .resolve_mark("TEST", date!(2026 - 06 - 29), || Ok(100.0))
                .expect("official settlement"),
            92.0
        );
    }

    #[test]
    fn observed_mark_requires_model_only_for_live_unquoted_contracts() {
        let mut terms = ListedFutureTerms::new(
            1.0,
            10.0,
            Currency::USD,
            90.0,
            date!(2026 - 06 - 28),
            date!(2026 - 06 - 30),
            Position::Long,
        )
        .expect("terms");
        assert_eq!(
            terms
                .get_observed_mark("TEST", date!(2026 - 06 - 28))
                .expect("live unquoted mark"),
            None
        );

        terms.quoted_price = Some(91.0);
        assert_eq!(
            terms
                .get_observed_mark("TEST", date!(2026 - 06 - 28))
                .expect("live observed mark"),
            Some(91.0)
        );
        let error = terms
            .get_observed_mark("TEST", date!(2026 - 06 - 29))
            .expect_err("a live quote cannot substitute for official settlement");
        assert!(error.to_string().contains("requires settlement_price"));

        terms.settlement_price = Some(92.0);
        assert_eq!(
            terms
                .get_observed_mark("TEST", date!(2026 - 06 - 29))
                .expect("official mark"),
            Some(92.0)
        );
        terms.contracts = 0.0;
        assert!(
            terms
                .get_observed_mark("TEST", date!(2026 - 06 - 29))
                .is_err(),
            "observed marks must still validate the terms"
        );
    }

    #[test]
    fn npv_from_model_price_validates_terms_after_settlement_and_requires_wire_settlement() {
        let mut terms = ListedFutureTerms::new(
            1.0,
            10.0,
            Currency::USD,
            90.0,
            date!(2026 - 06 - 28),
            date!(2026 - 06 - 30),
            Position::Long,
        )
        .expect("terms");
        // Malformed terms must error even strictly after settlement_date.
        terms.contracts = -1.0;
        assert!(
            terms
                .npv_from_model_price("TEST", date!(2026 - 07 - 05), || Ok(100.0))
                .is_err(),
            "post-settlement path must validate terms first"
        );
        // Valid terms without an official settlement_price must error after
        // settlement_date (no date-only zero and no model_mark call; Rec 01 §5).
        terms.contracts = 1.0;
        let err = terms
            .npv_from_model_price("TEST", date!(2026 - 07 - 05), || {
                panic!("model_mark must not run after last_trading_date")
            })
            .expect_err("missing settlement_price after settlement must error");
        assert!(err.to_string().contains("requires settlement_price"));
        // With an official settlement_price, post-settlement mark-to-market uses
        // the fixed final mark without invoking model_mark.
        terms.settlement_price = Some(92.0);
        assert_eq!(
            terms
                .npv_from_model_price("TEST", date!(2026 - 07 - 05), || {
                    panic!("model_mark must not run when settlement_price is authoritative")
                })
                .expect("post-settlement fixed final mark"),
            20.0
        );
        // Wire JSON omitting `settlement` must fail deserialization.
        let mut value = serde_json::to_value(&terms).expect("serialize");
        value.as_object_mut().expect("object").remove("settlement");
        assert!(
            serde_json::from_value::<ListedFutureTerms>(value).is_err(),
            "omitted settlement must be rejected on deserialization"
        );
    }
}
