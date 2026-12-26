//! Typed inputs shared by every instrument that one calibration step builds.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::dates::Date;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::market::conventions::CdsValuationConvention;

/// Inputs for deposits, FRAs, rate futures and swaps.
#[derive(Debug, Clone)]
pub(crate) struct RatesBuildCtx {
    /// Valuation date from which spot and tenor pillars are resolved.
    pub(crate) as_of: Date,
    /// Notional of every instrument, in its own currency.
    pub(crate) notional: f64,
    /// Discount curve of every instrument.
    pub(crate) discount_curve_id: CurveId,
    /// Projection curve of every floating rate.
    pub(crate) forward_curve_id: CurveId,
    /// Compounding of overnight swap legs in place of the index convention, for
    /// a step that follows another vendor's rule (Bloomberg SWPM uses
    /// `CompoundedWithRateCutoff { cutoff_days: 1 }` for SOFR).
    pub(crate) ois_compounding_override: Option<FloatingLegCompounding>,
}

impl RatesBuildCtx {
    pub(crate) fn new(
        as_of: Date,
        notional: f64,
        discount_curve_id: impl Into<CurveId>,
        forward_curve_id: impl Into<CurveId>,
    ) -> Self {
        Self {
            as_of,
            notional,
            discount_curve_id: discount_curve_id.into(),
            forward_curve_id: forward_curve_id.into(),
            ois_compounding_override: None,
        }
    }

    pub(crate) fn with_ois_compounding_override(
        mut self,
        compounding: Option<FloatingLegCompounding>,
    ) -> Self {
        self.ois_compounding_override = compounding;
        self
    }
}

/// Inputs for CDS and CDS tranches.
#[derive(Debug, Clone)]
pub(crate) struct CreditBuildCtx {
    /// Trade date of every contract.
    pub(crate) as_of: Date,
    /// CDS notional, or the index pool notional of a tranche.
    pub(crate) notional: f64,
    /// Discount curve of every contract.
    pub(crate) discount_curve_id: CurveId,
    /// Hazard curve of a CDS, or credit index of a tranche.
    pub(crate) credit_curve_id: CurveId,
    /// Valuation convention of the CDS quotes; the instrument default if absent.
    pub(crate) cds_valuation_convention: Option<CdsValuationConvention>,
}

impl CreditBuildCtx {
    pub(crate) fn new(
        as_of: Date,
        notional: f64,
        discount_curve_id: impl Into<CurveId>,
        credit_curve_id: impl Into<CurveId>,
    ) -> Self {
        Self {
            as_of,
            notional,
            discount_curve_id: discount_curve_id.into(),
            credit_curve_id: credit_curve_id.into(),
            cds_valuation_convention: None,
        }
    }

    pub(crate) fn with_cds_valuation_convention(
        mut self,
        convention: Option<CdsValuationConvention>,
    ) -> Self {
        self.cds_valuation_convention = convention;
        self
    }
}

/// Inputs for cross-currency basis swaps. Each leg projects on its own index curve.
#[derive(Debug, Clone)]
pub(crate) struct XccyBuildCtx {
    /// Valuation date from which spot is resolved.
    pub(crate) as_of: Date,
    /// Notional of the quote-currency leg.
    pub(crate) notional: f64,
    /// Discount curve of the quote-currency leg.
    pub(crate) domestic_discount_curve_id: CurveId,
    /// Discount curve of the base-currency leg.
    pub(crate) foreign_discount_curve_id: CurveId,
}

impl XccyBuildCtx {
    pub(crate) fn new(
        as_of: Date,
        notional: f64,
        domestic_discount_curve_id: impl Into<CurveId>,
        foreign_discount_curve_id: impl Into<CurveId>,
    ) -> Self {
        Self {
            as_of,
            notional,
            domestic_discount_curve_id: domestic_discount_curve_id.into(),
            foreign_discount_curve_id: foreign_discount_curve_id.into(),
        }
    }
}
