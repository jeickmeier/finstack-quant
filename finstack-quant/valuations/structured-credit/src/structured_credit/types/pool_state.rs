//! Public structured-credit deal, pool, tranche, and waterfall types.
//!
use super::cmbs::{BalloonSpec, PrepaymentPenalty};
use super::npl::LiquidationSpec;
use super::pool::{AssetPool, PoolAsset};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::math::units::BASIS_POINTS_PER_UNIT;
use std::sync::Arc;

/// Structure of Arrays (SoA) layout for pool assets to improve cache locality
/// and enable vectorization during pricing.
#[derive(Debug, Clone)]
pub(crate) struct PoolState {
    /// Asset identifiers
    pub(crate) ids: Arc<Vec<String>>,
    /// Current outstanding balances
    pub(crate) balances: Vec<f64>,
    /// Interest rates (decimal)
    pub(crate) rates: Vec<f64>,
    /// Spread over index (basis points)
    pub(crate) spread_bp: Vec<Option<f64>>,
    /// Maturity dates
    pub(crate) maturities: Vec<Date>,
    /// Day count conventions
    pub(crate) day_counts: Arc<Vec<DayCount>>,
    /// Default status
    pub(crate) defaulted: Vec<bool>,
    /// SMM overrides
    pub(crate) smm_overrides: Arc<Vec<Option<f64>>>,
    /// MDR overrides
    pub(crate) mdr_overrides: Arc<Vec<Option<f64>>>,
    /// Explicit per-asset recovery fractions.
    pub(crate) recovery_rates: Arc<Vec<Option<f64>>>,
    /// Integer indices for curve lookups (optimization)
    pub(crate) curve_indices: Vec<Option<usize>>,
    /// Unique curve identifiers (referenced by curve_indices)
    pub(crate) unique_curves: Arc<Vec<String>>,
    /// Whether each asset amortizes through level payments (mortgages, auto, etc.)
    pub(crate) is_amortizing: Arc<Vec<bool>>,
    /// Frozen contractual level payment per amortizing asset.
    ///
    /// `None` until the first period the asset is amortized; then populated
    /// with the level payment computed from the balance and remaining term at
    /// that point, and reused for every subsequent period. A level-pay loan's
    /// scheduled payment is fixed at origination — prepayments shorten the
    /// loan, they do NOT reduce the scheduled payment. Recomputing it each
    /// period off the (shrinking) remaining balance understates scheduled
    /// principal after every prepayment.
    pub(crate) level_payments: Vec<Option<f64>>,
    /// Acquisition date per asset (the anchor for non-performing-loan
    /// timelines); `None` means the deal closing date.
    pub(crate) acquisition_dates: Arc<Vec<Option<Date>>>,
    /// Seasoning anchor per asset (origination, else acquisition): the base
    /// for seasoning-dependent curves and the amortization schedule; `None`
    /// means the deal closing date.
    pub(crate) origination_dates: Arc<Vec<Option<Date>>>,
    /// Amortization schedule length in months from origination per asset.
    pub(crate) amortization_term_months: Arc<Vec<Option<u32>>>,
    /// Interest-only months from origination per asset.
    pub(crate) io_months: Vec<Option<u32>>,
    /// Minimum all-in coupon per asset (a floor on the resolved floating
    /// rate); `None` for every asset except reinvestment purchases with a
    /// `all_in_floor_bp` (held here as an annual decimal).
    pub(crate) rate_floors: Vec<Option<f64>>,
    /// Floor on the floating index per asset (annual decimal), applied
    /// before the spread; `None` for unfloored or fixed-rate rows.
    pub(crate) index_floors: Vec<Option<f64>>,
    /// Business-day fixing lag per asset; `None` on fixed-rate rows.
    pub(crate) reset_lags: Vec<Option<i32>>,
    /// Delinquent balance per bucket for each asset (empty until a
    /// delinquency model sizes it); the asset's `balances` entry includes
    /// these amounts.
    pub(crate) delinquent: Vec<Vec<f64>>,
    /// Balloon terms per asset, taken when the extension happens.
    pub(crate) balloon: Vec<Option<BalloonSpec>>,
    /// Prepayment penalty per asset.
    pub(crate) prepayment_penalty: Vec<Option<PrepaymentPenalty>>,
    /// Appraisal reduction per asset as a decimal fraction (0 when not
    /// specially serviced).
    pub(crate) appraisal_reduction: Vec<f64>,
    /// Whether the asset is in special servicing: flagged at closing by its
    /// `special_servicing` spec, or from the period it defaults or takes a
    /// balloon loss.
    pub(crate) special_serviced: Vec<bool>,
    /// Interest the asset's delinquent balances have missed and still owe.
    pub(crate) arrears_interest: Vec<f64>,
    /// Scheduled principal the asset's delinquent balances have missed and
    /// still owe.
    pub(crate) arrears_principal: Vec<f64>,
    /// Servicer advances outstanding on the asset (a share of its arrears).
    pub(crate) advances: Vec<f64>,
    /// Pending NPL resolution per asset, taken when the loan resolves.
    pub(crate) liquidation: Vec<Option<LiquidationSpec>>,
}

impl PoolState {
    /// Append one asset row (a reinvestment purchase made during the
    /// simulation), registering its index curve when it is new.
    ///
    /// # Arguments
    ///
    /// * `asset` - Purchased asset; its balance, coupon, spread, index,
    ///   maturity, day count and amortization type seed the new row.
    /// * `rate_floor` - Minimum all-in annual coupon (decimal) applied when
    ///   the row's floating rate is resolved, if any.
    pub(crate) fn push_asset(&mut self, asset: &PoolAsset, rate_floor: Option<f64>) {
        Arc::make_mut(&mut self.ids).push(asset.id.to_string());
        self.balances.push(asset.balance.amount());
        self.rates.push(asset.rate);
        self.spread_bp.push(asset.spread_bp);
        self.maturities.push(asset.maturity);
        Arc::make_mut(&mut self.day_counts).push(asset.day_count);
        self.defaulted.push(asset.defaulted);
        Arc::make_mut(&mut self.smm_overrides).push(asset.smm_override);
        Arc::make_mut(&mut self.mdr_overrides).push(asset.mdr_override);
        Arc::make_mut(&mut self.recovery_rates).push(asset.recovery_rate);
        self.level_payments
            .push(asset.contractual_payment.map(|m| m.amount()));
        Arc::make_mut(&mut self.acquisition_dates).push(asset.acquisition_date);
        Arc::make_mut(&mut self.origination_dates).push(asset.seasoning_anchor());
        Arc::make_mut(&mut self.amortization_term_months).push(asset.amortization_term_months);
        self.io_months.push(asset.io_months);
        Arc::make_mut(&mut self.is_amortizing).push(asset.asset_type.is_amortizing());
        self.delinquent.push(Vec::new());
        self.balloon.push(asset.balloon);
        self.prepayment_penalty
            .push(asset.prepayment_penalty.clone());
        self.appraisal_reduction.push(
            asset
                .special_servicing
                .map_or(0.0, |spec| spec.appraisal_reduction_pct / 100.0),
        );
        self.special_serviced
            .push(asset.special_servicing.is_some());
        self.arrears_interest.push(0.0);
        self.arrears_principal.push(0.0);
        self.advances.push(0.0);
        self.liquidation.push(asset.liquidation);
        self.rate_floors.push(rate_floor);
        self.index_floors
            .push(asset.index_floor_bp.map(|bp| bp / BASIS_POINTS_PER_UNIT));
        self.reset_lags.push(asset.reset_lag_days);
        let curve_index = asset.forward_curve_id.as_ref().map(|id| {
            self.unique_curves
                .iter()
                .position(|curve| curve == id)
                .unwrap_or_else(|| {
                    let curves = Arc::make_mut(&mut self.unique_curves);
                    curves.push(id.clone());
                    curves.len() - 1
                })
        });
        self.curve_indices.push(curve_index);
    }

    /// Create a new PoolState from a AssetPool (AoS to SoA conversion).
    pub(crate) fn from_pool(pool: &AssetPool) -> Self {
        let n = pool.assets.len();
        let mut ids = Vec::with_capacity(n);
        let mut balances = Vec::with_capacity(n);
        let mut rates = Vec::with_capacity(n);
        let mut spread_bp = Vec::with_capacity(n);
        let mut index_ids = Vec::with_capacity(n);
        let mut maturities = Vec::with_capacity(n);
        let mut day_counts: Vec<DayCount> = Vec::with_capacity(n);
        let mut defaulted = Vec::with_capacity(n);
        let mut smm_overrides = Vec::with_capacity(n);
        let mut mdr_overrides = Vec::with_capacity(n);
        let mut recovery_rates = Vec::with_capacity(n);
        let mut level_payments = Vec::with_capacity(n);
        let mut acquisition_dates = Vec::with_capacity(n);
        let mut origination_dates = Vec::with_capacity(n);
        let mut amortization_term_months = Vec::with_capacity(n);
        let mut io_months = Vec::with_capacity(n);

        let mut is_amortizing = Vec::with_capacity(n);
        let mut delinquent = Vec::with_capacity(n);
        let mut balloon = Vec::with_capacity(n);
        let mut prepayment_penalty = Vec::with_capacity(n);
        let mut appraisal_reduction = Vec::with_capacity(n);
        let mut liquidation = Vec::with_capacity(n);

        for asset in &pool.assets {
            ids.push(asset.id.to_string());
            balances.push(if asset.defaulted {
                0.0
            } else {
                asset.balance.amount()
            });
            rates.push(asset.rate);
            spread_bp.push(asset.spread_bp);
            index_ids.push(asset.forward_curve_id.clone());
            maturities.push(asset.maturity);
            day_counts.push(asset.day_count);
            defaulted.push(asset.defaulted);
            smm_overrides.push(asset.smm_override);
            mdr_overrides.push(asset.mdr_override);
            recovery_rates.push(asset.recovery_rate);
            level_payments.push(asset.contractual_payment.map(|m| m.amount()));
            acquisition_dates.push(asset.acquisition_date);
            origination_dates.push(asset.seasoning_anchor());
            amortization_term_months.push(asset.amortization_term_months);
            io_months.push(asset.io_months);
            is_amortizing.push(asset.asset_type.is_amortizing());
            delinquent.push(
                asset
                    .delinquency_buckets
                    .as_ref()
                    .map(|buckets| buckets.iter().map(|m| m.amount()).collect())
                    .unwrap_or_default(),
            );
            balloon.push(asset.balloon);
            prepayment_penalty.push(asset.prepayment_penalty.clone());
            appraisal_reduction.push(
                asset
                    .special_servicing
                    .map_or(0.0, |spec| spec.appraisal_reduction_pct / 100.0),
            );
            liquidation.push(asset.liquidation);
        }

        let mut unique_curves = Vec::new();
        let mut curve_map = finstack_quant_core::FxHashMap::default();
        let mut curve_indices = Vec::with_capacity(n);

        for id_opt in &index_ids {
            if let Some(id) = id_opt {
                if !curve_map.contains_key(id) {
                    curve_map.insert(id.clone(), unique_curves.len());
                    unique_curves.push(id.clone());
                }
                curve_indices.push(Some(curve_map[id]));
            } else {
                curve_indices.push(None);
            }
        }

        Self {
            ids: Arc::new(ids),
            balances,
            rates,
            spread_bp,
            maturities,
            day_counts: Arc::new(day_counts),
            defaulted,
            smm_overrides: Arc::new(smm_overrides),
            mdr_overrides: Arc::new(mdr_overrides),
            recovery_rates: Arc::new(recovery_rates),
            curve_indices,
            unique_curves: Arc::new(unique_curves),
            is_amortizing: Arc::new(is_amortizing),
            level_payments,
            acquisition_dates: Arc::new(acquisition_dates),
            origination_dates: Arc::new(origination_dates),
            amortization_term_months: Arc::new(amortization_term_months),
            io_months,
            rate_floors: vec![None; n],
            index_floors: pool
                .assets
                .iter()
                .map(|asset| asset.index_floor_bp.map(|bp| bp / BASIS_POINTS_PER_UNIT))
                .collect(),
            reset_lags: pool
                .assets
                .iter()
                .map(|asset| asset.reset_lag_days)
                .collect(),
            delinquent,
            balloon,
            prepayment_penalty,
            appraisal_reduction,
            special_serviced: pool
                .assets
                .iter()
                .map(|asset| asset.special_servicing.is_some())
                .collect(),
            arrears_interest: pool
                .assets
                .iter()
                .map(|asset| asset.arrears_interest.map_or(0.0, |m| m.amount()))
                .collect(),
            arrears_principal: pool
                .assets
                .iter()
                .map(|asset| asset.arrears_principal.map_or(0.0, |m| m.amount()))
                .collect(),
            advances: pool
                .assets
                .iter()
                .map(|asset| asset.advances.map_or(0.0, |m| m.amount()))
                .collect(),
            liquidation,
        }
    }

    /// Get the number of assets in the pool.
    pub(crate) fn len(&self) -> usize {
        self.balances.len()
    }
}
