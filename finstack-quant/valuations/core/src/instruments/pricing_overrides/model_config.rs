//! Model selection, tree/lattice settings, and Monte Carlo controls.

use super::check_finite_fields;
use finstack_quant_core::dates::Date;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::credit::pool::PoolGranularity;
use finstack_quant_models::trees::tree_framework::CallRate;

/// Short-rate lattice used by the rates-only bond tree.
///
/// Selected explicitly by `instrument_pricing_overrides.model_config.tree_model`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ShortRateTreeModel {
    /// Hull-White one-factor (normal short rate) with `(κ, σ)` from
    /// `model_config.hw1f_mean_reversion` / `model_config.hw1f_sigma` or the
    /// pre-fitted market parameter block.
    HullWhite,
    /// Black-Derman-Toy (lognormal short rate) with volatility
    /// `model_config.bdt_sigma`.
    BlackDermanToy,
    /// Black-Karasinski (mean-reverting lognormal short rate) with `(κ, σ)`
    /// from `model_config.bk_mean_reversion` / `model_config.bk_sigma`.
    BlackKarasinski,
}

/// Binomial lattice construction for American and Bermudan equity options.
///
/// Selected by `instrument_pricing_overrides.model_config.lattice_method` when
/// pricing under [`ModelKey::Tree`](crate::pricer::ModelKey::Tree).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LatticeMethod {
    /// Leisen–Reimer binomial lattice (Peizer–Pratt inversion on odd step
    /// counts and exact binomial inversion on even step counts).
    LeisenReimer,
    /// Cox–Ross–Rubinstein symmetric log-step binomial lattice.
    Crr,
}

/// Policy for evaluating volatility surfaces outside their calibrated grid.
///
/// Market-standard production systems typically make this choice explicit because
/// extrapolation can materially affect PV and greeks.
///
/// # Market Standards
///
/// - **Error**: Conservative approach for production systems; forces explicit handling.
/// - **Clamp**: Simple flat extrapolation; common for quick prototyping.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum VolSurfaceExtrapolation {
    /// Fail fast if `(expiry, strike)` is out of bounds.
    #[default]
    Error,
    /// Flat extrapolation to the nearest edge (clamp to grid).
    Clamp,
}

/// Wire path of the OAS quote-compounding field, quoted in errors.
const OAS_QUOTE_COMPOUNDING_PATH: &str =
    "instrument_pricing_overrides.model_config.oas_quote_compounding";

/// Wire path of the loan call-rate rule, quoted in errors.
const CALL_RATE_PATH: &str = "instrument_pricing_overrides.model_config.call_rate";

/// Actual/365 year of the call-rate clock, which does not follow the discount
/// curve's day count.
const CALL_CLOCK_DAYS: f64 = 365.0;
/// Days before maturity at which refinancing ahead of maturity starts.
const MATURITY_WINDOW_DAYS: i64 = 730;

/// How often borrowers call a term loan, as a yearly rate that depends on the
/// loan's value and its time to maturity.
///
/// The borrower does not call at a fixed cutoff. With `x` the loan's value if
/// held less its call price, in points per 100 of outstanding principal, and
/// `tau` the years to maturity, loans are called at a yearly rate that
///
/// - equals `base_rate` at the call price;
/// - halves for every `discount_halving_points * tau` points of discount, so a
///   distressed loan is rarely repaid at par;
/// - gains `(x / premium_scale_points)^2` above the call price, so a loan worth
///   well above it is almost certain to be refinanced;
/// - rises inside the last two years, so that `maturity_refinanced_share` of the
///   loans at the call price are refinanced between two years and one year
///   before maturity, on top of `base_rate`.
///
/// The four inputs describe the market rather than one borrower, so the same
/// set serves premium, par and distressed loans. All four are required and none
/// has a default. The lender receives the contractual call price. Yearly rates
/// run on actual days over 365. Where calls are allowed only on coupon dates,
/// each date covers the time up to the next one.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct CallRateModel {
    /// Share of loans called in a year when the loan is worth its call price,
    /// as a decimal in `[0, 1)`: `0.22` means 22% a year. Raise it when
    /// acquisition and refinancing activity is high.
    pub base_rate: f64,
    /// Premium over the call price, in points per 100 of outstanding principal,
    /// that adds a continuously compounded call rate of 100% a year. Twice the
    /// premium adds four times the rate. Must be positive; smaller values move
    /// the rule towards an optimal call.
    pub premium_scale_points: f64,
    /// Discount to the call price that halves the call rate, in points per 100
    /// of outstanding principal **for each year to maturity**. Must be positive.
    pub discount_halving_points: f64,
    /// Share of loans worth their call price that are refinanced between two
    /// years and one year before maturity, beyond `base_rate`, as a decimal in
    /// `[0, 1)`. The same yearly rate continues to maturity.
    pub maturity_refinanced_share: f64,
}

impl CallRateModel {
    /// Check that the shares lie in `[0, 1)` and the point scales are positive.
    ///
    /// # Errors
    ///
    /// Returns a validation error naming the first input out of range.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        for (name, value, valid, range) in [
            (
                "base_rate",
                self.base_rate,
                (0.0..1.0).contains(&self.base_rate),
                "in [0, 1)",
            ),
            (
                "premium_scale_points",
                self.premium_scale_points,
                self.premium_scale_points.is_finite() && self.premium_scale_points > 0.0,
                "positive and finite",
            ),
            (
                "discount_halving_points",
                self.discount_halving_points,
                self.discount_halving_points.is_finite() && self.discount_halving_points > 0.0,
                "positive and finite",
            ),
            (
                "maturity_refinanced_share",
                self.maturity_refinanced_share,
                (0.0..1.0).contains(&self.maturity_refinanced_share),
                "in [0, 1)",
            ),
        ] {
            if !valid {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "{CALL_RATE_PATH}.{name} must be {range}, got {value}"
                )));
            }
        }
        Ok(())
    }

    /// The call rate applied by one exercise decision.
    ///
    /// # Arguments
    ///
    /// * `start` - Date of the decision, before `maturity`.
    /// * `end` - Date up to which this decision covers the call right: the next
    ///   decision date, or maturity for the last one. Not before `start`.
    /// * `maturity` - Legal maturity of the loan, which sets the discount fade
    ///   and the two-year refinancing window.
    /// * `outstanding` - Positive principal outstanding at `start`, in currency
    ///   units. Converts points per 100 into claim value units.
    #[must_use]
    pub fn over_interval(
        &self,
        start: Date,
        end: Date,
        maturity: Date,
        outstanding: f64,
    ) -> CallRate {
        let covered = (end - start).whole_days();
        let days_left = (maturity - start).whole_days();
        let before_window = (days_left - MATURITY_WINDOW_DAYS).clamp(0, covered);
        let window_share = if covered > 0 {
            (covered - before_window) as f64 / covered as f64
        } else {
            0.0
        };
        let point = outstanding / 100.0;
        CallRate {
            base: -(-self.base_rate).ln_1p()
                - (-self.maturity_refinanced_share).ln_1p() * window_share,
            premium_scale: self.premium_scale_points * point,
            discount_halving: self.discount_halving_points * point * days_left as f64
                / CALL_CLOCK_DAYS,
            exposure: covered as f64 / CALL_CLOCK_DAYS,
        }
    }
}

/// Model selection and tree pricing parameters.
#[derive(
    Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(default, deny_unknown_fields)]
pub struct ModelConfig {
    /// Required absolute premium and relative time-value tolerances on the rough Heston Fourier route.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rough_heston_fourier:
        Option<finstack_quant_models::volatility::rough_heston::RoughHestonControls>,
    /// Volatility surface extrapolation policy when `implied_volatility` is not set.
    pub vol_surface_extrapolation: VolSurfaceExtrapolation,
    /// Short-rate lattice for the rates-only bond tree (`hull_white`,
    /// `black_derman_toy` or `black_karasinski`). Required explicitly for the
    /// rates-only bond tree.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree_model: Option<ShortRateTreeModel>,
    /// Binomial lattice construction for American and Bermudan equity options
    /// (`leisen_reimer` or `crr`). Defaults to `leisen_reimer` when omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lattice_method: Option<LatticeMethod>,
    /// Tree step count; dated equity, commodity and convertible lattices treat this as the minimum target for exact event alignment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree_steps: Option<usize>,
    /// Explicit positive count `m` of equal subdivisions per civil day for dated
    /// rates-credit lattices (`N = d * m`, ACT/365F horizon `d / 365`).
    ///
    /// When set, every calendar date `k` days from model origin lands on exact
    /// node `k * m` without minimum-step rounding. Must be at least 1 when
    /// supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub substeps_per_day: Option<usize>,
    /// Maximum node evaluations per dated equity, commodity or convertible tree. The owner default is 10,000,000.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree_node_budget: Option<usize>,
    /// Exercise friction cost for issuer/borrower calls, expressed as **cents per 100 of par**.
    ///
    /// This models the real-world costs of refinancing / reissue (fees, OID, documentation),
    /// by requiring the issuer/borrower to see sufficient economic benefit before exercising.
    ///
    /// ## Convention
    /// - `0.0` (or `None`) means frictionless optimal exercise (pure model)
    /// - `50.0` means **$0.50 per $100** of outstanding principal (0.50 points)
    /// - `200.0` means **$2.00 per $100** of outstanding principal (2.00 points)
    ///
    /// The friction affects the **exercise decision threshold**, but redemption still occurs
    /// at the contractual call price.
    ///
    /// On a term loan this selects the price-friction call rule. Set
    /// [`Self::call_rate`] instead to select the call-rate rule; setting both is
    /// an error.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_friction_cents: Option<f64>,
    /// Call-rate rule for borrower calls on a term loan priced on a tree.
    ///
    /// Selects how the borrower uses the loan's call schedule:
    /// - unset, with `call_friction_cents` unset or zero: an optimal call as soon
    ///   as the loan is worth more than its call price;
    /// - `call_friction_cents` set: a call once the loan is worth that much more
    ///   than its call price;
    /// - `call_rate` set: a yearly call rate that moves smoothly with the loan's
    ///   value, so price has no jump at a cutoff.
    ///
    /// It has no effect on a loan without a call schedule. Bonds reject it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_rate: Option<CallRateModel>,
    /// Hull-White 1F short-rate absolute volatility override (σ), in annual decimal units.
    ///
    /// This is the **short-rate** σ used directly in the HW1F stochastic differential
    /// equation `dr = [θ(t) − κr] dt + σ dW`. It is **not** an option implied
    /// volatility (Black/Normal) and must not be confused with `implied_volatility`.
    ///
    /// Typical values: 0.005–0.015 (50–150 bp/year annualised short-rate vol).
    /// A value of 0.20 (a typical lognormal swaption vol) would be approximately
    /// 13–40× too large and would produce a wildly mis-priced HW tree.
    ///
    /// Supply this override with [`Self::hw1f_mean_reversion`]. Pricing
    /// requires a complete finite pair or a complete pre-fitted market
    /// model. Explicit cap and floor inputs admit zero volatility and
    /// zero mean reversion. A scalar cap or floor override conflicts with
    /// a fitted volatility schedule for the same discount curve, projection
    /// curve and index. Other models require positive parameters
    /// except for the deterministic bond cases below.
    ///
    /// This is the only short-rate volatility input of both bond lattices:
    /// the rates-only Hull-White tree (callable bond without
    /// `credit_curve_id`) and the **rates-credit** callable path. Neither
    /// reads `implied_volatility`, which is an option quote; the rates-credit
    /// path rejects it outright. On both bond lattices an explicit `0.0`
    /// selects deterministic rates (the rates-only tree still requires a
    /// positive `hw1f_mean_reversion`); it is the only rates-only setting
    /// that prices floating coupons. The rates-credit model
    /// checks stochastic support and variance retention on the actual grid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hw1f_sigma: Option<f64>,
    /// Optional piecewise-constant Hull-White short-rate volatility schedule.
    ///
    /// The schedule is right-continuous and starts at time zero. Each knot
    /// sets the absolute annual short-rate volatility until the next knot.
    /// For caps and floors, supply it with [`Self::hw1f_mean_reversion`]
    /// and omit [`Self::hw1f_sigma`]. Times are ACT/365F years from valuation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hw1f_sigma_schedule: Option<finstack_quant_core::math::piecewise::PiecewiseConstantCurve>,
    /// Hull-White 1F mean-reversion speed override (κ), in annualised units.
    ///
    /// Companion to [`Self::hw1f_sigma`] or, on supported paths,
    /// [`Self::hw1f_sigma_schedule`]. Omit both model inputs to use a
    /// complete pre-fitted market model. Typical values range from 0.01 to 0.10.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hw1f_mean_reversion: Option<f64>,
    /// Black-Derman-Toy lognormal short-rate volatility (σ), as an annual
    /// decimal proportion of the short rate (`0.20` = 20%).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bdt_sigma: Option<f64>,
    /// Black-Karasinski lognormal short-rate volatility (σ), as an annual
    /// decimal proportion of the short rate (`0.20` = 20%).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bk_sigma: Option<f64>,
    /// Black-Karasinski mean-reversion speed (κ) of the log short rate, in
    /// annualised units (`0.03` = 3% per year).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bk_mean_reversion: Option<f64>,
    /// Pre-calibrated flat LMM forward-rate volatility loading scale.
    ///
    /// This is the positive annualized decimal scale applied to the Bermudan
    /// LMM loading shape. Obtain it from the top-level calibration helper;
    /// pricing never reads or fits a volatility surface.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lmm_base_vol: Option<f64>,
    /// Credit hazard-rate volatility for the two-factor rates-credit callable
    /// lattice (σ_λ), annualised, in **absolute** decimal hazard-rate points
    /// per √year.
    ///
    /// This is an additive-normal hazard volatility on the same scale as the
    /// hazard rate itself: `0.02` means the instantaneous hazard diffuses by
    /// about 2 percentage points of hazard per √year. It is **not** a relative
    /// or lognormal credit-spread volatility — inserting a CDS-option quote
    /// such as `0.35` here would be roughly an order of magnitude too large.
    /// Convert a fractional spread vol first (see
    /// [`models::credit::market_anchored`](finstack_quant_models::credit::market_anchored)):
    /// `σ_λ = σ_fractional · λ_ref`.
    ///
    /// `None` and `0.0` are equivalent and both mean a **deterministic** credit
    /// factor: the lattice still reprices the survival curve exactly, it just
    /// carries no hazard diffusion. Requires `credit_curve_id` on the
    /// instrument; setting it without one is a validation error rather than a
    /// silent no-op.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hazard_sigma: Option<f64>,
    /// Mean-reversion speed of the hazard factor (κ_λ) on the rates-credit
    /// lattice, annualised.
    ///
    /// `None` and `0.0` both mean no reversion. The centered binary law
    /// requires interior branch weights and checks correlation at every row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hazard_mean_reversion: Option<f64>,
    /// Instantaneous correlation between the short-rate and hazard-rate
    /// shocks on the rates-credit lattice, in `[-1, 1]`.
    ///
    /// Supply an explicit value for two positive volatilities, including
    /// zero for independence. Omit when either factor is deterministic.
    /// Requires `credit_curve_id`.
    ///
    /// Feasibility depends on the mean-reversion settings — see
    /// [`Self::hazard_mean_reversion`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_credit_correlation: Option<f64>,
    /// Optional discount curve identifier for tree-based option/OAS models.
    ///
    /// Some vendor OAS screens use a model curve distinct from the bond's pricing
    /// or spread curve. When set, tree pricers calibrate to this curve while
    /// non-tree spread metrics continue to use the instrument's discount curve.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tree_discount_curve_id: Option<CurveId>,
    /// Optional forward curve identifier for asset-swap spread metrics.
    ///
    /// When set, ASW par/market metrics project the floating receiver leg from
    /// this forward curve instead of using a discount-curve par-rate proxy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asw_forward_curve_id: Option<CurveId>,
    /// Contractual floating index used for asset-swap accruals and historical resets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asw_index_id: Option<finstack_quant_core::types::IndexId>,
    /// Optional government discount curve identifier for the bond `g_spread` metric.
    ///
    /// The metric subtracts this curve's par yield from the bond's yield. It
    /// enters no price, and `g_spread` is an error when it is unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub government_curve_id: Option<CurveId>,
    /// Compounding of the OAS, when it differs from the instrument's other
    /// spread quotes. Unset, the OAS uses the instrument's `quote_compounding`;
    /// agency MBS and structured-credit tranches, which state none, use semiannual.
    ///
    /// The OAS is added to the risk-free rate on its compounding: a semiannual
    /// (`{"periodic": 2}`) OAS discounts at `1 + (z + oas) / 2` per half
    /// year. Must be `"continuous"` or periodic. The Bloomberg OAS screen shows
    /// a semiannual curve for a euro bond too, whose Z-spread is annual, so set
    /// this to `{"periodic": 2}` to compare such a bond with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oas_quote_compounding: Option<Compounding>,
    /// Optional independent-estimator count for Monte Carlo pricers.
    ///
    /// When set, overrides the selected pricer's default simulation size.
    /// Antithetic sampling evaluates two factor paths per independent estimator.
    /// The rates-credit bond engine defaults to 20,000 estimators per training
    /// and pricing stage; other pricers retain their own defaults. Intended for
    /// tests, benchmarks, and controlled revaluation, not as a market quote.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mc_paths: Option<usize>,
    /// Explicit Monte Carlo time discretization density (steps per year) for
    /// stochastic-volatility Monte Carlo pricers such as Heston QE.
    ///
    /// Must be finite and strictly positive when supplied. Required explicitly
    /// by `EquityOption` Heston Monte Carlo (no implicit `252.0` default).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps_per_year: Option<f64>,
    /// Positive count of uniform base intervals for live rough equity Monte Carlo.
    /// Rough Bergomi adds interior strip ends before checking the history budget.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rough_steps: Option<usize>,
    /// Maximum total kernel-cell visits plus state updates, including both
    /// antithetic legs. Required on live rough equity Monte Carlo routes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rough_history_budget: Option<u64>,
    /// Explicitly select parallel (true) or serial (false) execution for live
    /// rough equity Monte Carlo. Either choice uses the same estimator streams.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rough_use_parallel: Option<bool>,
    /// Select geometric control for a GBM arithmetic Asian by supplying 2 through
    /// 10 million independent pilot groups. Requires an explicit held-out
    /// `mc_paths` budget. Omission selects plain Monte Carlo.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 2, max = 10000000))]
    pub asian_control_pilot_groups: Option<usize>,
    /// Additional independent base streams for fitting a callable HW1F issuer policy. Defaults to the pricing group count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hw1f_training_groups: Option<usize>,
    /// Optional antithetic-variates override for Monte Carlo pricing.
    ///
    /// `None` keeps the selected pricer's default. Structured equity pricers
    /// default to `true`; set `Some(false)` only for controlled diagnostics.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mc_antithetic: Option<bool>,
    /// Optional Monte Carlo seed label.
    ///
    /// Monte Carlo pricers derive their RNG seed as
    /// `derive_seed(instrument_id, label)`, so the same label always replays
    /// the same random streams for the same instrument. `None` seeds with the
    /// pricer's base label. Finite-difference Greeks set a fixed label on the
    /// repriced clone so base and bumped legs share common random numbers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mc_seed_scenario: Option<String>,
    /// Optional absolute target for the Monte Carlo confidence-interval
    /// half-width in instrument currency.
    ///
    /// The Heston, piecewise GBM and rates-credit bond engines consume
    /// their full budgets. They reject the completed estimate if its
    /// 95% confidence interval exceeds this positive finite half-width.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mc_target_ci_half_width: Option<f64>,
    /// Pool-granularity policy for structured-credit copula default models.
    ///
    /// Required for copula defaults. `PerName` realizes finite-pool indicators
    /// and `ConditionalFraction` applies each name's conditional probability.
    /// Ignored for other default models.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structured_credit_pool_granularity: Option<PoolGranularity>,
    /// Explicit checked configuration for LMM/BGM Bermudan swaption pricing.
    ///
    /// Supplies authored displacement, loading profile, disjoint training and
    /// held-out pricing base-group budgets, root Philox seed, discretization
    /// step count, polynomial basis degree, and out-of-sample LSMC flag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lmm_bermudan: Option<LmmBermudanConfig>,
}

/// Versioned constant two-factor loading profile for displaced LMM Bermudans.
///
/// For zero-based original period index `i` and original contractual period
/// count `m`, `LinearTwoFactorV1` sets `g_i = (1 - 0.4 * i / m, 0.4 * i / m)`
/// and `lambda_i = base_vol * g_i`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LmmLoadingProfile {
    /// Two-factor linear decay profile with slope parameter 0.4.
    LinearTwoFactorV1,
}

impl LmmLoadingProfile {
    /// Evaluate the normalized two-factor loading vector for original period
    /// `original_index` out of `original_count` contractual periods.
    ///
    /// # Arguments
    ///
    /// * `original_index` - Zero-based index of the period in the original swap schedule.
    /// * `original_count` - Total number of periods in the original swap schedule.
    #[must_use]
    pub fn shape(self, original_index: usize, original_count: usize) -> [f64; 3] {
        match self {
            Self::LinearTwoFactorV1 => {
                let frac = original_index as f64 / original_count as f64;
                [1.0 - 0.4 * frac, 0.4 * frac, 0.0]
            }
        }
    }
}

/// Checked explicit configuration for LMM Bermudan pricing.
///
/// Carries no implicit path, seed, basis, displacement, loading-profile, or
/// in-sample defaults. Training and pricing base-group budgets are disjoint:
/// Philox training groups use `[0, train_groups)` and held-out pricing groups
/// use `[train_groups, train_groups + price_groups)`.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct LmmBermudanConfig {
    /// Signed common displacement `d` for shifted-lognormal forwards.
    pub displacement: f64,
    /// Explicit versioned two-factor loading shape.
    pub loading_profile: LmmLoadingProfile,
    /// Disjoint training base-group count (must lie in `2..=10_000_000`).
    #[schemars(range(min = 2, max = 10000000))]
    pub train_groups: usize,
    /// Disjoint held-out pricing base-group count (must lie in `2..=10_000_000`).
    #[schemars(range(min = 2, max = 10000000))]
    pub price_groups: usize,
    /// Exact Philox root seed serialized as a decimal string on the wire.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// Pair each base group as `(Z, -Z)` antithetic legs.
    pub antithetic: bool,
    /// Minimum simulation intervals between consecutive critical dates.
    #[schemars(range(min = 1))]
    pub min_steps_between_events: usize,
    /// Total-degree polynomial regression order (`0..=3`).
    #[schemars(range(min = 0, max = 3))]
    pub basis_degree: usize,
    /// Held-out out-of-sample policy evaluation (required `true`).
    pub oos_lsmc: bool,
}

impl LmmBermudanConfig {
    /// Validate all explicit LMM run controls before simulation.
    ///
    /// # Errors
    ///
    /// Returns a validation error when displacement is non-finite, either
    /// disjoint stage count is outside `2..=10_000_000`, step count is zero,
    /// `basis_degree > 3`, or `oos_lsmc` is `false`.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if !self.displacement.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LMM displacement must be finite, got {}",
                self.displacement
            )));
        }
        for (name, count) in [
            ("train_groups", self.train_groups),
            ("price_groups", self.price_groups),
        ] {
            if !(2..=10_000_000).contains(&count) {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "LMM {name} must lie in [2, 10_000_000], got {count}"
                )));
            }
        }
        if self.min_steps_between_events == 0 {
            return Err(finstack_quant_core::Error::Validation(
                "LMM min_steps_between_events must be positive".into(),
            ));
        }
        if self.basis_degree > 3 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "LMM basis_degree must be <= 3, got {}",
                self.basis_degree
            )));
        }
        if !self.oos_lsmc {
            return Err(finstack_quant_core::Error::Validation(
                "LMM checked configuration requires out-of-sample evaluation (oos_lsmc = true)"
                    .into(),
            ));
        }
        Ok(())
    }
}

impl ModelConfig {
    /// Return whether every model setting is at its default.
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    /// Compounding of an instrument's OAS.
    ///
    /// # Arguments
    ///
    /// * `quote_compounding` - Compounding the instrument states for its spread
    ///   quotes, used unless `oas_quote_compounding` is set.
    ///
    /// # Errors
    ///
    /// Rejects simple compounding: an OAS is added to each short rate, over
    /// steps of any length.
    pub fn oas_compounding(
        &self,
        quote_compounding: Compounding,
    ) -> finstack_quant_core::Result<Compounding> {
        let compounding = self.oas_quote_compounding.unwrap_or(quote_compounding);
        if compounding == Compounding::Simple {
            return Err(finstack_quant_core::Error::Validation(format!(
                "an OAS needs continuous or periodic compounding, got {compounding}; set \
                 {OAS_QUOTE_COMPOUNDING_PATH}, for example to {{\"periodic\": 2}}"
            )));
        }
        Ok(compounding)
    }

    /// Derive a Philox seed from a product-selected scenario or its override.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Instrument identifier hashed as its literal UTF-8 bytes.
    /// * `owner_scenario` - Product-selected label used when `mc_seed_scenario`
    ///   is absent. The 64-bit hash does not guarantee unique stream keys.
    pub fn mc_seed(
        &self,
        instrument_id: &finstack_quant_core::types::InstrumentId,
        owner_scenario: &str,
    ) -> u64 {
        finstack_quant_models::monte_carlo::seed::derive_seed(
            instrument_id,
            self.mc_seed_scenario.as_deref().unwrap_or(owner_scenario),
        )
    }

    /// Validate model config (tree steps > 0, non-negative vol/friction).
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if let Some(groups) = self.asian_control_pilot_groups
            && (!(2..=10_000_000).contains(&groups)
                || !matches!(self.mc_paths, Some(2..=10_000_000)))
        {
            return Err(finstack_quant_core::Error::Validation("asian_control_pilot_groups and mc_paths must each be 2 through 10000000 for controlled Asian pricing".into()));
        }
        if self.hw1f_training_groups.is_some_and(|n| n < 2) {
            return Err(finstack_quant_core::Error::Validation(
                "hw1f_training_groups must be at least two".into(),
            ));
        }
        if self.tree_node_budget == Some(0) {
            return Err(finstack_quant_core::Error::Validation(
                "tree_node_budget must be positive".into(),
            ));
        }
        if let Some(steps) = self.tree_steps
            && steps == 0
        {
            return Err(finstack_quant_core::Error::Validation(
                "tree_steps must be greater than zero".to_string(),
            ));
        }
        if self.substeps_per_day == Some(0) {
            return Err(finstack_quant_core::Error::Validation(
                "substeps_per_day must be greater than zero".to_string(),
            ));
        }
        if self.rough_steps == Some(0)
            || self
                .rough_history_budget
                .is_some_and(|budget| !(1..=9_007_199_254_740_991).contains(&budget))
        {
            return Err(finstack_quant_core::Error::Validation(
                "rough_steps must be positive and rough_history_budget must be a positive safe integer".into(),
            ));
        }
        if let Some(paths) = self.mc_paths
            && paths == 0
        {
            return Err(finstack_quant_core::Error::Validation(
                "mc_paths must be greater than zero".to_string(),
            ));
        }
        if let Some(steps_per_year) = self.steps_per_year
            && (!steps_per_year.is_finite() || steps_per_year <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "steps_per_year must be finite and positive, got {steps_per_year}"
            )));
        }
        if let Some(target) = self.mc_target_ci_half_width
            && (!target.is_finite() || target <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "mc_target_ci_half_width must be finite and positive, got {target}"
            )));
        }
        check_finite_fields(&[
            (self.call_friction_cents, true),
            (self.hw1f_sigma, true),
            (self.hw1f_mean_reversion, true),
            (self.bdt_sigma, true),
            (self.bk_sigma, true),
            (self.bk_mean_reversion, true),
            (self.hazard_sigma, true),
            (self.hazard_mean_reversion, true),
        ])?;
        if let Some(base_vol) = self.lmm_base_vol
            && (!base_vol.is_finite() || base_vol <= 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "lmm_base_vol must be positive and finite, got {base_vol}"
            )));
        }
        if let Some(compounding) = self.oas_quote_compounding {
            self.oas_compounding(compounding)?;
        }
        if let Some(call_rate) = &self.call_rate {
            call_rate.validate()?;
            if self.call_friction_cents.is_some() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "set either {CALL_RATE_PATH} or call_friction_cents, not both: each \
                     selects a different borrower call rule"
                )));
            }
        }
        if let Some(rho) = self.rate_credit_correlation
            && (!rho.is_finite() || !(-1.0..=1.0).contains(&rho))
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "rate_credit_correlation must be finite and in [-1, 1], got {rho}"
            )));
        }
        if let Some(lmm) = &self.lmm_bermudan {
            lmm.validate()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substeps_per_day_requires_positive_count() {
        let mut cfg = ModelConfig::default();
        assert!(cfg.validate().is_ok());
        cfg.substeps_per_day = Some(1);
        assert!(cfg.validate().is_ok());
        cfg.substeps_per_day = Some(4);
        assert!(cfg.validate().is_ok());
        cfg.substeps_per_day = Some(0);
        assert!(cfg.validate().is_err());
    }
}
