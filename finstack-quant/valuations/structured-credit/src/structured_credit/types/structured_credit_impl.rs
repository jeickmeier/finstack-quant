use super::{
    CoverageTestSpec, DealFees, DealType, LossAllocationPolicy, PaymentCalculation, PaymentType,
    Recipient, RecipientType, StructuredCredit, TemplateFees, TrancheSeniority, Waterfall,
};
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use finstack_quant_core::money::Money;

impl StructuredCredit {
    /// Set the payment calendar ID for business day adjustments.
    ///
    /// This is required for accurate schedule generation. Structured credit deals
    /// are calendar-specific (e.g., NY, TARGET2), and using the wrong calendar
    /// shifts payment dates around holidays, breaking WAC/WAL and OC tests.
    ///
    /// # Example
    ///
    /// ```
    /// use finstack_quant_valuations_structured_credit::structured_credit::StructuredCredit;
    ///
    /// let clo = StructuredCredit::example().expect("example").with_calendar_id("nyse");
    /// # let _ = clo;
    /// ```
    #[must_use]
    pub fn with_calendar_id(
        mut self,
        calendar_id: impl Into<finstack_quant_core::types::CalendarId>,
    ) -> Self {
        self.calendar_id = Some(calendar_id.into());
        self
    }

    /// Build the template's fee recipients from the deal's [`DealFees`]:
    /// senior fees (trustee, senior management, servicing) ahead of every
    /// note, the subordinated management fee after the note coupons, and the
    /// incentive fee ahead of the residual.
    ///
    /// Returns empty recipients when no fees are attached (fee tiers skipped).
    /// Basis-point fees use [`PaymentCalculation::PercentageOfCollateral`]
    /// with `annualized: true`. The trustee fee is annual and is divided by
    /// payment periods per year.
    fn template_fees(&self) -> finstack_quant_core::Result<TemplateFees> {
        let ccy = self.pool.get_currency();
        // Reserve replenishment ranks with the junior fees: after every note
        // coupon, ahead of principal. Its target is set per period by the
        // engine from the live pool (`ReserveTarget::resolve`).
        let reserve_replenishment = self
            .waterfall_rules
            .as_ref()
            .and_then(|rules| rules.reserve.as_ref())
            .filter(|spec| spec.replenish)
            .map(|_| {
                Recipient::new(
                    "reserve_replenishment",
                    RecipientType::ReserveAccount("reserve".to_string()),
                    PaymentCalculation::ReserveReplenishment {
                        target_balance: Money::from((0_i64, ccy)),
                    },
                )
            });
        // Net-WAC carryover recipients, one per capped tranche.
        let carryover: Vec<Recipient> = self
            .waterfall_rules
            .as_ref()
            .and_then(|rules| rules.afc.as_ref())
            .filter(|afc| afc.carryover)
            .map(|afc| {
                afc.capped_tranches
                    .iter()
                    .map(|id| {
                        Recipient::new(
                            format!("net_wac_carryover_{id}"),
                            RecipientType::Tranche(id.clone()),
                            PaymentCalculation::NetWacCarryover {
                                tranche_id: id.clone(),
                                amount: Money::from((0_i64, ccy)),
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let Some(fees) = self.fees.as_ref() else {
            return Ok(TemplateFees {
                junior: reserve_replenishment.into_iter().collect(),
                carryover,
                ..TemplateFees::default()
            });
        };
        let mut recipients = Vec::new();

        fn bp_recipient(
            id: &str,
            name: &str,
            bp: f64,
            allow_zero: bool,
        ) -> finstack_quant_core::Result<Option<Recipient>> {
            if !bp.is_finite() || bp < 0.0 || (!allow_zero && bp <= 0.0) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "fee '{id}' basis points must be finite and {} (got {bp})",
                    if allow_zero {
                        "non-negative"
                    } else {
                        "positive"
                    }
                )));
            }
            Ok((bp > 0.0).then(|| {
                Recipient::new(
                    id,
                    RecipientType::ServiceProvider(name.to_string()),
                    PaymentCalculation::PercentageOfCollateral {
                        rate: bp / BASIS_POINTS_PER_UNIT,
                        annualized: true,
                        day_count: None,
                        rounding: None,
                    },
                )
            }))
        }

        // Trustee fee first: a flat administrative charge senior to everything.
        let months_per_period = f64::from(self.frequency.months().unwrap_or(12).max(1));
        let periods_per_year = (12.0 / months_per_period).max(1.0);
        if !fees.trustee_fee.amount().is_finite() || fees.trustee_fee.amount() < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "trustee_fee must be finite and non-negative, got {}",
                fees.trustee_fee.amount()
            )));
        }
        let trustee_period = fees.trustee_fee.amount() / periods_per_year;
        if trustee_period > 0.0 {
            recipients.push(Recipient::new(
                "trustee_fee",
                RecipientType::ServiceProvider("Trustee".to_string()),
                PaymentCalculation::FixedAmount {
                    amount: Money::new(trustee_period, ccy)?,
                    rounding: None,
                },
            ));
        }

        recipients.extend(bp_recipient(
            "senior_mgmt_fee",
            "Manager",
            fees.senior_mgmt_fee_bp,
            true,
        )?);
        recipients.extend(bp_recipient(
            "servicing_fee",
            "Servicer",
            fees.servicing_fee_bp,
            true,
        )?);
        if let Some(bp) = fees.master_servicer_fee_bp {
            recipients.extend(bp_recipient(
                "master_servicer_fee",
                "MasterServicer",
                bp,
                false,
            )?);
        }
        if let Some(bp) = fees.special_servicer_fee_bp {
            if !bp.is_finite() || bp <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "special_servicer_fee_bp must be finite and positive when set, got {bp}"
                )));
            }
            // Special servicing is paid on the specially serviced loans only.
            recipients.push(Recipient::new(
                "special_servicer_fee",
                RecipientType::ServiceProvider("SpecialServicer".to_string()),
                PaymentCalculation::PercentageOfSpecialServiced {
                    rate: bp / BASIS_POINTS_PER_UNIT,
                    annualized: true,
                    day_count: None,
                    rounding: None,
                },
            ));
        }

        // The subordinated management fee ranks after every note coupon.
        if !fees.subordinated_mgmt_fee_bp.is_finite() || fees.subordinated_mgmt_fee_bp < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "subordinated_mgmt_fee_bp must be finite and non-negative, got {}",
                fees.subordinated_mgmt_fee_bp
            )));
        }
        let junior = (fees.subordinated_mgmt_fee_bp > 0.0)
            .then(|| {
                Recipient::new(
                    "subordinated_mgmt_fee",
                    RecipientType::ManagerFee(super::ManagementFeeType::Subordinated),
                    PaymentCalculation::PercentageOfCollateral {
                        rate: fees.subordinated_mgmt_fee_bp / BASIS_POINTS_PER_UNIT,
                        annualized: true,
                        day_count: None,
                        rounding: None,
                    },
                )
            })
            .into_iter()
            .chain(reserve_replenishment)
            .collect();
        if let Some(spec) = fees.incentive_fee
            && (!spec.share.is_finite() || !(0.0..=1.0).contains(&spec.share))
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "fees.incentive_fee.share must be a decimal fraction in [0, 1] \
                     (0.2 = 20%), got {}",
                spec.share
            )));
        }
        let incentive = fees.incentive_fee.map(|spec| {
            Recipient::new(
                "incentive_fee",
                RecipientType::ManagerFee(super::ManagementFeeType::Incentive),
                PaymentCalculation::IncentiveFee {
                    hurdle_irr: spec.hurdle_irr,
                    share: spec.share,
                },
            )
        });

        Ok(TemplateFees {
            senior: recipients,
            junior,
            incentive,
            carryover,
        })
    }

    /// Attach the deal-type standard fee calibration.
    ///
    /// Pulls the embedded-registry [`DealFees`] starter profile for this deal's
    /// type (CLO senior management, ABS servicing, CMBS master/special
    /// servicing, RMBS servicing).
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded assumptions registry fails to load,
    /// fails validation, or rejects the trustee fee in the pool currency.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use finstack_quant_valuations_structured_credit::structured_credit::StructuredCredit;
    /// let deal = StructuredCredit::example().expect("example").with_standard_fees().expect("fees");
    /// assert!(deal.fees.is_some());
    /// ```
    pub fn with_standard_fees(mut self) -> finstack_quant_core::Result<Self> {
        let ccy = self.pool.get_currency();
        self.fees = Some(match self.deal_type {
            DealType::Clo | DealType::Cbo => DealFees::clo_standard(ccy)?,
            DealType::Cmbs => DealFees::cmbs_standard(ccy)?,
            DealType::Rmbs => DealFees::rmbs_standard(ccy)?,
            _ => DealFees::abs_standard(ccy)?,
        });
        Ok(self)
    }

    /// Validate a set of coverage tests against this deal's tranches: known,
    /// non-equity tranche ids (tested and placement), finite positive levels,
    /// unique ids and at most one test per `(tranche, kind)`.
    pub(super) fn validate_coverage_tests<'a>(
        &self,
        tests: impl Iterator<Item = &'a CoverageTestSpec>,
    ) -> finstack_quant_core::Result<()> {
        let invalid = |msg: String| finstack_quant_core::Error::Validation(msg);
        let tranche = |id: &str| self.tranches.tranches.iter().find(|t| t.id.as_str() == id);
        let mut seen_ids: finstack_quant_core::FxHashSet<&str> =
            finstack_quant_core::FxHashSet::default();
        let mut seen_keys: finstack_quant_core::FxHashSet<(&str, super::CoverageTestType)> =
            finstack_quant_core::FxHashSet::default();
        for test in tests {
            if let Some(pct) = test.divert_pct
                && (!pct.is_finite() || pct <= 0.0 || pct > 100.0)
            {
                return Err(invalid(format!(
                    "coverage test '{}' divert_pct ({pct}) must be a percent in (0, 100]",
                    test.id
                )));
            }
            let placement = test.placement_tranche().unwrap_or(test.tranche_id.as_str());
            for id in [test.tranche_id.as_str(), placement] {
                match tranche(id) {
                    None => {
                        return Err(invalid(format!(
                            "coverage test '{}' references tranche '{id}', which is not \
                             part of deal '{}'",
                            test.id,
                            self.id.as_str()
                        )));
                    }
                    Some(t) if t.seniority == TrancheSeniority::Equity => {
                        return Err(invalid(format!(
                            "coverage test '{}' references equity tranche '{id}'; coverage \
                             tests apply to debt classes",
                            test.id
                        )));
                    }
                    Some(_) => {}
                }
            }
            if !test.trigger_level.is_finite() || test.trigger_level <= 0.0 {
                return Err(invalid(format!(
                    "coverage test '{}' level must be finite and positive, got {}",
                    test.id, test.trigger_level
                )));
            }
            if !seen_ids.insert(test.id.as_str()) {
                return Err(invalid(format!("duplicate coverage test id '{}'", test.id)));
            }
            if !seen_keys.insert((test.tranche_id.as_str(), test.kind)) {
                return Err(invalid(format!(
                    "duplicate {} coverage test for tranche '{}'",
                    test.kind.label(),
                    test.tranche_id
                )));
            }
        }
        Ok(())
    }

    /// Explicit loss-allocation policy in force for pricing.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `loss_allocation` is not set (family
    /// defaults were removed per Record 14).
    pub fn effective_loss_allocation(&self) -> finstack_quant_core::Result<LossAllocationPolicy> {
        self.loss_allocation.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "explicit loss_allocation is required (family defaults removed)".into(),
            )
        })
    }

    /// Explicit loss-recognition timing in force for pricing.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `loss_recognition` is not set (family
    /// defaults were removed per Record 14).
    pub fn effective_loss_recognition(
        &self,
    ) -> finstack_quant_core::Result<super::LossRecognition> {
        self.loss_recognition.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "explicit loss_recognition is required (family defaults removed)".into(),
            )
        })
    }

    /// Whether the template waterfall pays senior fees and senior note
    /// interest from principal proceeds when interest proceeds fall short:
    /// the explicit [`Self::principal_covers_senior_interest`] when set, else
    /// `true` for CLO/CBO deals and `false` for every other deal type.
    pub fn effective_principal_covers_senior_interest(&self) -> bool {
        self.principal_covers_senior_interest
            .unwrap_or(matches!(self.deal_type, DealType::Clo | DealType::Cbo))
    }

    /// Create waterfall from instrument configuration.
    ///
    /// Returns the deal's custom [`Self::waterfall`] when one is attached,
    /// otherwise synthesizes the canonical sequential template. In both cases
    /// deal-level [`Self::coverage_triggers`] are placed as coverage-test
    /// tiers after the interest tier of their placement tranche.
    pub fn create_waterfall(&self) -> finstack_quant_core::Result<Waterfall> {
        let mut waterfall = match self.waterfall.as_ref() {
            Some(custom) => custom.clone(),
            None => {
                // Senior transaction fees, paid ahead of every note.
                let mut template = Waterfall::standard_sequential(
                    self.pool.get_currency(),
                    &self.tranches,
                    self.template_fees()?,
                    &[],
                );
                if self.effective_principal_covers_senior_interest() {
                    template.fund_senior_interest_from_principal(&self.tranches);
                }
                template
            }
        };

        for test in &self.coverage_triggers {
            waterfall.insert_coverage_test(test.clone());
        }
        if waterfall.coverage_rules.is_none() {
            waterfall.coverage_rules = self.coverage_rules.clone();
        }
        Ok(waterfall)
    }

    /// Validate an attached custom waterfall against the deal.
    ///
    /// No-op when the deal carries no custom waterfall. Called by
    /// `validate_invariants` and again by the simulation engine, so every
    /// construction path (Rust, JSON, bindings) gets identical errors instead
    /// of silently mispricing.
    pub(crate) fn validate_custom_waterfall(&self) -> finstack_quant_core::Result<()> {
        let Some(waterfall) = self.waterfall.as_ref() else {
            return Ok(());
        };
        let invalid = |msg: String| finstack_quant_core::Error::Validation(msg);

        // Structural tier validation (duplicate ids, empty tiers, weights,
        // non-finite payment parameters) — shared with the executor.
        let tier_errors = crate::structured_credit::utils::validate_tiers(&waterfall.tiers);
        if let Some(first) = tier_errors.first() {
            return Err(invalid(format!(
                "custom waterfall is structurally invalid ({} error(s); first: {first})",
                tier_errors.len(),
            )));
        }
        if waterfall.tiers.is_empty() {
            return Err(invalid(
                "custom waterfall must define at least one tier".to_string(),
            ));
        }

        let pool_currency = self.pool.get_currency();
        if waterfall.currency != pool_currency {
            return Err(invalid(format!(
                "custom waterfall currency {} does not match pool currency {}",
                waterfall.currency, pool_currency
            )));
        }

        if self.fees.is_some() {
            return Err(invalid(
                "deal-level `fees` conflict with a custom waterfall; encode senior fees as \
                 leading Fee tiers of the waterfall instead (leading fee tiers feed the IC \
                 numerator and excess-spread sizing exactly like template fees)"
                    .to_string(),
            ));
        }

        let tranche = |id: &str| self.tranches.tranches.iter().find(|t| t.id.as_str() == id);

        // Every tranche-keyed recipient must resolve to a real, non-equity
        // tranche. The engine records equity flows under RecipientType::Equity
        // (see `tranche_recipient_keys` in the simulation engine), so paying an
        // equity tranche by id would distribute cash that is never recorded.
        //
        // The waterfall also DEFINES each tranche's interest claim (F3): at
        // most one interest-type recipient may name a tranche, otherwise the
        // claim is ambiguous (split-coupon tiers are not supported).
        let mut interest_claim_owner: finstack_quant_core::FxHashMap<&str, &str> =
            finstack_quant_core::FxHashMap::default();
        for tier in &waterfall.tiers {
            for recipient in &tier.recipients {
                let mut referenced: Vec<&str> = Vec::new();
                if let RecipientType::Tranche(id) = &recipient.recipient_type {
                    referenced.push(id.as_str());
                }
                match &recipient.calculation {
                    PaymentCalculation::TrancheInterest { tranche_id, .. }
                    | PaymentCalculation::CappedTrancheInterest { tranche_id, .. } => {
                        referenced.push(tranche_id.as_str());
                        if let Some(prev_tier) =
                            interest_claim_owner.insert(tranche_id.as_str(), tier.id.as_str())
                        {
                            return Err(invalid(format!(
                                "custom waterfall defines tranche '{tranche_id}'s interest \
                                 claim in both tier '{prev_tier}' and tier '{}'; a tranche's \
                                 interest claim must come from exactly one recipient",
                                tier.id
                            )));
                        }
                    }
                    PaymentCalculation::TranchePrincipal { tranche_id, .. } => {
                        referenced.push(tranche_id.as_str());
                    }
                    // The engine sets the amount from the balance the cap built
                    // and settles the payment against that balance by this id,
                    // so anything else pays interest no claim stands behind.
                    PaymentCalculation::NetWacCarryover { tranche_id, .. } => {
                        referenced.push(tranche_id.as_str());
                        let accrues = self
                            .waterfall_rules
                            .as_ref()
                            .and_then(|rules| rules.afc.as_ref())
                            .is_some_and(|afc| {
                                afc.carryover && afc.capped_tranches.contains(tranche_id)
                            });
                        if !accrues || recipient.id != format!("net_wac_carryover_{tranche_id}") {
                            return Err(invalid(format!(
                                "custom waterfall tier '{}' recipient '{}' repays net-WAC \
                                 carryover for tranche '{tranche_id}'; the recipient must be \
                                 named 'net_wac_carryover_{tranche_id}' and the tranche must \
                                 accrue carryover under waterfall_rules.afc",
                                tier.id, recipient.id
                            )));
                        }
                    }
                    _ => {}
                }
                for id in referenced {
                    let Some(t) = tranche(id) else {
                        return Err(invalid(format!(
                            "custom waterfall tier '{}' recipient '{}' references unknown \
                             tranche '{id}'",
                            tier.id, recipient.id
                        )));
                    };
                    if t.seniority == TrancheSeniority::Equity {
                        return Err(invalid(format!(
                            "custom waterfall tier '{}' recipient '{}' pays equity tranche \
                             '{id}' by id; equity distributions must use RecipientType::Equity \
                             with ResidualCash (the engine records equity flows under that key)",
                            tier.id, recipient.id
                        )));
                    }
                }
            }
        }

        // Coverage tests carried by the waterfall's test tiers plus the
        // deal-level tests (placed by `create_waterfall`) must resolve, carry
        // sane levels, and not double-test one (tranche, kind) — a duplicated
        // test would evaluate and cure the same ratio twice per period.
        self.validate_coverage_tests(
            waterfall
                .coverage_tests()
                .chain(self.coverage_triggers.iter()),
        )?;

        // A test tier pays nobody and must sit after the tier that pays its
        // tested tranche's interest: a test evaluated ahead of that coupon
        // would divert the coupon it is meant to protect. Every test in one
        // tier shares an action and a divert_pct, since the tier diverts once.
        let mut ordered: Vec<&super::WaterfallTier> = waterfall.tiers.iter().collect();
        ordered.sort_by_key(|tier| tier.priority);
        for (position, tier) in ordered.iter().enumerate() {
            let is_test_tier = tier.payment_type == PaymentType::CoverageTest;
            if is_test_tier && !tier.recipients.is_empty() {
                return Err(invalid(format!(
                    "coverage-test tier '{}' must not carry recipients",
                    tier.id
                )));
            }
            if !is_test_tier && !tier.tests.is_empty() {
                return Err(invalid(format!(
                    "tier '{}' carries coverage tests but is not a coverage-test tier",
                    tier.id
                )));
            }
            if is_test_tier && tier.tests.is_empty() {
                return Err(invalid(format!(
                    "coverage-test tier '{}' must carry at least one test",
                    tier.id
                )));
            }
            if is_test_tier
                && tier
                    .tests
                    .iter()
                    .any(|test| test.action != tier.tests[0].action)
            {
                return Err(invalid(format!(
                    "coverage-test tier '{}' mixes actions; every test in one tier must \
                     share an action",
                    tier.id
                )));
            }
            if is_test_tier
                && tier
                    .tests
                    .iter()
                    .any(|test| test.divert_pct != tier.tests[0].divert_pct)
            {
                return Err(invalid(format!(
                    "coverage-test tier '{}' mixes divert_pct caps; the tier diverts once, \
                     so every test in one tier must share a divert_pct (put differently \
                     capped tests in separate tiers)",
                    tier.id
                )));
            }
            for test in &tier.tests {
                let interest_position = ordered
                    .iter()
                    .position(|t| t.interest_tranche_ids().any(|id| id == test.tranche_id));
                if let Some(interest_position) = interest_position
                    && interest_position > position
                {
                    return Err(invalid(format!(
                        "coverage test '{}' sits before the tier that pays tranche '{}' \
                             interest; place it after that tier",
                        test.id, test.tranche_id
                    )));
                }
            }
        }

        Ok(())
    }
}

impl core::fmt::Debug for StructuredCredit {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("StructuredCredit")
            .field("id", &self.id)
            .field("deal_type", &self.deal_type)
            .field("closing_date", &self.closing_date)
            .field("first_payment_date", &self.first_payment_date)
            .field("maturity", &self.maturity)
            .field("frequency", &self.frequency)
            .field("discount_curve_id", &self.discount_curve_id)
            .finish()
    }
}

impl core::fmt::Display for StructuredCredit {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let pool_balance = self
            .pool
            .total_balance()
            .unwrap_or(Money::from((0_i64, self.pool.get_currency())));
        let tranche_count = self.tranches.tranches.len();

        write!(
            f,
            "{} {:?} | AssetPool: {} {} | {} tranches | {} -> {}",
            self.id.as_str(),
            self.deal_type,
            pool_balance.amount(),
            pool_balance.currency(),
            tranche_count,
            self.closing_date,
            self.maturity,
        )
    }
}
