//! Workout-based LGD model using a collateral-first recovery waterfall.
//!
//! Computes LGD via:
//!
//! ```text
//! gross_recovery  = min(EAD, sum(collateral_i.book_value * (1 - haircut_i)))
//! signed_proceeds = (gross_recovery - costs * EAD) * DF(workout_years)
//! net_recovery    = max(signed_proceeds, 0)
//! LGD             = 1 - net_recovery / EAD
//! ```
//!
//! Both liquidation proceeds and workout costs are realized at the
//! supplied resolution time. Discount the signed net amount once at
//! the caller's annual effective rate.
//!
//! # References
//!
//! - Basel Committee (2005). "Guidance on Paragraph 468 of the Framework
//!   Document" (workout LGD methodology). `docs/REFERENCES.md#basel-ii-2006`
//! - Qi, M. & Yang, X. (2009). "Loss Given Default of High Loan-to-Value
//!   Residential Mortgages." Journal of Banking & Finance. `docs/REFERENCES.md#basel-ii-2006`

use finstack_quant_core::math::elementary::{log, log1p};
use finstack_quant_core::validation::require_finite_input;
use finstack_quant_core::{InputError, Result};

/// Collateral asset class with associated liquidation haircut.
///
/// Haircuts represent the discount from book value realized in a
/// forced-sale / workout scenario. Values are in \[0, 1\] where 0 means
/// full recovery of book value and 1 means total loss.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WorkoutCollateralType {
    /// Cash and cash equivalents. Typical haircut: 0-5%.
    Cash,
    /// Government securities. Typical haircut: 2-10%.
    Securities,
    /// Accounts receivable. Typical haircut: 20-40%.
    Receivables,
    /// Inventory (raw materials, finished goods). Typical haircut: 30-60%.
    Inventory,
    /// Equipment and machinery. Typical haircut: 30-50%.
    Equipment,
    /// Commercial real estate. Typical haircut: 20-40%.
    RealEstate,
    /// Intellectual property (patents, trademarks). Typical haircut: 50-90%.
    IntellectualProperty,
    /// Other / custom collateral.
    Other,
}

/// A single piece of collateral in the recovery waterfall.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "CollateralPieceWire")]
pub struct CollateralPiece {
    /// Caller-assigned unique workout identifier.
    id: u32,
    /// Collateral asset class.
    collateral_type: WorkoutCollateralType,
    /// Book value (pre-haircut) of the collateral.
    book_value: f64,
    /// Liquidation haircut in \[0, 1\]. Applied as: liquidation_value = book_value * (1 - haircut).
    haircut: f64,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct CollateralPieceWire {
    id: u32,
    /// Collateral asset class.
    collateral_type: WorkoutCollateralType,
    /// Book value (pre-haircut) of the collateral.
    book_value: f64,
    /// Liquidation haircut in \[0, 1\]. Applied as: liquidation_value = book_value * (1 - haircut).
    haircut: f64,
}
impl TryFrom<CollateralPieceWire> for CollateralPiece {
    type Error = finstack_quant_core::Error;
    fn try_from(wire: CollateralPieceWire) -> Result<Self> {
        Self::new(wire.id, wire.collateral_type, wire.book_value, wire.haircut)
    }
}

impl CollateralPiece {
    /// Create a new collateral piece.
    ///
    /// # Arguments
    /// * `id` - Unique unsigned identifier of this piece in the workout.
    /// * `collateral_type` - Asset class used to identify this recovery-waterfall entry.
    /// * `book_value` - Finite, non-negative collateral value in the same monetary units as EAD.
    /// * `haircut` - Finite liquidation discount as a decimal fraction in `[0, 1]`.
    ///
    /// # Errors
    ///
    /// Returns an error if inputs are non-finite, `book_value < 0`, or `haircut` is not in \[0, 1\].
    pub fn new(
        id: u32,
        collateral_type: WorkoutCollateralType,
        book_value: f64,
        haircut: f64,
    ) -> Result<Self> {
        require_finite_input(book_value)?;
        require_finite_input(haircut)?;
        if book_value < 0.0 {
            return Err(InputError::NegativeValue.into());
        }
        if !(0.0..=1.0).contains(&haircut) {
            return Err(finstack_quant_core::Error::Validation(
                "collateral haircut must lie in [0, 1]".to_string(),
            ));
        }
        if book_value > 0.0 && haircut < 1.0 && book_value * (1.0 - haircut) == 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "positive collateral proceeds underflow".into(),
            ));
        }
        Ok(Self {
            id,
            collateral_type,
            book_value,
            haircut,
        })
    }

    /// Unique identifier within this workout.
    pub fn id(&self) -> u32 {
        self.id
    }
    /// Caller-selected collateral class.
    pub fn collateral_type(&self) -> WorkoutCollateralType {
        self.collateral_type
    }
    /// Pre-haircut value in EAD monetary units.
    pub fn book_value(&self) -> f64 {
        self.book_value
    }
    /// Decimal liquidation haircut.
    pub fn haircut(&self) -> f64 {
        self.haircut
    }

    /// Net liquidation value after haircut.
    pub fn liquidation_value(&self) -> f64 {
        self.book_value * (1.0 - self.haircut)
    }
}

/// Workout and resolution costs.
///
/// These reduce the net recovery available to creditors.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "WorkoutCostsWire")]
pub struct WorkoutCosts {
    /// Direct costs as fraction of EAD (legal fees, administrative). Typical: 3-8%.
    direct_cost_rate: f64,
    /// Indirect costs as fraction of EAD (opportunity cost, management distraction). Typical: 2-5%.
    indirect_cost_rate: f64,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct WorkoutCostsWire {
    /// Direct costs as fraction of EAD (legal fees, administrative). Typical: 3-8%.
    direct_cost_rate: f64,
    /// Indirect costs as fraction of EAD (opportunity cost, management distraction). Typical: 2-5%.
    indirect_cost_rate: f64,
}
impl TryFrom<WorkoutCostsWire> for WorkoutCosts {
    type Error = finstack_quant_core::Error;
    fn try_from(wire: WorkoutCostsWire) -> Result<Self> {
        Self::new(wire.direct_cost_rate, wire.indirect_cost_rate)
    }
}

impl WorkoutCosts {
    /// Create workout costs specification.
    ///
    /// # Arguments
    /// * `direct_cost_rate` - Finite, non-negative legal and administration costs as a fraction of EAD.
    /// * `indirect_cost_rate` - Finite, non-negative indirect resolution costs as a fraction of EAD.
    ///
    /// # Errors
    ///
    /// Returns an error if either rate is non-finite or negative.
    pub fn new(direct_cost_rate: f64, indirect_cost_rate: f64) -> Result<Self> {
        require_finite_input(direct_cost_rate)?;
        require_finite_input(indirect_cost_rate)?;
        if direct_cost_rate < 0.0 || indirect_cost_rate < 0.0 {
            return Err(InputError::NegativeValue.into());
        }
        Ok(Self {
            direct_cost_rate,
            indirect_cost_rate,
        })
    }

    /// Direct resolution cost as a fraction of EAD.
    pub fn direct_cost_rate(&self) -> f64 {
        self.direct_cost_rate
    }
    /// Indirect resolution cost as a fraction of EAD.
    pub fn indirect_cost_rate(&self) -> f64 {
        self.indirect_cost_rate
    }

    /// Total cost rate (direct + indirect).
    pub fn total_rate(&self) -> Result<f64> {
        let sum = self.direct_cost_rate + self.indirect_cost_rate;
        if !sum.is_finite() {
            return Err(finstack_quant_core::Error::Computation(
                "total workout cost rate overflow".into(),
            ));
        }
        Ok(sum)
    }

    /// Zero costs (for testing or when costs are embedded elsewhere).
    pub fn zero() -> Self {
        Self {
            direct_cost_rate: 0.0,
            indirect_cost_rate: 0.0,
        }
    }
}

/// Workout-based LGD model using a collateral-first recovery waterfall.
///
/// Computes LGD via the formula:
///
/// ```text
/// gross_recovery  = min(EAD, sum(collateral_i.book_value * (1 - haircut_i)))
/// signed_proceeds = (gross_recovery - costs * EAD) * DF(workout_years)
/// net_recovery    = max(signed_proceeds, 0)
/// LGD             = 1 - net_recovery / EAD
/// ```
///
/// where `DF` is the discount factor for the expected time-to-resolution
/// and costs include both direct (legal, administrative) and indirect
/// (opportunity cost) components. Costs are discounted to the default date
/// with the same factor as recoveries.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "WorkoutLgdWire")]
pub struct WorkoutLgd {
    /// Eligible collateral, each piece counted once.
    collateral: Vec<CollateralPiece>,
    /// Nonnegative duration until resolution in years.
    workout_years: f64,
    /// Discount rate for time-value-of-money during workout.
    discount_rate: f64,
    /// Direct and indirect resolution costs.
    costs: WorkoutCosts,
}

/// Outcome of evaluating a [`WorkoutLgd`] model at one exposure at default.
///
/// Receipts and costs settle together. The loss rate complements bounded recovery.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct WorkoutLgdResult {
    /// Signed present value of proceeds less costs, in EAD units.
    pub signed_proceeds: f64,
    /// Net recovery amount in the same monetary units as the EAD, after the
    /// collateral cap, workout costs, and discounting to the default date.
    pub net_recovery: f64,
    /// Loss given default as a decimal fraction of EAD in `[0, 1]`.
    pub lgd: f64,
    /// Recovery rate `1 - lgd` as a decimal fraction in `[0, 1]`.
    pub recovery_rate: f64,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct WorkoutLgdWire {
    /// Eligible collateral, each piece counted once.
    collateral: Vec<CollateralPiece>,
    /// Nonnegative duration until resolution in years.
    workout_years: f64,
    /// Discount rate for time-value-of-money during workout.
    discount_rate: f64,
    /// Direct and indirect resolution costs.
    costs: WorkoutCosts,
}
impl TryFrom<WorkoutLgdWire> for WorkoutLgd {
    type Error = finstack_quant_core::Error;
    fn try_from(wire: WorkoutLgdWire) -> Result<Self> {
        Self::from_parts(
            wire.collateral,
            wire.workout_years,
            wire.discount_rate,
            wire.costs,
        )
    }
}

impl WorkoutLgd {
    fn from_parts(
        collateral: Vec<CollateralPiece>,
        workout_years: f64,
        discount_rate: f64,
        costs: WorkoutCosts,
    ) -> Result<Self> {
        require_finite_input(workout_years)?;
        require_finite_input(discount_rate)?;
        if workout_years < 0.0 || discount_rate < 0.0 {
            return Err(InputError::NegativeValue.into());
        }
        let mut ids = std::collections::BTreeSet::new();
        for piece in &collateral {
            if !ids.insert(piece.id) {
                return Err(finstack_quant_core::Error::Validation(
                    "duplicate collateral id".into(),
                ));
            }
            CollateralPiece::new(
                piece.id,
                piece.collateral_type,
                piece.book_value,
                piece.haircut,
            )?;
        }
        WorkoutCosts::new(costs.direct_cost_rate, costs.indirect_cost_rate)?;
        Ok(Self {
            collateral,
            workout_years,
            discount_rate,
            costs,
        })
    }

    /// Start building a WorkoutLgd.
    #[must_use]
    pub fn builder() -> WorkoutLgdBuilder {
        WorkoutLgdBuilder::default()
    }

    /// Evaluate net recovery, LGD, and recovery rate at one exposure at default.
    ///
    /// # Arguments
    ///
    /// * `ead` - Exposure at default in the same monetary units as the
    ///   collateral book values; must be finite and strictly positive.
    ///
    /// # Errors
    ///
    /// Rejects nonpositive or nonfinite EAD and unrepresentable proceeds.
    pub fn evaluate(&self, ead: f64) -> Result<WorkoutLgdResult> {
        require_finite_input(ead)?;
        if ead <= 0.0 {
            return Err(InputError::NonPositiveValue.into());
        }
        // The cap is part of the payoff. Validate all pieces at construction,
        // then accumulate only the part of each receipt still eligible.
        let mut gross = 0.0;
        let mut correction = 0.0;
        for piece in &self.collateral {
            let receipt = piece.liquidation_value();
            if receipt >= ead - gross {
                gross = ead;
                break;
            }
            let y = receipt - correction;
            let next = gross + y;
            if next >= ead {
                gross = ead;
                break;
            }
            correction = (next - gross) - y;
            gross = next;
        }
        let costs = self.costs.direct_cost_rate + self.costs.indirect_cost_rate;
        let log_df = -self.workout_years * log1p(self.discount_rate);
        let undiscounted = (-costs).mul_add(ead, gross);
        let signed_proceeds = if undiscounted.is_finite() {
            if undiscounted == 0.0 {
                if gross == 0.0 && costs > 0.0 {
                    return Err(finstack_quant_core::Error::Computation(
                        "workout costs underflow".into(),
                    ));
                }
                0.0
            } else {
                finstack_quant_core::math::scale_mul_exp(undiscounted.abs(), log_df)
                    .map_err(|_| {
                        finstack_quant_core::Error::Computation(
                            "discounted workout proceeds underflowed".into(),
                        )
                    })?
                    .copysign(undiscounted)
            }
        } else {
            // A cost larger than the amount range can discount back into range.
            let scale = self
                .costs
                .direct_cost_rate
                .max(self.costs.indirect_cost_rate);
            let relative = self.costs.direct_cost_rate / scale
                + self.costs.indirect_cost_rate / scale
                - (gross / ead) / scale;
            -finstack_quant_core::math::scale_mul_exp(ead, log_df + log(scale) + log(relative))?
        };
        let net_recovery = signed_proceeds.max(0.0);
        let recovery_rate = net_recovery / ead;
        // A represented monetary amount can imply a fraction smaller than
        // half the minimum subnormal. Preserve the amount in that case.
        if !(0.0..=1.0).contains(&recovery_rate) {
            return Err(finstack_quant_core::Error::Computation(
                "workout recovery rate outside representable range".into(),
            ));
        }
        Ok(WorkoutLgdResult {
            signed_proceeds,
            net_recovery,
            lgd: 1.0 - recovery_rate,
            recovery_rate,
        })
    }

    /// Eligible collateral pieces in input order.
    pub fn collateral(&self) -> &[CollateralPiece] {
        &self.collateral
    }

    /// Expected workout duration in years.
    pub fn workout_years(&self) -> f64 {
        self.workout_years
    }

    /// Annual decimal discount rate applied over the workout horizon.
    pub fn discount_rate(&self) -> f64 {
        self.discount_rate
    }

    /// Direct and indirect resolution cost rates.
    pub fn costs(&self) -> &WorkoutCosts {
        &self.costs
    }
}

/// Builder for `WorkoutLgd`.
#[derive(Debug, Clone, Default)]
pub struct WorkoutLgdBuilder {
    collateral: Vec<CollateralPiece>,
    workout_years: Option<f64>,
    discount_rate: Option<f64>,
    costs: Option<WorkoutCosts>,
}

impl WorkoutLgdBuilder {
    /// Add a collateral piece to the waterfall.
    pub fn collateral(mut self, piece: CollateralPiece) -> Self {
        self.collateral.push(piece);
        self
    }

    /// Add multiple collateral pieces.
    pub fn collateral_pieces(mut self, pieces: Vec<CollateralPiece>) -> Self {
        self.collateral.extend(pieces);
        self
    }

    /// Set expected workout duration in years.
    pub fn workout_years(mut self, years: f64) -> Self {
        self.workout_years = Some(years);
        self
    }

    /// Set discount rate for workout period.
    pub fn discount_rate(mut self, rate: f64) -> Self {
        self.discount_rate = Some(rate);
        self
    }

    /// Set workout costs.
    pub fn costs(mut self, costs: WorkoutCosts) -> Self {
        self.costs = Some(costs);
        self
    }

    /// Build the WorkoutLgd model.
    ///
    /// # Errors
    ///
    /// Returns an error if workout duration, discount rate, costs or collateral are non-finite or outside their accepted ranges.
    pub fn build(self) -> Result<WorkoutLgd> {
        let missing =
            |name| finstack_quant_core::Error::Validation(format!("missing workout {name}"));
        WorkoutLgd::from_parts(
            self.collateral,
            self.workout_years.ok_or_else(|| missing("duration"))?,
            self.discount_rate.ok_or_else(|| missing("discount rate"))?,
            self.costs.ok_or_else(|| missing("costs"))?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::wire::serde_parse;

    #[test]
    fn replay_and_builder_reject_invalid_workout_inputs() {
        let model = WorkoutLgd::builder()
            .workout_years(2.0)
            .discount_rate(0.05)
            .costs(WorkoutCosts::new(0.05, 0.03).unwrap())
            .build()
            .expect("valid model");
        let mut wire = serde_json::to_value(&model).expect("serialize");
        for field in ["workout_years", "discount_rate"] {
            let mut invalid = wire.clone();
            invalid[field] = serde_json::json!(-1.0);
            assert!(serde_json::from_value::<WorkoutLgd>(invalid).is_err());
        }
        wire["costs"]["direct_cost_rate"] = serde_json::json!(-1.0);
        assert!(serde_json::from_value::<WorkoutLgd>(wire).is_err());
        assert!(
            serde_json::from_str::<CollateralPiece>(
                r#"{"id":1,"collateral_type":"cash","book_value":100.0,"haircut":1.1}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<WorkoutCosts>(
                r#"{"direct_cost_rate":-1.0,"indirect_cost_rate":0.0}"#
            )
            .is_err()
        );
        let bad_costs = WorkoutCosts {
            direct_cost_rate: -1.0,
            indirect_cost_rate: 0.0,
        };
        assert!(
            WorkoutLgd::builder()
                .workout_years(2.0)
                .discount_rate(0.05)
                .costs(bad_costs)
                .build()
                .is_err()
        );
        let bad_piece = CollateralPiece {
            id: 1,
            collateral_type: WorkoutCollateralType::Cash,
            book_value: -1.0,
            haircut: 0.0,
        };
        assert!(
            WorkoutLgd::builder()
                .workout_years(2.0)
                .discount_rate(0.05)
                .costs(WorkoutCosts::zero())
                .collateral(bad_piece)
                .build()
                .is_err()
        );
        let replay: WorkoutLgd =
            serde_json::from_str(&serde_json::to_string(&model).expect("serialize"))
                .expect("valid replay");
        assert_eq!(
            replay.evaluate(100.0).expect("ead").lgd,
            model.evaluate(100.0).expect("ead").lgd
        );
    }

    #[test]
    fn collateral_piece_liquidation_value() {
        let piece = CollateralPiece::new(1, WorkoutCollateralType::RealEstate, 80.0, 0.30)
            .expect("valid collateral");
        assert!((piece.liquidation_value() - 56.0).abs() < 1e-12);
    }

    #[test]
    fn collateral_type_label_rejects_noncanonical_spellings() {
        assert_eq!(
            serde_parse::<WorkoutCollateralType>("cash").expect("cash"),
            WorkoutCollateralType::Cash
        );

        for rejected in [
            "real estate",
            "realestate",
            "IP",
            "ip",
            "RealEstate",
            "crypto",
        ] {
            let error = serde_parse::<WorkoutCollateralType>(rejected)
                .expect_err("noncanonical collateral type should be rejected");
            assert!(error.to_string().contains("unknown variant"));
        }
    }

    #[test]
    fn collateral_piece_validation() {
        // Negative book value
        assert!(CollateralPiece::new(2, WorkoutCollateralType::Cash, -1.0, 0.0).is_err());
        // Haircut out of range
        assert!(CollateralPiece::new(2, WorkoutCollateralType::Cash, 100.0, -0.1).is_err());
        assert!(CollateralPiece::new(2, WorkoutCollateralType::Cash, 100.0, 1.1).is_err());
        assert!(CollateralPiece::new(2, WorkoutCollateralType::Cash, f64::NAN, 0.0).is_err());
    }

    #[test]
    fn explicit_inputs_and_loss_of_recovery_precision() {
        let cash = CollateralPiece::new(17, WorkoutCollateralType::Cash, 1e-20, 0.0).unwrap();
        let setup = WorkoutLgd::builder().workout_years(0.0).discount_rate(0.0);
        assert!(setup.clone().build().is_err());
        assert!(
            setup
                .clone()
                .costs(WorkoutCosts::zero())
                .collateral(cash)
                .collateral(cash)
                .build()
                .is_err()
        );
        let tiny = setup
            .clone()
            .costs(WorkoutCosts::zero())
            .collateral(cash)
            .build()
            .unwrap()
            .evaluate(100.0)
            .unwrap();
        // CREDIT-06 hand example. Loss rounds to one but the direct rate survives.
        assert_eq!(tiny.lgd, 1.0);
        assert!((tiny.recovery_rate - 1e-22).abs() < 1e-37);
        let loss = setup
            .collateral_pieces(vec![])
            .costs(WorkoutCosts::new(0.05, 0.03).unwrap())
            .build()
            .unwrap()
            .evaluate(100.0)
            .unwrap();
        assert_eq!(loss.signed_proceeds, -8.0);
        assert_eq!(loss.net_recovery, 0.0);
        assert_eq!(loss.recovery_rate, 0.0);
        assert_eq!(loss.lgd, 1.0);
        assert!(
            WorkoutCosts::new(f64::MAX, f64::MAX)
                .unwrap()
                .total_rate()
                .is_err()
        );
    }

    #[test]
    fn explicit_workout_costs() {
        let costs = WorkoutCosts::new(0.05, 0.03).expect("explicit costs");
        assert!((costs.direct_cost_rate - 0.05).abs() < 1e-12);
        assert!((costs.indirect_cost_rate - 0.03).abs() < 1e-12);
        assert!((costs.total_rate().unwrap() - 0.08).abs() < 1e-12);
    }

    #[test]
    fn workout_costs_validation() {
        assert!(WorkoutCosts::new(-0.01, 0.03).is_err());
        assert!(WorkoutCosts::new(0.05, -0.01).is_err());
        assert!(WorkoutCosts::new(f64::NAN, 0.03).is_err());
        assert!(WorkoutCosts::new(0.05, f64::INFINITY).is_err());
        assert!(WorkoutCosts::new(0.05, 0.03).is_ok());
    }

    #[test]
    fn workout_lgd_single_collateral() {
        // Single collateral: RE $80M, 30% haircut, EAD $100M, 2yr workout at 5%, 8% total costs
        let piece = CollateralPiece::new(1, WorkoutCollateralType::RealEstate, 80.0, 0.30)
            .expect("valid collateral");
        let costs = WorkoutCosts::new(0.05, 0.03).expect("valid costs");

        let model = WorkoutLgd::builder()
            .collateral(piece)
            .workout_years(2.0)
            .discount_rate(0.05)
            .costs(costs)
            .build()
            .expect("valid model");

        let ead = 100.0;
        let lgd = model.evaluate(ead).expect("valid ead").lgd;

        // gross_recovery = 80 * 0.70 = 56.0 (capped at 100)
        // df = (1.05)^-2 = 0.907029...
        // Costs are discounted alongside recoveries.
        // net = (56.0 - 8.0) * 0.907029 = 43.5374
        // LGD = 1 - 43.5374 / 100 = 0.564626
        let expected_lgd = 0.564_625_850_340_136;
        assert!(
            (lgd - expected_lgd).abs() < 1e-6,
            "LGD = {}, expected {}",
            lgd,
            expected_lgd
        );
    }

    #[test]
    fn workout_lgd_zero_collateral() {
        let model = WorkoutLgd::builder()
            .workout_years(2.0)
            .discount_rate(0.05)
            .costs(WorkoutCosts::new(0.05, 0.03).unwrap())
            .build()
            .expect("valid model");

        let lgd = model.evaluate(100.0).expect("valid ead").lgd;
        assert!(
            (lgd - 1.0).abs() < 1e-12,
            "LGD with no collateral should be 1.0, got {}",
            lgd
        );
    }

    #[test]
    fn workout_lgd_collateral_exceeds_ead() {
        // Collateral liquidation value > EAD: recovery capped at EAD
        let piece = CollateralPiece::new(2, WorkoutCollateralType::Cash, 200.0, 0.0)
            .expect("valid collateral");

        let model = WorkoutLgd::builder()
            .collateral(piece)
            .workout_years(0.0)
            .discount_rate(0.0)
            .costs(WorkoutCosts::zero())
            .build()
            .expect("valid model");

        let lgd = model.evaluate(100.0).expect("valid ead").lgd;
        assert!(
            (lgd - 0.0).abs() < 1e-12,
            "LGD should be 0 when collateral exceeds EAD, got {}",
            lgd
        );
    }

    /// Costs are a share of the exposure and come off the capped recovery.
    /// Both amounts are discounted at 6% for two and a half years.
    #[test]
    fn recovery_above_the_exposure_is_capped_before_costs_and_discounting() {
        let model = WorkoutLgd::builder()
            .collateral(
                CollateralPiece::new(1, WorkoutCollateralType::Cash, 130.7, 0.0)
                    .expect("valid collateral"),
            )
            .workout_years(2.5)
            .discount_rate(0.06)
            .costs(WorkoutCosts::new(0.05, 0.03).expect("valid costs"))
            .build()
            .expect("valid model");
        for (ead, net_recovery, lgd) in [
            (55.0, 43.740_712_562_546_78, 0.204_714_317_044_603_9),
            (200.0, 99.151_378_081_504_27, 0.504_243_109_592_478_6),
        ] {
            let result = model.evaluate(ead).expect("valid ead");
            let actual = result.net_recovery;
            assert!((actual - net_recovery).abs() < 1e-10, "EAD {ead}: {actual}");
            assert!(
                (result.lgd - lgd).abs() < 1e-14,
                "EAD {ead}: {}",
                result.lgd
            );
        }
    }

    #[test]
    fn workout_lgd_ead_validation() {
        let model = WorkoutLgd::builder()
            .workout_years(2.0)
            .discount_rate(0.05)
            .costs(WorkoutCosts::new(0.05, 0.03).unwrap())
            .build()
            .expect("valid model");
        assert!(model.evaluate(0.0).is_err());
        assert!(model.evaluate(-1.0).is_err());
        assert!(model.evaluate(f64::NAN).is_err());
        assert!(model.evaluate(f64::INFINITY).is_err());
    }

    #[test]
    fn workout_lgd_builder_validation() {
        // Negative workout years
        assert!(WorkoutLgd::builder().workout_years(-1.0).build().is_err());
        // Negative discount rate
        assert!(WorkoutLgd::builder().discount_rate(-0.01).build().is_err());
        assert!(
            WorkoutLgd::builder()
                .workout_years(f64::NAN)
                .build()
                .is_err()
        );
        assert!(
            WorkoutLgd::builder()
                .discount_rate(f64::INFINITY)
                .build()
                .is_err()
        );
    }

    #[test]
    fn workout_lgd_multiple_collateral() {
        let p1 = CollateralPiece::new(2, WorkoutCollateralType::Cash, 20.0, 0.0).expect("valid");
        let p2 =
            CollateralPiece::new(1, WorkoutCollateralType::RealEstate, 60.0, 0.25).expect("valid");

        let model = WorkoutLgd::builder()
            .collateral(p1)
            .collateral(p2)
            .workout_years(1.0)
            .discount_rate(0.05)
            .costs(WorkoutCosts::zero())
            .build()
            .expect("valid model");

        let ead = 100.0;
        let lgd = model.evaluate(ead).expect("valid ead").lgd;

        // gross = 20*1.0 + 60*0.75 = 20 + 45 = 65
        // df = 1.05^-1 = 0.9523809...
        // net = 65 * 0.9523809 = 61.9047...
        // LGD = 1 - 61.9047/100 = 0.380952
        let expected_lgd = 0.380_952_380_952_380_93;
        assert!(
            (lgd - expected_lgd).abs() < 1e-4,
            "LGD = {}, expected {}",
            lgd,
            expected_lgd
        );
    }

    #[test]
    fn workout_lgd_recovery_rate_complement() {
        let piece =
            CollateralPiece::new(6, WorkoutCollateralType::Equipment, 50.0, 0.40).expect("valid");
        let model = WorkoutLgd::builder()
            .collateral(piece)
            .workout_years(2.0)
            .discount_rate(0.05)
            .costs(WorkoutCosts::new(0.05, 0.03).unwrap())
            .build()
            .expect("valid model");

        let eval = model.evaluate(100.0).expect("valid");
        assert!((eval.lgd + eval.recovery_rate - 1.0).abs() < 1e-12);
    }

    #[test]
    fn workout_lgd_serialization_roundtrip() {
        let piece =
            CollateralPiece::new(1, WorkoutCollateralType::RealEstate, 80.0, 0.30).expect("valid");
        let model = WorkoutLgd::builder()
            .collateral(piece)
            .workout_years(2.0)
            .discount_rate(0.05)
            .costs(WorkoutCosts::new(0.05, 0.03).unwrap())
            .build()
            .expect("valid model");

        let json = serde_json::to_string(&model).expect("serialize");
        let model2: WorkoutLgd = serde_json::from_str(&json).expect("deserialize");

        assert!(
            (model.evaluate(100.0).expect("ok").lgd - model2.evaluate(100.0).expect("ok").lgd)
                .abs()
                < 1e-12
        );
    }
}
