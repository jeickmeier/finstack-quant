// Generated from the finstack-quant crates' shared JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type { Autocallable, BalanceSheetArticulation, BarrierOption, BasisSwap, Basket, BermudanSwaption, BondFuture, BootstrapParams, BoundsParams, CalibrationOutcome, CallableRangeAccrual, CapFloor, CashReconciliation, CdsIndex, CdsOption, CdsTranche, CirParams, CliquetOption, CmsOption, CmsSpreadOption, CmsSwap, CommodityAsianOption, CommodityForward, CommodityFuture, CommodityFutureOption, CommoditySpotOption, CommoditySpreadOption, CommoditySwap, CommoditySwaption, CompositeInstrument, ConvertibleBond, CreditDefaultSwap, DealFees, DelinquencyModel, Deposit, DiscountedCashFlow, DollarRoll, Equity, EquityFuture, EquityFutureOption, EquityOption, EquityTotalReturnFuture, EquityTotalReturnSwap, Expr, FiIndexTotalReturnSwap, ForwardRateAgreement, FundingPeriod, FxBarrierOption, FxDigitalOption, FxForward, FxFuture, FxFutureOption, FxOption, FxSpot, FxSwap, FxTouchOption, FxVarianceSwap, InflationCapFloor, InflationLinkedBond, InflationSeries, InflationSwap, InterestRateFuture, InterestRateFutureOption, InterestRateSwap, LeveredRealEstateEquity, LookbackOption, MissingValueCheck, MonthlyControls, Ndf, NonFiniteCheck, ObservedCouponFixing, PendingNoteCoupon, PriceTrigger, PrivateMarketsFund, QuantoOption, RangeAccrual, RealEstateAsset, ReinvestmentAssumptions, ReinvestmentCriteria, RepLine, Repo, RetainedEarningsReconciliation, SabrParameterData, SignConventionCheck, Snowball, StructuredCredit, StructuredCreditTranche, Swaption, Tarn, TaylorAttributionConfig, TermOutSpec, TrancheClaim, TrancheSlice, VarianceSwap, VolatilityIndexFuture, VolatilityIndexFutureOption, XccySwap, YoYInflationSwap } from './part-1.js';
import type { CompositeValuationDetails, CreditCalibrationConfig, CreditCalibrationInputs, CreditDerivativeValuationDetails, CreditHierarchicalConfig, CreditMemberState, CurvePctParams, DiscountCurveTransform, DistributionParams, FadeToTargetParams, FiscalConfig, ForwardCurveTransform, ForwardVarianceCurve, FxDeltaVolSurface, FxValuationDetails, GbmParams, GrowthPctParams, HazardCalibrationRecipe, HazardConditionSource, HierarchicalConfig, HullWhite1FParams, HurstExponent, LocalVolSurface, MappingRule, MeanRevertingParams, MonteCarloValuationDetails, OverrideParams, PiecewiseLinearAdjustment, RateCalibrationExecution, RateCalibrationRecipe, RevolvingCreditValuationDetails, SeasonalParams, ShortRateQuotes, SobolProfile, StochasticPricingResult, TimeSeriesParams, VolCube } from './part-2.js';

/**
 * Exact decimal encoded only as a JSON string.
 *
 * Restoration routes through [`crate::decimal::parse_decimal`], the single
 * exact text-admission rule: JSON numbers, malformed text and inexact values
 * are rejected rather than rounded. Serialization writes canonical
 * fixed-point text with trailing zeros removed and signed zero normalized
 * (`"1.5"`, `"0"`), never scientific notation.
 */
export type DecimalWire = string;
/**
 * ISO 4217 currency enumeration
 */
export type Currency =
  | "AED"
  | "AFN"
  | "ALL"
  | "AMD"
  | "ANG"
  | "AOA"
  | "ARS"
  | "AUD"
  | "AWG"
  | "AZN"
  | "BAM"
  | "BBD"
  | "BDT"
  | "BGN"
  | "BHD"
  | "BIF"
  | "BMD"
  | "BND"
  | "BOB"
  | "BRL"
  | "BSD"
  | "BTN"
  | "BWP"
  | "BYN"
  | "BZD"
  | "CAD"
  | "CDF"
  | "CHF"
  | "CLF"
  | "CLP"
  | "CNY"
  | "COP"
  | "CRC"
  | "CUC"
  | "CUP"
  | "CVE"
  | "CZK"
  | "DJF"
  | "DKK"
  | "DOP"
  | "DZD"
  | "EGP"
  | "ERN"
  | "ETB"
  | "EUR"
  | "FJD"
  | "FKP"
  | "GBP"
  | "GEL"
  | "GHS"
  | "GIP"
  | "GMD"
  | "GNF"
  | "GTQ"
  | "GYD"
  | "HKD"
  | "HNL"
  | "HRK"
  | "HTG"
  | "HUF"
  | "IDR"
  | "ILS"
  | "INR"
  | "IQD"
  | "IRR"
  | "ISK"
  | "JMD"
  | "JOD"
  | "JPY"
  | "KES"
  | "KGS"
  | "KHR"
  | "KMF"
  | "KPW"
  | "KRW"
  | "KWD"
  | "KYD"
  | "KZT"
  | "LAK"
  | "LBP"
  | "LKR"
  | "LRD"
  | "LSL"
  | "LYD"
  | "MAD"
  | "MDL"
  | "MGA"
  | "MKD"
  | "MMK"
  | "MNT"
  | "MOP"
  | "MRU"
  | "MUR"
  | "MVR"
  | "MWK"
  | "MXN"
  | "MYR"
  | "MZN"
  | "NAD"
  | "NGN"
  | "NIO"
  | "NOK"
  | "NPR"
  | "NZD"
  | "OMR"
  | "PAB"
  | "PEN"
  | "PGK"
  | "PHP"
  | "PKR"
  | "PLN"
  | "PYG"
  | "QAR"
  | "RON"
  | "RSD"
  | "RUB"
  | "RWF"
  | "SAR"
  | "SBD"
  | "SCR"
  | "SDG"
  | "SEK"
  | "SGD"
  | "SHP"
  | "SLE"
  | "SLL"
  | "SOS"
  | "SRD"
  | "SSP"
  | "STN"
  | "SYP"
  | "SZL"
  | "THB"
  | "TJS"
  | "TMT"
  | "TND"
  | "TOP"
  | "TRY"
  | "TTD"
  | "TWD"
  | "TZS"
  | "UAH"
  | "UGX"
  | "USD"
  | "UYU"
  | "UZS"
  | "VED"
  | "VES"
  | "VND"
  | "VUV"
  | "WST"
  | "XAF"
  | "XCD"
  | "XCG"
  | "XOF"
  | "XPF"
  | "YER"
  | "ZAR"
  | "ZMW"
  | "ZWG"
  | "ZWL";
/**
 * A proleptic Gregorian calendar date in canonical YYYY-MM-DD or -YYYY-MM-DD
 * form, including year 0000. Years range from -9999 to 9999. Runtime admission
 * checks the exact day of the month and leap years.
 */
export type DateWire = string;
/**
 * Concrete market-data source namespace resolved for an active binding.
 */
export type ActiveBindingNamespace =
  | "discount_curve"
  | "forward_curve"
  | "hazard_curve"
  | "inflation_curve"
  | "inflation_index"
  | "price_curve"
  | "credit_index"
  | "vol_surface"
  | "vol_cube"
  | "fx_delta_vol_surface"
  | "market_scalar"
  | "fx_pair"
  | "time_series"
  | "instrument_override";
/**
 * Source provenance of an issuer's idiosyncratic vol estimate.
 */
export type AdderVolSource =
  | "from_history"
  | {
      bucket_peer_proxy: {
        /**
         * Number of issuers with measured, non-overridden history in the bucket.
         */
        eligible_count: number;
        /**
         * Dotted bucket path used as proxy (e.g. `"IG.EU.FIN"`).
         */
        peer_bucket: string;
        /**
         * Why the issuer did not qualify for a history estimate.
         */
        reason: ResidualUnavailable;
      };
    }
  | {
      global_peer_proxy: {
        /**
         * Number of issuers with measured, non-overridden history in the pool.
         */
        eligible_count: number;
        /**
         * Why the issuer did not qualify for a history estimate.
         */
        reason: ResidualUnavailable;
      };
    }
  | "caller_supplied";
/**
 * Reason the issuer cannot supply an independent residual volatility estimate.
 */
export type ResidualUnavailable = "singleton" | "insufficient_history";
/**
 * A cap on the magnitude of one adjustment. The adjustment keeps its sign.
 * Each cap applies to its own adjustment only; it is not a shared basket.
 */
export type AdjustmentCap =
  | {
      /**
       * Non-negative limit: a scalar for a scalar target, money in the
       * target's currency for a monetary one.
       */
      amount: AmountOrScalar;
      type: "absolute";
    }
  | {
      /**
       * When `base_node` is the target: size the cap against its reported
       * value (the default) or against the reported value plus every
       * earlier applied adjustment. Any other base node is always read at
       * its reported value.
       */
      base_mode?: CapBaseMode;
      /**
       * Node the cap is sized against; it must share the target's units.
       */
      base_node: string;
      /**
       * Non-negative decimal fraction of the base (0.30 for 30%). It may
       * exceed 1.
       */
      fraction: number;
      type: "reference";
    };
/**
 * Value that can be currency-aware or unitless.
 *
 * Used for node values that can represent:
 * - **Amount**: Currency-aware monetary values (e.g., USD 1,000,000)
 * - **Scalar**: Unitless values (e.g., ratios, percentages, counts)
 */
export type AmountOrScalar = Money | number;
/**
 * How a self-referential cap base (where `base_node == target_node`) is
 * resolved each period.
 */
export type CapBaseMode = "reported" | "progressive";
/**
 * Defines how an adjustment value is derived.
 */
export type AdjustmentValue =
  | {
      /**
       * Map of period_id -> signed amount
       */
      amounts: {
        [k: string]: AmountOrScalar;
      };
      type: "fixed";
    }
  | {
      /**
       * Signed decimal fraction to apply (0.05 for 5%)
       */
      fraction: number;
      /**
       * Node ID to reference (e.g., "revenue")
       */
      node_id: string;
      type: "fraction_of_node";
    };
/**
 * Selects which adjustments share an aggregate cap basket.
 */
export type BasketSelector =
  | {
      /**
       * Identifiers matching [`Adjustment::id`].
       */
      ids: string[];
      type: "adjustment_ids";
    }
  | {
      /**
       * Category labels matched against [`Adjustment::category`].
       */
      categories: string[];
      type: "categories";
    };
/**
 * Servicer advancing policy for missed principal and interest.
 */
export type AdvancingPolicy =
  | {
      policy: "none";
    }
  | {
      policy: "principal_and_interest";
      /**
       * Cap on advances outstanding as a percent of the delinquent
       * balance (`100.0` = advance up to the full delinquent balance).
       */
      recoverability_cap_pct: number;
      /**
       * `true` reimburses non-recoverable advances from all pool
       * collections at the top of the waterfall (the trust bears the
       * shortfall); `false` (default) leaves them with the servicer.
       */
      reimburse_from_collections?: boolean;
    };
/**
 * Agency program enumeration.
 *
 * Identifies the government-sponsored enterprise (GSE) or government agency
 * that guarantees the mortgage-backed security.
 *
 * # GNMA Programs
 *
 * Ginnie Mae has two distinct programs with different payment day conventions:
 * - **GNMA I**: Single-issuer pools paying on the 15th of M+1.
 * - **GNMA II**: Multi-issuer pools paying on the 20th of M+1.
 *
 * Their persisted wire values are `fnma`, `fhlmc`, `gnma_i`, and `gnma_ii`.
 */
export type AgencyProgram = "fnma" | "fhlmc" | "gnma_i" | "gnma_ii";
/**
 * Supported day-count conventions with industry-standard definitions.
 *
 * Each variant implements a specific day count convention as defined by
 * ISDA, ICMA, or local market conventions. The conventions determine how
 * interest accrues between payment dates.
 *
 * The variant docs are deliberately short: they are published verbatim as the
 * `description` of each wire value in the `common/1/day_count` JSON Schema,
 * which every instrument contract inlines. Each one carries the convention
 * name, its defining rule and its standards citation. Formulas, market usage
 * and worked examples live in the sections below.
 *
 * # Standards References
 *
 * Implementations follow:
 * - **ISDA**: 2006 ISDA Definitions, Section 4.16.
 *   `docs/REFERENCES.md#isda-2006-definitions`
 * - **ICMA**: ICMA Rule Book, Rule 251. `docs/REFERENCES.md#icma-rule-book`
 * - **ISMA** (1999). "Recommendations for Accrued Interest Calculations."
 * - **SIA/PSA**: Standard Securities Calculation Methods (SIA Standard Formulas)
 * - **ISO**: ISO 20022 Day Count Fraction Codes
 *
 * # Formulas
 *
 * The 30/360 family shares one day-count formula and differs only in how the
 * day-of-month values are adjusted:
 *
 * ```text
 * Days = 360(Y₂ - Y₁) + 30(M₂ - M₁) + (D₂' - D₁')
 * year_fraction = Days / 360
 *
 * Thirty360 (fixed US 30U/360 EOM):
 *   D₁' = 30   if D₁ is 31 or last day of February
 *   D₂' = 30   if D₂ is 31 and D₁' = 30
 *   D₂' = 30   if D₂ is last day of Feb and D₁ is last day of Feb
 *
 * Thirty360Isda (ISDA bond basis, §4.16(f)):
 *   D₁' = min(D₁, 30)
 *   D₂' = 30   if D₂ is 31 and D₁' = 30
 *
 * ThirtyE360 (ISDA §4.16(g)):
 *   D₁' = min(D₁, 30)
 *   D₂' = min(D₂, 30)
 *
 * ThirtyE360Isda (ISDA §4.16(h)):
 *   D₁' = 30   if D₁ is the last day of its month (incl. end of February)
 *   D₂' = 30   if D₂ is 31, or if D₂ is the last day of February and the
 *              period does not end on the termination (maturity) date
 *
 * Thirty360It (QuantLib `Thirty360::Italian`):
 *   D₁' = 30   if D₁ is 31 or (month is February and D₁ > 27)
 *   D₂' = 30   if D₂ is 31 or (month is February and D₂ > 27)
 * ```
 *
 * - **`Thirty360` versus `Thirty360Isda`**: `Thirty360` is the fixed US
 *   30U/360 EOM algorithm with its paired February month-end rule (QuantLib
 *   `Thirty360::USA`); it is not `30/360 PSA`, which lacks the paired end
 *   adjustment. `Thirty360Isda` is ISDA 2006 §4.16(f) bond basis without any
 *   February rule (QuantLib `Thirty360::BondBasis`). They differ for periods
 *   that start or end on the last day of February.
 * - **`ThirtyE360Isda` termination-date exception**: ISDA §4.16(h) keeps D₂
 *   unadjusted when the period ends on the termination date and that date is
 *   the last day of February. [`DayCountContext::end_is_termination_date`]
 *   must be explicit for this convention: `Some(true)` when the
 *   chronologically later endpoint is the contractual termination date,
 *   `Some(false)` otherwise. QuantLib's `Thirty360::ISDA` is this convention.
 * - **`Thirty360It`** is distinct from US 30U/360 EOM (February EOM only when both
 *   ends are February EOM) and from 30E/360 (no February-after-27 rule).
 *
 * The actual-day conventions:
 *
 * - **`Act365L`** (ISDA, A009): requires the enclosing calculation period
 *   `coupon_period` in [`DayCountContext`]; no frequency is needed. The
 *   denominator is 366 if that period's end date is in a leap year, else
 *   365, for every coupon frequency. Partial accrual keeps the enclosing
 *   coupon's denominator.
 *   Accrual dates outside that coupon are rejected; sum separate coupon
 *   slices for calculations spanning multiple coupon periods. This is **not**
 *   ACT/ACT AFB, which uses a sub-period splitting algorithm; use
 *   [`DayCount::ActActAfb`] for AFB / Actual/Actual Euro.
 * - **`Nl365`**: counts the actual calendar days in `(start, end]` and removes
 *   every February 29 that falls in the period, so a full leap year still
 *   yields exactly 1.0.
 * - **`ActAct`** (ISDA): split the period at calendar-year boundaries, take
 *   (days in segment) / (days in that year) for each segment, and sum.
 * - **`ActActIsma`** (ICMA): single-period contained ICMA fraction
 *   `actual_days(start, end) / (coupons_per_year * actual_days(coupon_period))`.
 *   Requires both `frequency` (`1M`, `2M`, `3M`, `4M`, `6M`, `12M` or `1Y`)
 *   and the enclosing unadjusted nominal `coupon_period` in
 *   [`DayCountContext`]; spans crossing nominal coupon boundaries must be
 *   sliced by the schedule builder before calling `year_fraction`.
 * - **`ActActAfb`** (QuantLib `ActualActual::AFB`): walk whole years
 *   **backwards from `end`** until the candidate is before `start`; each
 *   accepted year-step adds `1.0`. A year-step that lands on 28 February of a
 *   leap year is bumped to 29 February. The residual fraction is
 *   `days(start, residual_end) / den`, where `den` is 366 if 29 February lies
 *   in `[start, residual_end)`, else 365. No [`DayCountContext`] is required.
 * - **`Bus252`**: requires `calendar` in [`DayCountContext`] and counts its
 *   business days in `[start, end)` through
 *   [`HolidayCalendar::count_business_days`](crate::dates::HolidayCalendar::count_business_days).
 *   Built-in calendars answer from a cached per-year prefix count; custom
 *   calendars scan each calendar day unless they override the count. A count
 *   outside `0..=elapsed days` is an error.
 * - **`OneOne`**: inflation fixed legs compound across annual periods using
 *   this convention. Empty intervals return zero and reversed intervals are
 *   rejected, as for all day counts in this API.
 *
 * # Usage
 *
 * | Convention | Standard for |
 * | --- | --- |
 * | `Act360` | USD and EUR money markets, short-term rate derivatives (SOFR, €STR), FX swaps and forwards |
 * | `Act365F` | GBP money markets (SONIA), cable (GBP/USD) FX, some Commonwealth bond markets |
 * | `Act365L` | GBP floating-rate notes, some European bond markets |
 * | `Thirty360` | US corporate bonds, US municipal bonds, US agency debt |
 * | `ThirtyE360` | Eurobonds, international bonds, some interest rate swaps |
 * | `Nl365` | Some Canadian money-market and mortgage instruments, legacy systems that ignore leap days |
 * | `ActAct` | US Treasury bonds, USD and EUR swap fixed legs, government bonds in many markets |
 * | `ActActIsma` | International bonds with regular coupons, Eurobonds, ICMA-governed securities |
 * | `Bus252` | BRL-denominated instruments (ANBIMA), some equity derivatives and variance swaps |
 */
export type DayCount =
  | "one_one"
  | "act_360"
  | "act_365f"
  | "act_365l"
  | "30_360"
  | "30_360_isda"
  | "30e_360"
  | "30e_360_isda"
  | "30_360_it"
  | "nl_365"
  | "act_act"
  | "act_act_isma"
  | "act_act_afb"
  | "bus_252";
/**
 * A phantom-typed identifier that prevents mixing different kinds of IDs.
 *
 * This type wraps a string identifier with a phantom type parameter to ensure
 * type safety at compile time. Different `Id<T>` types with different `T`
 * cannot be compared or mixed accidentally, preventing entire classes of bugs.
 *
 * # Type Parameters
 *
 * * `T` - Phantom type tag that distinguishes this ID from IDs with different tags
 *
 * # Invariants
 *
 * - Storage uses `Arc<str>` for efficient cloning
 * - The phantom marker has zero size and runtime cost
 * - Two `Id<T>` values are equal if their string values are equal
 * - IDs with different type tags (`Id<A>` vs `Id<B>`) cannot be compared
 *
 * # Thread Safety
 *
 * `Id<T>` is `Send + Sync` as it wraps an `Arc<str>`. Multiple threads can
 * safely share and clone IDs with minimal synchronization overhead.
 */
export type Id = string;
/**
 * Binomial lattice construction for American and Bermudan equity options.
 *
 * Selected by `instrument_pricing_overrides.model_config.lattice_method` when
 * pricing under [`ModelKey::Tree`](crate::pricer::ModelKey::Tree).
 */
export type LatticeMethod = "leisen_reimer" | "crr";
/**
 * Versioned constant two-factor loading profile for displaced LMM Bermudans.
 *
 * For zero-based original period index `i` and original contractual period
 * count `m`, `LinearTwoFactorV1` sets `g_i = (1 - 0.4 * i / m, 0.4 * i / m)`
 * and `lambda_i = base_vol * g_i`.
 */
export type LmmLoadingProfile = "linear_two_factor_v1";
/**
 * Schema of a random seed on the wire: the canonical decimal string of an
 * unsigned 64-bit integer.
 *
 * A seed spans the full `u64` range, and an integer above 2^53 does not
 * survive a JSON number in every host: JavaScript rounds it, and a rounded
 * seed replays a different simulation. A string carries all 64 bits
 * everywhere. Pair it with the [`seed`] or [`optional_seed`] adapter:
 */
export type SeedWire = string;
/**
 * Compounding convention for interest rates.
 *
 * Used to specify how interest rates should be quoted or converted.
 * All variants produce mathematically equivalent discount factors when
 * applied consistently.
 *
 * # Relationship Between Conventions
 *
 * For a given discount factor DF at time t, the rates under different
 * conventions are related by:
 *
 * ```text
 * DF = e^(-r_cc × t)                    [Continuous]
 *    = (1 + r_ann)^(-t)                 [Periodic(1)]
 *    = (1 + r_per/n)^(-n×t)             [Periodic(n)]
 *    = 1 / (1 + r_simple × t)           [Simple]
 * ```
 *
 * # Ordering of Rates
 *
 * For a common discount factor below one, annual and simple rates both exceed
 * the continuous rate. Their ordering depends on the maturity `t` in years:
 * `r_annual > r_simple` for `0 < t < 1`, they agree at `t = 1`, and
 * `r_simple > r_annual` for `t > 1`.
 */
export type Compounding =
  | "continuous"
  | {
      periodic: number;
    }
  | "simple";
/**
 * Explicit resolution of each name's period default.
 */
export type PoolGranularity = "per_name" | "conditional_fraction";
/**
 * Short-rate lattice used by the rates-only bond tree.
 *
 * Selected explicitly by `instrument_pricing_overrides.model_config.tree_model`.
 */
export type ShortRateTreeModel = "hull_white" | "black_derman_toy" | "black_karasinski";
/**
 * Policy for evaluating volatility surfaces outside their calibrated grid.
 *
 * Market-standard production systems typically make this choice explicit because
 * extrapolation can materially affect PV and greeks.
 *
 * # Market Standards
 *
 * - **Error**: Conservative approach for production systems; forces explicit handling.
 * - **Clamp**: Simple flat extrapolation; common for quick prototyping.
 */
export type VolSurfaceExtrapolation = "error" | "clamp";
/**
 * Linear (first-order) or iterative (full-reprice root-find) solve mode.
 *
 * # Why the two modes disagree
 *
 * The gap between them is usually **not** dominated by convexity. `Linear`
 * divides by the sensitivity measured at `as_of`, whereas `Iterative`
 * reprices at the horizon date, where the instrument has less remaining time
 * and therefore a different sensitivity. On a 5Y bond over a 6M horizon the
 * two differ by several percent even though convexity over the ~9bp solved
 * shift contributes only a fraction of that. The gap grows with horizon
 * length, not just with curvature.
 *
 * `Iterative` is the more accurate answer where it is supported; `Linear` is
 * the fast approximation and the default.
 */
export type BreakevenMode = "linear" | "iterative";
/**
 * Which valuation parameter to solve the breakeven for.
 *
 * # Result units
 *
 * The breakeven metric is a bare `f64` whose unit depends on the target. Read
 * the per-variant docs before interpreting a value:
 *
 * | Target             | Sensitivity     | Result unit          |
 * |--------------------|-----------------|----------------------|
 * | `ZSpread`          | CS01            | basis points         |
 * | `Ytm`              | DV01            | basis points         |
 * | `Oas`              | unavailable (no dedicated OAS sensitivity metric) | basis points |
 * | `ImpliedVol`       | Vega            | vol points (1 = 1%)  |
 * | `BaseCorrelation`  | Correlation01   | correlation points   |
 * | `Price`            | Delta           | underlying points    |
 * | `Fx`               | FX01            | relative percent     |
 * | `VolIndex`         | DeltaVol        | index points         |
 * | `Wacc`             | DCF WACC01      | basis points         |
 * | `DiscountRate`     | property rate01 | basis points         |
 * | `Nav`              | NAV01           | relative percent     |
 * | `BasketMark`       | BasketMarkShock | relative percent     |
 */
export type BreakevenTarget =
  | "z_spread"
  | "ytm"
  | "parallel_zero_rate"
  | "implied_vol"
  | "base_correlation"
  | "oas"
  | "price"
  | "fx"
  | "vol_index"
  | "wacc"
  | "discount_rate"
  | "nav"
  | "basket_mark";
/**
 * Day basis used to convert annual analytic option theta into a per-day amount.
 *
 * Applied by the analytic-theta pricers (EquityOption, FxOption,
 * FxDigitalOption) through `metric_pricing_overrides.theta_day_basis`.
 */
export type ThetaDayBasis = "calendar_365" | "trading_252";
/**
 * Unit of a tenor period.
 */
export type TenorUnit = "days" | "weeks" | "months" | "years";
/**
 * Finite JSON number in the open interval `(0.5, 1)`.
 */
export type TailConfidenceF64Wire = number;
/**
 * VaR calculation method.
 */
export type VarMethod = "full_revaluation" | "taylor_approximation";
/**
 * Business day adjustment conventions per ISDA standards.
 *
 * Defines how dates are adjusted when they fall on non-business days
 * (weekends or holidays). Used throughout fixed income and derivatives
 * markets for determining payment dates, fixing dates, and maturity dates.
 *
 * # Standards References
 *
 * - **ISDA**: 2006 ISDA Definitions, Section 4.12
 * - **FpML**: BusinessDayConventionEnum
 * - **ISO 20022**: Business Day Convention codes
 */
export type BusinessDayConvention =
  "unadjusted" | "following" | "modified_following" | "preceding" | "modified_preceding" | "nearest";
/**
 * Day-of-month rule for an agency MBS distribution date.
 */
export type PaymentDayRule =
  | {
      exact_day: number;
    }
  | "month_end";
/**
 * Ownership and settlement status of a determined pending P&I distribution.
 */
export type PendingDistributionStatus = "pending_holder_receivable" | "seller_retained" | "settled";
/**
 * Pool type classification.
 *
 * Labels a pool as generic (TBA-eligible) or specified. The label is
 * informational metadata carried with the instrument: pricing, prepayment
 * and metrics treat both variants identically.
 */
export type PoolType = "generic" | "specified";
/**
 * Explicit refinancing-rate prepayment response policy for MBS effective rate
 * risk and Monte Carlo OAS (Rec 14 §§2–3).
 *
 * Replaces the retired implicit doubling rule and WAM-endpoint / short-rate
 * refinancing proxies.
 */
export type PrepaymentResponseSpec =
  | {
      mode: "frozen";
    }
  | {
      mode: "responsive";
      /**
       * Positive calendar tenor in whole months for the forward refinance
       * proxy `q(d)` (for example `120` for a 10-year constant-tenor proxy).
       */
      proxy_tenor_months: number;
      /**
       * Optional distinct refinance discount curve identifier. When `None`,
       * explicitly shares the pool's `discount_curve_id`.
       */
      refinance_curve_id?: Id | null;
      /**
       * Finite non-negative sensitivity `β` per unit of annual decimal
       * refinancing rate (for example `ln(2) / 0.01` for doubling per 100 bp
       * decline).
       */
      sensitivity: number;
    };
/**
 * An immutable prepayment assumption. Every parameter is checked at construction
 * and on deserialization, including rates that apply only to future months.
 */
export type PrepaymentModelSpec = PrepaymentCurve;
/**
 * Curve parameters for inspection and risk transformations.
 * Only a validated [`PrepaymentModelSpec`] can evaluate mortality.
 */
export type PrepaymentCurve =
  | {
      /**
       * Annual decimal CPR in [0, 1].
       */
      cpr: number;
      curve: "constant";
    }
  | {
      curve: "psa";
      /**
       * Nonnegative speed multiplier (1.0 = 100% PSA).
       */
      speed_multiplier: number;
    }
  | {
      curve: "lockout";
      /**
       * Initial number of months with zero prepayment.
       */
      lockout_months: number;
      /**
       * Annual decimal CPR after lockout, in [0, 1].
       */
      post_lockout_cpr: number;
    }
  | {
      curve: "abs";
      /**
       * Monthly fraction of the original loan count in [0, 1].
       */
      speed: number;
    }
  | {
      /**
       * Annual decimal CPRs, month one first.
       *
       * @minItems 1
       * @maxItems 4294967295
       */
      annual_cpr: [number, ...number[]];
      curve: "vector";
    };
/**
 * CMO tranche type enumeration.
 */
export type CmoTrancheType = "sequential" | "pac" | "support" | "interest_only" | "principal_only" | "accrual";
/**
 * TBA term enumeration (original loan term).
 */
export type TbaTerm = "fifteen_year" | "twenty_year" | "thirty_year";
/**
 * Settlement and delivery lifecycle state of a TBA forward (Rec 15 §1).
 */
export type TbaDeliveryState =
  | {
      status: "open";
    }
  | {
      /**
       * Authenticated DVP completion date.
       */
      completion_date: DateWire;
      /**
       * Confirmed dirty invoice cash exchanged at DVP.
       */
      confirmed_invoice_cash: Money;
      /**
       * Confirmed delivered current face.
       */
      delivered_current_face: Money;
      /**
       * Confirmed delivered original face.
       */
      delivered_original_face: Money;
      status: "completed_dvp";
    }
  | {
      /**
       * Optional confirmed fail compensation / TMPG fail charge paid/received
       * at rescheduled settlement (signed from long holder perspective).
       */
      fail_compensation?: Money | null;
      /**
       * Authoritative remaining open current face.
       */
      open_current_face: Money;
      /**
       * Original scheduled settlement date that failed.
       */
      original_settlement_date: DateWire;
      /**
       * Authorized rescheduled settlement date. When `None`, valuation of
       * the failed trade is unavailable and returns a validation error.
       */
      rescheduled_settlement_date?: DateWire | null;
      status: "failed";
    }
  | {
      /**
       * Optional signed due-bill or compensation adjustment on the open portion.
       */
      compensation?: Money | null;
      /**
       * Authoritative remaining open current face.
       */
      open_current_face: Money;
      /**
       * Date on which the partial delivery settled DVP.
       */
      partial_settlement_date: DateWire;
      /**
       * Authorized settlement date for the remaining open face. When `None`,
       * valuation is unavailable.
       */
      remaining_settlement_date?: DateWire | null;
      /**
       * Confirmed settled current face.
       */
      settled_current_face: Money;
      /**
       * Confirmed dirty invoice cash exchanged for the settled portion.
       */
      settled_invoice_cash: Money;
      status: "partial_delivery";
    };
/**
 * SIFMA MBS settlement class.
 *
 * SIFMA publishes distinct settlement dates for four classes of agency MBS.
 * The class determines which specific settlement date applies within a given
 * month. There is no default class: every lookup selects one explicitly. See <https://www.sifma.org/resources/general/mbs-notification-and-settlement-dates/>.
 */
export type SifmaSettlementClass = "a" | "b" | "c" | "d";
/**
 * The explicit selection of every modeled node (`"all"`).
 */
export type AllNodes = "all";
/**
 * Allocation mode within a tier
 */
export type AllocationMode = "sequential" | "pro_rata";
/**
 * Event that ends the revolving period early and turns the facility out
 * (principal collections then repay the lender sequentially).
 */
export type AmortizationEvent =
  | {
      /**
       * Date revolving stops.
       */
      date: DateWire;
      kind: "date";
    }
  | {
      kind: "cumulative_loss";
      /**
       * Loss threshold as a decimal fraction of the original collateral
       * (`0.04` = 4%), in `(0, 1]`.
       */
      max_cumulative_loss: number;
    }
  | {
      kind: "excess_spread";
      /**
       * Excess-spread floor as an annual decimal (`0.01` = 1%).
       */
      min_excess_spread_3m: number;
    };
/**
 * Amortization specification for principal over time.
 *
 * Describes how principal amortizes or is exchanged during the life of the contract.
 * Used by instruments (e.g., bonds, term loans) and cashflow legs for consistent behavior.
 */
export type AmortizationSpec =
  | "none"
  | {
      linear_to: {
        /**
         * Target remaining principal at the end of the amortization schedule.
         */
        final_notional: Money;
      };
    }
  | {
      step_remaining: {
        /**
         * Ordered list of `(date, remaining_principal_after_amortization)`.
         */
        schedule: [DateWire, Money][];
      };
    }
  | {
      percent_of_original_per_period: {
        /**
         * Exact fraction in `[0, 1]`, encoded as a decimal string. `"0.05"` repays
         * 5% of original principal per boundary, with no annualization.
         */
        fraction: DecimalWire;
      };
    }
  | {
      percent_of_remaining_per_period: {
        /**
         * Exact fraction in `[0, 1]`, encoded as a decimal string. `"0.05"` repays
         * 5% of the remaining balance per boundary, with no annualization.
         */
        fraction: DecimalWire;
      };
    }
  | {
      linear_between: {
        /**
         * Economic end of amortization (full repayment), which must be an
         * actual coupon accrual boundary on or before the effective terminal
         * accrual date. Cash settlement may follow this date due to payment lag.
         */
        end: DateWire;
        /**
         * Economic amortization start, on or after issue; installments fall
         * on coupon accrual boundaries strictly after it.
         */
        start: DateWire;
      };
    }
  | {
      custom_principal: {
        /**
         * List of `(date, principal_amount)` exchanges; amounts are absolute cashflows.
         */
        items: [DateWire, Money][];
      };
    }
  | {
      sculpted: {
        /**
         * Strictly increasing economic dates and signed amounts in the loan currency.
         */
        items: [DateWire, Money][];
      };
    }
  | {
      level_payment: {
        /**
         * Optional total amortization period count (must be at least the number
         * of active coupon boundaries; values greater than the active count
         * leave a natural balloon redeemed as `CFKind::Notional` at maturity).
         * Mutually exclusive with `final_notional`.
         */
        amortization_periods?: number | null;
        /**
         * Optional economic end of level-payment amortization (defaults to the
         * terminal coupon accrual boundary).
         */
        end?: DateWire | null;
        /**
         * Optional target remaining balloon principal at `end`. Mutually
         * exclusive with `amortization_periods`. Defaults to zero when neither
         * is set.
         */
        final_notional?: Money | null;
        /**
         * Policy for floating-rate resets and step-up coupon changes. Defaults
         * to [`LevelPaymentResetPolicy::ReamortizeOnReset`].
         */
        reset_policy?: LevelPaymentResetPolicy;
        /**
         * Optional economic amortization start (interest-only grace period ends
         * on `start`; installments fall on coupon boundaries strictly after it).
         * Defaults to the issue date.
         */
        start?: DateWire | null;
      };
    }
  | {
      weighted_schedule: {
        /**
         * Optional economic end of weighted amortization (defaults to the
         * terminal coupon accrual boundary).
         */
        end?: DateWire | null;
        /**
         * Optional target remaining principal after the weighted schedule
         * completes. Defaults to zero.
         */
        final_notional?: Money | null;
        /**
         * Optional economic amortization start (grace/IO period ends on `start`;
         * weights apply to coupon boundaries strictly after it). Defaults to
         * the issue date.
         */
        start?: DateWire | null;
        /**
         * Non-negative period weights aligned 1-to-1 with active coupon
         * boundaries in `(start, end]`. Must be non-empty with strictly
         * positive sum.
         */
        weights: number[];
      };
    };
/**
 * Policy controlling how [`AmortizationSpec::LevelPayment`] responds to
 * coupon rate changes (floating-rate resets or step-up coupon steps).
 */
export type LevelPaymentResetPolicy = "reamortize_on_reset" | "fixed_payment_cap_zero" | "fixed_payment_negative_amort";
/**
 * Anti-dilution protection applied to conversion terms.
 */
export type AntiDilutionPolicy = "none" | "full_ratchet" | "weighted_average";
/**
 * What one applied shock was applied to.
 */
export type AppliedShockTarget =
  | {
      scope: "market";
      /**
       * Concrete market-data target that was shocked.
       */
      target: ScenarioMarketTarget;
    }
  | {
      /**
       * Zero-based inventory indices of the instruments the shock changed,
       * ascending.
       */
      indices: number[];
      scope: "instruments";
    };
/**
 * A concrete market-data target changed while applying a scenario.
 *
 * Targets are recorded from hierarchy-expanded operations together with the
 * effects that were actually accepted by the engine. Consequently, every
 * identifier is a resolved market identifier rather than an unresolved
 * hierarchy path or a best-effort reconstruction of the original spec.
 */
export type ScenarioMarketTarget =
  | {
      /**
       * Concrete identifier changed in that collection.
       */
      curve_id: Id;
      /**
       * Curve family used to select the market-data collection.
       */
      curve_kind: CurveKind;
      kind: "curve";
    }
  | {
      /**
       * Concrete volatility-index curve identifier.
       */
      curve_id: Id;
      kind: "volatility_index";
    }
  | {
      kind: "base_correlation";
      /**
       * Concrete base-correlation surface identifier.
       */
      surface_id: Id;
    }
  | {
      kind: "vol_surface";
      /**
       * Concrete volatility-surface identifier.
       */
      vol_surface_id: Id;
    }
  | {
      kind: "equity_price";
      /**
       * Concrete `MarketContext::get_price` scalar identifier.
       */
      spot_id: Id;
    }
  | {
      /**
       * Base currency strengthened or weakened by the operation.
       */
      base: Currency;
      kind: "fx";
      /**
       * Quote currency used for the shocked rate.
       */
      quote: Currency;
    };
/**
 * Identifies which family of curve an operation targets.
 *
 * These variants map to the market data collections exposed by
 * `finstack_quant_core::market_data::context::MarketContext`.
 * They also determine which quoting and interpolation conventions apply when
 * downstream helpers extract rates or apply node shocks.
 */
export type CurveKind = "discount" | "forward" | "par_cds" | "inflation" | "commodity";
/**
 * Size and shape of one applied shock.
 *
 * Sizes are the shock as requested on the (hierarchy-expanded) operation, in
 * that operation's own quote space, with the resolved location where the
 * engine produced one. Delivery adjustments that change how the request
 * reaches the market object — solve-to-par recalibration, first-order hazard
 * shifts, clamping — are reported in [`ApplicationReport::warnings`], not
 * here.
 */
export type ShockMagnitude =
  | {
      kind: "uniform";
      /**
       * Unit of `value`.
       */
      unit: ShockUnit;
      /**
       * Shock size in `unit`.
       */
      value: number;
    }
  | {
      kind: "key_rate";
      /**
       * Knot time the bump is centred on, in years on the curve's own time
       * axis.
       */
      time_years: number;
      /**
       * Unit of `value`.
       */
      unit: ShockUnit;
      /**
       * Bump size delivered at that knot, in `unit`. Under
       * `TenorMatchMode::Interpolate` this is the value at the knot's time
       * of the shock curve through the requested nodes.
       */
      value: number;
    }
  | {
      kind: "nodes";
      /**
       * Requested `(tenor, size)` nodes in operation order.
       */
      nodes: ShockNode[];
      /**
       * Unit of every node `value`.
       */
      unit: ShockUnit;
    }
  | {
      /**
       * Surface grid expiries the shock was restricted to, in years. Each
       * requested tenor matched a grid expiry exactly. Absent when every
       * expiry is shocked.
       */
      expiries_years?: number[] | null;
      kind: "vol_bucket";
      /**
       * Strikes the shock was restricted to. Absent when every strike is
       * shocked.
       */
      strikes?: number[] | null;
      /**
       * Unit of `value`.
       */
      unit: ShockUnit;
      /**
       * Shock size in `unit`.
       */
      value: number;
    }
  | {
      /**
       * Detachment points the shock was restricted to, in basis points
       * (`300` = 3%), as supplied on the operation.
       */
      detachments_bp: number[];
      kind: "detachment_bucket";
      /**
       * Unit of `value`.
       */
      unit: ShockUnit;
      /**
       * Shock size in `unit`.
       */
      value: number;
    };
/**
 * Unit in which an applied shock's size is expressed.
 */
export type ShockUnit = "bp" | "percent" | "absolute";
/**
 * Rounding modes supported by the library (record CORE-CONVENTIONS-012 #8).
 *
 * There is no default mode: every financial rounding names one explicitly.
 */
export type RoundingMode = "bankers" | "midpoint_away_from_zero" | "toward_zero" | "floor" | "ceil";
/**
 * A single warning emitted by an adapter, the engine, or a downstream helper.
 *
 * New variants will be added over time; pattern matches on `Warning` should
 * always include a wildcard arm.
 */
export type Warning =
  | {
      kind: "unresolved_target";
      /**
       * The unresolved identifier or filter, as written in the operation.
       */
      target: string;
      /**
       * What kind of target failed to resolve.
       */
      target_kind: UnresolvedTargetKind;
      [k: string]: unknown;
    }
  | {
      /**
       * Curve identifier from which the rate would have been extracted.
       */
      curve_id: string;
      kind: "rate_binding_no_forecast_values";
      /**
       * Statement node identifier.
       */
      node_id: string;
      [k: string]: unknown;
    }
  | {
      /**
       * Curve identifier.
       */
      curve_id: string;
      kind: "rate_binding_failed";
      /**
       * Statement node identifier.
       */
      node_id: string;
      /**
       * Underlying error message.
       */
      reason: string;
      [k: string]: unknown;
    }
  | {
      kind: "statement_op_failed";
      /**
       * Statement node identifier.
       */
      node_id: string;
      /**
       * Operation name.
       */
      op: string;
      /**
       * Underlying error message.
       */
      reason: string;
      [k: string]: unknown;
    }
  | {
      /**
       * Free-text detail naming the inconsistent pair and computed values.
       */
      detail: string;
      kind: "fx_triangulation_inconsistent";
      [k: string]: unknown;
    }
  | {
      /**
       * Canonical type of the instrument that could not take the shock.
       */
      inst_type: InstrumentType;
      /**
       * Identifier of the instrument left unchanged.
       */
      instrument_id: string;
      kind: "instrument_shock_not_applied";
      /**
       * Whether the shock is a price (`"price"`) or spread (`"spread"`).
       */
      shock_kind: string;
      [k: string]: unknown;
    }
  | {
      kind: "correlation_shock_no_match";
      [k: string]: unknown;
    }
  | {
      kind: "structured_credit_assumptions_no_match";
      [k: string]: unknown;
    }
  | {
      /**
       * Curve identifier.
       */
      curve_id: string;
      /**
       * Free-text describing the tenor and the gap.
       */
      detail: string;
      kind: "tenor_extrapolated";
      [k: string]: unknown;
    }
  | {
      /**
       * Earlier expiry, in years.
       */
      earlier_expiry: number;
      /**
       * Total variance at the earlier expiry.
       */
      earlier_total_variance: number;
      kind: "vol_surface_calendar_arbitrage";
      /**
       * Later expiry, in years.
       */
      later_expiry: number;
      /**
       * Total variance at the later expiry, below the earlier one.
       */
      later_total_variance: number;
      /**
       * Strike of the column.
       */
      secondary_value: number;
      /**
       * Volatility-surface identifier.
       */
      vol_surface_id: string;
      [k: string]: unknown;
    }
  | {
      kind: "vol_surface_bucket_empty_selection";
      /**
       * Volatility-surface identifier.
       */
      vol_surface_id: string;
      [k: string]: unknown;
    }
  | {
      /**
       * Instrument identifier.
       */
      instrument_id: string;
      kind: "time_roll_instrument_failed";
      /**
       * Underlying valuation error message.
       */
      reason: string;
      [k: string]: unknown;
    };
/**
 * Kind of target named by a [`Warning::UnresolvedTarget`].
 */
export type UnresolvedTargetKind = "equity" | "instrument_types" | "instrument_attrs";
/**
 * Strongly-typed instrument classification for pricer dispatch.
 *
 * Each variant represents a distinct instrument type with its own pricing
 * logic and risk characteristics. Used by the pricing registry to route
 * instruments to appropriate pricer implementations.
 */
export type InstrumentType =
  | "bond"
  | "credit_default_swap"
  | "cds_index"
  | "cds_tranche"
  | "cds_option"
  | "interest_rate_swap"
  | "cap_floor"
  | "swaption"
  | "bermudan_swaption"
  | "basis_swap"
  | "basket"
  | "convertible_bond"
  | "deposit"
  | "equity_option"
  | "fx_option"
  | "fx_spot"
  | "fx_swap"
  | "xccy_swap"
  | "inflation_linked_bond"
  | "inflation_swap"
  | "yoy_inflation_swap"
  | "inflation_cap_floor"
  | "interest_rate_future"
  | "variance_swap"
  | "fx_variance_swap"
  | "equity"
  | "repo"
  | "forward_rate_agreement"
  | "structured_credit"
  | "private_markets_fund"
  | "revolving_credit"
  | "asian_option"
  | "barrier_option"
  | "lookback_option"
  | "quanto_option"
  | "autocallable"
  | "cms_option"
  | "cms_swap"
  | "cliquet_option"
  | "range_accrual"
  | "fx_barrier_option"
  | "term_loan"
  | "discounted_cash_flow"
  | "real_estate_asset"
  | "levered_real_estate_equity"
  | "trs_equity"
  | "trs_fixed_income_index"
  | "bond_future"
  | "commodity_forward"
  | "commodity_swap"
  | "commodity_spot_option"
  | "commodity_asian_option"
  | "commodity_swaption"
  | "commodity_spread_option"
  | "volatility_index_future"
  | "fx_forward"
  | "ndf"
  | "agency_mbs_passthrough"
  | "agency_tba"
  | "dollar_roll"
  | "agency_cmo"
  | "fx_digital_option"
  | "fx_touch_option"
  | "tarn"
  | "cms_spread_option"
  | "callable_range_accrual"
  | "snowball"
  | "composite"
  | "commodity_future"
  | "fx_future"
  | "equity_future"
  | "equity_total_return_future"
  | "interest_rate_future_option"
  | "equity_future_option"
  | "fx_future_option"
  | "commodity_future_option"
  | "volatility_index_future_option"
  | "asset_backed_facility"
  | "structured_credit_tranche";
/**
 * Explicit Monte Carlo estimator election for GBM Asian option pricing.
 */
export type AsianMcEstimator = "plain_gbm" | "geometric_control_variate";
/**
 * Asian averaging method.
 *
 * Serialized as `"arithmetic"` / `"geometric"`; this is the single definition
 * shared by the Monte Carlo payoffs and the `averaging_method` wire field of
 * the Asian option instruments.
 */
export type AveragingMethod = "arithmetic" | "geometric";
/**
 * Option payoff direction used by analytical and numerical model engines.
 */
export type OptionType = "call" | "put";
/**
 * Recorded disposition of a contractual cash leg as of valuation.
 */
export type PaymentDisposition = "pending" | "discharged";
/**
 * Position direction for futures and forwards.
 */
export type Position = "long" | "short";
/**
 * Dimension a concentration limit is measured on.
 */
export type ConcentrationScope = "obligor" | "industry" | "asset_class";
/**
 * Asset type classification for pool composition (flattened hierarchy)
 */
export type AssetType =
  | {
      type: "first_lien_loan";
    }
  | {
      type: "second_lien_loan";
    }
  | {
      type: "revolver_loan";
    }
  | {
      type: "bridge_loan";
    }
  | {
      type: "mezzanine_loan";
    }
  | {
      type: "high_yield_bond";
    }
  | {
      type: "investment_grade_bond";
    }
  | {
      type: "distressed_bond";
    }
  | {
      type: "emerging_markets_bond";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "single_family_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "multifamily_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "commercial_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "industrial_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "retail_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "office_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "hospitality_mortgage";
    }
  | {
      /**
       * Free-text description of the property type.
       */
      description: string;
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "other_mortgage";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "new_auto_loan";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "used_auto_loan";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "lease_auto_loan";
    }
  | {
      /**
       * Ltv.
       */
      ltv?: number | null;
      type: "fleet_auto_loan";
    }
  | {
      type: "prime_credit_card";
    }
  | {
      type: "sub_prime_credit_card";
    }
  | {
      type: "super_prime_credit_card";
    }
  | {
      type: "commercial_credit_card";
    }
  | {
      type: "federal_student_loan";
    }
  | {
      type: "private_student_loan";
    }
  | {
      type: "ffelp_student_loan";
    }
  | {
      type: "consolidation_student_loan";
    }
  | {
      /**
       * Equipment type.
       */
      equipment_type: string;
      type: "equipment";
    }
  | {
      /**
       * Asset class.
       */
      asset_class: string;
      /**
       * Description.
       */
      description: string;
      type: "generic";
    };
/**
 * Anchor date convention when an NPL workout is specified by
 * `months_to_resolution` rather than an explicit literal `resolution_date`
 * (Record 05 item 1).
 */
export type NplResolutionAnchor = "acquisition" | "closing";
/**
 * Prepayment protection on a commercial mortgage.
 *
 * The premium a prepayment owes is collected by the trust as interest
 * (nothing is charged after `through`); a lockout blocks voluntary
 * prepayment outright.
 */
export type PrepaymentPenalty =
  | {
      kind: "lockout";
      /**
       * Last date of the lockout; `None` locks out to maturity.
       */
      through?: DateWire | null;
    }
  | {
      kind: "fixed";
      /**
       * Premium in percent of the prepaid balance (`3.0` = 3%).
       */
      pct: number;
      /**
       * Last date the penalty applies; `None` applies it to maturity.
       */
      through?: DateWire | null;
    }
  | {
      kind: "step_down";
      /**
       * Steps in ascending `through` order, at least one.
       */
      schedule: PenaltyStep[];
    }
  | {
      /**
       * Day-count convention for the remaining protection horizon and
       * discounted lost-coupon accrual fractions.
       */
      day_count: DayCount;
      /**
       * Discount curve the lost coupons are valued on; `None` leaves them
       * undiscounted.
       */
      discount_curve_id?: Id | null;
      /**
       * Minimum premium in percent of the prepaid balance; `None` for no
       * floor.
       */
      floor_pct?: number | null;
      kind: "yield_maintenance";
      /**
       * Annual reinvestment rate as a decimal; `None` uses the curve's
       * zero rate to maturity (then `discount_curve_id` is required).
       */
      reinvestment_rate?: number | null;
      /**
       * Last date the penalty applies; `None` applies it to maturity.
       */
      through?: DateWire | null;
    };
/**
 * Unified credit rating scale with notch-level precision (agency-agnostic).
 *
 * Each variant represents a specific notch in the rating scale. Ratings
 * without a `Plus`/`Minus` suffix represent the "flat" (middle) notch.
 *
 * | Variant     | S&P/Fitch | Moody's |
 * |-------------|-----------|---------|
 * | `AAA`       | AAA       | Aaa     |
 * | `AAPlus`    | AA+       | Aa1     |
 * | `AA`        | AA        | Aa2     |
 * | `AAMinus`   | AA-       | Aa3     |
 * | `APlus`     | A+        | A1      |
 * | `A`         | A         | A2      |
 * | `AMinus`    | A-        | A3      |
 * | `BBBPlus`   | BBB+      | Baa1    |
 * | `BBB`       | BBB       | Baa2    |
 * | `BBBMinus`  | BBB-      | Baa3    |
 * | `BBPlus`    | BB+       | Ba1     |
 * | `BB`        | BB        | Ba2     |
 * | `BBMinus`   | BB-       | Ba3     |
 * | `BPlus`     | B+        | B1      |
 * | `B`         | B         | B2      |
 * | `BMinus`    | B-        | B3      |
 * | `CCCPlus`   | CCC+      | Caa1    |
 * | `CCC`       | CCC       | Caa2    |
 * | `CCCMinus`  | CCC-      | Caa3    |
 * | `CC`        | CC        | Ca      |
 * | `C`         | C         | C       |
 * | `D`         | D         | (none)  |
 * | `NR`        | NR        | NR      |
 *
 * # Ladder, ordering and grades
 *
 * The rated ladder is consecutive, `AAA` = 0 through `C` = 20 and `D` = 21:
 * library notch positions, not equally spaced risks. `NR` is explicit
 * unrated status outside the ladder (CORE-CONVENTIONS-019). Ratings are
 * partially ordered: rated values compare by ladder position (`<` means
 * better quality), `NR` is incomparable with every rated value and equal to
 * itself. There is no total order, so a rating cannot key an ordered map.
 *
 * Investment grade is `AAA` through `BBB-`; speculative grade is `BB+`
 * through `D`, so `D` is both speculative and the generic default marker.
 * `NR` is neither.
 */
export type CreditRating =
  | "AAA"
  | "AA+"
  | "AA"
  | "AA-"
  | "A+"
  | "A"
  | "A-"
  | "BBB+"
  | "BBB"
  | "BBB-"
  | "BB+"
  | "BB"
  | "BB-"
  | "B+"
  | "B"
  | "B-"
  | "CCC+"
  | "CCC"
  | "CCC-"
  | "CC"
  | "C"
  | "D"
  | "NR";
/**
 * Primary structured credit deal classification
 */
export type DealType = "clo" | "cbo" | "abs" | "rmbs" | "cmbs" | "auto" | "card";
/**
 * Thin facade over canonical builder coupon specs for bond cashflows.
 *
 * Wraps `FixedCouponSpec`, `FloatingCouponSpec`, `StepUpCouponSpec`,
 * amortizing structures, genuine couponless (`ZeroCoupon`), and supplied
 * schedules (`Custom`) as one single tagged election on [`crate::bond::Bond`].
 */
export type CashflowSpec =
  | {
      fixed: FixedCouponSpec;
    }
  | {
      floating: FloatingCouponSpec;
    }
  | {
      step_up: StepUpCouponSpec;
    }
  | {
      amortizing: {
        /**
         * Base cashflow specification (fixed or floating).
         */
        base: CashflowSpec;
        /**
         * Amortization schedule.
         */
        schedule: AmortizationSpec;
        [k: string]: unknown;
      };
    }
  | {
      zero_coupon: ZeroCouponSpec;
    }
  | {
      custom: CustomCashflowSpec;
    };
/**
 * Coupon cashflow type for fixed/floating coupons.
 *
 * - `Cash`: 100% paid in cash.
 * - `PIK`: 100% capitalized into principal.
 * - `Split`: pay the quoted cash share and capitalize its exact complement.
 */
export type CouponType =
  | "cash"
  | "pik"
  | {
      split: {
        /**
         * Exact fraction of the coupon paid in cash, in [0, 1].
         */
        cash_fraction: DecimalWire;
      };
    };
/**
 * Regular-grid selection for schedule generation (record
 * CORE-CONVENTIONS-008 #2, #5, #6).
 *
 * Exactly one grid is chosen; there is no default. Every regular roll is
 * computed from the original anchor (`start` for no-stub and back-stub
 * policies, `end` for front-stub policies) and then snapped to the grid:
 *
 * - **`Natural`**: the date the tenor arithmetic produces (month-end
 *   clamping only for month/year tenors).
 * - **`EndOfMonth`**: the last calendar day of each target month. Requires a
 *   month/year frequency and a calendar month-end regular anchor.
 * - **`QuarterlyImm`**: the third Wednesday of Mar/Jun/Sep/Dec. Requires a
 *   whole number of quarters and an IMM-date regular anchor; the anchor's
 *   month sets the phase of 6M, 9M, 1Y and longer frequencies.
 *
 * Only the declared stub side of a schedule may be off the grid; with
 * [`StubKind::None`] both endpoints must be on it. These are unadjusted grid
 * dates, not exchange expiries or settlement dates.
 */
export type GridMode = "natural" | "end_of_month" | "quarterly_imm";
/**
 * Stub period handling when start/end dates don't align with payment frequency.
 *
 * Controls how schedules are generated when the start and end dates don't
 * divide evenly by the payment frequency, resulting in an irregular period
 * (stub) at the beginning or end of the schedule.
 *
 * # Variants
 *
 * - **`None`**: No stub allowed (default). Generates regular periods from
 *   start to end and returns an error
 *   ([`InputError::NonIntegerScheduleTenor`]) when the dates don't divide
 *   evenly by the frequency. Use a stub variant for misaligned schedules.
 *
 * [`InputError::NonIntegerScheduleTenor`]: crate::InputError::NonIntegerScheduleTenor
 * - **`ShortFront`**: Short stub period at the start. Schedule is built
 *   backward from the end date, creating a short first period.
 * - **`ShortBack`**: Short stub period at the end. Schedule is built forward
 *   from the start date, creating a short final period.
 * - **`LongFront`**: Long stub period at the start. Combines the first two
 *   periods into a single longer period.
 * - **`LongBack`**: Long stub period at the end. Combines the last two periods
 *   into a single longer period.
 *
 * # Financial Context
 *
 * Stub conventions are important for:
 * - Interest accrual calculations (short/long first coupons)
 * - Cash flow present value computations
 * - Matching market conventions for specific instruments
 *
 * # See Also
 *
 * - [`ScheduleBuilder::stub_rule`] to configure stub behavior
 */
export type StubKind = "none" | "short_front" | "short_back" | "long_front" | "long_back";
/**
 * How the fixings of one accrual period combine into the period rate.
 *
 * One canonical enum for every floating leg and coupon: swaps, basis and
 * cross-currency legs, TRS financing, IR futures, FRN / loan / structured
 * credit coupons.
 *
 * | Variant | Period rate | Typical use |
 * |---------|-------------|-------------|
 * | `simple` | One term fixing / forward over the period | EURIBOR, Term SOFR, legacy IBOR |
 * | `simple_average` | `(Σ rᵢ·dᵢ) / D` of daily overnight fixings | Averaged overnight loans, Fed-Funds futures |
 * | `compounded_in_arrears` | `[∏(1 + rᵢ·dᵢ/B) − 1]·B/D` | SOFR / SONIA / €STR / TONA OIS (lookback 0) |
 * | `compounded_with_observation_shift` | as above, over a window ending before the period does | ISDA 2021 observation shift |
 * | `compounded_with_rate_cutoff` | as above, last fixings frozen | ARRC lockout / SWPM "Rate Cut-Off Days" |
 *
 * `dᵢ` and `D` are calendar days and `B` is the index's day-count basis. The
 * lookback, shift and cut-off are business days and must be non-negative.
 *
 * # References
 *
 * - ISDA 2021 Definitions, compounded RFR conventions `docs/REFERENCES.md#isda-2021-definitions`
 * - ARRC (2020). "SOFR: A User's Guide." `docs/REFERENCES.md#arrc-sofr-users-guide`
 * - BoE SONIA conventions `docs/REFERENCES.md#boe-sonia-key-features`
 */
export type FloatingLegCompounding =
  | "simple"
  | "simple_average"
  | {
      compounded_in_arrears: {
        /**
         * Business days by which observation dates move backward while the
         * day-count weights stay on the original accrual dates ("lookback
         * without observation shift", ISDA 2021 / ARRC). `0` is plain
         * in-arrears, the cleared-OIS convention.
         */
        lookback_days: number;
      };
    }
  | {
      compounded_with_observation_shift: {
        /**
         * Business days to count back from each end of the accrual period.
         */
        shift_days: number;
      };
    }
  | {
      compounded_with_rate_cutoff: {
        /**
         * Business days before period end over which the rate is frozen.
         */
        cutoff_days: number;
      };
    };
/**
 * Where overnight index floors/caps are applied for daily-compounded rates.
 */
export type OvernightIndexConstraintApplication = "daily" | "period";
/**
 * Enumeration of cash-flow kinds for classification and ordering.
 *
 * Used to distinguish between different types of cashflows for
 * proper sequencing, risk calculation, and accounting treatment.
 *
 * # Sign Convention
 *
 * The enum itself is **view agnostic**: individual instruments are
 * responsible for mapping these kinds into a holder or issuer view.
 * By convention in this crate:
 *
 * | Kind | Holder View (Long) | Issuer View (Short) |
 * |------|-------------------|---------------------|
 * | Interest (Fixed/Float) | Positive (receive) | Negative (pay) |
 * | Notional (initial) | Negative (pay) | Positive (receive) |
 * | Notional (final) | Positive (receive) | Negative (pay) |
 * | Amortization | Positive (receive) | Negative (pay) |
 * | PIK | Increases notional | Increases liability |
 * | Fee | Negative (pay) | Positive (receive) |
 *
 * When constructing cashflow schedules, instruments should apply the appropriate
 * sign based on the economic perspective being represented.
 *
 * # Cashflow Categories
 *
 * Variants are grouped by category:
 * - **Interest**: `Fixed`, `Floating`, `Stub`
 * - **Inflation**: `InflationCoupon`
 * - **Fees**: `Fee`, `CommitmentFee`, `UsageFee`, `FacilityFee`, `LcFee`, `FrontingFee`
 * - **Principal**: `Notional`, `PIK`, `Amortization`, `PrePayment`
 * - **Revolving**: `RevolvingDraw`, `RevolvingRepayment`
 * - **Credit Events**: `DefaultedNotional`, `Recovery`
 * - **Margin/Collateral**: `InitialMarginPost`, `VariationMarginPay`, etc.
 *
 * # Labels
 *
 * `Display`, `FromStr`, and serde share one snake_case label per kind
 * (`"fixed"`, `"floating"`, `"pre_payment"`). `FromStr` is ASCII
 * case-insensitive and ignores surrounding whitespace; serde accepts only
 * the canonical label.
 */
export type CFKind =
  | "fixed"
  | "floating"
  | "inflation_coupon"
  | "fee"
  | "commitment_fee"
  | "usage_fee"
  | "facility_fee"
  | "lc_fee"
  | "fronting_fee"
  | "notional"
  | "pik"
  | "amortization"
  | "pre_payment"
  | "revolving_draw"
  | "revolving_repayment"
  | "defaulted_notional"
  | "recovery"
  | "accrued_on_default"
  | "protection_payment"
  | "stub"
  | "initial_margin_post"
  | "initial_margin_return"
  | "variation_margin_receive"
  | "variation_margin_pay"
  | "margin_interest"
  | "collateral_substitution_in"
  | "collateral_substitution_out"
  | "derivative_settlement";
/**
 * Meaning of the emitted schedule relative to pricing and waterfall policy.
 */
export type CashflowRepresentation = "contractual" | "projected" | "no_residual";
/**
 * Right-tail extrapolation policy for [`ScalarTimeSeries`].
 *
 * Applies only to dates strictly after the latest observation; queries on an
 * empty series or strictly before the earliest observation always fail.
 */
export type SeriesExtrapolation = "flat" | "error";
/**
 * Interpolation strategy for [`ScalarTimeSeries`].
 */
export type SeriesInterpolation = "step" | "linear";
/**
 * Issue price = invested capital `V0` (amount funded at issue; IRR initial outflow
 * and MOIC denominator).
 *
 * Defaults to [`IssuePrice::Par`] when not specified.
 */
export type IssuePrice =
  | "par"
  | {
      amount: Money;
    }
  | {
      pct_of_par: number;
    };
/**
 * Barrier-crossing detection policy for first-passage default simulation.
 *
 * `Discrete` only checks the barrier at grid points (fast but biased for
 * coarse time steps). `BrownianBridge` uses a Brownian-bridge crossing
 * probability between grid points to approximate continuous monitoring.
 */
export type BarrierCrossing = "discrete" | "brownian_bridge";
/**
 * Time-varying PIK schedule for the MC engine.
 *
 * Controls per-coupon PIK behavior, either uniformly or as a step
 * function over time.
 */
export type PikSchedule =
  | {
      uniform: PikMode;
    }
  | {
      stepped: [number, PikMode][];
    };
/**
 * Per-coupon PIK behavior for the MC engine.
 *
 * Determines how each coupon payment is handled: paid in cash, accreted
 * to notional (PIK), split between cash and PIK, or decided dynamically
 * by a [`ToggleExerciseModel`].
 */
export type PikMode =
  | "cash"
  | "pik"
  | {
      split: {
        /**
         * Exact fraction of the coupon paid in cash, in `[0, 1]`.
         */
        cash_fraction: DecimalWire;
      };
    }
  | {
      toggle: {
        /**
         * Nonnegative annual decimal rate if paid in cash.
         */
        cash_rate: number;
        /**
         * Nonnegative annual decimal rate if capitalized.
         */
        pik_rate: number;
      };
    };
/**
 * Which structural parameter to calibrate in the MC engine.
 */
export type CalibrationParameter = "debt_barrier" | "asset_vol";
/**
 * Quote input for the bond quote engine.
 *
 * All spreads are expressed in **decimal** (`0.01 = 100bp`).
 */
export type BondQuoteInput =
  | {
      clean_price_pct: number;
    }
  | {
      dirty_price_currency: number;
    }
  | {
      ytm: number;
    }
  | {
      ytw: number;
    }
  | {
      z_spread: number;
    }
  | {
      discount_margin: number;
    }
  | {
      oas: number;
    }
  | {
      asw_par: number;
    }
  | {
      asw_market: number;
    }
  | {
      i_spread: number;
    }
  | {
      japanese_simple_yield: number;
    };
/**
 * Recovery model specification.
 */
export type DynamicRecoveryModel =
  | "constant"
  | "inverse_linear"
  | {
      inverse_power: {
        /**
         * Power exponent (`alpha`).
         */
        exponent: number;
      };
    }
  | {
      floored_inverse: {
        /**
         * Minimum recovery rate floor.
         */
        floor: number;
      };
    }
  | {
      linear_decline: {
        /**
         * Minimum recovery rate floor.
         */
        floor: number;
        /**
         * Sensitivity of recovery to leverage increase (`beta`).
         */
        sensitivity: number;
      };
    };
/**
 * Map from leverage to hazard rate.
 */
export type LeverageHazardMap =
  | {
      power_law: {
        /**
         * Power-law exponent (`beta`).
         */
        exponent: number;
      };
    }
  | {
      exponential: {
        /**
         * Exponential sensitivity (`beta`).
         */
        sensitivity: number;
      };
    }
  | {
      tabular: {
        /**
         * Corresponding hazard rates at each breakpoint.
         */
        hazard_points: number[];
        /**
         * Leverage breakpoints (must be sorted ascending).
         */
        leverage_points: number[];
      };
    };
/**
 * Barrier monitoring type for default determination.
 */
export type MertonBarrierType =
  | "terminal"
  | {
      first_passage: {
        /**
         * Growth rate of the default barrier over time.
         */
        barrier_growth_rate: number;
      };
    };
/**
 * Asset dynamics specification for the Merton model.
 *
 * Controls the stochastic process assumed for the firm's asset value.
 */
export type AssetDynamics =
  | "geometric_brownian"
  | {
      jump_diffusion: {
        /**
         * Poisson jump arrival intensity (jumps per year).
         */
        jump_intensity: number;
        /**
         * Mean log-jump size.
         */
        jump_mean: number;
        /**
         * Volatility of log-jump size.
         */
        jump_vol: number;
        /**
         * Maximum conditional normal components, from 1 through 1,000,000.
         */
        max_terms: number;
        /**
         * Maximum omitted Poisson probability, strictly between zero and one half.
         */
        omitted_mass_budget: number;
      };
    }
  | {
      credit_grades: {
        /**
         * Log-normal barrier volatility `λ`: the standard deviation of the
         * natural log of the default barrier (Finger et al. 2002,
         * "CreditGrades Technical Document"). Despite the field name, this
         * is *not* a generic uncertainty scalar — it is the lognormal
         * dispersion of the global recovery rate, entering the survival
         * formula as `a_t² = σ²t + λ²` and the barrier shift `exp(λ²)`.
         */
        barrier_uncertainty: number;
        /**
         * Barrier mean recovery on the model's debt basis, independent of
         * the recovery of a priced obligation.
         */
        mean_recovery: number;
      };
    };
/**
 * Election rule for one eligible coupon.
 */
export type ToggleExerciseModel =
  | {
      threshold: ThresholdToggle;
    }
  | {
      stochastic: StochasticToggle;
    }
  | {
      equity_comparison: EquityComparison;
    };
/**
 * Strict threshold direction. Equality elects cash.
 */
export type ThresholdDirection = "above" | "below";
/**
 * Observable feature selected by a threshold or logistic rule.
 */
export type CreditStateVariable = "hazard_rate" | "distance_to_default" | "leverage";
/**
 * Which return metric is guaranteed by the floor, and its target.
 *
 * Use [`ReturnFloorKind::Moic`] for money-multiple protection (common in
 * leveraged loans and private credit) or [`ReturnFloorKind::Xirr`] for
 * annualized IRR protection.
 */
export type ReturnFloorKind =
  | {
      moic: number;
    }
  | {
      xirr: number;
    };
/**
 * When the return-floor protection window applies.
 *
 * The window defines the interval over which the issuer can trigger a
 * floor-protected early redemption. Outside this window the floor is
 * inactive (the bond behaves as uncallable or follows its normal call
 * schedule). The floor binds only on early issuer-called redemptions; it
 * never applies at maturity.
 */
export type ProtectionWindow =
  | "full"
  | {
      from: DateWire;
    }
  | {
      between: {
        /**
         * Last date on which the floor-protected call window closes (inclusive).
         */
        end: DateWire;
        /**
         * First date on which the floor-protected call window opens.
         */
        start: DateWire;
        [k: string]: unknown;
      };
    };
/**
 * Lattice time-grid admission policy for rates-only bond trees
 * (VALUATIONS-BONDS-04 §4 & Owner Decision #29).
 *
 * - [`Self::ExactNodes`] (default): enforces exact integer uniform-grid
 *   event placement `N * d = j * D` on BDT/BK lattices and rejects off-grid
 *   cashflow or exercise nodes with no snapping, splitting, or compensating
 *   discount adjustments.
 * - [`Self::SnappedSteps`]: explicit opt-in exclusively for legacy fixed-step
 *   vendor screens (such as 200-step Bloomberg BDT OAS displays) whose
 *   contractual dates do not divide the uniform horizon evenly.
 */
export type TreeGridPolicy = "exact_nodes" | "snapped_steps";
/**
 * Yield Compounding enumeration.
 *
 * Defines how yield-to-maturity is compounded when calculating present values.
 * Plain rate bases reuse the canonical core [`Compounding`]; the remaining
 * variants are schedule-aware bond conventions core cannot express.
 *
 * # Market Standard Conventions
 *
 * | Convention | Use Case | Formula |
 * |------------|----------|---------|
 * | `Street` | Most secondary market trading | `(1 + y/f)^(-f*t)` |
 * | `Rate(Simple)` | Money market instruments | `1/(1 + y*t)` |
 * | `Rate(Annual)` | Annual bond yields | `(1 + y)^(-t)` |
 * | `Rate(Periodic(m))` | Explicit periods per year | `(1 + y/m)^(-m*t)` |
 * | `Rate(Continuous)` | Theoretical/academic | `exp(-y*t)` |
 */
export type YieldCompounding =
  | {
      rate: Compounding;
    }
  | "street"
  | "moosmuller";
/**
 * Rule the pool engine applies to issuer call options on the collateral.
 *
 * Set at the deal level on [`InstrumentCollateral::call_exercise`] and
 * overridable per instrument through [`InstrumentExerciseOverride`].
 */
export type CallExercisePolicy =
  | {
      policy: "contractual";
    }
  | {
      policy: "first_call";
    }
  | {
      policy: "worst";
    }
  | {
      policy: "refinancing_incentive";
      /**
       * Minimum coupon-over-refinancing-rate saving, in basis points, that
       * triggers exercise.
       */
      threshold_bp: number;
    };
/**
 * Rule the pool engine applies to holder put options on the collateral.
 */
export type PutExercisePolicy =
  | {
      policy: "never";
    }
  | {
      policy: "first_put";
    }
  | {
      policy: "reinvestment_incentive";
      /**
       * Minimum reinvestment-rate-over-coupon pickup, in basis points,
       * that triggers exercise.
       */
      threshold_bp: number;
    };
/**
 * Corporate ABL borrowing-base specification capping drawable availability on a
 * [`RevolvingCredit`](super::RevolvingCredit).
 */
export type CorporateBorrowingBaseSpec =
  | {
      /**
       * Ordered `(effective_date, borrowing_base_cap)` pairs with strictly
       * increasing dates and non-negative amounts in the facility currency.
       */
      caps: [DateWire, Money][];
      type: "schedule";
    }
  | {
      /**
       * Dated borrowing-base certificate updates, strictly increasing in date.
       */
      balance_updates?: AblBalanceUpdate[];
      /**
       * Opening collateral buckets and advance-rate rules.
       */
      categories: AblCollateralCategory[];
      /**
       * Opening availability/dilution reserves deducted from gross
       * borrowing base.
       */
      reserves?: AblReserve[];
      type: "collateral";
    };
/**
 * Draw and repayment specification.
 *
 * Determines whether the facility uses a known (deterministic) schedule
 * or stochastic utilization for Monte Carlo pricing.
 */
export type DrawRepaySpec =
  | {
      deterministic: DrawRepayEvent[];
    }
  | {
      stochastic: StochasticUtilizationSpec;
    };
/**
 * Credit spread process specification.
 */
export type CreditSpreadProcessSpec =
  | {
      cir: {
        /**
         * Initial credit spread
         */
        initial: number;
        /**
         * Mean reversion speed (κ)
         */
        kappa: number;
        /**
         * Volatility (σ)
         */
        sigma: number;
        /**
         * Long-term mean (θ)
         */
        theta: number;
        [k: string]: unknown;
      };
    }
  | {
      constant: number;
    }
  | {
      market_anchored: {
        /**
         * Credit curve identifier in `MarketContext` used to anchor spreads.
         */
        credit_curve_id: Id;
        /**
         * Annualized CDS (index) option implied volatility for spreads.
         */
        implied_vol: number;
        /**
         * Mean reversion speed (κ) of the CIR process.
         */
        kappa: number;
        /**
         * Optional tenor in years; if None, uses facility maturity horizon.
         */
        tenor_years?: number | null;
        [k: string]: unknown;
      };
    };
/**
 * Interest rate process specification (for floating rates).
 */
export type InterestRateProcessSpec = {
  hull_white_1f: {
    /**
     * Hull-White 1F mean reversion speed κ per year. Zero selects the Ho–Lee limit.
     */
    hw1f_mean_reversion: number;
    /**
     * Hull-White 1F short-rate volatility σ, absolute annual decimal
     * (`0.01` = 100 bp).
     */
    hw1f_sigma: number;
  };
};
/**
 * Utilization process for stochastic draws/repayments.
 *
 * For the 80/20 implementation, we support a single mean-reverting process.
 * This can be extended in the future to support other processes (jump-diffusion,
 * regime-switching, etc.).
 */
export type UtilizationProcess = {
  mean_reverting: {
    /**
     * Mean-reversion speed κ, per year.
     */
    kappa: number;
    /**
     * Utilization volatility σ, annualized (absolute utilization units).
     */
    sigma: number;
    /**
     * Sensitivity of the utilization target to the simulated credit
     * spread (adverse selection), as a decimal per unit of relative
     * spread change.
     *
     * The target used by the OU step becomes
     * `θ(t) = clamp(theta + spread_sensitivity · (s(t) / s(0) − 1), 0, 1)`
     * where `s(t)` is the simulated spread and `s(0)` its initial level,
     * so a spread that doubles raises the target by `spread_sensitivity`.
     * Defaults to `0.0` (no link); the utilization/credit shock
     * correlation in `McConfig` applies on top of it. Ignored when the
     * facility has no credit-spread process.
     */
    spread_sensitivity?: number;
    /**
     * Long-run utilization level θ, as a fraction in `[0, 1]`.
     */
    theta: number;
  };
};
/**
 * Upfront (arrangement or original-issue-discount) fee of a facility.
 *
 * Paid by the borrower to the lender on the issue date. Enters the
 * present value only while the commitment date lies after the valuation
 * date, and the effective-interest-rate metrics always.
 */
export type UpfrontFee =
  | {
      amount: Money;
    }
  | {
      fraction_of_commitment: number;
    };
/**
 * Fee category that can be explicitly elected as integral to a loan's
 * effective interest rate under record VALUATIONS-OTHER-FIXED-INCOME-06 §7.
 *
 * A fee's contract type or running cash-cost eligibility does not make it
 * integral; each category enters the effective-interest-rate schedule only
 * when explicitly listed in [`OidEirSpec::integral_fees`].
 */
export type IntegralFeeKind =
  "upfront_and_origination" | "commitment" | "usage" | "facility" | "letter_of_credit" | "fronting";
/**
 * Policy applied when a commitment step-down, borrowing-base contraction, or
 * letter-of-credit issuance causes `drawn + lc_outstanding` to exceed the
 * facility's effective limit `min(commitment, borrowing_base)`.
 */
export type OveradvancePolicy = "error" | "auto_paydown";
/**
 * A fixed all-in coupon or a floating benchmark plus contractual controls.
 */
export type RateSpec =
  | {
      fixed: {
        /**
         * Annual decimal rate, e.g. 0.06 for 6%.
         */
        rate: DecimalWire;
      };
    }
  | {
      floating: FloatingRateSpec;
    };
/**
 * Annual basis of an effective-rate quote.
 *
 * A rate `q` on a basis with `B` days per year grows one unit to
 * `(1 + q)^(days / B)` over `days` calendar days. ACT/365F and ACT/360 are
 * the supported bases because each is exactly days over a constant, which
 * makes the conversion from the canonical ACT/365F rate exact.
 */
export type YieldBasis = "act_365f" | "act_360";
/**
 * Type of borrower call provision on a term loan.
 *
 * Institutional term loans use several types of call provisions:
 * - **Hard call**: Non-callable until the call date, then callable at the stated price.
 * - **Soft call**: Callable at any time, but subject to a premium (call protection).
 *   Typically applies for the first 6-24 months ("non-call period").
 * - **Make-whole**: Borrower must pay the present value of remaining cashflows
 *   discounted at a reference rate (typically a Treasury rate) plus a spread.
 *   This ensures the lender receives full economic value upon early prepayment.
 *
 * # Industry Practice
 *
 * Leveraged term loans typically have 6-12 months of soft call protection
 * (101% of par, sometimes called "soft call 101"), after which they become
 * callable at par. Make-whole provisions are more common in investment-grade
 * term loans and private placements.
 */
export type LoanCallType =
  | "hard"
  | "soft"
  | {
      make_whole: MakeWholeSpec;
    };
/**
 * Event-driven mandatory prepayment proceeds source category.
 */
export type ProceedsSource =
  "asset_disposal" | "equity_issuance" | "debt_issuance" | "insurance" | "condemnation" | "extraordinary_receipt";
/**
 * Policy controlling how unscheduled prepayments (`CFKind::PrePayment`, such as
 * cash sweeps, proceeds sweeps, or external waterfall postings) reduce future
 * scheduled amortization installments.
 *
 * [`AmortizationSpec::StepRemaining`] fixes the balance after each date instead
 * of the installments, so no order changes it: a prepayment always reduces the
 * next payments.
 */
export type PrepaymentApplicationOrder = "inverse_order" | "pro_rata" | "forward_order";
/**
 * Basis for calculating commitment fees on undrawn portions.
 *
 * Determines the denominator for commitment fee calculations on
 * revolving or delayed-draw facilities.
 */
export type CommitmentFeeBase = "undrawn" | "commitment_minus_outstanding";
/**
 * Original Issue Discount (OID) policy for term loan origination.
 *
 * OID represents the discount from par value at loan origination. The policy
 * determines how the discount is handled: withheld from proceeds or tracked separately.
 *
 * # Industry Practice
 *
 * OID is common in institutional term loans and private credit, particularly for:
 * - Leveraged buyout financing (LBO loans)
 * - Distressed refinancings
 * - High-yield institutional term loans
 *
 * Typical OID ranges from 1-5% (100-500 bp) of par value.
 *
 * # Accounting Treatment
 *
 * OID affects accounting under GAAP/IFRS:
 * - **Withheld**: Reduces initial cash proceeds, increases effective yield
 * - **Separate**: May be accounted as upfront fee or amortized discount
 *
 * For effective interest rate (EIR) amortization schedules, see [`OidEirSpec`](crate::loan_terms::OidEirSpec).
 *
 * # Variants
 *
 * - `WithheldBp`: Discount in basis points of each funded draw, withheld
 *   from proceeds
 * - `WithheldAmount`: Fixed facility-level amount withheld from funded
 *   proceeds, pro-rated across draws by draw size
 * - `SeparateBp`: Discount in basis points of each draw, tracked
 *   separately and not withheld
 * - `SeparateAmount`: Fixed facility-level amount tracked separately,
 *   pro-rated across draws by draw size
 */
export type OidPolicy =
  | {
      withheld_bp: DecimalWire;
    }
  | {
      withheld_amount: Money;
    }
  | {
      separate_bp: DecimalWire;
    }
  | {
      separate_amount: Money;
    };
/**
 * Where the interest earned on the deal reserve account is paid.
 */
export type ReserveInterestDestination =
  | {
      kind: "waterfall";
    }
  | {
      kind: "tranche";
      /**
       * Identifier of the receiving tranche; must exist in the deal.
       */
      tranche_id: string;
    }
  | {
      kind: "retain";
    };
/**
 * Correlation structure specification.
 *
 * Captures the various correlation parameters needed for
 * stochastic structured credit modeling.
 */
export type CorrelationStructure =
  | {
      asset_correlation: number;
      structure: "flat";
    }
  | {
      inter_sector: number;
      intra_sector: number;
      structure: "sectored";
    }
  | {
      correlations: number[];
      labels: string[];
      /**
       * Explicit PSD pivot tolerance in [0, 1) for unit-diagonal coefficients.
       */
      psd_tolerance: number;
      structure: "matrix";
    };
/**
 * Immutable default assumptions, checked across the entire model horizon.
 */
export type DefaultModelSpec = DefaultCurve;
/**
 * Default curve shape.
 */
export type DefaultCurve =
  | {
      /**
       * Annual decimal CDR in `[0, 1]`.
       */
      cdr: number;
      curve: "constant";
    }
  | {
      curve: "sda_age";
      /**
       * Speed multiplier (1.0 = 100% SDA)
       */
      speed_multiplier: number;
    }
  | {
      /**
       * Annual CDR per month of seasoning as decimals, month 1 first.
       *
       * @minItems 1
       * @maxItems 4294967295
       */
      annual_cdr: [number, ...number[]];
      curve: "vector";
    }
  | {
      /**
       * Cumulative net loss in percent of the original balance per month
       * of seasoning (`1.5` = 1.5%), non-decreasing, month 1 first; the
       * last value is held.
       *
       * @minItems 1
       * @maxItems 4294967295
       */
      cumulative_net_loss_pct: [number, ...number[]];
      curve: "cumulative_loss";
      /**
       * Loss severity as a decimal fraction of defaulted par in `(0, 1]`.
       */
      severity: number;
    }
  | {
      /**
       * Nonnegative relative weights by seasoning year. At least one weight must
       * be positive. For instance, `[1, 3]` allocates 25% and 75%.
       *
       * @minItems 1
       * @maxItems 357913941
       */
      annual_weights: [number, ...number[]];
      /**
       * Lifetime defaults as a decimal fraction of the original balance.
       */
      cumulative_default_rate: number;
      curve: "timing";
    };
/**
 * Immutable, validated assumptions with exactly one primary credit input.
 */
export type RecoveryModelSpec = RecoveryCurve;
/**
 * Primary recovery input and its associated receipt lag.
 */
export type RecoveryCurve =
  | {
      curve: "constant";
      /**
       * Unsigned calendar months after default.
       */
      lag_months: number;
      /**
       * Primary recovery fraction in [0, 1].
       */
      rate: number;
    }
  | {
      curve: "vector";
      /**
       * Unsigned calendar months after default.
       */
      lag_months: number;
      /**
       * Loss fractions in [0, 1], starting with month one and holding the last value.
       *
       * @minItems 1
       * @maxItems 4294967295
       */
      severity_by_month: [number, ...number[]];
    };
/**
 * Stochastic default model specification.
 *
 * Allows default model selection and configuration without
 * constructing the full model.
 */
export type StochasticDefaultSpec =
  | (DefaultModelSpec & {
      model: "deterministic";
      [k: string]: unknown;
    })
  | {
      /**
       * Unconditional annual default probability in [0, 1].
       */
      base_cdr: ClosedUnitIntervalF64Wire;
      /**
       * Copula specification
       */
      copula_spec: CopulaSpec;
      /**
       * Latent asset correlation in [0, 1].
       */
      correlation: ClosedUnitIntervalF64Wire;
      model: "copula";
    }
  | {
      /**
       * Nonnegative base intensity in inverse years.
       */
      base_hazard: number;
      /**
       * Signed log-intensity response to a one-sigma adverse factor move.
       */
      log_loading: number;
      /**
       * Stationary product factor reversion in inverse years. Zero selects persistence.
       */
      mean_reversion: number;
      model: "lognormal_intensity";
    }
  | {
      /**
       * Conditional CDR assumption, excluding original-balance targets.
       */
      base_spec: DefaultModelSpec;
      /**
       * Signed log-rate loading. Positive values increase default at low factors.
       */
      log_loading: number;
      model: "factor_correlated";
      /**
       * Explicit maximum monthly conditional default probability.
       */
      monthly_cap: ClosedUnitIntervalF64Wire;
    };
/**
 * Finite JSON number in the closed interval `[0, 1]`.
 */
export type ClosedUnitIntervalF64Wire = number;
/**
 * Copula model specification for configuration and serialization.
 *
 * Allows copula selection without constructing the full model,
 * enabling deferred construction with market data.
 */
export type CopulaSpec =
  | {
      type: "gaussian";
    }
  | {
      /**
       * Degrees of freedom (must lie in `(2, 1e8]`)
       */
      degrees_of_freedom: number;
      type: "student_t";
    }
  | {
      /**
       * Standard deviation of the loading before clipping.
       */
      loading_volatility: number;
      type: "random_factor_loading";
    }
  | {
      /**
       * Fraction of shared variance assigned to the sector, in [0, 1].
       */
      sector_share: number;
      type: "two_factor_gaussian";
    };
/**
 * Product-owned prepayment scenario applied once per model month.
 */
export type StochasticPrepaySpec =
  | (PrepaymentModelSpec & {
      model: "deterministic";
      [k: string]: unknown;
    })
  | {
      /**
       * Conditional CPR curve. ABS count benchmarks cannot be shocked.
       */
      base_spec: PrepaymentModelSpec;
      /**
       * Signed log-CPR response to a one-sigma common factor move.
       */
      log_loading: number;
      model: "factor_correlated";
    }
  | {
      /**
       * Full-season annual CPR in [0,1].
       */
      base_cpr: number;
      /**
       * Required for a nonzero stochastic burnout baseline. Bounds all
       * Gaussian integration work for one monthly baseline calculation.
       */
      baseline_controls?: MonthlyControls | null;
      /**
       * Monthly feedback coefficient in [0,1].
       */
      burnout_rate: number;
      /**
       * Remaining prepayment propensity in [0,1] at the start of the first simulation month.
       */
      initial_burnout: number;
      /**
       * Signed log-CPR response to a one-sigma common factor move.
       */
      log_loading: number;
      model: "refinancing_burnout";
      /**
       * Annual decimal weighted average coupon.
       */
      pool_coupon: number;
      /**
       * Nonnegative amplitude of the refinancing response.
       */
      refi_sensitivity: number;
      /**
       * Nonnegative arctangent slope per unit decimal rate.
       */
      refi_slope: number;
    }
  | {
      /**
       * Upper annual CPR in [low_cpr,1].
       */
      high_cpr: number;
      /**
       * Observed prior regime or explicit age-only initialization from Low.
       */
      initialization: RegimeInitialization;
      /**
       * Signed log-CPR response to a one-sigma common factor move.
       */
      log_loading: number;
      /**
       * Lower annual CPR in [0,1].
       */
      low_cpr: number;
      model: "regime_switching";
      /**
       * Monthly probability of switching from high to low.
       */
      transition_down: number;
      /**
       * Monthly probability of switching from low to high.
       */
      transition_up: number;
    };
/**
 * Initial regime immediately before the first simulated month.
 */
export type RegimeInitialization = "age_only" | "known_low" | "known_high";
/**
 * An explicitly selected common recovery law.
 */
export type RecoverySpec =
  | {
      rate: ClosedUnitIntervalF64Wire;
      type: "constant";
    }
  | {
      center: OpenUnitIntervalF64Wire;
      logit_scale: PositiveF64Wire;
      systematic_loading: CorrelationWire;
      type: "logistic_normal";
    };
/**
 * Finite JSON number in the open interval `(0, 1)`.
 */
export type OpenUnitIntervalF64Wire = number;
/**
 * Finite JSON number that is strictly greater than zero.
 *
 * This type is used by serde field adapters so runtime deserialization and
 * generated schemas enforce the same positive-number contract.
 */
export type PositiveF64Wire = number;
/**
 * Finite correlation coefficient in the closed interval `[-1, 1]`.
 */
export type CorrelationWire = number;
/**
 * Evidence for the cash earned at an observed qualifying barrier hit.
 * Only complete payment and a fully outstanding amount are represented.
 */
export type AtHitPayment =
  | {
      /**
       * Confirmed cash date, including any separately established lag.
       */
      due_date: DateWire;
      /**
       * Eligible first hit, on the contract calendar.
       */
      hit_date: DateWire;
      status: "unpaid";
    }
  | {
      /**
       * Effective settlement or discharge date.
       */
      discharge_date: DateWire;
      /**
       * Eligible first hit, on the contract calendar.
       */
      hit_date: DateWire;
      status: "discharged";
    };
/**
 * Factor types for P&L attribution.
 *
 * Groups `MarketContext` inputs by their economic role:
 * - **RatesCurves**: discount_curves + forward_curves
 * - **CreditCurves**: hazard_curves
 * - **InflationCurves**: inflation_curves + published inflation_indices
 * - **Correlations**: base_correlation_curves
 * - **Fx**: FxMatrix
 * - **Volatility**: surfaces and declared scalar volatility quotes
 * - **MarketScalars**: other prices, non-fixing series and dividends
 */
export type AttributionFactor =
  | "carry"
  | "rates_curves"
  | "credit_curves"
  | "inflation_curves"
  | "correlations"
  | "fx"
  | "volatility"
  | "market_scalars"
  | "model_parameters";
/**
 * Controls where attribution repricing work spends parallelism.
 *
 * `Serial` is the default: typical standalone factor sets are small enough
 * that inner Rayon costs more than it saves. `Parallel` opts into Rayon for
 * independent factor repricings when the caller is not already parallelizing
 * an outer portfolio or batch loop.
 */
export type ExecutionPolicy = "parallel" | "serial";
/**
 * Provider-selection purpose of a point-date FX query (record
 * CORE-CONVENTIONS-013 #1/#2).
 *
 * The policy tells a provider which source purpose the rate serves; it does
 * not calculate dates or choose spot versus forward. There is no default:
 * every query names its policy. Period averages are not point queries; an
 * owner that needs one computes the oriented aggregate itself.
 */
export type FxConversionPolicy = "cashflow_date" | "period_end";
/**
 * Attribution methodology for decomposing P&L.
 *
 * Four methodologies are supported:
 * - **Parallel**: Independent factor isolation (may not sum due to cross-effects)
 * - **Waterfall**: Sequential application (guarantees sum = total, order matters)
 * - **MetricsBased**: Linear approximation using existing metrics (fast but approximate)
 * - **Taylor**: Sensitivity-based Taylor expansion (first/second order via bump-and-reprice)
 */
export type AttributionMethod =
  | "parallel"
  | {
      waterfall: AttributionFactor[];
    }
  | "metrics_based"
  | {
      taylor: TaylorAttributionConfig;
    };
/**
 * Final payoff type for autocallable products.
 */
export type FinalPayoffType =
  | {
      capital_protection: {
        /**
         * Maximum final performance ratio applied before participation.
         */
        cap_level: number;
        /**
         * Minimum return floor (e.g., 1.0 for 100% protection)
         */
        floor: number;
        /**
         * Decimal multiplier on the capped performance ratio (1.0 = 100%).
         */
        participation_rate: number;
      };
    }
  | {
      participation: {
        /**
         * Maximum final performance ratio applied before participation.
         */
        cap_level: number;
        /**
         * Decimal multiplier on the capped upside (1.0 = 100% participation).
         */
        participation_rate: number;
      };
    }
  | {
      knock_in_put: {
        /**
         * Inclusive discrete knock-in threshold as a multiple of the initial spot.
         */
        final_barrier: number;
        /**
         * Put strike as a ratio of the initial level (`1.0` = 100%, the same
         * units as `final_barrier`); the put loss is
         * `max(strike_ratio - S_T / S_0, 0)`.
         */
        strike_ratio: number;
      };
    };
/**
 * Inequality sense of an inclusive barrier touch.
 *
 * At a contractually eligible observation `x` of barrier `H` (finite, same
 * units), `Up` is hit when `x >= H` and `Down` when `x <= H`. Equality is a
 * hit. The direction does not assert where the barrier sits relative to
 * current spot: an observation already at or beyond the barrier is a hit.
 */
export type BarrierDirection = "up" | "down";
/**
 * Four-state barrier option classification.
 *
 * In/out describes whether a qualifying hit deactivates or activates the
 * option. It does not describe payment entitlement or the option's current
 * state.
 */
export type BarrierType = "up_and_out" | "up_and_in" | "down_and_out" | "down_and_in";
/**
 * Financing carry policy for constant-coefficient analytical and PDE barrier pricing.
 */
export type FlatCarryPolicy = "exact_constant" | "terminal_matched_proxy";
/**
 * Contractual barrier-monitoring convention.
 */
export type Monitoring =
  | {
      type: "continuous";
    }
  | {
      /**
       * Strictly increasing dates on which the barrier level is observed.
       */
      observation_dates: DateWire[];
      type: "discrete";
    };
/**
 * When an otherwise entitled barrier-conditional cash amount is paid.
 *
 * The timing schedules a payment; it does not grant entitlement, choose the
 * amount or currency, or set a settlement lag, curve or clock. Each product
 * validates which timings its payoff supports. For example, a no-hit
 * (knock-in) rebate is only determined at expiry, so products reject
 * `AtHit` for it rather than silently replacing the selection.
 */
export type PayoutTiming = "at_hit" | "at_expiry";
/**
 * Cheyette base volatility in decimal rate units per square-root model year.
 *
 * A level of 0.005 is a 50 basis point rate amplitude. The process samples
 * the amplitude at the left endpoint of each step and squares it for the
 * variance-state drift.
 */
export type BaseVolatility =
  | {
      amplitudes: [number, number][];
      interpolation: "linear";
    }
  | {
      amplitudes: [number, number][];
      interpolation: "constant_intervals";
    };
/**
 * Reference to a constituent asset in the basket
 */
export type ConstituentReference =
  | {
      kind: "instrument";
      value: InstrumentJson;
    }
  | {
      kind: "market_data";
      value: {
        /**
         * Type of asset for validation
         */
        asset_type: BasketAssetType;
        /**
         * Price identifier in MarketContext
         */
        price_id: Id;
      };
    };
/**
 * Canonical tagged union of all supported instrument serde types.
 */
export type InstrumentJson =
  | {
      spec: Bond;
      type: "bond";
    }
  | {
      spec: ConvertibleBond;
      type: "convertible_bond";
    }
  | {
      spec: InflationLinkedBond;
      type: "inflation_linked_bond";
    }
  | {
      spec: TermLoan;
      type: "term_loan";
    }
  | {
      spec: RevolvingCredit;
      type: "revolving_credit";
    }
  | {
      spec: AgencyMbsPassthrough;
      type: "agency_mbs_passthrough";
    }
  | {
      spec: AgencyTba;
      type: "agency_tba";
    }
  | {
      spec: AgencyCmo;
      type: "agency_cmo";
    }
  | {
      spec: DollarRoll;
      type: "dollar_roll";
    }
  | {
      spec: InterestRateSwap;
      type: "interest_rate_swap";
    }
  | {
      spec: BasisSwap;
      type: "basis_swap";
    }
  | {
      spec: XccySwap;
      type: "xccy_swap";
    }
  | {
      spec: InflationSwap;
      type: "inflation_swap";
    }
  | {
      spec: YoYInflationSwap;
      type: "yoy_inflation_swap";
    }
  | {
      spec: InflationCapFloor;
      type: "inflation_cap_floor";
    }
  | {
      spec: ForwardRateAgreement;
      type: "forward_rate_agreement";
    }
  | {
      spec: Swaption;
      type: "swaption";
    }
  | {
      spec: BermudanSwaption;
      type: "bermudan_swaption";
    }
  | {
      spec: InterestRateFuture;
      type: "interest_rate_future";
    }
  | {
      spec: InterestRateFutureOption;
      type: "interest_rate_future_option";
    }
  | {
      spec: CapFloor;
      type: "cap_floor";
    }
  | {
      spec: CmsSwap;
      type: "cms_swap";
    }
  | {
      spec: CmsOption;
      type: "cms_option";
    }
  | {
      spec: Deposit;
      type: "deposit";
    }
  | {
      spec: Repo;
      type: "repo";
    }
  | {
      spec: CreditDefaultSwap;
      type: "credit_default_swap";
    }
  | {
      spec: CdsIndex;
      type: "cds_index";
    }
  | {
      spec: CdsTranche;
      type: "cds_tranche";
    }
  | {
      spec: CdsOption;
      type: "cds_option";
    }
  | {
      spec: Equity;
      type: "equity";
    }
  | {
      spec: EquityOption;
      type: "equity_option";
    }
  | {
      spec: AsianOption;
      type: "asian_option";
    }
  | {
      spec: BarrierOption;
      type: "barrier_option";
    }
  | {
      spec: LookbackOption;
      type: "lookback_option";
    }
  | {
      spec: VarianceSwap;
      type: "variance_swap";
    }
  | {
      spec: VolatilityIndexFuture;
      type: "volatility_index_future";
    }
  | {
      spec: VolatilityIndexFutureOption;
      type: "volatility_index_future_option";
    }
  | {
      spec: FxSpot;
      type: "fx_spot";
    }
  | {
      spec: FxSwap;
      type: "fx_swap";
    }
  | {
      spec: FxForward;
      type: "fx_forward";
    }
  | {
      spec: Ndf;
      type: "ndf";
    }
  | {
      spec: FxOption;
      type: "fx_option";
    }
  | {
      spec: FxDigitalOption;
      type: "fx_digital_option";
    }
  | {
      spec: FxTouchOption;
      type: "fx_touch_option";
    }
  | {
      spec: FxBarrierOption;
      type: "fx_barrier_option";
    }
  | {
      spec: FxVarianceSwap;
      type: "fx_variance_swap";
    }
  | {
      spec: QuantoOption;
      type: "quanto_option";
    }
  | {
      spec: CommoditySpotOption;
      type: "commodity_spot_option";
    }
  | {
      spec: CommodityAsianOption;
      type: "commodity_asian_option";
    }
  | {
      spec: CommodityForward;
      type: "commodity_forward";
    }
  | {
      spec: CommoditySwap;
      type: "commodity_swap";
    }
  | {
      spec: CommoditySwaption;
      type: "commodity_swaption";
    }
  | {
      spec: CommoditySpreadOption;
      type: "commodity_spread_option";
    }
  | {
      spec: CommodityFuture;
      type: "commodity_future";
    }
  | {
      spec: CommodityFutureOption;
      type: "commodity_future_option";
    }
  | {
      spec: FxFuture;
      type: "fx_future";
    }
  | {
      spec: FxFutureOption;
      type: "fx_future_option";
    }
  | {
      spec: EquityFuture;
      type: "equity_future";
    }
  | {
      spec: EquityFutureOption;
      type: "equity_future_option";
    }
  | {
      spec: EquityTotalReturnFuture;
      type: "equity_total_return_future";
    }
  | {
      spec: Autocallable;
      type: "autocallable";
    }
  | {
      spec: CliquetOption;
      type: "cliquet_option";
    }
  | {
      spec: RangeAccrual;
      type: "range_accrual";
    }
  | {
      spec: Tarn;
      type: "tarn";
    }
  | {
      spec: Snowball;
      type: "snowball";
    }
  | {
      spec: CmsSpreadOption;
      type: "cms_spread_option";
    }
  | {
      spec: EquityTotalReturnSwap;
      type: "trs_equity";
    }
  | {
      spec: FiIndexTotalReturnSwap;
      type: "trs_fixed_income_index";
    }
  | {
      spec: Basket;
      type: "basket";
    }
  | {
      spec: PrivateMarketsFund;
      type: "private_markets_fund";
    }
  | {
      spec: RealEstateAsset;
      type: "real_estate_asset";
    }
  | {
      spec: DiscountedCashFlow;
      type: "discounted_cash_flow";
    }
  | {
      spec: CallableRangeAccrual;
      type: "callable_range_accrual";
    }
  | {
      spec: BondFuture;
      type: "bond_future";
    }
  | {
      spec: StructuredCredit;
      type: "structured_credit";
    }
  | {
      spec: StructuredCreditTranche;
      type: "structured_credit_tranche";
    }
  | {
      spec: AssetBackedFacility;
      type: "asset_backed_facility";
    }
  | {
      spec: LeveredRealEstateEquity;
      type: "levered_real_estate_equity";
    }
  | {
      spec: CompositeInstrument;
      type: "composite";
    };
/**
 * How dividends affect conversion terms (dividend protection).
 */
export type DividendAdjustment = "none" | "adjust_price" | "adjust_ratio";
/**
 * Defines how and when conversion can occur.
 */
export type ConversionPolicy =
  | "voluntary"
  | {
      mandatory_on: DateWire;
    }
  | {
      window: {
        /**
         * End.
         */
        end: DateWire;
        /**
         * Start.
         */
        start: DateWire;
      };
    }
  | {
      upon_event: ConversionEvent;
    }
  | {
      mandatory_variable: {
        /**
         * Date of mandatory conversion.
         */
        conversion_date: DateWire;
        /**
         * Lower conversion price (below this, holder receives max shares).
         */
        lower_conversion_price: number;
        /**
         * Upper conversion price (above this, holder receives min shares).
         */
        upper_conversion_price: number;
      };
    };
/**
 * Events that may trigger conversion.
 */
export type ConversionEvent =
  | "qualified_ipo"
  | "change_of_control"
  | {
      price_trigger: PriceTrigger;
    };
/**
 * Deflation protection type
 */
export type DeflationProtection = "none" | "maturity_only" | "all_payments";
/**
 * Indexation method for inflation adjustment
 */
export type IndexationMethod = "canadian" | "tips" | "uk" | "french" | "japanese";
/**
 * Contractual observation lag for inflation index reference dates.
 *
 * Specifies how far before a contractual reference date the historical or
 * projected CPI anchor is sampled. Publication and knowledge cutoffs are
 * tracked separately on [`InflationIndex`].
 */
export type InflationLag =
  | {
      months: number;
    }
  | {
      days: number;
    }
  | "none";
/**
 * Real-yield quote convention (Rec 05 §2).
 */
export type RealYieldConvention = "street" | "tips_auction" | "uk_dmo3_month" | "french_cno_annual";
/**
 * Clearing status for OTC derivatives.
 *
 * Determines whether a trade is cleared through a CCP or remains bilateral
 * under a CSA agreement.
 */
export type ClearingStatus =
  | "bilateral"
  | {
      cleared: {
        /**
         * Optional clearing account identifier (e.g., house vs segregated client).
         */
        account_id?: string | null;
        /**
         * CCP identifier (e.g., "LCH", "CME", "ICE", "JSCC")
         */
        ccp: string;
        /**
         * Optional clearing member identifier scoping the cleared account.
         */
        clearing_member_id?: string | null;
        /**
         * Optional CCP clearing service identifier (e.g., SwapClear, CDSClear).
         */
        service_id?: string | null;
      };
    };
/**
 * Collateral asset classes per BCBS-IOSCO standards.
 *
 * Asset classes determine baseline haircuts and eligibility criteria.
 * The BCBS-IOSCO framework specifies minimum haircuts by asset class.
 *
 * # Reference
 *
 * BCBS-IOSCO "Margin requirements for non-centrally cleared derivatives" (2020)
 * Annex A: Standardized haircut schedule `docs/REFERENCES.md#bcbs-iosco-uncleared-margin`
 */
export type CollateralAssetClass =
  | "cash"
  | "government_bonds"
  | "agency_bonds"
  | "covered_bonds"
  | "corporate_bonds"
  | "equity"
  | "gold"
  | "mutual_funds";
/**
 * Initial margin calculation methodology.
 *
 * Different methodologies are used depending on regulatory requirements,
 * product type, and whether trades are cleared or bilateral.
 *
 * # BCBS-IOSCO Standards
 *
 * For bilateral (uncleared) OTC derivatives, either SIMM or the regulatory
 * schedule approach may be used. SIMM is the industry standard for large
 * dealers due to its risk-sensitivity.
 */
export type ImMethodology = "haircut" | "simm" | "schedule" | "clearing_house";
/**
 * Margin call frequency.
 *
 * Determines how often margin calls are made and collateral is exchanged.
 * Industry standard for OTC derivatives is daily under BCBS-IOSCO rules.
 */
export type MarginTenor = "daily" | "weekly" | "monthly" | "on_demand";
/**
 * Explicit ISDA SIMM credit risk-class and bucket assignment.
 *
 * Corporate, sovereign, and index credit exposures belong to credit
 * qualifying, including high-yield sectors represented by SIMM buckets 7-12.
 * Credit non-qualifying is reserved for securitizations and other exposures
 * governed by the non-qualifying risk class.
 */
export type SimmCreditClassification =
  | {
      risk_class: "qualifying";
      /**
       * Sector bucket used for credit-qualifying delta aggregation.
       */
      sector: SimmCreditSector;
    }
  | {
      risk_class: "non_qualifying";
    };
/**
 * SIMM credit sector for bucket assignment.
 *
 * Maps reference entities to ISDA SIMM credit qualifying buckets.
 * See ISDA SIMM v2.6 Table 2.
 */
export type SimmCreditSector =
  | "sovereign"
  | "financial"
  | "basic_materials"
  | "consumer_goods"
  | "technology_media"
  | "health_care"
  | "high_yield_sovereign"
  | "high_yield_financial"
  | "high_yield_basic_materials"
  | "high_yield_consumer_goods"
  | "high_yield_technology_media"
  | "high_yield_health_care"
  | "residual";
/**
 * Direction for instrument legs (universal for IRS, CDS, variance swaps, etc.)
 *
 * For interest rate swaps: Pay = pay fixed/receive floating, Receive = receive fixed/pay floating
 * For credit default swaps: Pay = buy protection (pay premium), Receive = sell protection (receive premium)
 * For variance swaps: Pay = short variance, Receive = long variance
 */
export type PayReceive = "pay" | "receive";
/**
 * Principal exchange schedule options for cross-currency swaps.
 */
export type NotionalExchange =
  | "none"
  | "final"
  | "initial_and_final"
  | {
      mtm_resetting: {
        /**
         * Which leg (`Leg1` or `Leg2`) has its notional reset each period.
         */
        resetting_side: ResettingSide;
      };
    };
/**
 * Identifies which leg of an XCCY swap has its notional reset under
 * MtM-resetting. `Leg1` and `Leg2` refer to `XccySwap::leg1` and `XccySwap::leg2`
 * respectively.
 */
export type ResettingSide = "leg1" | "leg2";
/**
 * Fixed-leg compounding exponent basis for zero-coupon inflation swaps (Rec 13 Cl. 5).
 *
 * Keeps generic [`DayCount::OneOne`] as a single contractual unit (`1.0`) and
 * exposes the product-owned annual backward-rolled grid with short-front stub
 * prorating as an explicit election.
 */
export type FixedCompoundingBasis = "day_count" | "annual_grid_short_front";
/**
 * Type of interest rate option
 */
export type RateOptionType = "cap" | "floor" | "caplet" | "floorlet";
/**
 * Expiry convention of the annualized inflation-option volatility surface.
 */
export type InflationVolatilityExpiry = "reference_date" | "publication_date";
/**
 * Cash settlement annuity method for cash-settled swaptions.
 *
 * The trade confirmation or ISDA settlement matrix determines the method.
 * Modern EUR cash-settled swaptions use collateralized cash price; legacy
 * trades may retain par-yield terms.
 */
export type CashSettlementMethod = "collateralized_cash_price" | "par_yield";
/**
 * A checked SABR backbone with optional signed displacement.
 */
export type SabrParameters = SabrParameterData;
/**
 * Settlement type for options
 */
export type SettlementType = "physical" | "cash";
/**
 * Swaption quote convention. Both Black families use Black76 pricing.
 */
export type VolatilityModel = "black" | "shifted_black" | "normal";
/**
 * Final settlement mode for a listed future.
 */
export type ListedFutureSettlement =
  | {
      type: "cash";
    }
  | {
      /**
       * Deliverable asset, grade, location, or basket identifier.
       */
      asset: string;
      /**
       * Physical units delivered per exchange contract.
       */
      quantity_per_contract: number;
      type: "physical";
    };
/**
 * Exercise schedule convention for option models.
 */
export type ExerciseStyle = "european" | "american" | "bermudan";
/**
 * Quotation model used for an option on a futures price.
 */
export type FutureOptionModel = "black76" | "normal";
/**
 * Premium-settlement convention.
 */
export type FutureOptionPremiumStyle = "premium_paid" | "futures_style";
/**
 * Settlement delivered by exercise or assignment.
 */
export type FutureOptionSettlement =
  | {
      /**
       * Date on which the fixed exercise payoff is paid, including after
       * early exercise; this date is not relative to the exercise date.
       */
      payment_date: DateWire;
      type: "cash";
    }
  | {
      type: "future";
      /**
       * Last trading date of the delivered underlying future.
       */
      underlying_last_trading_date: DateWire;
      /**
       * Final settlement date of the delivered underlying future.
       */
      underlying_settlement_date: DateWire;
      /**
       * Official final settlement of the delivered future once trading has ended.
       */
      underlying_settlement_price?: number | null;
    };
/**
 * Whether a contractual spread is included in overnight daily compounding.
 *
 * ISDA-standard RFR coupons normally compound only the overnight index and add
 * any spread as simple interest after compounding. `Include` represents the
 * less common contract where the spread enters every daily compound factor.
 */
export type OvernightSpreadCompounding = "exclude" | "include";
/**
 * Volatility convention for cap/floor pricing.
 *
 * The volatility type determines how the input volatility is interpreted
 * and which pricing model is used:
 *
 * # Lognormal (Black-Scholes)
 *
 * The standard market convention where volatility is expressed as a
 * proportion of the forward rate. Uses the Black (1976) formula.
 *
 * **Constraints**: Requires positive forward rates and strikes.
 *
 * # Normal (Bachelier)
 *
 * Volatility expressed in absolute rate terms (e.g., 50bp = 0.50%).
 * Uses the Bachelier model, which naturally handles negative rates.
 *
 * **Use case**: EUR/CHF markets with negative rates.
 *
 * # Market Convention Notes
 *
 * - **USD**: Historically lognormal, shifting to normal post-SOFR
 * - **EUR**: Predominantly normal since negative rates became common
 * - **GBP/JPY**: Mixed, check dealer quotes
 *
 * Always verify the vol convention with your data provider as using
 * the wrong type will produce materially incorrect prices.
 */
export type CapFloorVolType = "lognormal" | "shifted_lognormal" | "normal";
/**
 * Funding leg specification for a CMS swap.
 */
export type FundingLeg =
  | {
      /**
       * Day count convention used to calculate period year fractions.
       */
      day_count: DayCount;
      /**
       * Funding accrual and payment schedule, in chronological order.
       */
      periods: FundingPeriod[];
      /**
       * Fixed coupon rate as a decimal annual rate (0.03 = 3%).
       */
      rate: DecimalWire;
      type: "fixed";
    }
  | {
      /**
       * Day count convention used to calculate period year fractions.
       */
      day_count: DayCount;
      /**
       * Forward curve for floating rate projection.
       */
      forward_curve_id: Id;
      /**
       * Funding accrual, reset and payment schedule, in chronological order.
       */
      periods: FundingPeriod[];
      /**
       * Additive spread over the floating index in basis points (10 = 10bp).
       */
      spread_bp: DecimalWire;
      type: "floating";
    };
/**
 * Classification of collateral for repos.
 */
export type CollateralType = "general" | "special";
/**
 * Regional ISDA CDS schedule family.
 *
 * Exact documentation clauses stay on the instrument or quote. This enum
 * identifies the regional schedule family used to resolve calendars,
 * day-count, frequency, stub, and settlement from the convention registry.
 */
export type CdsConvention = "isda_na" | "isda_eu" | "isda_as" | "custom";
/**
 * CDS market standard documentation clauses.
 *
 * Represents the ISDA documentation clause used for CDS contracts. Different clauses
 * define different restructuring events and settlement procedures. Used as part of
 * [`CdsConventionKey`] to look up CDS conventions.
 */
export type CdsDocClause =
  "cr14" | "mr14" | "mm14" | "xr14" | "isda_na" | "isda_eu" | "isda_as" | "isda_au" | "isda_nz" | "custom";
/**
 * Named contractual date regime of a CDS product.
 *
 * The regime owns how the premium grid, its stub and its endpoints are
 * derived; no regime is inferred and none is a default.
 */
export type CdsDateRegime = "standard" | "bespoke";
/**
 * Valuation presentation and pricing policy for CDS marks.
 *
 * Each variant bundles a coherent set of choices (premium-leg accrual schedule,
 * Act/360 accrual day counting, accrual-on-default bias, clean/dirty NPV,
 * par-spread denominator). Mixing those choices via separate boolean
 * overrides is intentionally not supported — the variants here are the only
 * conventions traded in practice.
 */
export type CdsValuationConvention =
  "isda_dirty" | "bloomberg_cdsw_clean" | "bloomberg_cdsw_clean_full_premium" | "quant_lib_isda_parity";
/**
 * Pricing mode for CDS indices.
 */
export type IndexPricing = "single_curve" | "constituents";
/**
 * Confirmed legal settlement for one index credit event.
 */
export type IndexEventCash =
  | {
      status: "settled";
    }
  | {
      /**
       * Signed cash received by the protection buyer.
       */
      amount: Money;
      /**
       * Contractual payment date.
       */
      due: DateWire;
      status: "net";
    }
  | {
      /**
       * Signed accrued premium, negative when the buyer pays.
       */
      accrued: Money;
      /**
       * Contractual payment date.
       */
      due: DateWire;
      /**
       * Protection payment received by the buyer.
       */
      protection: Money;
      status: "components";
    };
/**
 * Explicit source of the copula used by a tranche and its risk calculations.
 */
export type TrancheCopula =
  | {
      /**
       * Fully specified dependence law.
       */
      spec: CopulaSpec;
      type: "explicit";
    }
  | {
      /**
       * Authored ID of the fitted Student-t law, fixed correlation and tranche identity.
       */
      fit_id: string;
      type: "fitted_student_t";
    };
/**
 * Authored premium dates, independent of trade, valuation and quote settlement.
 */
export type TrancheSchedule =
  | {
      /**
       * Explicit registered Following payment calendar.
       */
      calendar_id: string;
      /**
       * Inclusive original accrual anchor.
       */
      first_accrual_day: DateWire;
      type: "quarterly";
    }
  | {
      /**
       * Positive slices ending at maturity plus one day exclusive.
       */
      slices: TrancheSlice[];
      type: "bespoke";
    };
/**
 * Explicit entitlement election for completed coupon periods, premium earned
 * through exhaustion, and actual event or upfront cash. Live premium remains
 * on the prospective projection until the period ends or exposure is exhausted.
 */
export type TrancheClaims =
  | {
      type: "settled";
    }
  | {
      type: "scheduled";
    }
  | {
      /**
       * Close at which all supplied balances and event history are authoritative.
       */
      as_of: DateWire;
      /**
       * Full list of adjustments. Other coupons and upfront settle as scheduled.
       */
      rows: TrancheClaim[];
      type: "confirmed";
    };
/**
 * Origin of a confirmed cash obligation. Effective event dates identify
 * the corresponding recognized close in the trade's credit history.
 */
export type TrancheClaimKind =
  | {
      /**
       * Inclusive first accrual date of the original coupon slice.
       */
      period_start: DateWire;
      type: "earned";
    }
  | {
      type: "upfront";
    }
  | {
      /**
       * Date the principal loss became effective at close.
       */
      effective: DateWire;
      /**
       * Covered date on which the event occurred.
       */
      occurrence: DateWire;
      type: "protection";
    }
  | {
      /**
       * Recognition close of the underlying event.
       */
      effective: DateWire;
      /**
       * Covered event date.
       */
      occurrence: DateWire;
      /**
       * Inclusive start of the coupon being adjusted, including an earlier period.
       */
      period_start: DateWire;
      type: "rebate";
    }
  | {
      /**
       * At least two distinct IDs of non-net components on this trade.
       */
      components: string[];
      type: "net";
    };
/**
 * Payment state of one contractual component or a net settlement.
 */
export type TranchePayment =
  | {
      status: "unpaid";
    }
  | {
      status: "settled";
    }
  | {
      /**
       * Aggregate amount already exchanged, in signed buyer cash.
       */
      paid: Money;
      status: "partial";
      /**
       * Remaining obligation due on the supplied date, in signed buyer cash.
       */
      unpaid: Money;
    };
/**
 * Rule applied to each modeled loss day, independently of coupon dates.
 */
export type ProtectionSettlement =
  | {
      type: "civil_day";
    }
  | {
      /**
       * Registered settlement calendar identifier.
       */
      calendar_id: string;
      /**
       * Positive number of business days.
       */
      lag: number;
      type: "business_days";
    };
/**
 * Residual running-quote basis. Economic value always uses earned premium.
 */
export type TrancheQuoteBasis =
  | {
      type: "dirty";
    }
  | {
      /**
       * Date on which the quoted upfront exchanges.
       */
      settlement: DateWire;
      type: "clean";
    };
/**
 * Authoritative exercise or earlier default status for a CDS option.
 * Cash is signed to the holder and still owed on the contractual exercise
 * payment date. Use settled or transferred status after rights leave the option.
 */
export type CdsOptionOutcome =
  | {
      status: "expired";
    }
  | {
      status: "settled";
    }
  | {
      status: "transferred";
    }
  | {
      /**
       * Effective date of the covered credit event.
       */
      effective: DateWire;
      status: "knocked_out";
    }
  | {
      /**
       * Actual signed holder entitlement in the notional currency.
       */
      amount: Money;
      /**
       * Effective date of the covered credit event.
       */
      effective: DateWire;
      status: "default_cash";
    }
  | {
      /**
       * Actual signed holder entitlement in the notional currency.
       */
      amount: Money;
      status: "cash";
    }
  | {
      /**
       * Signed holder exercise cash in the notional currency.
       */
      amount: Money;
      /**
       * Delivered trade, excluding separate option exercise cash.
       */
      cds: CreditDefaultSwap;
      status: "delivery";
    }
  | {
      /**
       * Signed holder exercise cash in the notional currency.
       */
      amount: Money;
      /**
       * Delivered index, excluding separate option exercise cash.
       */
      index: CdsIndex;
      status: "index_delivery";
    };
/**
 * Accrual-start convention for the synthetic underlying CDS used by CDSO.
 */
export type ProtectionStartConvention = "spot" | "forward";
/**
 * Mapping from lognormal exercise spreads to clean index or CDS values.
 * Both models resolve the legal strike and forward from dated CDS legs.
 */
export type CdsOptionSpreadModel = "dated" | "cdx_market";
/**
 * Typed CDS-option strike: forward-spread or clean-price convention.
 *
 * Wire format: externally tagged JSON — `{"spread": "0.0325"}` or
 * `{"clean_price_pct": "107.0"}` — with no bare-decimal fallback.
 */
export type CdsOptionStrike =
  | {
      spread: DecimalWire;
    }
  | {
      clean_price_pct: DecimalWire;
    };
/**
 * Lookback option type.
 */
export type LookbackType = "fixed_strike" | "floating_strike";
/**
 * Evidence of the outstanding claim, separate from the observation cutoff.
 */
export type VariancePayment =
  | {
      status: "unpaid";
    }
  | {
      /**
       * Effective date of the discharge.
       */
      date: DateWire;
      status: "discharged";
    }
  | {
      /**
       * Outstanding signed amount in the contractual settlement currency.
       */
      amount: Money;
      /**
       * Agreed date of payment for the residual amount.
       */
      due: DateWire;
      status: "residual";
    };
/**
 * Event state at the information cutoff on a scheduled observation date.
 */
export type VariancePhase = "before_close" | "unpublished" | "released";
/**
 * Methods for calculating realized variance from price series.
 */
export type RealizedVarMethod = "close_to_close" | "parkinson" | "garman_klass" | "rogers_satchell" | "yang_zhang";
/**
 * Value-date basis of the selected ordered FX quote.
 */
export type FxSpotBasis =
  | {
      type: "cash";
    }
  | {
      /**
       * Fixed value date of the spot quote.
       */
      date: DateWire;
      type: "value_date";
    };
/**
 * Official NDF fixing source/benchmark.
 *
 * NDF settlements reference official fixing rates published by central banks
 * or designated fixing bodies. Using the correct fixing source is critical
 * for proper settlement calculations.
 *
 * # Market Standards
 *
 * | Currency | Fixing Source | Publisher | Settlement |
 * |----------|---------------|-----------|------------|
 * | CNY | PBOC | People's Bank of China | USD T+2 |
 * | CNH | CNHFIX | Treasury Markets Association (HK) | USD T+2 |
 * | INR | RBI | Reserve Bank of India | USD T+2 |
 * | KRW | KFTC | Korea Financial Telecommunications | USD T+1 |
 * | BRL | PTAX | Banco Central do Brasil | USD T+2 |
 * | TWD | TAIFX | Taipei Forex Inc. | USD T+2 |
 * | PHP | PHP BVAL | Bankers Association of the Philippines | USD T+1 |
 * | IDR | JISDOR | Bank Indonesia | USD T+2 |
 * | MYR | BNM | Bank Negara Malaysia | USD T+2 |
 */
export type NdfFixingSource =
  "pboc" | "cnhfix" | "rbi" | "kftc" | "ptax" | "taifx" | "php_bval" | "jisdor" | "bnm" | "other";
/**
 * Non-Deliverable Forward (NDF) rate quote convention.
 *
 * Determines how fixing and contracted forward rates are expressed and settled.
 */
export type NdfQuoteConvention = "base_per_settlement" | "settlement_per_base";
/**
 * Settlement profile of the FX option.
 */
export type FxOptionDelivery =
  | {
      /**
       * Authoritative observed benchmark fixing at or after expiry (quote per base).
       */
      observed_fixing?: number | null;
      /**
       * Contractual payment date on or after expiry (defaults to `expiry` when omitted).
       */
      payment_date?: DateWire | null;
      /**
       * Explicit settlement disposition on or after the payment date.
       */
      payment_status?: PaymentDisposition | null;
      /**
       * Signed holder position with positive base notional.
       */
      position?: FxOptionPosition;
      type: "cash_at_expiry";
    }
  | {
      /**
       * Booked value date of both currency legs, on or after expiry.
       */
      date: DateWire;
      /**
       * Confirmed expiry outcome. The live option has no known outcome.
       */
      exercised?: boolean | null;
      /**
       * Explicit settlement disposition on or after the delivery date.
       */
      payment_status?: PaymentDisposition | null;
      /**
       * Signed holder position with positive base notional.
       */
      position: FxOptionPosition;
      type: "physical";
    };
/**
 * Holder direction of an FX option.
 */
export type FxOptionPosition = "long" | "short";
/**
 * Payout type for digital (binary) options.
 */
export type DigitalPayoutType = "cash_or_nothing" | "asset_or_nothing";
/**
 * Provenance-backed observation state for an FX barrier or touch monitoring window.
 */
export type FxBarrierObservation =
  | {
      /**
       * Information cutoff date through which elapsed observations are certified.
       */
      as_of: DateWire;
      /**
       * Authorized benchmark or market feed identifier (e.g. `"WMR-4PM"`, `"EBS"`).
       */
      benchmark: string;
      /**
       * Event phase or cut label (e.g. `"london_4pm"`, `"ny_10am"`, `"continuous"`).
       */
      cut: string;
      status: "not_breached";
    }
  | {
      /**
       * Authorized benchmark or market feed identifier.
       */
      benchmark: string;
      /**
       * Event phase or cut label.
       */
      cut: string;
      /**
       * Observed quote-per-base FX fixing that satisfied the barrier condition.
       */
      fixing: number;
      /**
       * First eligible date on which the barrier was touched (`S >= H` or `S <= H`).
       */
      hit_date: DateWire;
      status: "breached";
    };
/**
 * Touch type: one-touch (pays if barrier is hit) or no-touch (pays if not hit).
 */
export type TouchType = "one_touch" | "no_touch";
/**
 * Wing continuation policy outside the quoted strike strip during Carr-Madan replication.
 */
export type VarianceWingPolicy = "finite_strip" | "flat_black";
/**
 * Standard commodity market conventions by product type.
 *
 * Each variant provides market-standard defaults for settlement days and
 * business day convention. Use when constructing commodity forwards, options,
 * or swaps without explicitly specifying these parameters.
 */
export type CommodityConvention =
  "wti_crude" | "brent_crude" | "natural_gas" | "gold" | "silver" | "copper" | "agricultural" | "power";
/**
 * Settlement model at exercise for a commodity swaption.
 */
export type CommoditySwaptionSettlement = "swap_handoff" | "cash_closeout";
/**
 * Final-settlement price fixing rule for a linear commodity future: which
 * observations set the official settlement price and how they are averaged.
 * The cash/physical delivery method lives in `terms.settlement`.
 */
export type CommodityFutureFixing =
  | {
      /**
       * Date whose forward or realized price determines final settlement.
       */
      observation_date: DateWire;
      /**
       * Official observed price once the observation date has passed.
       */
      realized_price?: number | null;
      type: "single";
    }
  | {
      /**
       * Ordered, unique exchange observation dates.
       */
      fixing_dates: DateWire[];
      /**
       * Official prices already fixed, keyed by observation date.
       */
      past_fixings?: [DateWire, number][];
      type: "arithmetic_average";
    };
/**
 * Explicit live mark election for a listed commodity future.
 */
export type CommodityFutureMarkBasis = "observed_mark" | "curve_projection";
/**
 * Explicit live-mark source election for [`FxFuture`].
 *
 * Selecting a source never activates fallback to the other route
 * (`FX-LISTED-CONTRACTS` Clause 2).
 */
export type FxFutureMarkSource = "observed_mark" | "cip_proxy";
/**
 * Cliquet payoff aggregation type.
 */
export type CliquetPayoffType = "additive" | "multiplicative";
/**
 * Specifies how the range bounds are interpreted.
 */
export type BoundsType = "absolute" | "relative_to_initial_spot";
/**
 * Authorized historical state for a seasoned TARN.
 */
export type TarnState =
  | {
      /**
       * Ordered fixings covering the exact elapsed prefix of the schedule.
       */
      fixings: ObservedCouponFixing[];
      kind: "fixing_prefix";
    }
  | {
      kind: "snapshot";
      /**
       * Fixed coupons from the processed prefix that remain unpaid as of valuation.
       */
      pending_coupons?: PendingNoteCoupon[];
      /**
       * Number of leading coupon periods already fixed and processed.
       */
      processed_periods: number;
      /**
       * Remaining cumulative coupon entitlement fraction (`0 <= remaining_target <= target_coupon`).
       */
      remaining_target: DecimalWire;
      /**
       * Zero-based index of the period (`< processed_periods`) that triggered
       * early redemption, if the target was reached in the processed prefix.
       */
      triggered_period?: number | null;
    };
/**
 * Authorized historical state for a seasoned snowball or inverse-floater note.
 */
export type SnowballState =
  | {
      /**
       * Ordered fixings covering the exact elapsed prefix of the schedule.
       */
      fixings: ObservedCouponFixing[];
      kind: "fixing_prefix";
    }
  | {
      kind: "snapshot";
      /**
       * Last applied annual decimal coupon rate after `processed_periods`
       * (required for `SnowballVariant::Snowball`, omitted for `InverseFloater`).
       */
      last_applied_coupon?: DecimalWire | null;
      /**
       * Fixed coupons from the processed prefix that remain unpaid as of valuation.
       */
      pending_coupons?: PendingNoteCoupon[];
      /**
       * Number of leading coupon periods already fixed and processed.
       */
      processed_periods: number;
    };
/**
 * Snowball or inverse-floater variant carrying only its variant-specific terms.
 */
export type SnowballVariant =
  | {
      /**
       * Non-negative initial annual decimal coupon rate (`c_0`) seeding the first reset.
       */
      initial_coupon: DecimalWire;
      kind: "snowball";
    }
  | {
      /**
       * Positive annual decimal multiplier applied to the floating index fixing.
       */
      gearing: DecimalWire;
      kind: "inverse_floater";
    };
/**
 * Settlement timing for manufactured discrete dividends on an equity TRS.
 */
export type TrsDividendSettlement = "on_dividend_date" | "at_period_end";
/**
 * Type of fund event.
 */
export type FundEventKind = "contribution" | "distribution" | "proceeds";
/**
 * Catch-up mode for GP profit sharing.
 */
export type CatchUpMode = "full" | "partial";
/**
 * Waterfall allocation style.
 */
export type WaterfallStyle = "european" | "american";
/**
 * Individual tranche in the waterfall.
 */
export type PeFundWaterfallTranche =
  | "return_of_capital"
  | {
      preferred_irr: {
        /**
         * LP preferred-return hurdle as an annual decimal IRR (`0.08` = 8%),
         * compounded on the spec's `day_count`; must be finite and greater than -1.
         */
        hurdle_irr: number;
      };
    }
  | {
      catch_up: {
        /**
         * GP share of each catch-up dollar, in `[0, 1]`. In
         * [`CatchUpMode::Partial`] this caps the GP's take per dollar; in
         * [`CatchUpMode::Full`] the GP takes 100% of catch-up dollars and
         * this value is only the fallback target share when no promote tier
         * follows.
         */
        gp_share: number;
      };
    }
  | {
      promote_tier: {
        /**
         * GP share of each split dollar, in `[0, 1]`; must sum to 1 with
         * `lp_share`.
         */
        gp_share: number;
        /**
         * Annual decimal IRR hurdle (`0.12` = 12%) the LP must reach (at
         * 100% payout) before this tier's split activates; must be finite and greater than -1.
         */
        hurdle_irr: number;
        /**
         * LP share of each split dollar, in `[0, 1]`; must sum to 1 with
         * `gp_share`.
         */
        lp_share: number;
      };
    };
/**
 * Broad property classification for reporting / tagging.
 */
export type RealEstatePropertyType =
  "office" | "multifamily" | "retail" | "industrial" | "hospitality" | "mixed_use" | "other";
/**
 * Valuation method for a real estate asset.
 */
export type RealEstateValuationMethod = "dcf" | "direct_cap";
/**
 * Timing election for the dates of the explicit FCFF projection.
 */
export type ForecastTiming =
  | {
      kind: "dated_receipts";
    }
  | {
      kind: "midpoints";
      /**
       * Actual start date for each forecast period, aligned to its authored
       * flow end date. A forward stub begins on the valuation date.
       */
      period_starts: DateWire[];
    };
/**
 * Terminal value calculation method for DCF.
 */
export type TerminalValueSpec =
  | {
      /**
       * Perpetual stable growth rate as an annual decimal (e.g., 0.02 for
       * 2%). Must be < WACC.
       */
      stable_growth_rate: number;
      type: "gordon_growth";
      [k: string]: unknown;
    }
  | {
      /**
       * Multiple to apply (e.g., 10.0 for 10x EBITDA)
       */
      multiple: number;
      /**
       * Terminal metric in major currency units (for example, EBITDA).
       * Required for standalone pricing. A statement DCF can resolve it from a metric node.
       */
      terminal_metric?: number | null;
      type: "exit_multiple";
      [k: string]: unknown;
    }
  | {
      /**
       * Half-life of the growth fade in years (e.g., 5.0).
       */
      half_life_years: number;
      /**
       * Initial high growth rate (e.g., 0.15 for 15%).
       */
      high_growth_rate: number;
      /**
       * Long-run stable growth rate (e.g., 0.03 for 3%). Must be < WACC.
       */
      stable_growth_rate: number;
      type: "h_model";
      [k: string]: unknown;
    };
/**
 * Authoritative lifecycle outcome of elapsed issuer call dates.
 *
 * Elapsed call dates are never silently ignored: once an eligible call date
 * falls on or before valuation, the contract must explicitly record either
 * non-exercise through that date or the exercised call date and settlement.
 */
export type IssuerCallState =
  | {
      status: "not_called";
      /**
       * Latest date through which non-exercise of eligible call dates is certified.
       */
      through_date: DateWire;
    }
  | {
      /**
       * Eligible call date on which the issuer exercised.
       */
      call_date: DateWire;
      /**
       * Actual settlement date of the call redemption and accrued coupon.
       * Defaults to `call_date` (same-node settlement) when omitted.
       */
      settlement_date?: DateWire | null;
      status: "called";
    };
export type RepoDayCountWire = "act_360" | "act_365f";
/**
 * Which notes an assumed call redeems.
 */
export type CallScope =
  | "deal"
  | {
      tranche: string;
    };
/**
 * How defaulted collateral enters the OC numerator until its recovery cash
 * arrives.
 */
export type DefaultedValuation =
  | "recovery"
  | {
      market_value: {
        /**
         * Percent of defaulted par carried (`40.0` = 40%).
         */
        pct: number;
        [k: string]: unknown;
      };
    };
/**
 * What a failing coverage test does with the interest it diverts.
 */
export type CoverageTestAction = "pay_down_senior" | "reinvest";
/**
 * Type of coverage test (simplified to OC/IC only)
 */
export type CoverageTestType = "oc" | "ic" | "borrowing_base";
/**
 * Where the template places a coverage test tier.
 */
export type CoveragePlacement =
  | {
      kind: "after_tranche";
      /**
       * Tranche whose interest tier the test follows.
       */
      tranche_id: string;
    }
  | {
      kind: "after_junior_fees";
    };
/**
 * Notional a hedge swap's flows are scaled to each period.
 */
export type SwapNotional =
  | "contractual"
  | {
      tranche_par: string;
    }
  | "pool_par";
/**
 * Where a hedge swap's net payments rank in the waterfall.
 */
export type SwapPriority = "senior_fee" | "junior_fee";
/**
 * How collateral losses reach the note balances.
 *
 * Realized net loss (`default × (1 − recovery)`) is always tracked for the
 * cumulative-loss triggers; this policy decides whether it also reduces the
 * notes' outstanding principal before legal final.
 *
 * | Policy | Market | Note balances | Loss realized |
 * |---|---|---|---|
 * | `WriteDown` | RMBS, CMBS | reduced junior-first at each default | at default |
 * | `ParPreserving` | CLO, CBO, ABS, cards | carried at par; OC tests and the residual absorb losses | unpaid principal at legal final / liquidation |
 *
 * Under `ParPreserving` a subordinated note keeps accruing its full coupon
 * ahead of the residual holder; the OC numerator carries each defaulted
 * asset at its modeled recovery value until the recovery cash arrives.
 */
export type LossAllocationPolicy = "write_down" | "par_preserving";
/**
 * When a collateral loss is booked: at default (expected net loss, the
 * INTEX/Moody's Analytics convention for corporate collateral) or when the
 * defaulted loan liquidates and its recovery settles (mortgage servicing
 * convention, where the realized loss is known only at liquidation).
 *
 * The timing drives every cumulative-loss quantity: note write-downs under
 * [`LossAllocationPolicy::WriteDown`], the step-down and early-amortization
 * loss triggers and the excess-spread trap. The OC tests carry defaulted
 * collateral at its recovery value from the default date under both.
 */
export type LossRecognition = "at_default" | "at_liquidation";
/**
 * Consequences when triggers are breached
 */
export type TriggerConsequence =
  "divert_cash_flow" | "trap_excess_spread" | "accelerate_amortization" | "stop_reinvestment";
/**
 * Tranche seniority levels
 */
export type TrancheSeniority = "senior" | "mezzanine" | "subordinated" | "equity";
/**
 * Collection account(s) a waterfall tier draws on.
 *
 * Interest and principal proceeds are separate accounts in the executor.
 * A tier normally draws on the account matching its [`PaymentType`]; a
 * `Fee` or `Interest` tier may instead be allowed to top up from principal
 * proceeds (the CLO principal-waterfall convention that senior fees and
 * senior note interest shortfalls are paid from principal before any note
 * is redeemed). Cash taken from principal this way is reported as
 * [`WaterfallDistribution::principal_used_for_interest`].
 */
export type FundingSource = "interest" | "principal" | "interest_then_principal";
/**
 * Payment type classification
 */
export type PaymentType = "fee" | "interest" | "principal" | "residual" | "coverage_test";
/**
 * How to calculate payment amount
 */
export type PaymentCalculation =
  | {
      fixed_amount: {
        /**
         * Amount.
         */
        amount: Money;
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
      };
    }
  | {
      percentage_of_collateral: {
        /**
         * Annualized.
         */
        annualized: boolean;
        /**
         * Day count convention for annualization.
         */
        day_count?: DayCount | null;
        /**
         * Rate.
         */
        rate: number;
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
      };
    }
  | {
      percentage_of_special_serviced: {
        /**
         * Annualized.
         */
        annualized: boolean;
        /**
         * Day count convention for annualization.
         */
        day_count?: DayCount | null;
        /**
         * Rate.
         */
        rate: number;
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
      };
    }
  | {
      tranche_interest: {
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
        /**
         * Tranche id.
         */
        tranche_id: string;
      };
    }
  | {
      tranche_principal: {
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
        /**
         * Balance the regular principal pass amortizes the tranche down to;
         * `None` pays it in full. A coverage-test cure diversion at an earlier
         * position pays toward zero and counts toward this target, so the
         * regular pass only completes the remaining distance to it.
         */
        target_balance?: Money | null;
        /**
         * Tranche id.
         */
        tranche_id: string;
      };
    }
  | "residual_cash"
  | {
      reserve_replenishment: {
        /**
         * Target reserve balance the account should be replenished to.
         */
        target_balance: Money;
      };
    }
  | {
      capped_tranche_interest: {
        /**
         * Cap on the annualized coupon rate (decimal, e.g. `0.03` = 3%).
         */
        cap_rate: number;
        /**
         * Rounding convention.
         */
        rounding?: RoundingConvention | null;
        /**
         * Tranche id.
         */
        tranche_id: string;
      };
    }
  | {
      net_wac_carryover: {
        /**
         * Carryover balance outstanding at the period's opening.
         */
        amount: Money;
        /**
         * Tranche id.
         */
        tranche_id: string;
      };
    }
  | {
      incentive_fee: {
        /**
         * Equity IRR hurdle as an annual decimal.
         */
        hurdle_irr: number;
        /**
         * Share of the residual paid once the hurdle is met, in `[0, 1]`.
         */
        share: number;
      };
    };
/**
 * Rounding convention for payments
 */
export type RoundingConvention = "nearest" | "floor" | "ceiling";
/**
 * Recipient of waterfall payments
 */
export type RecipientType =
  | {
      service_provider: string;
    }
  | {
      manager_fee: ManagementFeeType;
    }
  | {
      tranche: string;
    }
  | "equity"
  | {
      reserve_account: string;
    };
/**
 * Type of management fee
 */
export type ManagementFeeType = "senior" | "subordinated" | "incentive";
/**
 * Target balance of the deal reserve account, re-evaluated every period.
 */
export type ReserveTarget =
  | {
      fixed: Money;
    }
  | {
      fraction_of_current: number;
    }
  | {
      fraction_of_original: number;
    }
  | {
      /**
       * @minItems 2
       * @maxItems 2
       */
      max: [ReserveTarget, ReserveTarget];
    };
/**
 * How a shifting-interest schedule value is read.
 */
export type ShiftMode = "shift_of_subordinate" | "senior_share";
/**
 * A single step-down performance trigger.
 *
 * Each variant is a per-period *health check* the deal must pass (in addition
 * to seasoning past the step-down date) for principal to switch to pro-rata.
 * All configured triggers must pass simultaneously; while any is breached the
 * deal reverts to sequential, so the switch is re-evaluated every period.
 *
 * Conventions (all evaluated on *current* balances each period):
 * - cumulative loss is a fraction of the *original* pool balance;
 * - the OC ratio is `current pool balance ÷ rated (non-equity) note balance`;
 * - credit enhancement is the senior cushion `(pool − senior note) ÷ pool`,
 *   where the senior note is the tranche with the lowest `payment_priority`.
 *   `TrancheStructure` gives every tranche a distinct priority, so for
 *   same-seniority senior classes (e.g. A-1/A-2) this is the first one in
 *   input order: A-1 is subtracted and A-2, ranked behind it, is not.
 *
 * `MaxDelinquency` reads the delinquent share of the pool, which is zero
 * unless the deal carries a `credit_model.delinquency` model.
 */
export type StepDownTrigger =
  | {
      max_cumulative_loss: number;
    }
  | {
      min_oc_ratio: number;
    }
  | {
      min_credit_enhancement: number;
    }
  | {
      max_delinquency: number;
    };
/**
 * Financing instruments supported by levered real-estate valuation and metrics.
 */
export type RealEstateFinancing =
  | {
      spec: Bond;
      type: "bond";
    }
  | {
      spec: TermLoan;
      type: "term_loan";
    }
  | {
      spec: RevolvingCredit;
      type: "revolving_credit";
    }
  | {
      spec: Repo;
      type: "repo";
    };
/**
 * Rule controlling when dynamic quantities may be explicitly recalculated.
 */
export type RebalanceRule =
  | {
      kind: "manual";
    }
  | {
      /**
       * Strictly increasing dates on which the new state becomes eligible.
       */
      dates: DateWire[];
      kind: "dates";
    }
  | {
      /**
       * Business-day adjustment applied to each generated date.
       */
      business_day_convention: BusinessDayConvention;
      /**
       * Registered holiday-calendar identifier.
       */
      calendar_id: string;
      /**
       * Optional final unadjusted schedule date.
       */
      end?: DateWire | null;
      /**
       * Rebalance cadence as a tenor (for example `1D`, `1W`, `1M`, `3M`).
       */
      frequency: Tenor;
      kind: "calendar";
      /**
       * Unadjusted schedule start.
       */
      start: DateWire;
    };
/**
 * Policy used to resolve signed leg quantities at initialization or rebalance.
 *
 * Each variant consumes the signed `score` on [`CompositeLegSpec`] as either
 * the quantity itself or a target score. Resolution happens only in
 * [`CompositeSpec::initialize`] / [`CompositeSpec::initialize_fixed`] or
 * [`CompositeInstrument::rebalance`].
 *
 * [`CompositeSpec::initialize`]: crate::instruments::composite::CompositeSpec::initialize
 * [`CompositeSpec::initialize_fixed`]: crate::instruments::composite::CompositeSpec::initialize_fixed
 * [`CompositeInstrument::rebalance`]: crate::instruments::composite::CompositeInstrument::rebalance
 *
 * # Formulas
 *
 * Let `w_i` be the leg score, `G` a positive reporting-currency gross
 * notional, `N_i` the absolute unit notional, `m_i` the unit metric, `s_i`
 * the (optionally neutralized) score, and `σ_i` annualized unit-P&L
 * volatility. With an anchor quantity `q_a`:
 *
 * ```text
 * FixedQuantity:     q_i = w_i
 * NotionalWeighted:  q_i = sign(w_i) · G · |w_i| / Σ|w| / N_i
 * MetricWeighted:    q_i = (s_i / s_a) · (q_a · m_a) / m_i
 * VolatilityWeighted:q_i = (w_i / w_a) · q_a · σ_a / σ_i
 * ```
 *
 * Neutralization rescales positive scores to sum to `+1` and negative scores
 * to sum to `-1` before metric weighting. User-defined expressions replace
 * these closed forms and must return a finite non-zero quantity per leg.
 *
 * # References
 *
 * - DV01-neutral and duration-weighted curve trades:
 *   `docs/REFERENCES.md#tuckman-serrat-fixed-income`
 */
export type WeightingMethod =
  | {
      kind: "fixed_quantity";
    }
  | {
      /**
       * Positive gross notional in the composite reporting currency.
       */
      gross_notional: Money;
      kind: "notional_weighted";
    }
  | {
      /**
       * Leg whose resolved quantity fixes the overall scale.
       */
      anchor_leg_id: Id;
      /**
       * Non-zero signed quantity assigned to the anchor leg.
       */
      anchor_quantity: number;
      kind: "metric_weighted";
      /**
       * Metric used as the weighting measure, such as `dv01` or `delta`.
       */
      metric: MetricId;
      /**
       * Whether positive and negative scores are normalized to `+1` and `-1`.
       */
      neutralize: boolean;
    }
  | {
      /**
       * Leg whose resolved quantity fixes the overall scale.
       */
      anchor_leg_id: Id;
      /**
       * Non-zero signed quantity assigned to the anchor leg.
       */
      anchor_quantity: number;
      /**
       * Positive periods-per-year factor used to annualize sample volatility.
       */
      annualization_factor: number;
      kind: "volatility_weighted";
      /**
       * Maximum number of most-recent P&L observations used.
       */
      lookback: number;
      /**
       * Minimum P&L observations required for every active leg.
       */
      min_observations: number;
    }
  | {
      /**
       * Positive periods-per-year factor used to annualize the
       * `leg.{id}.volatility` column (for example `252.0` for daily history).
       */
      annualization_factor: number;
      kind: "user_defined";
      /**
       * One scalar expression per leg, keyed by instrument identifier.
       *
       * Available columns: `as_of_days`, `leg.{id}.score`,
       * `leg.{id}.value`, `leg.{id}.fx_rate`, optional `leg.{id}.notional`,
       * `leg.{id}.metric.{metric}` for each required metric, and
       * `leg.{id}.volatility` when history has at least three observations
       * (annualized with `sqrt(annualization_factor)`). `leg.{id}.notional`
       * is the signed reporting-currency notional.
       */
      quantity_expressions: {
        [k: string]: Expr;
      };
      /**
       * Metrics populated into the expression context for every leg.
       */
      required_metrics: MetricId[];
    };
/**
 * Strongly-typed metric identifier.
 *
 * Provides compile-time validation, autocomplete support, and safe refactoring
 * when metric names change. Covers bond, IRS, deposit, and risk metrics.
 *
 * See unit tests and `examples/` for usage.
 */
export type MetricId = string;
/**
 * The core expression node types.
 *
 * Deserialization is strict (`deny_unknown_fields`): unknown fields inside
 * struct variants (`CsRef`, `BinOp`, `UnaryOp`, `IfThenElse`) are rejected.
 */
export type ExprNode =
  | {
      column: string;
    }
  | {
      cs_ref: {
        /**
         * Capital-structure component.
         */
        component: string;
        /**
         * Instrument id or `total`.
         */
        instrument_or_total: string;
      };
    }
  | {
      literal: number;
    }
  | {
      money_literal: Money;
    }
  | {
      /**
       * @minItems 2
       * @maxItems 2
       */
      call: [Function, Expr[]];
    }
  | {
      bin_op: {
        /**
         * Left operand
         */
        left: Expr;
        /**
         * Operator
         */
        op: BinOp;
        /**
         * Right operand
         */
        right: Expr;
      };
    }
  | {
      unary_op: {
        /**
         * Operator
         */
        op: UnaryOp;
        /**
         * Operand
         */
        operand: Expr;
      };
    }
  | {
      if_then_else: {
        /**
         * Condition expression
         */
        condition: Expr;
        /**
         * Else branch
         */
        else_expr: Expr;
        /**
         * Then branch
         */
        then_expr: Expr;
      };
    };
/**
 * Built-in function identifiers.
 */
export type Function =
  | "lag"
  | "diff"
  | "pct_change"
  | "cum_sum"
  | "cum_prod"
  | "cum_min"
  | "cum_max"
  | "rolling_mean"
  | "rolling_sum"
  | "ewm_mean"
  | "std"
  | "var"
  | "median"
  | "rolling_std"
  | "rolling_var"
  | "rolling_median"
  | "shift"
  | "rank"
  | "quantile"
  | "rolling_min"
  | "rolling_max"
  | "rolling_count"
  | "ewm_std"
  | "ewm_var"
  | "sum"
  | "mean"
  | "annualize"
  | "annualize_rate"
  | "ttm"
  | "ytd"
  | "qtd"
  | "fiscal_ytd"
  | "coalesce"
  | "ratio"
  | "min"
  | "max"
  | "abs"
  | "sign"
  | "growth_rate"
  | "pow"
  | "round"
  | "floor"
  | "ceil"
  | "ln"
  | "exp"
  | "log10"
  | "sqrt"
  | "clamp"
  | "is_missing";
/**
 * Binary operators for expressions.
 */
export type BinOp = "add" | "sub" | "mul" | "div" | "mod" | "eq" | "ne" | "lt" | "le" | "gt" | "ge" | "and" | "or";
/**
 * Unary operators for expressions.
 */
export type UnaryOp = "neg" | "not";
/**
 * Type of asset in the basket
 */
export type BasketAssetType = "equity" | "bond" | "etf" | "cash" | "commodity" | "derivative";
/**
 * Mutually exclusive per-basket-unit sizing mode for a constituent.
 */
export type ConstituentSizing =
  | {
      kind: "weight";
      value: number;
    }
  | {
      kind: "units";
      value: number;
    };
/**
 * Operating expense accrued at the basket's valuation cut.
 */
export type BasketExpense =
  | {
      type: "none";
    }
  | {
      /**
       * Nonnegative accrued cash per basket unit in the reporting currency.
       */
      amount: Money;
      type: "accrued";
    };
/**
 * OLS β shrinkage rule.
 */
export type BetaShrinkage =
  | "none"
  | {
      toward_one: {
        /**
         * Shrinkage weight in `[0, 1]`.
         */
        alpha: number;
      };
    };
/**
 * How a published loading was selected.
 */
export type BetaSource = "fitted" | "elected" | "folded" | "unit_proxy" | "supplied";
/**
 * What a bootstrap resamples from its historical series.
 */
export type ForecastBootstrapMode = "growth" | "diff";
/**
 * Direction of inequality for numeric covenants.
 */
export type BoundKind = "at_most" | "at_least";
/**
 * Reason a forecast entry appears in `BatchCovenantForecast::breaches`.
 */
export type BreachInclusionReason = "base_case_breach" | "probability_alert";
/**
 * How bucket factor means are weighted across issuers in the bucket.
 *
 * DTS (duration-times-spread) is the desk-standard credit-factor weight
 * (Ben Dor / Barclays): it avoids overweighting tight or short-duration
 * names. Position risk exposure remains `β × CS01`; DTS does not replace
 * CS01. [`BucketWeighting::Equal`] is the opt-out for tests and simple
 * equally-weighted books.
 *
 * The historical peel weights each date by **contemporaneous** DTS
 * (`SD × begin-of-period spread` in Returns space, `SD × same-date spread`
 * in Levels space), so no as-of information enters historical factor
 * construction. The anchor peel and decomposition use the as-of / current
 * cross-section DTS. Spread durations are a single per-issuer value across
 * the window; duration drift within the window is a documented
 * simplification.
 */
export type BucketWeighting = "equal" | "dts";
/**
 * Tagged enum describing any built-in check in a serializable form.
 *
 * Each variant wraps its check struct, so the struct is the single schema;
 * the JSON shape is the struct's fields plus a `type` tag. Convert into a
 * boxed [`Check`] via [`BuiltinCheckSpec::to_check`].
 */
export type BuiltinCheckSpec =
  | (BalanceSheetArticulation & {
      type: "balance_sheet_articulation";
      [k: string]: unknown;
    })
  | (RetainedEarningsReconciliation & {
      type: "retained_earnings_reconciliation";
      [k: string]: unknown;
    })
  | (CashReconciliation & {
      type: "cash_reconciliation";
      [k: string]: unknown;
    })
  | (MissingValueCheck & {
      type: "missing_value";
      [k: string]: unknown;
    })
  | (SignConventionCheck & {
      type: "sign_convention";
      [k: string]: unknown;
    })
  | (NonFiniteCheck & {
      type: "non_finite";
      [k: string]: unknown;
    });
/**
 * Declared sign convention for a flow / magnitude input to a reconciliation
 * check.
 *
 * Each reconciliation declares its input expectation so callers can
 * validate data at construction time rather than at P&L
 * reconciliation. Previously each reconciliation embedded its sign
 * assumptions implicitly (e.g. `CapexReconciliation` expected
 * `capex_cf` to be a positive magnitude while INVARIANTS.md §3
 * documented the CFS convention as negative), which produced silent
 * cross-check failures on any model that used the other convention.
 *
 * # Variants
 *
 * * [`Self::MagnitudePositive`] — the value is a non-negative magnitude;
 *   direction (inflow vs outflow) is encoded in the reconciliation's
 *   formula via `+` / `-` operators. Used by capex, depreciation,
 *   dividends, and disposal magnitudes across the cross-statement
 *   reconciliations.
 * * [`Self::InflowPositive`] — the value is a signed flow where positive
 *   means "inflow" / "addition" and negative means "outflow" /
 *   "reduction". Used by `total_cash_flow` in `CashReconciliation` and
 *   `net_income` in `RetainedEarningsReconciliation`.
 */
export type SignConventionPolicy = "magnitude_positive" | "inflow_positive";
/**
 * Scope that determines which periods a check applies to.
 */
export type PeriodScope = "all_periods" | "actuals_only" | "forecast_only";
/**
 * The nodes a validity check covers: every modeled node, selected
 * explicitly, or a named list.
 *
 * The JSON form is the string `"all"` or an array of node identifiers.
 */
export type NodeSelection = AllNodes | Id[];
/**
 * Units for the bump magnitude. These control normalization to fraction or factor.
 */
export type BumpUnits = "rate_bp" | "percent" | "fraction" | "factor";
/**
 * Absolute short-rate volatility per square root ACT/365F model year.
 */
export type CapFloorHullWhiteVolatility =
  | {
      scalar: number;
    }
  | {
      piecewise: PiecewiseConstantCurve;
    }
  | {
      dated: {
        /**
         * Ordered effective dates beginning at the fit origin.
         */
        dates: DateWire[];
        /**
         * Absolute annual short-rate volatilities, one per date. The last extends flat.
         */
        values: number[];
      };
    };
/**
 * How capital-structure totals are converted into the reporting currency.
 *
 * Period-close conversion is the only supported policy. It must still be
 * chosen explicitly before instruments of more than one currency are
 * consolidated.
 */
export type CapitalFxPolicy = "period_end";
/**
 * Typed value carried by covenant thresholds, observations, and headroom.
 *
 * The three wire representations are disjoint JSON tokens:
 * - `Money`: JSON object `{"amount": "<decimal>", "currency": "<ISO>"}`
 * - `Decimal`: JSON string `"<decimal>"` (exact via [`finstack_quant_core::wire::DecimalWire`])
 * - `Scalar`: finite JSON number (ratios in turns, fractions, or dimensionless scalars)
 */
export type CovenantValue = Money | DecimalWire | number;
/**
 * Consequence of a covenant breach.
 */
export type CovenantConsequence =
  | {
      kind: "default";
    }
  | {
      /**
       * Exact non-negative increase in basis points (for example `"200"` or `"12.5"`).
       */
      bp_increase: DecimalWire;
      kind: "rate_increase";
    }
  | {
      kind: "cash_sweep";
      /**
       * Exact decimal fraction of excess cash flow to sweep, in `[0, 1]`.
       */
      sweep_fraction: DecimalWire;
    }
  | {
      kind: "block_distributions";
    }
  | {
      /**
       * Non-blank description of the collateral requirement.
       */
      description: string;
      kind: "require_collateral";
    }
  | {
      kind: "accelerate_maturity";
      /**
       * New accelerated maturity date; must be `>= execution_date` and earlier than current maturity.
       */
      new_maturity: DateWire;
    }
  | {
      kind: "draw_stop";
    }
  | {
      kind: "cash_trap";
      /**
       * Optional reserve account ID in a waterfall; falls back to retained cash when omitted.
       */
      reserve_id?: string | null;
      /**
       * Explicit exact fraction of distributable cash to trap, in `(0, 1]`.
       */
      trap_fraction: DecimalWire;
    };
/**
 * Outcome of attempting one captured consequence action against a target.
 */
export type ConsequenceApplicationOutcome = "applied" | "deferred_missing_input" | "failed";
/**
 * Basis under which a breach episode was cured.
 */
export type CureBasis = "numerical_recovery" | "documented_cure";
/**
 * Cure rule captured immutably when a breach episode opens.
 */
export type CureRule =
  | {
      kind: "no_cure_period";
    }
  | {
      /**
       * Captured non-negative cure period in calendar days.
       */
      cure_period_days: number;
      /**
       * Inclusive last date on which numerical recovery cures the episode.
       */
      deadline: DateWire;
      kind: "numerical_recovery";
    };
/**
 * Reason a built-in ratio covenant could not be meaningfully assessed.
 */
export type IndeterminateReason =
  "non_positive_denominator" | "negative_gross_leverage" | "negative_gross_leverage_and_non_positive_denominator";
/**
 * Whether a covenant is tested periodically or only upon an action.
 */
export type CovenantScope = "maintenance" | "incurrence";
/**
 * Source that produced the effective covenant threshold on a test date.
 */
export type ThresholdSource = "static" | "schedule" | "amendment";
/**
 * Payment priority levels in the waterfall.
 */
export type PaymentPriority =
  | "fees"
  | "interest"
  | "amortization"
  | "reserve"
  | "mandatory_prepayment"
  | "voluntary_prepayment"
  | "sweep"
  | "equity";
/**
 * What moved a facility's pricing.
 */
export type LoanPricingSource = "pricing_grid" | "default_interest" | "covenant";
/**
 * Whether a refinancing happened, and why not.
 */
export type RefinancingStatus =
  "issued" | "gate_failed" | "gate_unavailable" | "maximum_too_small" | "not_callable" | "nothing_to_retire";
/**
 * Comparable units of an elected statement observation bound to a covenant metric.
 */
export type CovenantStatementUnit =
  | {
      kind: "ratio";
    }
  | {
      /**
       * Expected consistent ISO reporting currency.
       */
      currency: Currency;
      kind: "money";
    };
/**
 * Resolution rule when multiple active episodes emit `AccelerateMaturity`.
 */
export type MaturityConflictRule = "earliest_date" | "reject_conflict";
/**
 * Resolution rule when multiple active episodes emit `CashSweep` or `CashTrap`.
 */
export type SweepConflictRule = "max_fraction" | "reject_conflict";
/**
 * Resolution rule when multiple active episodes emit `RateIncrease`.
 */
export type RateConflictRule = "cumulative" | "max_rate" | "reject_conflict";
/**
 * The facilities a prepayment may repay.
 *
 * Eligibility is elected, never implied: either every eligible facility of
 * the structure (its term loans and revolvers), or the named ones.
 */
export type FacilitySelection =
  | "all_eligible"
  | {
      named: string[];
    };
/**
 * Type of financial, monetary, basket, custom, or qualitative covenant.
 */
export type CovenantType =
  | {
      kind: "max_debt_to_ebitda";
      /**
       * Maximum allowed ratio in turns.
       */
      threshold: number;
    }
  | {
      kind: "min_interest_coverage";
      /**
       * Minimum required ratio in turns.
       */
      threshold: number;
    }
  | {
      kind: "min_fixed_charge_coverage";
      /**
       * Minimum required coverage in turns.
       */
      threshold: number;
    }
  | {
      kind: "max_total_leverage";
      /**
       * Maximum allowed leverage in turns.
       */
      threshold: number;
    }
  | {
      kind: "max_senior_leverage";
      /**
       * Maximum allowed senior leverage in turns.
       */
      threshold: number;
    }
  | {
      kind: "min_asset_coverage";
      /**
       * Minimum required coverage in turns.
       */
      threshold: number;
    }
  | {
      kind: "negative";
      /**
       * Non-blank description of the restriction.
       */
      restriction: string;
    }
  | {
      kind: "affirmative";
      /**
       * Non-blank description of the requirement.
       */
      requirement: string;
    }
  | {
      kind: "custom";
      /**
       * Non-blank name of the custom metric.
       */
      metric: string;
      /**
       * Threshold test (maximum or minimum).
       */
      test: ThresholdTest;
    }
  | {
      kind: "basket";
      /**
       * Maximum allowed utilization (exact `Decimal`/`Money` or finite non-negative scalar).
       */
      limit: CovenantValue;
      /**
       * Non-blank basket identifier.
       */
      name: string;
    }
  | {
      kind: "min_dscr";
      /**
       * Minimum required coverage in turns.
       */
      threshold: number;
    }
  | {
      kind: "max_net_debt_to_ebitda";
      /**
       * Maximum allowed ratio in turns.
       */
      threshold: number;
    }
  | {
      kind: "max_capex";
      /**
       * Maximum allowed capex amount (`Money` or `Decimal`).
       */
      threshold: CovenantValue;
    }
  | {
      kind: "min_liquidity";
      /**
       * Minimum required liquidity (`Money` or `Decimal`).
       */
      threshold: CovenantValue;
    }
  | {
      kind: "max_ltv";
      /**
       * Maximum allowed LTV ratio (decimal fraction).
       */
      threshold: number;
    }
  | {
      kind: "min_debt_yield";
      /**
       * Minimum required debt yield (decimal fraction).
       */
      threshold: number;
    };
/**
 * Threshold test direction and typed bound.
 */
export type ThresholdTest =
  | {
      kind: "maximum";
      value: CovenantValue;
    }
  | {
      kind: "minimum";
      value: CovenantValue;
    };
/**
 * Policy electing how invalid ratio domains are reported.
 */
export type IndeterminatePolicy = "indeterminate" | "contractual_breach";
/**
 * Piecewise-constant threshold schedule for covenants.
 *
 * Entries are stored sorted by date ascending and must all share the same
 * [`CovenantValue`] domain and currency. If no entry applies on a test date,
 * [`ThresholdSchedule::threshold_for`] returns `None`.
 */
export type ThresholdSchedule = [DateWire, CovenantValue][];
/**
 * Instruments supported by company financial statement capital structures.
 *
 * This intentionally smaller union keeps the financial statement schema
 * focused on debt and its common interest-rate hedges. The payloads are
 * converted to the canonical valuations registry only when a model is
 * evaluated.
 */
export type FinancialStatementInstrument =
  | {
      spec: Bond;
      type: "bond";
    }
  | {
      spec: ConvertibleBond;
      type: "convertible_bond";
    }
  | {
      spec: RevolvingCredit;
      type: "revolving_credit";
    }
  | {
      spec: TermLoan;
      type: "term_loan";
    }
  | {
      spec: InterestRateSwap;
      type: "interest_rate_swap";
    }
  | {
      spec: CapFloor;
      type: "cap_floor";
    }
  | {
      spec: Swaption;
      type: "swaption";
    };
/**
 * Pricing when the metric of a [`PricingGridSpec`] has no value.
 */
export type MissingMetric = "error" | "highest_tier";
/**
 * Limit of a [`RefinancingGate`]. A metric exactly on the limit passes.
 */
export type RefinancingLimit =
  | {
      at_most: number;
    }
  | {
      at_least: number;
    };
/**
 * What a prepayment costs the borrower.
 */
export type PrepaymentPrice = "at_par" | "call_schedule";
/**
 * One elected deduction from, or credit to, the excess-cash-flow measure.
 */
export type EcfTerm =
  | {
      /**
       * Node id or formula.
       */
      expression: string;
      type: "input";
    }
  | {
      type: "paid_cash_interest";
    }
  | {
      type: "paid_fees";
    }
  | {
      type: "paid_scheduled_principal";
    }
  | {
      type: "paid_voluntary_prepayment";
    };
/**
 * Trigger condition for an inline reserve cash trap.
 */
export type CashTrapTrigger =
  | {
      /**
       * Pre-waterfall CFADS/cash-measure node or formula in the waterfall currency.
       */
      cash_measure: string;
      /**
       * Minimum DSCR required to keep distributions open (positive finite turns).
       */
      threshold: number;
      type: "min_paid_dscr";
    }
  | {
      /**
       * Strict Boolean DSL expression (may not read same-period `cs.*`).
       */
      condition: string;
      type: "expression";
    };
/**
 * Target balance rule for a waterfall reserve account (such as a DSRA).
 */
export type ReserveTargetSpec =
  | {
      /**
       * Non-negative target amount.
       */
      amount: Money;
      type: "fixed";
    }
  | {
      /**
       * Node id or formula evaluating to a non-negative amount in waterfall currency.
       */
      expression: string;
      type: "expression";
    }
  | {
      /**
       * Number of months of scheduled debt service to hold (e.g. `6` for a 6-month DSRA).
       */
      months: number;
      type: "months_of_debt_service";
    };
/**
 * Typed reason for a capital-structure evaluation warning.
 */
export type CapitalStructureWarning =
  | {
      /**
       * Negative amount that was floored, in the waterfall currency.
       */
      amount: number;
      kind: "negative_available_cash_floored";
      /**
       * Statement node supplying the available-cash amount.
       */
      node_id: string;
      [k: string]: unknown;
    }
  | {
      /**
       * Unpaid amount in the waterfall currency.
       */
      amount: number;
      /**
       * Instrument carrying the unpaid claim forward.
       */
      instrument_id: string;
      kind: "interest_shortfall";
      [k: string]: unknown;
    }
  | {
      /**
       * Unpaid amount in the waterfall currency.
       */
      amount: number;
      /**
       * Instrument carrying the unpaid claim forward.
       */
      instrument_id: string;
      kind: "fee_shortfall";
      [k: string]: unknown;
    }
  | {
      /**
       * Unpaid amount in the waterfall currency.
       */
      amount: number;
      /**
       * Instrument carrying the unpaid claim forward.
       */
      instrument_id: string;
      kind: "principal_shortfall";
      [k: string]: unknown;
    }
  | {
      /**
       * Blocked cash amount in the waterfall currency (retained or swept).
       */
      amount: number;
      kind: "distribution_blocked";
      [k: string]: unknown;
    }
  | {
      kind: "revolver_exhausted";
      /**
       * Remaining uncovered cash deficit in the waterfall currency.
       */
      shortfall: number;
      [k: string]: unknown;
    };
/**
 * Physical trajectory membership policy.
 */
export type PathMode = "all" | "sample";
/**
 * Which value source produced a statement cell (one node in one period).
 *
 * The evaluator resolves every unmasked cell by the precedence
 * `Value > Forecast > Formula`. The selected source is recorded on the cell,
 * including when that source's result is unavailable.
 */
export type CellSource = "value" | "forecast" | "formula";
/**
 * Whether a cell has a value, and if not, which kind of absence it is.
 */
export type CellStatus = "value" | "missing" | "masked" | "unavailable";
/**
 * Category that groups related checks together.
 */
export type CheckCategory =
  | "accounting_identity"
  | "cross_statement_reconciliation"
  | "internal_consistency"
  | "credit_reasonableness"
  | "data_quality";
/**
 * Severity level for a check finding, ordered from least to most severe.
 */
export type CheckSeverity = "info" | "warning" | "error";
/**
 * Verdict of a check, or of a whole report, decided from every outcome
 * before any reporting filter is applied.
 */
export type CheckOutcome = "pass" | "fail" | "incomplete" | "unevaluated";
/**
 * How a formula check judges its formula.
 */
export type FormulaCheckMode = "predicate" | "residual";
/**
 * Kind of a [`RecoverySource`].
 */
export type RecoverySourceKind = "collateral" | "obligor";
/**
 * Model-specific typed valuation details.
 *
 * These details are for rich structured outputs that do not fit the scalar
 * `measures` map while still belonging in the standard valuation envelope.
 */
export type ValuationDetails =
  | {
      data: CompositeValuationDetails;
      type: "composite";
    }
  | {
      data: CreditDerivativeValuationDetails;
      type: "credit_derivative";
    }
  | {
      data: StochasticPricingResult;
      type: "structured_credit_stochastic";
    }
  | {
      data: FxValuationDetails;
      type: "fx";
    }
  | {
      data: MonteCarloValuationDetails;
      type: "monte_carlo";
    }
  | {
      data: RevolvingCreditValuationDetails;
      type: "revolving_credit";
    };
/**
 * Linear measure basis declared by the instrument's metric owner.
 */
export type MetricAggregation = "native_money" | "theta_period_money" | "factor_quantity" | "position_only";
/**
 * Financial experiment underlying a sensitivity in its published unit.
 */
export type ShockBasis =
  | "none"
  | "direct_rate"
  | "discount_rate"
  | "forward_rate"
  | "per_curve_rate"
  | "rate_quote"
  | "workout_yield"
  | "callable_oas"
  | "par_spread"
  | "z_spread"
  | "option_adjusted_spread"
  | "index_spread_duration"
  | "hazard_rate";
/**
 * Pricing model selection for the pricer registry.
 *
 * Determines which mathematical model is used to price an instrument.
 * Each model has different computational characteristics and accuracy
 * profiles for different instrument types.
 *
 * # Model Categories
 *
 * ## Analytical Models
 * - [`Discounting`](Self::Discounting): Simple present value discounting
 * - [`Black76`](Self::Black76): Black-76 formula for options
 * - [`Normal`](Self::Normal): Bachelier (normal) model for rate options
 *
 * ## Tree Models
 * - [`Tree`](Self::Tree): Binomial/trinomial lattice
 * - [`HullWhite1F`](Self::HullWhite1F): Hull-White one-factor short rate
 *
 * ## Credit Models
 * - [`HazardRate`](Self::HazardRate): Fractional-recovery hazard-rate pricing
 * - [`RatesCredit`](Self::RatesCredit): Joint short-rate and hazard-rate pricing
 * - [`TsiveriotisFernandes`](Self::TsiveriotisFernandes): Convertible lattice with
 *   spread-discounted cash component
 *
 * ## Monte Carlo Models
 * - [`MonteCarloGBM`](Self::MonteCarloGBM): GBM simulation
 * - [`MonteCarloHeston`](Self::MonteCarloHeston): Heston stochastic vol
 * - [`MonteCarloThreeFactor`](Self::MonteCarloThreeFactor): revolver
 *   utilization, short-rate and credit-spread simulation
 *
 * ## Exotic Analytical
 * - [`BarrierBSContinuous`](Self::BarrierBSContinuous): Reiner-Rubinstein barriers
 * - [`AsianGeometricBS`](Self::AsianGeometricBS): Geometric Asian (exact)
 * - [`AsianTurnbullWakeman`](Self::AsianTurnbullWakeman): Arithmetic Asian (approx)
 */
export type ModelKey =
  | "discounting"
  | "tree"
  | "black76"
  | "black_scholes"
  | "hull_white_1f"
  | "hazard_rate"
  | "rates_credit"
  | "normal"
  | "monte_carlo_gbm"
  | "monte_carlo_heston"
  | "monte_carlo_hull_white_1f"
  | "monte_carlo_three_factor"
  | "barrier_bs_continuous"
  | "asian_geometric_bs"
  | "asian_turnbull_wakeman"
  | "lookback_bs_continuous"
  | "quanto_bs"
  | "fx_barrier_bs_continuous"
  | "heston_fourier"
  | "merton_mc"
  | "monte_carlo_schwartz_smith"
  | "static_replication"
  | "lmm_monte_carlo"
  | "structured_credit_stochastic"
  | "bond_future_clean_price_proxy"
  | "monte_carlo_rough_bergomi"
  | "monte_carlo_rough_heston"
  | "rough_heston_fourier"
  | "pde_crank_nicolson_1d"
  | "pde_adi_2d"
  | "cds_spread_quadrature"
  | "tsiveriotis_fernandes"
  | "kirk"
  | "cms_spread_lognormal";
/**
 * Discounting basis used to present-value simulated trajectories.
 */
export type StochasticDiscountingBasis = "deterministic_relative_curve";
/**
 * Stochastic pricing mode.
 *
 * Monte Carlo is the only engine: each scenario path draws its monthly
 * systematic factors from a seeded Philox substream and runs the full deal
 * waterfall. The mode is echoed on
 * [`StochasticPricingResult::pricing_mode`]
 * so a result records the estimator count it was produced with.
 *
 * Test coverage:
 * `tests/instruments/structured_credit/unit/{stochastic_pricing_tests,stochastic_tranche_pv_tests}`
 * plus the convergence tests.
 */
export type StructuredCreditPricingMode = {
  monte_carlo: {
    /**
     * Pair each estimator's path with its sign-flipped mirror.
     */
    antithetic: boolean;
    /**
     * Number of independent estimators; must be at least two to estimate
     * sampling uncertainty. With `antithetic` each estimator averages a
     * `(Z, -Z)` pair, so the engine prices `2 × num_paths` scenario paths.
     * Sample standard error and the Student-t interval use this estimator
     * count, with `num_paths - 1` degrees of freedom.
     */
    num_paths: number;
  };
};
/**
 * Probability measure under which collateral trajectories were projected.
 */
export type StochasticProjectionMeasure = "physical_scenario";
/**
 * Statistical unit of a monetary Monte Carlo estimate.
 */
export type Sampling =
  | {
      type: "independent";
    }
  | {
      type: "antithetic";
    }
  | {
      type: "deterministic";
    }
  | {
      /**
       * Complete replay profile with root seed and block shape.
       */
      profile: SobolProfile;
      /**
       * Sample standard deviation across equal block means in price units.
       */
      replicate_std_dev: number;
      /**
       * Actual grid knots in years from time zero to maturity.
       *
       * @minItems 2
       * @maxItems 41
       */
      times: [number, number, ...number[]];
      type: "sobol";
      /**
       * Whether evaluation used worker threads. Always false for Sobol.
       */
      use_parallel: false;
    };
/**
 * Assignment of a Sobol point to exact GBM increments.
 */
export type SobolConstruction = "chronological" | "brownian_bridge";
/**
 * A checked diagnostic record. Cashflow views do not reconstruct exact money.
 */
export type TraceEntry =
  | {
      /**
       * Finite cash amount in major cashflow currency units.
       */
      cashflow_amount: number;
      /**
       * Currency of the cashflow.
       */
      cashflow_currency: Currency;
      /**
       * Nonblank discount curve identifier.
       */
      curve_id: string;
      /**
       * Payment date in the supported calendar range.
       */
      date: DateWire;
      /**
       * Positive finite discount factor to payment, or `None` for excluded rows.
       */
      discount_factor?: number | null;
      kind: "cashflow_pv";
      /**
       * Finite projected present value in major PV currency units.
       */
      pv_amount: number;
      /**
       * Currency of the present value.
       */
      pv_currency: Currency;
      /**
       * Optional conditional survival to payment as a fraction in `[0, 1]`.
       */
      survival_probability?: number | null;
    }
  | {
      /**
       * Human-readable description of the step.
       */
      description: string;
      kind: "computation_step";
      /**
       * Optional JSON detail.
       */
      metadata?: {
        [k: string]: unknown;
      };
      /**
       * Producer step label.
       */
      name: string;
    };
/**
 * Quantity or reference level underlying a normalized metric.
 */
export type MetricDenominator =
  | "current_face"
  | "contract_face"
  | "rate_index"
  | "equity_underlying"
  | "total_return_index"
  | "base_currency"
  | "commodity_unit"
  | "pool_balance"
  | "collateral_value"
  | "short_rate_sigma"
  | "market_volatility"
  | "annualized_variance"
  | "no_default_pv"
  | "initial_face";
/**
 * Scale of the value relative to its denominator. A quote or fraction
 * remains unchanged when a portfolio sizes the holding.
 */
export type MetricNormalization = "amount" | "fraction" | "per_hundred" | "per_unit" | "per_vol_point" | "index_level";
/**
 * Unit family of a metric value.
 *
 * The classification follows the unit documented on each `MetricId`
 * constant. Currency-per-bump sensitivities (`dv01`, `cs01` and `rho` per
 * 1bp, `vega` per volatility point) are reported as
 * [`MetricUnit::Currency`]: the value is a currency amount and the bump is
 * part of the metric's definition, not of its unit.
 */
export type MetricUnit =
  | "currency"
  | "decimal"
  | "basis_points"
  | "years"
  | "percent"
  | "price_points"
  | "index_points"
  | "fx_rate"
  | "currency_per_unit"
  | "dimensionless"
  | "unknown";
/**
 * Coarse classification of an [`Error`] for host-language exception mapping.
 *
 * Language bindings map this three-way split onto their native exception
 * types (Python `KeyError` / `ValueError` / `RuntimeError`; JS error
 * `kind` of `"not_found"` / `"validation"` / `"computation"`), so the
 * partition is defined once here, by variant, never by message text.
 */
export type ErrorKind = "not_found" | "validation" | "computation";
/**
 * Numeric schema revision for contracts whose sole supported revision is v1.
 */
export type SchemaVersion = number;
/**
 * Estimator for issuer residuals and standalone factor variances.
 *
 * Sample variance divides the sum of squared, demeaned changes by n−1.
 * Zero-mean EWMA divides the sum of squared changes weighted by λ^age by
 * the sum of those same finite-window weights. The newest observation
 * has age zero. Both estimators require at least two aligned bp changes.
 * Under [`PanelSpace::Levels`] these are differences of peeled levels.
 *
 * The final covariance supplies published marginals and forecasts. They
 * may differ from standalone estimates after ridge or shrinkage.
 */
export type VolModelChoice =
  | "sample"
  | {
      ewma: {
        /**
         * Smoothing parameter λ ∈ (0, 1) (RiskMetrics daily default 0.94).
         */
        lambda: number;
      };
    };
/**
 * Strategy for assembling the factor covariance matrix.
 */
export type CovarianceStrategy =
  | "diagonal"
  | {
      ridge: {
        /**
         * Ridge regularisation in annualized **bp²**; must be `>= 0`.
         */
        alpha: number;
      };
    }
  | "full_sample_repaired"
  | "ledoit_wolf";
/**
 * Explicit covenant forecast mode (no hidden default mode or seed).
 */
export type ForecastMode =
  | {
      kind: "deterministic";
    }
  | {
      kind: "analytic";
      /**
       * Explicit horizon anchor date (must be on or before all test dates).
       */
      reference_date: DateWire;
      /**
       * Finite non-negative annualized log-volatility on the ACT/365.25 basis.
       */
      volatility: number;
    }
  | {
      /**
       * Simulate `(Z, -Z)` antithetic pairs treated as single sampling units.
       */
      antithetic: boolean;
      kind: "monte_carlo";
      /**
       * Exact path count (`>= 2` plain, or even `>= 4` with `antithetic == true`).
       */
      num_paths: number;
      /**
       * Explicit horizon anchor date (must be on or before all test dates).
       */
      reference_date: DateWire;
      /**
       * Explicit RNG seed (encoded as a decimal string on JSON wire).
       */
      seed: SeedWire;
      /**
       * Finite non-negative annualized log-volatility on the ACT/365.25 basis.
       */
      volatility: number;
    };
/**
 * Outcome of evaluating one covenant test on one date.
 *
 * Only `Passed` and `Breached` represent a contractual pass/fail result.
 */
export type CovenantOutcome =
  | "passed"
  | "breached"
  | "indeterminate"
  | "inactive"
  | "waived"
  | "untriggered"
  | "incomplete"
  | "requires_external_assessment";
/**
 * Arithmetic overflow encountered when computing headroom measures.
 */
export type HeadroomOverflow = "absolute_and_relative" | "relative_only";
/**
 * A single level in the credit factor hierarchy.
 *
 * Built-in variants (`Rating`, `Region`, `Sector`) have canonical tag keys.
 * `Custom(key)` reads `issuer_tags[key]` for arbitrary user-defined dimensions
 * such as `"Currency"` or `"AssetType"`.
 */
export type HierarchyDimension =
  | "rating"
  | "region"
  | "sector"
  | {
      custom: string;
    };
/**
 * Observation frequency of a complete, regular credit history panel.
 *
 * Annualization used for sample/EWMA variance and Ledoit-Wolf covariance
 * is derived from this enum (`252` / `12` / `4`). There is no free
 * annualization float.
 */
export type PanelFrequency = "daily" | "monthly" | "quarterly";
/**
 * Calibration policy governing which issuers receive a per-issuer regression.
 *
 * - `Dynamic` — apply a minimum-history threshold and honour per-issuer overrides.
 * - `GloballyOff` — every issuer is treated as `BucketOnly`; no per-issuer
 *   regression is run.  Useful for simpler factor models or data-sparse periods.
 */
export type IssuerBetaPolicy =
  | {
      dynamic: {
        /**
         * Minimum observations in the elected panel space for automatic issuer fitting.
         * Counts levels or consecutive changes at the chosen frequency. Each fitted
         * coefficient also requires at least three identifiable paired observations.
         */
        min_history: number;
        /**
         * Per-issuer overrides that can force or suppress per-issuer regression.
         *
         * Keys must identify observed panel issuers. Other observed issuers
         * use [`IssuerBetaOverride::Auto`].
         */
        overrides: {
          [k: string]: IssuerBetaOverride;
        };
      };
    }
  | "globally_off";
/**
 * Per-issuer regression behavior override supplied by the user before calibration.
 *
 * This is the *input* override; the *resolved* outcome is [`IssuerBetaMode`].
 *
 * - `Auto` — let the calibration decide based on `min_history`.
 * - `ForceIssuerBeta` — always run per-issuer regression regardless of history.
 * - `ForceBucketOnly` — never run per-issuer regression for this issuer.
 */
export type IssuerBetaOverride = "auto" | "force_issuer_beta" | "force_bucket_only";
/**
 * Whether the calibrator works in price-difference (return) or raw-level space.
 *
 * `Returns` matches the spec's reference math: `r_i(t) =
 * S_i(t) - S_i(t-1)` and the generic factor is differenced the same way.
 */
export type PanelSpace = "returns" | "levels";
/**
 * Required credit pool composition. Named entries remain a list until duplicate checks.
 */
export type CreditCompositionState =
  | {
      mode: "homogeneous";
      /**
       * Positive original pool size.
       */
      num_constituents: number;
      /**
       * Future cash recovery fraction.
       */
      recovery_rate: number;
    }
  | {
      /**
       * One complete entry per issuer, including zero-weight names.
       */
      members: CreditMemberState[];
      mode: "named";
    };
/**
 * Unit of one change on an ordered factor axis.
 */
export type FactorCoordinate =
  | "rates_bp"
  | "credit_bp"
  | "hazard_bp"
  | "inflation_bp"
  | "equity_pct"
  | "commodity_pct"
  | "fx_pct"
  | "vol_points"
  | {
      custom: {
        /**
         * Exact nonblank risk-family name.
         */
        name: string;
        /**
         * Basis points, percentage points, or decimal fraction.
         */
        units: BumpUnits;
      };
    };
/**
 * Broad classification of a risk factor.
 */
export type FactorType =
  | "rates"
  | "credit"
  | "equity"
  | "fx"
  | "volatility"
  | "commodity"
  | "inflation"
  | {
      custom: {
        /**
         * Nonblank user-defined risk family.
         */
        name: string;
        /**
         * Declared additive curve coordinate, independent of rate-factor settings.
         */
        units: BumpUnits;
      };
    };
/**
 * How a factor movement translates to market-data perturbations.
 */
export type MarketMapping =
  | "assignment_credit"
  | {
      credit_spread: {
        /**
         * Exact hazard-curve IDs with qualified CDS quote replay inputs.
         *
         * @minItems 1
         */
        curve_ids: [string, ...string[]];
      };
    }
  | {
      curve_parallel: {
        /**
         * Curves bumped by the factor.
         *
         * @minItems 1
         */
        curve_ids: [string, ...string[]];
        /**
         * Rate and credit factors use additive basis points. Commodity price
         * curves use relative percent (`5` moves a price of `80` to `84`).
         */
        units: BumpUnits;
      };
    }
  | {
      curve_bucketed: {
        /**
         * Curve receiving the bucketed bump.
         */
        curve_id: string;
        /**
         * `(tenor_years, weight)` pairs describing the bucketed shift.
         *
         * Supply strictly increasing finite source coordinates and finite
         * signed weights, with at least one nonzero weight. The engine
         * preserves the supplied weights, including any net slope exposure.
         *
         * @minItems 1
         */
        tenor_weights: [[number, number], ...[number, number][]];
      };
    }
  | {
      equity_spot: {
        /**
         * Tickers moved by the factor.
         *
         * @minItems 1
         */
        tickers: [string, ...string[]];
      };
    }
  | {
      fx_rate: {
        /**
         * Currency pair moved by the factor.
         *
         * @minItems 2
         * @maxItems 2
         */
        pair: [Currency, Currency];
      };
    }
  | {
      vol_shift: {
        /**
         * Volatility surfaces moved by the factor.
         *
         * @minItems 1
         */
        vol_surface_ids: [string, ...string[]];
      };
    };
/**
 * Declarative matcher configuration that can be serialized and rebuilt.
 */
export type MatchingConfig =
  | {
      mapping_table: MappingRule[];
    }
  | {
      cascade: MatchingConfig[];
    }
  | {
      hierarchical: HierarchicalConfig;
    }
  | {
      credit_hierarchical: CreditHierarchicalConfig;
    };
/**
 * Classification of a curve dependency's role.
 */
export type CurveType = "discount" | "forward" | "hazard" | "inflation" | "base_correlation";
/**
 * Classification used by dependency filters and declarative matching config.
 */
export type DependencyType = "discount" | "forward" | "credit" | "spot" | "vol" | "fx" | "series";
/**
 * Finite JSON number greater than or equal to zero.
 */
export type NonNegativeF64Wire = number;
/**
 * Resolved regression mode stored in the calibrated artifact.
 *
 * A `BucketOnly` issuer uses unit loadings on active factors and has no fit statistics.
 */
export type IssuerBetaMode = "issuer_beta" | "bucket_only";
/**
 * Risk measure used when aggregating factor exposures.
 */
export type RiskMeasure =
  | "variance"
  | "volatility"
  | {
      var: {
        /**
         * Confidence level in the open interval `(0.5, 1)`.
         */
        confidence: number;
      };
    }
  | {
      expected_shortfall: {
        /**
         * Confidence level in the open interval `(0.5, 1)`.
         */
        confidence: number;
      };
    };
/**
 * Policy for handling dependencies that do not match any factor.
 *
 * Serializes in `snake_case`, matching the crate-wide wire convention and
 * this type's own `Display` representation.
 */
export type UnmatchedPolicy = "strict" | "warn";
/**
 * Sole supported credit-factor-model contract marker.
 */
export type CreditFactorModelSchema = "finstack_quant.credit_factor_model/1";
/**
 * Origin of the published issuer rows and covariance.
 *
 * A supplied model declares its coefficients directly. Only a replayable
 * calibration may claim fitted loadings or calibrated covariance diagnostics.
 */
export type CreditModelSource =
  | "supplied"
  | {
      calibrated_v1: {
        /**
         * Canonical digest of the frequency, calendar, observation cut and exact session grid.
         */
        calendar_id: string;
        /**
         * Effective estimator choices, weighting and proxy authorizations.
         */
        config: CreditCalibrationConfig;
        /**
         * Canonical digest of input observations, overrides and effective settings.
         */
        input_id: string;
        /**
         * Original decimal spread observations and dated cross-section.
         */
        inputs: CreditCalibrationInputs;
      };
    };
/**
 * Volatility model for a systematic factor or an issuer's idiosyncratic adder.
 *
 * Both variants hold annual variance in bp². The source settings record
 * the smoothing parameter of a calibrated EWMA estimate.
 */
export type VolModel =
  | {
      sample: {
        /**
         * Annualized variance estimate.
         */
        variance: number;
      };
    }
  | {
      ewma: {
        /**
         * Annualized one-step-ahead variance forecast.
         */
        variance: number;
      };
    };
/**
 * Serializable state representation for any curve type.
 *
 * Produced when persisting market data snapshots through serde.
 */
export type CurveState =
  | {
      /**
       * Base date
       */
      base: DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Day count convention for discount time basis
       */
      day_count: DayCount;
      /**
       * Extrapolation policy
       */
      extrapolation: ExtrapolationPolicy;
      /**
       * Opaque FX policy stamp; see [`DiscountCurve::fx_policy`].
       */
      fx_policy?: string | null;
      /**
       * Curve identifier
       */
      id: string;
      /**
       * Interpolation style
       */
      interp_style: InterpStyle;
      /**
       * Time/value pairs stored on the curve (must already contain origin `(0.0, 1.0)`).
       */
      knot_points: [number, number][];
      /**
       * Exact typed calibration replay recipe.
       */
      rate_calibration?: RateCalibrationRecipe | null;
      /**
       * Canonical source interpolation and accumulated continuous transformations.
       */
      transform?: DiscountCurveTransform | null;
      type: "discount";
    }
  | {
      /**
       * Base date.
       */
      base: DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Day-count convention for projection factor time basis.
       */
      day_count: DayCount;
      /**
       * Extrapolation policy.
       */
      extrapolation: ExtrapolationPolicy;
      /**
       * Opaque FX policy stamp; see [`ForwardCurve::fx_policy`].
       */
      fx_policy?: string | null;
      /**
       * Curve identifier.
       */
      id: string;
      /**
       * Optional index accrual tenor metadata.
       */
      index_tenor?: Tenor | null;
      /**
       * Interpolation style.
       */
      interp_style: InterpStyle;
      /**
       * Time/factor pairs stored on the curve (must already contain origin `(0.0, 1.0)`).
       */
      knot_points: [number, number][];
      /**
       * Exact typed calibration replay recipe.
       */
      rate_calibration?: RateCalibrationRecipe | null;
      /**
       * Dated short-end quotes, mutually exclusive with `rate_calibration`.
       */
      short_rate_quotes?: ShortRateQuotes | null;
      /**
       * Canonical source interpolation and accumulated continuous transformations.
       */
      transform?: ForwardCurveTransform | null;
      type: "forward";
    }
  | {
      /**
       * Merged continuous piecewise-linear intensity overlay in source-clock coordinates.
       */
      adjustment?: PiecewiseLinearAdjustment | null;
      /**
       * Base date.
       */
      base: DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Currency.
       */
      currency?: Currency | null;
      /**
       * Day count convention.
       */
      day_count: DayCount;
      /**
       * Opaque FX policy stamp; see [`crate::market_data::term_structures::DiscountCurve::fx_policy`].
       */
      fx_policy?: string | null;
      /**
       * Exact calibration replay inputs.
       */
      hazard_calibration?: HazardCalibrationRecipe | null;
      /**
       * Curve identifier.
       */
      id: string;
      /**
       * Optional issuer.
       */
      issuer?: string | null;
      /**
       * Strictly positive ending `(time_years, hazard_rate)` pillars.
       */
      knot_points: [number, number][];
      /**
       * Recovery rate in `[0, 1]`.
       */
      recovery_rate: number;
      /**
       * Seniority.
       */
      seniority?: Seniority | null;
      /**
       * Source coordinate anchor for conditioned curves.
       */
      source?: HazardConditionSource | null;
      type: "hazard";
    }
  | {
      /**
       * Anchor date represented by the `t = 0.0` CPI pillar.
       */
      base_date: DateWire;
      /**
       * Optional registered holiday calendar identifier (`"brbd"`, `"usny+target2"`, etc.).
       */
      calendar_id?: string | null;
      /**
       * Explicit day-count convention.
       */
      day_count: DayCount;
      /**
       * Explicit extrapolation policy (`flat`, `extend`, or `error`).
       */
      extrapolation: ExtrapolationPolicy;
      /**
       * Curve identifier.
       */
      id: string;
      /**
       * Explicit scalar interpolation style (`linear`, `cubic_hermite`, or `log_linear`).
       */
      interp_style: InterpStyle;
      /**
       * Strictly increasing `(time_years, cpi_level)` pillars starting at `0.0`.
       */
      knot_points: [number, number][];
      series: InflationSeries;
      type: "inflation";
    }
  | {
      correlations: number[];
      detachment_points: number[];
      /**
       * Canonical digest of the index, original exposures and fitted quote binding.
       */
      fit_fingerprint?: string | null;
      id: Id;
      type: "base_correlation";
    }
  | {
      /**
       * Base date
       */
      base: DateWire;
      /**
       * Registered holiday calendar for the source clock.
       */
      calendar_id?: string | null;
      /**
       * Day count convention
       */
      day_count: DayCount;
      /**
       * Extrapolation policy
       */
      extrapolation: ExtrapolationPolicy;
      /**
       * Curve identifier
       */
      id: string;
      /**
       * Interpolation style
       */
      interp_style: InterpStyle;
      /**
       * Time/value pairs used to construct the curve
       */
      knot_points: [number, number][];
      /**
       * Native level family.
       */
      level_kind: PriceCurveKind;
      type: "price";
    }
  | {
      /**
       * Accumulated continuous-zero shock adjustment on the source clock.
       */
      adjustment?: PiecewiseLinearAdjustment | null;
      /**
       * Base date.
       */
      base_date: DateWire;
      /**
       * Registered holiday calendar id for Bus/252.
       */
      calendar_id?: string | null;
      /**
       * Day count convention.
       */
      day_count: DayCount;
      /**
       * Curve identifier.
       */
      id: string;
      /**
       * Validated Nelson-Siegel model parameters.
       */
      model: NelsonSiegelModel;
      /**
       * Original anchor date when the curve has been conditioned.
       */
      source_base_date?: DateWire | null;
      type: "parametric";
    };
/**
 * Extrapolation policy for evaluation outside the knot range.
 *
 * Every interpolation strategy honours this policy at both ends of the knot
 * range. Callers must choose an explicit policy:
 *
 * - `Flat`: hold the boundary ordinate constant outside the knot range
 *   (and return derivative `0.0` strictly outside the knot range).
 * - `Extend`: extend the boundary segment's slope in the interpolation style's
 *   working space (table below).
 * - `Error`: refuse to extrapolate; return an explicit error for queries
 *   outside `[knots[0], knots[last]]`.
 *
 * What `Extend` extends depends on the [`InterpStyle`]:
 *
 * | Style | `Extend` extends | On a discount-factor curve | On a rate-valued curve |
 * |---|---|---|---|
 * | `Linear` | the value linearly | - | rates keep trending |
 * | `CubicHermite` | the value linearly, with the end-knot slope | - | rates keep trending |
 * | `LogLinear` | `ln(value)` linearly | flat forward rate | - |
 * | `PiecewiseQuadraticForward` | `ln(value)` linearly | flat forward rate | - |
 * | `MonotoneConvex` | the boundary instantaneous forward | flat forward rate | - |
 *
 * The market-standard tail for a discount-factor curve is a flat forward
 * rate (`Extend` with a log-space style). For a curve that stores rates or
 * spreads, holding the last rate constant is `Flat`.
 */
export type ExtrapolationPolicy = "flat" | "extend" | "error";
/**
 * Enum of supported interpolation styles.
 */
export type InterpStyle = "linear" | "log_linear" | "monotone_convex" | "cubic_hermite" | "piecewise_quadratic_forward";
/**
 * Provenance of the benchmark list attached to a rate curve.
 */
export type RateCalibrationOrigin =
  | "benchmark"
  | {
      fit: RateCalibrationExecution;
    };
/**
 * Numerical method used to calibrate a rate curve.
 */
export type RateCalibrationMethod =
  | "bootstrap"
  | {
      global_solve: {
        /**
         * Whether the original solve requested its specialized Jacobian.
         */
        use_analytical_jacobian: boolean;
        [k: string]: unknown;
      };
    };
/**
 * OIS floating-leg compounding convention used during calibration.
 */
export type RateCalibrationOisCompounding =
  | "simple"
  | {
      compounded_in_arrears: {
        /**
         * Business-day lookback applied to rate observations.
         */
        lookback_days: number;
        [k: string]: unknown;
      };
    }
  | {
      compounded_with_observation_shift: {
        /**
         * Business days by which observations and accrual weights are shifted.
         */
        shift_days: number;
        [k: string]: unknown;
      };
    }
  | {
      compounded_with_rate_cutoff: {
        /**
         * Number of business days in the rate-cutoff window.
         */
        cutoff_days: number;
        [k: string]: unknown;
      };
    };
/**
 * Lossless rate quote representation used by calibration replay.
 */
export type RateCalibrationQuote =
  | {
      deposit: {
        /**
         * Referenced rate index.
         */
        index_id: Id;
        /**
         * Relative-tenor or absolute-date pillar.
         */
        pillar: RateCalibrationPillar;
        /**
         * Quoted deposit rate.
         */
        rate: number;
      };
    }
  | {
      fra: {
        /**
         * FRA end pillar.
         */
        end: RateCalibrationPillar;
        /**
         * Referenced rate index.
         */
        index_id: Id;
        /**
         * Quoted FRA rate.
         */
        rate: number;
        /**
         * FRA start pillar.
         */
        start: RateCalibrationPillar;
      };
    }
  | {
      futures: {
        /**
         * Convention-registry identifier for the futures contract.
         */
        contract: Id;
        /**
         * Optional pre-computed convexity adjustment.
         */
        convexity_adjustment?: number | null;
        /**
         * Futures expiry date.
         */
        expiry: DateWire;
        /**
         * Quoted futures price.
         */
        price: number;
      };
    }
  | {
      swap: {
        /**
         * Referenced floating-rate index.
         */
        index_id: Id;
        /**
         * Relative-tenor or absolute-date maturity pillar.
         */
        pillar: RateCalibrationPillar;
        /**
         * Quoted fixed rate.
         */
        rate: number;
        /**
         * Optional floating-leg spread.
         */
        spread_decimal?: number | null;
      };
    }
  | {
      basis: {
        /**
         * Referenced projection-rate index.
         */
        index_id: Id;
        /**
         * Relative-tenor or absolute-date maturity pillar.
         */
        pillar: RateCalibrationPillar;
        /**
         * Quoted basis spread in decimal form.
         */
        spread_decimal: number;
      };
    };
/**
 * Typed maturity specification retained from an original market quote.
 */
export type RateCalibrationPillar =
  | {
      tenor: Tenor;
    }
  | {
      date: DateWire;
    };
/**
 * Role of a curve and its linked rate-curve identifier during calibration.
 */
export type RateCalibrationCurveRole =
  | {
      discount: {
        /**
         * Projection curve identifier used by the calibration instruments.
         */
        projection_curve_id: Id;
        [k: string]: unknown;
      };
    }
  | {
      linked_overnight: {
        /**
         * Source of the calibrated factors and original quote recipe.
         */
        discount_curve_id: Id;
        /**
         * Exact overnight fixing benchmark qualified by the calibration.
         */
        index_id: Id;
        /**
         * Identifier under which the overnight projection is queried.
         */
        projection_curve_id: Id;
        [k: string]: unknown;
      };
    }
  | {
      projection: {
        /**
         * Discount curve identifier used by the calibration instruments.
         */
        discount_curve_id: Id;
        [k: string]: unknown;
      };
    };
/**
 * Provenance of a hazard curve's CDS bindings.
 */
export type HazardCalibrationOrigin =
  | "benchmark"
  | {
      fit: CalibrationOutcome;
    };
/**
 * Seniority level for credit exposures.
 *
 * Order is **not** total — `SeniorSecured` is strictly senior to `Senior`,
 * `Subordinated`, and `Junior`, but the relative ordering of `Subordinated`
 * vs. `Junior` is jurisdiction-dependent. Do not rely on `Ord` semantics.
 */
export type Seniority = "senior_secured" | "senior" | "subordinated" | "junior";
/**
 * Level family a [`PriceCurve`] represents.
 *
 * The kind determines level validation and the typed market-context lookup.
 */
export type PriceCurveKind = "price" | "vol_index";
/**
 * Validated Nelson-Siegel or Nelson-Siegel-Svensson model parameters.
 */
export type NelsonSiegelModel =
  | {
      beta0: number;
      beta1: number;
      beta2: number;
      tau: number;
      variant: "ns";
    }
  | {
      beta0: number;
      beta1: number;
      beta2: number;
      beta3: number;
      tau1: number;
      tau2: number;
      variant: "nss";
    };
/**
 * Stage of persisted artifact loading that produced a diagnostic.
 */
export type LoadPhase = "parse" | "version" | "structure" | "semantic" | "hash" | "build";
/**
 * Severity assigned to a persisted artifact diagnostic.
 */
export type Severity = "error" | "warning";
/**
 * Dividend payment specification.
 */
export type Dividend =
  | {
      cash: number;
    }
  | {
      proportional: number;
    };
/**
 * Method for computing downturn LGD from base (through-the-cycle) LGD.
 */
export type DownturnMethod =
  | {
      stressed_approximation: {
        /**
         * Asset correlation in [0, 1].
         */
        asset_correlation: number;
        /**
         * Nonnegative LGD sensitivity to the systematic factor.
         */
        lgd_sensitivity: number;
        /**
         * Stress quantile for the downturn scenario in [0.5, 1).
         */
        stress_quantile: number;
      };
    }
  | {
      add_on_and_floor: {
        /**
         * Additive LGD increment in [0, 1].
         */
        add_on: number;
        /**
         * Absolute LGD floor in [0, 1].
         */
        floor: number;
      };
    };
/**
 * DRC sector classification.
 */
export type DrcSector = "sovereign" | "corporate" | "local_government";
/**
 * DRC seniority for LGD assignment.
 */
export type DrcSeniority = "covered_bond" | "senior_unsecured" | "subordinated" | "equity";
/**
 * Source snapshot and sampling choices of a derived strike grid.
 * A shock changes current quotes while preserving their construction basis.
 */
export type VolConstruction =
  | {
      /**
       * Parameters, construction forwards, interpolation and source clock.
       */
      cube: VolCube;
      kind: "cube";
      /**
       * Fixed underlying tenor in years on the source axis.
       */
      tenor: number;
    }
  | {
      /**
       * Outright delivery forwards in quote per base unit, in exact row order.
       */
      delivery_forwards: number[];
      /**
       * Relative acceptance tolerance for represented forward delta.
       */
      delta_rel_tol: number;
      kind: "fx_delta";
      /**
       * Original ordered pair, quote rows, expiries and source clock.
       */
      surface: FxDeltaVolSurface;
    };
/**
 * Interpolation contract for vol surfaces.
 */
export type VolInterpolationMode = "vol" | "total_variance";
/**
 * Quoting convention of the volatilities stored on a [`VolSurface`].
 *
 * The same `vol_surface_id` channel is read by consumers with very different
 * expectations: rates calibrations typically read normal (Bachelier, absolute)
 * vols on an `expiry × tenor` ATM matrix, while equity/FX/swaption smile
 * consumers read Black (lognormal, relative) vols on `expiry × strike`. The
 * stored numbers are an order of magnitude apart (e.g. 0.008 normal vs 0.20
 * Black), so misreading one as the other silently mis-prices. Tagging the
 * quote type lets consumers enforce their convention via
 * [`VolSurface::require_quote_type`].
 */
export type VolQuoteType = "black_lognormal" | "shifted_black_lognormal" | "normal";
/**
 * Semantic meaning of the secondary axis on a [`VolSurface`].
 *
 * Most option surfaces are defined on `expiry × strike`, but some calibration
 * workflows materialize ATM matrices on `expiry × tenor`. Keeping the axis type
 * explicit prevents consumers from accidentally interpreting tenor buckets as
 * strikes.
 */
export type VolSurfaceAxis = "strike" | "tenor";
/**
 * Support for fixed-moneyness observations beyond a neighboring smile's strike grid.
 */
export type ImpliedWingPolicy = "strict" | "flat";
/**
 * Warning emitted during evaluation.
 */
export type EvalWarning =
  | {
      division_by_zero: {
        /**
         * Identifier of the node that triggered the warning.
         */
        node_id: string;
        /**
         * Period in which the warning occurred.
         */
        period: string;
        [k: string]: unknown;
      };
    }
  | {
      non_finite_value: {
        /**
         * Identifier of the node that produced the non-finite value.
         */
        node_id: string;
        /**
         * Period in which the warning occurred.
         */
        period: string;
        /**
         * The actual non-finite value, encoded as `"nan"`, `"inf"`, or `"-inf"`.
         */
        value: NonFiniteF64Wire;
        [k: string]: unknown;
      };
    }
  | {
      capital_structure: {
        /**
         * Period in which the warning was raised.
         */
        period: string;
        /**
         * Typed reason and associated diagnostic values.
         */
        warning: CapitalStructureWarning;
        [k: string]: unknown;
      };
    }
  | {
      forecast_clipped: {
        /**
         * Identifier of the forecast node.
         */
        node_id: string;
        /**
         * Period whose published level was clipped.
         */
        period: string;
        /**
         * Level published after the bound, in the node's units.
         */
        published: number;
        /**
         * Level the forecast generated, in the node's units.
         */
        raw: number;
        [k: string]: unknown;
      };
    }
  | {
      gapped_sample: {
        /**
         * Name of the statistic.
         */
        function: string;
        /**
         * Identifier of the node whose statistic has gaps.
         */
        node_id: string;
        /**
         * Observations that had a value.
         */
        observations: number;
        /**
         * Period the statistic was computed for.
         */
        period: string;
        /**
         * Plan slots from the model start through the period.
         */
        slots: number;
        [k: string]: unknown;
      };
    };
/**
 * An `f64` in the [`non_finite_f64`] wire form: a JSON number when finite,
 * otherwise one of the strings `"inf"`, `"-inf"` or `"nan"`.
 *
 * Contract types store plain `f64` fields with
 * `#[serde(with = "finstack_quant_core::wire::non_finite_f64")]` and name this
 * type in `#[schemars(with = ...)]`, so the generated schema describes the
 * sentinel strings the serializer actually writes.
 */
export type NonFiniteF64Wire = number | NonFiniteSentinel;
/**
 * Sentinel string the [`non_finite_f64`] adapter writes for a non-finite `f64`.
 */
export type NonFiniteSentinel = "inf" | "-inf" | "nan";
/**
 * Raw variance, allocation or derivative. Use a binary exponent only when
 * storing the amount directly in binary64 would overflow or lose precision.
 */
export type VarianceAmount =
  | number
  | {
      /**
       * Base-two exponent for the amount.
       */
      exponent: number;
      /**
       * Signed fraction of absolute magnitude in [0.5, 1).
       */
      significand: number;
    };
/**
 * Path of a fade to target.
 */
export type ForecastFadeShape = "linear" | "geometric" | "exponential";
/**
 * A forecast method with its typed parameters.
 *
 * Serializes as `{ "method": ..., "params": { ... } }`. `params` may be
 * omitted when the method needs none.
 */
export type ForecastSpec =
  | {
      method: "forward_fill";
      params?: BoundsParams;
      [k: string]: unknown;
    }
  | {
      method: "growth_pct";
      params: GrowthPctParams;
      [k: string]: unknown;
    }
  | {
      method: "curve_pct";
      params: CurvePctParams;
      [k: string]: unknown;
    }
  | {
      method: "normal";
      params: DistributionParams;
      [k: string]: unknown;
    }
  | {
      method: "log_normal";
      params: DistributionParams;
      [k: string]: unknown;
    }
  | {
      method: "override";
      params: OverrideParams;
      [k: string]: unknown;
    }
  | {
      method: "time_series";
      params: TimeSeriesParams;
      [k: string]: unknown;
    }
  | {
      method: "seasonal";
      params: SeasonalParams;
      [k: string]: unknown;
    }
  | {
      method: "mean_reverting";
      params: MeanRevertingParams;
      [k: string]: unknown;
    }
  | {
      method: "bootstrap";
      params: BootstrapParams;
      [k: string]: unknown;
    }
  | {
      method: "fade_to_target";
      params: FadeToTargetParams;
      [k: string]: unknown;
    };
/**
 * Trend model of a time-series forecast.
 */
export type ForecastTrendMethod = "linear" | "exponential" | "moving_average";
/**
 * Seasonal decomposition mode.
 */
export type SeasonalMode = "additive" | "multiplicative";
/**
 * Node computation type.
 *
 * Determines how a node's value is computed:
 * - **Value**: Only explicit values (actuals, assumptions)
 * - **Calculated**: Only formula-derived
 * - **Mixed**: Value OR Forecast OR Formula (precedence: Value > Forecast > Formula)
 */
export type NodeType = "value" | "calculated" | "mixed";
/**
 * How one node's values combine over the source periods of a target period.
 */
export type RollupMethod = "sum" | "period_end" | "formula";
/**
 * Node value type classification.
 *
 * Determines whether a node represents monetary values (with a specific currency)
 * or scalar values (ratios, percentages, counts, etc.).
 */
export type NodeValueType =
  | {
      /**
       * Currency of the monetary value
       */
      currency: Currency;
      type: "monetary";
      [k: string]: unknown;
    }
  | {
      type: "scalar";
      [k: string]: unknown;
    };
/**
 * Calendar context that bounds and steps period identifiers.
 *
 * An unprefixed identifier belongs to `Gregorian`, an `FY` identifier to
 * `Fiscal(config)`. A [`PeriodPlan`] retains its calendar once; operations
 * that resolve or step an identifier take this context explicitly (record
 * CORE-CONVENTIONS-014 #4).
 */
export type PeriodCalendar =
  | "gregorian"
  | {
      fiscal: FiscalConfig;
    };
/**
 * Identifier for a Gregorian period like `2025Q1` or a fiscal period like
 * `FY2025W53`.
 */
export type PeriodId = string;
export type Interpolation = "linear" | "constant_intervals";
/**
 * Discloses whether a Monte Carlo estimate hit an endpoint (zero SE conveys no certainty).
 */
export type SamplingEndpointFlag = "interior" | "zero_hit" | "all_hit";
/**
 * Canonical family-typed identifier for an addressable entry in
 * [`MarketContext`](crate::market_data::context::MarketContext).
 *
 * Identifiers in `MarketContext` are namespace-local: the same `CurveId` may
 * coexist across distinct stores (for example a `VolSurface` and a
 * `ScalarTimeSeries`). `MarketDataTarget` pairs an exact [`CurveId`] with the
 * exact store and subkind to select without multi-store probing.
 */
export type MarketDataTarget =
  | {
      id: Id;
      kind: "discount_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "forward_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "parametric_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "hazard_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "inflation_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "price_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "vol_index_curve";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "base_correlation";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "vol_surface";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "price_scalar";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "unitless_scalar";
      [k: string]: unknown;
    }
  | {
      id: Id;
      kind: "series";
      [k: string]: unknown;
    };
/**
 * Canonical schema marker for persisted instrument envelopes.
 */
export type InstrumentSchema = "finstack_quant.instrument/1";
/**
 * Origin and time interpretation of a local volatility grid.
 */
export type LocalVolGridKind = "explicit" | "pointwise" | "calibrated";
/**
 * Single market observable that doesn't require a full curve.
 *
 * Represents point-in-time market data like spot prices, spreads, or unitless
 * parameters. Stored in [`MarketContext`](crate::market_data::context::MarketContext)
 * alongside curves for simple lookups.
 *
 * # Use Cases
 *
 * - **Spot prices**: Equity spots, commodity prices, FX spots
 * - **Recovery rates**: Credit recovery assumptions (unitless)
 * - **Correlation parameters**: Equity-FX correlation, basis correlations
 * - **Spreads**: Credit spreads, basis spreads (unitless or monetary)
 * - **Multipliers**: Beta, vega notionals, adjustment factors
 */
export type MarketScalar =
  | {
      unitless: number;
    }
  | {
      price: Money;
    };
/**
 * Complete, typed stochastic-volatility parameter set.
 */
export type StochasticVolParameters =
  | {
      /**
       * Mean-reversion speed `kappa > 0` in inverse model years.
       */
      kappa: number;
      /**
       * Spot–variance correlation in `(-1, 1)`.
       */
      rho: number;
      /**
       * Long-run variance `theta > 0`.
       */
      theta: number;
      type: "heston";
      /**
       * Initial instantaneous variance `v0 >= 0`.
       */
      v0: number;
      /**
       * Volatility of variance `vol_of_vol >= 0`.
       */
      vol_of_vol: number;
    }
  | {
      /**
       * Hurst exponent in `(0, 0.5)`.
       */
      hurst: number;
      /**
       * Mean-reversion speed `kappa > 0` in inverse model years.
       */
      kappa: number;
      /**
       * Spot–variance correlation in `(-1, 1)`.
       */
      rho: number;
      /**
       * Long-run variance `theta > 0`.
       */
      theta: number;
      type: "rough_heston";
      /**
       * Initial instantaneous variance `v0 >= 0`.
       */
      v0: number;
      /**
       * Volatility of variance `vol_of_vol >= 0`.
       */
      vol_of_vol: number;
    }
  | {
      /**
       * Volatility-of-volatility scaling `eta >= 0`.
       */
      eta: number;
      /**
       * Hurst exponent in `(0, 0.5)`.
       */
      hurst: number;
      /**
       * Spot–volatility correlation in `(-1, 1)`.
       */
      rho: number;
      type: "rough_bergomi";
    };
/**
 * A single market dependency extracted from an instrument.
 */
export type MarketDependency =
  | {
      curve: {
        /**
         * Role played by the curve.
         */
        curve_type: CurveType;
        /**
         * Curve identifier.
         */
        id: Id;
      };
    }
  | {
      credit_curve: {
        /**
         * Curve identifier.
         */
        id: Id;
      };
    }
  | {
      spot: {
        /**
         * Spot identifier or ticker.
         */
        id: string;
      };
    }
  | {
      vol_surface: {
        /**
         * Surface identifier.
         */
        id: string;
      };
    }
  | {
      fx_pair: {
        /**
         * Base currency.
         */
        base: Currency;
        /**
         * Quote currency.
         */
        quote: Currency;
      };
    }
  | {
      series: {
        /**
         * Series identifier.
         */
        id: string;
      };
    };
/**
 * Unit of a [`SensitivityStep`] market move; the sensitivity is a currency
 * amount per one such unit.
 */
export type MoveUnit = "basis_point" | "vol_point" | "percent" | "price_unit";
/**
 * Identifies a margin netting set.
 *
 * Instruments in the same netting set can offset each other for margin
 * calculation purposes. The netting set is typically defined by the
 * CSA agreement (bilateral) or by CCP membership (cleared) — these two
 * shapes are mutually exclusive, so the type encodes them as enum
 * variants rather than as a struct with two `Option<String>` fields
 * that could in principle both be set or both be unset.
 */
export type NettingSetId =
  | {
      /**
       * Counterparty identifier
       */
      counterparty_id: string;
      /**
       * CSA identifier
       */
      csa_id: string;
      kind: "bilateral";
    }
  | {
      /**
       * Account identifier (e.g. house vs segregated client account).
       */
      account_id?: string | null;
      /**
       * CCP identifier (also used as the counterparty id)
       */
      ccp_id: string;
      /**
       * Clearing member identifier scoping the cleared netting set.
       */
      clearing_member_id?: string | null;
      kind: "cleared";
      /**
       * Clearing service identifier (e.g. SwapClear, CDSClear).
       */
      service_id?: string | null;
    };
/**
 * Which explicit observations an evaluation may read.
 *
 * On the wire: `"full_snapshot"`, or `{"through": "2025-04-25"}`.
 */
export type ObservationCutoff =
  | "full_snapshot"
  | {
      through: DateWire;
    };
/**
 * Period frequency type.
 *
 * Defines the frequency of periodic schedules (cashflow rolls, return-series
 * resampling, statement reporting). Two different yearly counts exist:
 * [`PeriodKind::annualization_factor`] is the conventional statistical
 * factor for explicitly selected observations (daily trading 252), and
 * [`PeriodKind::slots_per_year`] is the calendar partition count, defined
 * only for the month-block kinds (record CORE-CONVENTIONS-014 #9).
 *
 * Parses only the canonical snake_case wire values via [`std::str::FromStr`]:
 * `daily`, `weekly`, `monthly`, `quarterly`, `semi_annual`, and `annual`.
 * Aliases, whitespace padding and case variants are rejected.
 *
 * Ordering is daily, weekly, monthly, quarterly, semi-annual, annual. It is a
 * deterministic key order, not a chronology.
 */
export type PeriodKind = "daily" | "quarterly" | "monthly" | "weekly" | "semi_annual" | "annual";
/**
 * Source of a per-position residual variance contribution.
 *
 * Distinguishes residuals derived from a credit factor model (where the
 * idiosyncratic adder is calibrated per issuer) from generic / unattributed
 * residual sources used by other decomposers.
 */
export type ResidualContributionSource =
  | {
      /**
       * Issuer whose idiosyncratic vol drives this residual contribution.
       */
      issuer_id: string;
      kind: "from_credit_model";
    }
  | {
      kind: "other";
    };
/**
 * Stochastic process to simulate, with its parameters.
 *
 * Serialized as an internally tagged object: `{"type": "gbm", "r": 0.03, ...}`.
 * Parameters are re-validated when [`simulate_paths`](super::simulate_paths) runs, so a spec read
 * from JSON cannot bypass the range checks of the Rust constructors.
 */
export type ProcessSpec =
  | {
      /**
       * Dividend/foreign rate (annual)
       */
      q: number;
      /**
       * Risk-free rate (annual)
       */
      r: number;
      /**
       * Volatility (annual)
       */
      sigma: number;
      type: "gbm";
    }
  | {
      /**
       * Dividend schedule as `[time, dividend]` pairs. `time` is the
       * ex-dividend time in years, strictly positive and increasing. Uniform
       * grids include these times. Explicit grids must already contain them.
       * A cash dividend is a non-negative ex-value in spot units and
       * a proportional dividend a non-negative decimal fraction of spot.
       */
      dividends: [number, Dividend][];
      /**
       * Diffusion parameters between dividend dates. Set `q` to zero when
       * every dividend is listed explicitly.
       */
      params: GbmParams;
      type: "gbm_with_dividends";
    }
  | {
      /**
       * Per-asset parameters; the vector length is the state dimension.
       */
      assets: GbmParams[];
      /**
       * Row-major `n x n` correlation matrix of the driving Brownian
       * motions; omitted means independent assets.
       */
      correlation?: number[] | null;
      /**
       * Conditional-variance threshold in [0, 1), required exactly with a matrix.
       */
      pivot_tolerance?: number | null;
      type: "multi_gbm";
    }
  | {
      /**
       * Constant drift per year.
       */
      mu: number;
      /**
       * Constant diffusion scale per square root year.
       */
      sigma: number;
      type: "brownian";
    }
  | {
      /**
       * Row-major `n x n` correlation matrix of the driving Brownian
       * motions; omitted means independent components.
       */
      correlation?: number[] | null;
      /**
       * Per-component drifts per year; the vector length is the state
       * dimension.
       */
      mus: number[];
      /**
       * Conditional-variance threshold in [0, 1), required exactly with a matrix.
       */
      pivot_tolerance?: number | null;
      /**
       * Per-component diffusion scales per square-root year, non-negative.
       */
      sigmas: number[];
      type: "multi_brownian";
    }
  | {
      /**
       * Optional row-major `n x n` correlation matrix.
       */
      correlation?: number[] | null;
      /**
       * Mean-reversion speeds `κ_i` per year.
       */
      kappas: number[];
      /**
       * Conditional-variance tolerance in [0, 1), supplied only with a correlation matrix.
       */
      pivot_tolerance?: number | null;
      /**
       * Diffusion scales `σ_i` per square root year.
       */
      sigmas: number[];
      /**
       * Long-run means `θ_i` in state units.
       */
      thetas: number[];
      type: "multi_ou";
    }
  | (HullWhite1FParams & {
      type: "hull_white_1f";
      [k: string]: unknown;
    })
  | {
      /**
       * Positive mean reversion speed per model year.
       */
      kappa: number;
      /**
       * Diffusion in square-root factor units per square root model year.
       */
      sigma: number;
      /**
       * Nonnegative long-run level in factor units.
       */
      theta: number;
      type: "cir";
    }
  | {
      /**
       * Parameters of the unshifted CIR factor.
       */
      params: CirParams;
      /**
       * Shift values `φ` as decimal rates, one per entry of `shift_times`;
       * each applies from its time until the next.
       */
      shift_curve: number[];
      /**
       * Strictly increasing start times in years from zero. The final
       * shift remains constant beyond its knot.
       */
      shift_times: number[];
      type: "cir_plus_plus";
    }
  | {
      /**
       * Mean reversion speed.
       */
      kappa: number;
      /**
       * Continuously compounded dividend or foreign yield as an annual decimal.
       */
      q: number;
      /**
       * Continuously compounded risk-free rate as an annual decimal.
       */
      r: number;
      /**
       * Spot-variance correlation.
       */
      rho: number;
      /**
       * Long-run variance.
       */
      theta: number;
      type: "heston";
      /**
       * Initial variance.
       */
      v0: number;
      /**
       * Vol-of-vol.
       */
      vol_of_vol: number;
    }
  | {
      /**
       * Mean reversion per model year.
       */
      kappa: number;
      /**
       * Signed constant short drift shift per model year.
       */
      lambda_x: number;
      /**
       * Effective long log drift per model year.
       */
      mu_y: number;
      /**
       * Instantaneous Brownian correlation.
       */
      rho_xy: number;
      /**
       * Short log volatility per square root of model year.
       */
      sigma_x: number;
      /**
       * Long log volatility per square root of model year.
       */
      sigma_y: number;
      type: "schwartz_smith";
    }
  | {
      /**
       * Explicit out-of-grid coordinate policy.
       */
      boundary: VolBoundary;
      /**
       * Dividend yield or foreign rate, continuously compounded (annualized
       * decimal).
       */
      q: number;
      /**
       * Risk-free rate, continuously compounded (annualized decimal).
       */
      r: number;
      /**
       * Local volatility `σ_loc(t, S)`: expiry axis in years from the
       * simulation start, strike axis in spot price units.
       */
      surface: LocalVolSurface;
      type: "local_vol";
    }
  | {
      accrual_factors: number[];
      displacements: number[];
      initial_forwards: number[];
      num_factors: number;
      tenors: number[];
      type: "lmm";
      vol_times: number[];
      vol_values: number[][][];
    }
  | {
      /**
       * Vol-of-vol scaling (η ≥ 0).
       */
      eta: number;
      /**
       * Hurst exponent H ∈ (0, 0.5), typically 0.07–0.12 for equity indices.
       */
      hurst: HurstExponent;
      /**
       * Dividend yield (annual, continuously compounded).
       */
      q: number;
      /**
       * Risk-free rate (annual, continuously compounded).
       */
      r: number;
      /**
       * Spot-vol correlation ρ ∈ [-1, 1].
       */
      rho: number;
      type: "rough_bergomi";
      /**
       * Initial forward variance curve ξ₀(t).
       */
      xi: ForwardVarianceCurve;
    }
  | {
      /**
       * Hurst exponent H ∈ (0, 0.5) — controls the roughness of the variance.
       */
      hurst: HurstExponent;
      /**
       * Mean reversion speed (κ > 0).
       */
      kappa: number;
      /**
       * Dividend yield (annual, continuously compounded).
       */
      q: number;
      /**
       * Risk-free rate (annual, continuously compounded).
       */
      r: number;
      /**
       * Spot–variance correlation ρ ∈ (−1, 1).
       */
      rho: number;
      /**
       * Long-run variance level (θ > 0).
       */
      theta: number;
      type: "rough_heston";
      /**
       * Initial variance (v₀ > 0).
       */
      v0: number;
      /**
       * Volatility of variance — vol-of-vol (σᵥ > 0).
       */
      vol_of_vol: number;
    }
  | {
      /**
       * Vol-of-vol scaling (η ≥ 0).
       */
      eta: number;
      /**
       * Hurst exponent H ∈ (0, 0.5) for the rough vol driver.
       */
      hurst: HurstExponent;
      /**
       * Mean reversion of the short rate (κ ≥ 0).
       */
      kappa: number;
      /**
       * Time knots for the initial forward rate curve φ(t) = f(0, t).
       */
      phi_times: number[];
      /**
       * Value knots for the initial forward rate curve φ(t) = f(0, t).
       */
      phi_values: number[];
      /**
       * Correlation between rate and vol innovations ρ ∈ [-1, 1].
       */
      rho: number;
      /**
       * Base volatility term structure σ₀(t) for the rate process.
       */
      sigma_base: BaseVolatility;
      type: "cheyette_rough";
    };
/**
 * How to handle coordinates beyond a sampled volatility grid.
 */
export type VolBoundary = "strict" | "flat";
/**
 * Why a cell has no value although its node and period are valid.
 *
 * An unavailable cell is not an error: the model is well formed and the run
 * continues. Invalid arithmetic, an invalid mask and unrepresentable money
 * are errors instead and fail the run.
 */
export type UnavailableReason =
  | "missing_mask"
  | "hidden_by_cutoff"
  | "missing_input"
  | "undefined_base"
  | "missing_forecast_base"
  | "missing_peer_shock"
  | "missing_fx_quote";
/**
 * Why part of a position's risk is not in a decomposition.
 */
export type UnmodelledReason =
  | {
      unmatched_dependency: {
        /**
         * The unmatched dependency, as its debug description.
         */
        dependency: string;
      };
    }
  | {
      undeclared_factor: {
        /**
         * The undeclared factor identifier.
         */
        factor_id: Id;
      };
    }
  | {
      uncalibrated_issuer: {
        /**
         * The position's issuer id; `None` when the instrument carries none.
         */
        issuer_id?: string | null;
      };
    };
/**
 * Free alpha or a root on the supplied increasing branch of the observed ATM quote.
 */
export type SabrFitMode =
  | "free"
  | {
      pinned: {
        /**
         * Positive closed alpha bracket in model scale units.
         *
         * @minItems 2
         * @maxItems 2
         */
        alpha_bracket: [number, number];
        /**
         * Positive absolute root tolerance in alpha units.
         */
        alpha_tolerance: number;
        /**
         * Positive maximum Brent updates per pin.
         */
        max_updates: number;
        /**
         * Positive ATM volatility error budget, no greater than the slice cap.
         */
        quote_tolerance: number;
      };
    };
/**
 * Model-owned transition used to advance the process.
 */
export type SchemeSpec =
  | "exact"
  | "exact_schwartz_smith"
  | "log_euler"
  | "qe"
  | "qe_m"
  | "lmm_predictor_corrector"
  | "rough_bergomi_euler"
  | "rough_heston_hybrid"
  | "cheyette_rough_frozen_amplitude";
/**
 * Historical scoring specification, using the same tags as the request.
 */
export type ScoringModel =
  | "altman_z_score"
  | "altman_z_prime"
  | "altman_z_double_prime"
  | "altman_em_score"
  | "ohlson_o_score"
  | "zmijewski_score";
/**
 * Descriptive Altman screen, with both boundaries in the grey interval.
 */
export type ScoringZone = "safe" | "grey" | "distress";
/**
 * Risk classes for SIMM categorization.
 */
export type SimmRiskClass =
  "interest_rate" | "credit_qualifying" | "credit_non_qualifying" | "equity" | "commodity" | "fx";
/**
 * Column storage variants supported by the table envelope.
 */
export type TableColumnData =
  | {
      type: "string";
      values: string[];
    }
  | {
      type: "nullable_string";
      values: (string | null)[];
    }
  | {
      type: "float64";
      values: NonFiniteF64Wire[];
    }
  | {
      type: "nullable_float64";
      values: (NonFiniteF64Wire | null)[];
    }
  | {
      type: "u_int32";
      values: number[];
    }
  | {
      type: "nullable_u_int32";
      values: (number | null)[];
    }
  | {
      type: "int64";
      values: number[];
    }
  | {
      type: "nullable_int64";
      values: (number | null)[];
    }
  | {
      type: "boolean";
      values: boolean[];
    }
  | {
      type: "nullable_boolean";
      values: (boolean | null)[];
    }
  | {
      type: "date";
      values: DateWire[];
    }
  | {
      type: "nullable_date";
      values: (DateWire | null)[];
    };
/**
 * Optional semantic hint for a column.
 */
export type TableColumnRole = "dimension" | "index" | "measure" | "attribute";
/**
 * Dated borrowing-base certificate update revising collateral balances and/or
 * availability reserves from `date` onward (piecewise constant).
 */
export interface AblBalanceUpdate {
  /**
   * Updated eligible balances keyed by [`AblCollateralCategory::name`].
   * Categories omitted from the map retain their prior balance.
   */
  category_balances?: {
    [k: string]: Money;
  };
  /**
   * Effective date of the borrowing-base certificate (strictly after
   * `issue_date` and on or before `maturity`).
   */
  date: DateWire;
  /**
   * Optional replacement reserve schedule effective from `date` onward.
   * `None` retains the previously active reserves.
   */
  reserves?: AblReserve[] | null;
}
/**
 * Currency-tagged monetary amount with safe arithmetic.
 *
 * Values retain decimal precision independently of ISO 4217 display precision.
 *
 * When you need configurable rounding during ingestion, use
 * [`Money::new_with_config`].
 */
export interface Money {
  /**
   * Monetary amount, carried on the wire as an exact decimal string rather
   * than a JSON number so no precision is lost in transit. Construction with
   * configuration applies the selected ingest scale; raw construction does not.
   */
  amount: DecimalWire;
  /**
   * ISO 4217 currency of `amount`. Arithmetic between two `Money` values
   * requires this to match; there is no implicit conversion.
   */
  currency: Currency;
}
/**
 * Availability or dilution reserve deducted from the gross ABL borrowing base
 * (for example landlord rent reserve, dilution reserve, or bank-product reserve).
 */
export interface AblReserve {
  /**
   * Reserve amount deducted from gross borrowing base, in the facility
   * currency (non-negative).
   */
  amount: Money;
  /**
   * Human-readable reserve name (for example `"dilution_reserve"`).
   */
  name: string;
}
/**
 * One collateral bucket contributing to a corporate ABL borrowing base
 * (for example eligible accounts receivable at an 85% advance rate or
 * eligible inventory at a 50% advance rate with a sublimit).
 */
export interface AblCollateralCategory {
  /**
   * Advance rate applied to eligible collateral, as a decimal in `[0, 1]`
   * (for example `0.85` for 85%).
   */
  advance_rate: number;
  /**
   * Opening eligible collateral balance in force from `issue_date`, in the
   * facility currency (non-negative).
   */
  eligible_balance: Money;
  /**
   * Optional maximum share of the gross borrowing base that this category
   * may represent, as a decimal in `(0, 1]` (for example `0.35` caps
   * inventory at 35% of gross borrowing base).
   */
  max_concentration?: number | null;
  /**
   * Unique identifier for the collateral category (for example `"accounts_receivable"`).
   */
  name: string;
  /**
   * Optional dollar cap on this category's borrowing-base contribution, in
   * the facility currency.
   */
  sublimit?: Money | null;
}
/**
 * Active market binding resolved during valuation, distinct from static
 * [`MarketDependencies`] declarations.
 */
export interface ActiveMarketBinding {
  /**
   * Optional basis or provenance qualifier (such as day count, scalar kind,
   * strike/spot coordinate, or override provenance).
   */
  basis?: string | null;
  /**
   * Source identifier (curve ID, surface ID, scalar ID, series ID, or `BASE/QUOTE` FX pair).
   */
  id: string;
  /**
   * Resolved source namespace / concrete artifact kind.
   */
  namespace: ActiveBindingNamespace;
  /**
   * Financial role in which the valuation consumed this source
   * (`"discount"`, `"forward"`, `"credit"`, `"inflation"`, `"credit_index"`,
   * `"volatility"`, `"scalar"`, `"fx"`, or `"series"`).
   */
  role: string;
}
/**
 * Specification for a single adjustment (add-back or deduction).
 */
export interface Adjustment {
  /**
   * Optional cap on the adjustment amount
   */
  cap?: AdjustmentCap | null;
  /**
   * Category for grouping (optional)
   */
  category?: string | null;
  /**
   * Unique identifier for this adjustment
   */
  id: string;
  /**
   * Human-readable name (e.g., "Synergies", "Management Fees")
   */
  name: string;
  /**
   * How the adjustment value is calculated
   */
  value: AdjustmentValue;
}
/**
 * Shared aggregate cap across a group of adjustments.
 */
export interface AdjustmentBasketCap {
  /**
   * Aggregate limit on the summed magnitudes of member adjustments.
   */
  cap: AdjustmentCap;
  /**
   * Unique identifier for the shared basket.
   */
  id: string;
  /**
   * Human-readable label shown in the normalization bridge.
   */
  name: string;
  /**
   * Which adjustments share this basket's cap headroom.
   */
  selector: BasketSelector;
}
/**
 * Advance rate applied to one collateral class.
 *
 * `asset_class` is the wire name of the [`AssetType`](super::AssetType)
 * variant (`"first_lien_loan"`, `"new_auto_loan"`, ...) or `"*"` for every
 * class without a more specific entry; collateral with no matching entry is
 * ineligible.
 */
export interface AdvanceRate {
  /**
   * Collateral class the rate applies to (`AssetType` wire name or `"*"`).
   */
  asset_class: string;
  /**
   * Eligibility criteria the collateral must meet to count.
   */
  eligibility?: EligibilityRule;
  /**
   * Advance rate as a decimal share of eligible balance (`0.8` = 80%).
   */
  rate: number;
}
/**
 * Eligibility criteria for collateral under an advance rate.
 */
export interface EligibilityRule {
  /**
   * Defaulted collateral is ineligible (the default).
   */
  exclude_defaulted?: boolean;
  /**
   * Non-performing rows (an unresolved `liquidation` timeline) are
   * ineligible (the default); the re-performing share becomes eligible
   * once the timeline resolves.
   */
  exclude_non_performing?: boolean;
  /**
   * Delinquent balance more than this many days past due is ineligible
   * (delinquency buckets are 30 days each, so `60` keeps the 30- and
   * 60-day buckets and drops the rest). `None` keeps every delinquent
   * balance eligible.
   */
  max_days_past_due?: number | null;
  /**
   * Collateral maturing after this date is ineligible.
   */
  max_maturity?: DateWire | null;
}
/**
 * Available-funds cap (net-WAC cap) specification.
 */
export interface AfcSpec {
  /**
   * Ids of tranches whose interest coupon is capped at the collateral's
   * (net) weighted-average coupon.
   */
  capped_tranches: string[];
  /**
   * Net-WAC carryover: the interest the cap withholds from each capped
   * tranche accrues as a carryover balance (no interest on it) repaid from
   * excess interest through a `net_wac_carryover` tier ahead of the
   * incentive fee and the residual. Off by default: the capped-off coupon
   * is then simply never owed.
   */
  carryover?: boolean;
  /**
   * Senior fee load (annualized basis points) ranking ahead of the capped
   * interest — typically servicing plus trustee fees. Subtracted from the
   * gross collateral WAC to form the **net**-WAC cap. When `None` the cap is
   * the gross collateral WAC.
   */
  net_wac_fee_bp?: number | null;
}
/**
 * Agency CMO instrument.
 *
 * Represents a CMO deal backed by agency MBS collateral with multiple
 * tranches that receive cashflows according to waterfall rules.
 */
export interface AgencyCmo {
  /**
   * Agency program
   */
  agency: AgencyProgram;
  /**
   * Attributes for tagging and selection.
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Authoritative underlying agency MBS collateral pool (required; inferred
   * collateral assumptions are retired under Record 18 item 1).
   */
  collateral: AgencyMbsPassthrough;
  /**
   * Deal name (e.g., "FNR 2024-1")
   */
  deal_name: Id;
  /**
   * Discount curve identifier.
   */
  discount_curve_id: Id;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue date
   */
  issue_date: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Reference tranche ID for pricing (which tranche to value)
   */
  reference_tranche_id: string;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Waterfall configuration with tranches
   */
  waterfall: CmoWaterfall;
}
/**
 * User-defined tags and key-value metadata for instrument classification.
 *
 * Tags are a sorted set of labels. Metadata is a sorted string-to-string map.
 * Both fields are public so callers can insert, remove, and iterate entries
 * directly. [`Attributes::add_tag`] and [`Attributes::set_meta`] are the
 * in-place writers; [`Attributes::with_tag`] and [`Attributes::with_meta`]
 * return the bag for construction chains.
 *
 * [`Attributes::matches_selector`] accepts three forms:
 *
 * - `"*"` matches every attribute set
 * - `"tag:<name>"` matches when that tag is present
 * - `"meta:<key>=<value>"` matches an exact metadata entry
 *
 * Any other selector text returns `false`.
 */
export interface Attributes {
  /**
   * Structured metadata associated with the instrument.
   */
  meta?: {
    [k: string]: string;
  };
  /**
   * User-defined tags for categorization.
   */
  tags?: string[];
}
/**
 * Agency MBS passthrough instrument (pool or specified pool).
 *
 * Represents an agency mortgage-backed security where principal and interest
 * payments from the underlying mortgage pool are passed through to investors
 * under the stated net security coupon (`1/12` full-month 30/360 accrual) and
 * gross WAC level-pay amortization.
 *
 * # Cashflow Sign Convention
 *
 * All cashflows are from the holder's (investor's) perspective:
 * - Principal and interest received are positive
 * - The initial purchase price is handled at trade level
 */
export interface AgencyMbsPassthrough {
  /**
   * Agency program (FNMA, FHLMC, GNMA I, GNMA II).
   */
  agency: AgencyProgram;
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes?: Attributes;
  /**
   * Net pass-through coupon paid to the investor, as an annual decimal
   * (`0.04` = 4%). Governs investor interest cash directly.
   */
  coupon: number;
  /**
   * Current continuing face amount (remaining principal balance in
   * `[0, original_face]`). Zero continuing face is permitted when pending
   * distributions remain owned or the pool is retired.
   */
  current_face: Money;
  /**
   * Day count convention for agency MBS accrual. Must be
   * [`DayCount::Thirty360`]; full monthly investor interest uses `1/12`
   * unconditionally per Rec 13 §3.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * Optional factor-vintage and publication metadata (Rec 13 §6).
   */
  factor_vintage?: FactorVintage | null;
  /**
   * Optional disclosed annual agency guarantee fee (g-fee) in basis points
   * (`25.0` = 0.25%), retained as provenance. Never defaulted to `0.0` when
   * omitted.
   */
  guarantee_fee_bp?: number | null;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue date of the pool.
   */
  issue_date: DateWire;
  /**
   * Weighted average loan age in whole months at the start of the issue
   * month. Places the pool on the PSA/CPR seasoning ramp: the issue month's
   * accrual reads month `issue_loan_age_months + 1`, advancing by one per
   * calendar month.
   */
  issue_loan_age_months: number;
  /**
   * Explicit end date of the latest accrual period whose P&I is already
   * settled or accounted for prior to the continuing projection.
   *
   * For seasoned pools valued after the issue month, supply either this
   * field or [`Self::factor_vintage`] rather than relying on date inference.
   */
  last_paid_accrual_end?: DateWire | null;
  /**
   * Legal final maturity date of the security. Ordinary no-prepayment
   * installments must fit within `maturity` unless an explicit
   * [`Self::terminal_principal_rule`] is authorized.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Original face amount (initial principal balance).
   */
  original_face: Money;
  /**
   * Explicit monthly distribution date, business-day adjustment, and
   * qualified holiday calendar rule (Rec 13 §2).
   */
  payment_rule: MbsPaymentRule;
  /**
   * Determined prior-month P&I distributions carried separately from the
   * continuing balance projection (Rec 13 §6).
   */
  pending_distributions?: PendingDistribution[];
  /**
   * Pool identifier (CUSIP or internal pool ID).
   */
  pool_id: Id;
  /**
   * Pool type label (generic or specified). Informational only: no
   * pricing, prepayment or metric calculation reads it.
   */
  pool_type?: PoolType;
  /**
   * Optional explicit refinancing-rate response policy for effective rate
   * risk and Monte Carlo OAS (Rec 14 §§2–3).
   */
  prepayment_response?: PrepaymentResponseSpec | null;
  /**
   * Prepayment model specification.
   */
  prepayment_spec: PrepaymentModelSpec;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Optional disclosed annual servicing fee in basis points (`25.0` = 0.25%),
   * retained as provenance. Never defaulted to `0.0` when omitted.
   */
  servicing_fee_bp?: number | null;
  /**
   * Optional separately authorized terminal principal discharge rule for a
   * legal final earlier than modeled WAM depletion (Rec 13 §1).
   */
  terminal_principal_rule?: TerminalPrincipalRule | null;
  /**
   * Weighted average coupon (gross annual rate on underlying mortgages).
   */
  wac: number;
  /**
   * Exact integer count of remaining modeled monthly installments on
   * `current_face`. Must be positive whenever `current_face > 0`.
   */
  wam_months: number;
}
/**
 * Explicit factor-vintage and publication provenance for an agency MBS
 * opening balance snapshot (Rec 13 §6).
 *
 * For post-distribution factor profiles, `F(m)` represents the continuing
 * balance after principal payable in distribution month `m` (accrual month
 * `m - 1`), so the continuing projection begins with accrual month
 * `(effective_year, effective_month)`.
 */
export interface FactorVintage {
  /**
   * Effective factor/distribution month (`1..=12`).
   */
  effective_month: number;
  /**
   * Effective factor/distribution year.
   */
  effective_year: number;
  /**
   * Information cut or publication date of this factor vintage.
   */
  publication_date?: DateWire | null;
  /**
   * Optional published factor in `[0, 1]`. When supplied, validated against
   * `current_face / original_face`.
   */
  published_factor?: number | null;
  /**
   * Optional publication source identifier (for example `"fnma_monthly_factor"`).
   */
  source?: string | null;
  /**
   * Optional publication or correction version label (for example `"v1"`).
   */
  version?: string | null;
}
/**
 * Instrument-owned pricing inputs that can materially change valuation.
 */
export interface InstrumentPricingOverrides {
  /**
   * Market-quoted values (prices, implied vol, spreads, upfront payments).
   */
  market_quotes?: MarketQuoteOverrides;
  /**
   * Model selection and tree pricing parameters.
   */
  model_config?: ModelConfig;
}
/**
 * Overrides for market-quoted values (prices, vols, spreads, upfront payments).
 *
 * # Price-driving fields
 *
 * The following fields, when set, override the model PV returned by
 * [`Instrument::base_value`](crate::instruments::Instrument::base_value)
 * for bonds. At most one may be set at a time — [`Self::validate`] enforces this.
 * Precedence (applied top-to-bottom inside `Bond::base_value`):
 *
 * 1. `quoted_dirty_price_currency` — currency units (bond native currency)
 * 2. `quoted_clean_price_pct` — percentage of par
 * 3. `quoted_ytm` — decimal YTM (e.g. `0.055` = 5.5%)
 * 4. `quoted_ytw` — decimal yield-to-worst
 * 5. `quoted_z_spread` — decimal Z-spread
 * 6. `quoted_oas` — decimal OAS
 * 7. `quoted_discount_margin` — decimal DM (FRNs)
 * 8. `quoted_i_spread` — decimal I-spread
 * 9. `quoted_asw_market` — decimal ASW (market convention)
 * 10. `quoted_japanese_simple_yield` — decimal Tokyo simple yield (単利)
 */
export interface MarketQuoteOverrides {
  /**
   * CreditDefaultSwap clean par-spread quote in basis points.
   *
   * Used only by CreditDefaultSwap risk replay, where it replaces the
   * matching contractual hazard-curve pillar. It does not drive PV, and no
   * other instrument (CdsIndex included) reads it.
   */
  cds_quote_bp?: number | null;
  /**
   * Implied volatility (overrides vol surface). When set on surface-driven
   * pricers, it is used as a flat σ across tenor and strike. Options on
   * futures read it as their only volatility input: decimal lognormal for
   * Black-76, futures-price points per √year for the normal model.
   */
  implied_volatility?: number | null;
  /**
   * Quoted asset-swap spread (market convention) in decimal.
   */
  quoted_asw_market?: number | null;
  /**
   * Quoted clean price in percent of par (e.g., `99.5` = 99.5% of par).
   *
   * Inflation-linked bonds quote this per 100 of real (unindexed) face.
   */
  quoted_clean_price_pct?: number | null;
  /**
   * Quoted dirty price in the bond's currency units.
   */
  quoted_dirty_price_currency?: number | null;
  /**
   * Quoted discount margin (for FRNs) in decimal.
   */
  quoted_discount_margin?: number | null;
  /**
   * Quoted I-spread in decimal.
   */
  quoted_i_spread?: number | null;
  /**
   * Quoted Japanese simple yield (単利) in decimal.
   *
   * Seeds a JGB from the Tokyo quoted yield without touching Street
   * [`Self::quoted_ytm`].
   */
  quoted_japanese_simple_yield?: number | null;
  /**
   * Quoted OAS (option-adjusted spread) in decimal: the whole spread over the
   * risk-free curve after the instrument's options. A credit curve adds nothing
   * to it. It has the instrument's `quote_compounding`, unless
   * `model_config.oas_quote_compounding` is set.
   */
  quoted_oas?: number | null;
  /**
   * Observed option premium: the total trade PV in the instrument currency
   * (notional, contract multiplier and position included).
   *
   * This is the target every `ImpliedVol` calculator inverts; it does not
   * drive PV and is not one of the mutually exclusive price-driving fields.
   */
  quoted_premium?: number | null;
  /**
   * Quoted yield-to-maturity in decimal (e.g., `0.055` = 5.5%).
   */
  quoted_ytm?: number | null;
  /**
   * Quoted yield-to-worst in decimal.
   */
  quoted_ytw?: number | null;
  /**
   * Quoted Z-spread in decimal (e.g., `0.0125` = 125bp).
   */
  quoted_z_spread?: number | null;
}
/**
 * Model selection and tree pricing parameters.
 */
export interface ModelConfig {
  /**
   * Select geometric control for a GBM arithmetic Asian by supplying 2 through
   * 10 million independent pilot groups. Requires an explicit held-out
   * `mc_paths` budget. Omission selects plain Monte Carlo.
   */
  asian_control_pilot_groups?: number | null;
  /**
   * Optional forward curve identifier for asset-swap spread metrics.
   *
   * When set, ASW par/market metrics project the floating receiver leg from
   * this forward curve instead of using a discount-curve par-rate proxy.
   */
  asw_forward_curve_id?: Id | null;
  /**
   * Contractual floating index used for asset-swap accruals and historical resets.
   */
  asw_index_id?: Id | null;
  /**
   * Black-Derman-Toy lognormal short-rate volatility (σ), as an annual
   * decimal proportion of the short rate (`0.20` = 20%).
   */
  bdt_sigma?: number | null;
  /**
   * Black-Karasinski mean-reversion speed (κ) of the log short rate, in
   * annualised units (`0.03` = 3% per year).
   */
  bk_mean_reversion?: number | null;
  /**
   * Black-Karasinski lognormal short-rate volatility (σ), as an annual
   * decimal proportion of the short rate (`0.20` = 20%).
   */
  bk_sigma?: number | null;
  /**
   * Exercise friction cost for issuer/borrower calls, expressed as **cents per 100 of par**.
   *
   * This models the real-world costs of refinancing / reissue (fees, OID, documentation),
   * by requiring the issuer/borrower to see sufficient economic benefit before exercising.
   *
   * ## Convention
   * - `0.0` (or `None`) means frictionless optimal exercise (pure model)
   * - `50.0` means **$0.50 per $100** of outstanding principal (0.50 points)
   * - `200.0` means **$2.00 per $100** of outstanding principal (2.00 points)
   *
   * The friction affects the **exercise decision threshold**, but redemption still occurs
   * at the contractual call price.
   *
   * On a term loan this selects the price-friction call rule. Set
   * [`Self::call_rate`] instead to select the call-rate rule; setting both is
   * an error.
   */
  call_friction_cents?: number | null;
  /**
   * Call-rate rule for borrower calls on a term loan priced on a tree.
   *
   * Selects how the borrower uses the loan's call schedule:
   * - unset, with `call_friction_cents` unset or zero: an optimal call as soon
   *   as the loan is worth more than its call price;
   * - `call_friction_cents` set: a call once the loan is worth that much more
   *   than its call price;
   * - `call_rate` set: a yearly call rate that moves smoothly with the loan's
   *   value, so price has no jump at a cutoff.
   *
   * It has no effect on a loan without a call schedule. Bonds reject it.
   */
  call_rate?: CallRateModel | null;
  /**
   * Optional government discount curve identifier for the bond `g_spread` metric.
   *
   * The metric subtracts this curve's par yield from the bond's yield. It
   * enters no price, and `g_spread` is an error when it is unset.
   */
  government_curve_id?: Id | null;
  /**
   * Mean-reversion speed of the hazard factor (κ_λ) on the rates-credit
   * lattice, annualised.
   *
   * `None` and `0.0` both mean no reversion. The centered binary law
   * requires interior branch weights and checks correlation at every row.
   */
  hazard_mean_reversion?: number | null;
  /**
   * Credit hazard-rate volatility for the two-factor rates-credit callable
   * lattice (σ_λ), annualised, in **absolute** decimal hazard-rate points
   * per √year.
   *
   * This is an additive-normal hazard volatility on the same scale as the
   * hazard rate itself: `0.02` means the instantaneous hazard diffuses by
   * about 2 percentage points of hazard per √year. It is **not** a relative
   * or lognormal credit-spread volatility — inserting a CDS-option quote
   * such as `0.35` here would be roughly an order of magnitude too large.
   * Convert a fractional spread vol first (see
   * [`models::credit::market_anchored`](finstack_quant_models::credit::market_anchored)):
   * `σ_λ = σ_fractional · λ_ref`.
   *
   * `None` and `0.0` are equivalent and both mean a **deterministic** credit
   * factor: the lattice still reprices the survival curve exactly, it just
   * carries no hazard diffusion. Requires `credit_curve_id` on the
   * instrument; setting it without one is a validation error rather than a
   * silent no-op.
   */
  hazard_sigma?: number | null;
  /**
   * Hull-White 1F mean-reversion speed override (κ), in annualised units.
   *
   * Companion to [`Self::hw1f_sigma`] or, on supported paths,
   * [`Self::hw1f_sigma_schedule`]. Omit both model inputs to use a
   * complete pre-fitted market model. Typical values range from 0.01 to 0.10.
   */
  hw1f_mean_reversion?: number | null;
  /**
   * Hull-White 1F short-rate absolute volatility override (σ), in annual decimal units.
   *
   * This is the **short-rate** σ used directly in the HW1F stochastic differential
   * equation `dr = [θ(t) − κr] dt + σ dW`. It is **not** an option implied
   * volatility (Black/Normal) and must not be confused with `implied_volatility`.
   *
   * Typical values: 0.005–0.015 (50–150 bp/year annualised short-rate vol).
   * A value of 0.20 (a typical lognormal swaption vol) would be approximately
   * 13–40× too large and would produce a wildly mis-priced HW tree.
   *
   * Supply this override with [`Self::hw1f_mean_reversion`]. Pricing
   * requires a complete finite pair or a complete pre-fitted market
   * model. Explicit cap and floor inputs admit zero volatility and
   * zero mean reversion. A scalar cap or floor override conflicts with
   * a fitted volatility schedule for the same discount curve, projection
   * curve and index. Other models require positive parameters
   * except for the deterministic bond cases below.
   *
   * This is the only short-rate volatility input of both bond lattices:
   * the rates-only Hull-White tree (callable bond without
   * `credit_curve_id`) and the **rates-credit** callable path. Neither
   * reads `implied_volatility`, which is an option quote; the rates-credit
   * path rejects it outright. On both bond lattices an explicit `0.0`
   * selects deterministic rates (the rates-only tree still requires a
   * positive `hw1f_mean_reversion`); it is the only rates-only setting
   * that prices floating coupons. The rates-credit model
   * checks stochastic support and variance retention on the actual grid.
   */
  hw1f_sigma?: number | null;
  /**
   * Optional piecewise-constant Hull-White short-rate volatility schedule.
   *
   * The schedule is right-continuous and starts at time zero. Each knot
   * sets the absolute annual short-rate volatility until the next knot.
   * For caps and floors, supply it with [`Self::hw1f_mean_reversion`]
   * and omit [`Self::hw1f_sigma`]. Times are ACT/365F years from valuation.
   */
  hw1f_sigma_schedule?: PiecewiseConstantCurve | null;
  /**
   * Additional independent base streams for fitting a callable HW1F issuer policy. Defaults to the pricing group count.
   */
  hw1f_training_groups?: number | null;
  /**
   * Binomial lattice construction for American and Bermudan equity options
   * (`leisen_reimer` or `crr`). Defaults to `leisen_reimer` when omitted.
   */
  lattice_method?: LatticeMethod | null;
  /**
   * Pre-calibrated flat LMM forward-rate volatility loading scale.
   *
   * This is the positive annualized decimal scale applied to the Bermudan
   * LMM loading shape. Obtain it from the top-level calibration helper;
   * pricing never reads or fits a volatility surface.
   */
  lmm_base_vol?: number | null;
  /**
   * Explicit checked configuration for LMM/BGM Bermudan swaption pricing.
   *
   * Supplies authored displacement, loading profile, disjoint training and
   * held-out pricing base-group budgets, root Philox seed, discretization
   * step count, polynomial basis degree, and out-of-sample LSMC flag.
   */
  lmm_bermudan?: LmmBermudanConfig | null;
  /**
   * Optional antithetic-variates override for Monte Carlo pricing.
   *
   * `None` keeps the selected pricer's default. Structured equity pricers
   * default to `true`; set `Some(false)` only for controlled diagnostics.
   */
  mc_antithetic?: boolean | null;
  /**
   * Optional independent-estimator count for Monte Carlo pricers.
   *
   * When set, overrides the selected pricer's default simulation size.
   * Antithetic sampling evaluates two factor paths per independent estimator.
   * The rates-credit bond engine defaults to 20,000 estimators per training
   * and pricing stage; other pricers retain their own defaults. Intended for
   * tests, benchmarks, and controlled revaluation, not as a market quote.
   */
  mc_paths?: number | null;
  /**
   * Optional Monte Carlo seed label.
   *
   * Monte Carlo pricers derive their RNG seed as
   * `derive_seed(instrument_id, label)`, so the same label always replays
   * the same random streams for the same instrument. `None` seeds with the
   * pricer's base label. Finite-difference Greeks set a fixed label on the
   * repriced clone so base and bumped legs share common random numbers.
   */
  mc_seed_scenario?: string | null;
  /**
   * Optional absolute target for the Monte Carlo confidence-interval
   * half-width in instrument currency.
   *
   * The Heston, piecewise GBM and rates-credit bond engines consume
   * their full budgets. They reject the completed estimate if its
   * 95% confidence interval exceeds this positive finite half-width.
   */
  mc_target_ci_half_width?: number | null;
  /**
   * Compounding of the OAS, when it differs from the instrument's other
   * spread quotes. Unset, the OAS uses the instrument's `quote_compounding`;
   * agency MBS and structured-credit tranches, which state none, use semiannual.
   *
   * The OAS is added to the risk-free rate on its compounding: a semiannual
   * (`{"periodic": 2}`) OAS discounts at `1 + (z + oas) / 2` per half
   * year. Must be `"continuous"` or periodic. The Bloomberg OAS screen shows
   * a semiannual curve for a euro bond too, whose Z-spread is annual, so set
   * this to `{"periodic": 2}` to compare such a bond with it.
   */
  oas_quote_compounding?: Compounding | null;
  /**
   * Instantaneous correlation between the short-rate and hazard-rate
   * shocks on the rates-credit lattice, in `[-1, 1]`.
   *
   * Supply an explicit value for two positive volatilities, including
   * zero for independence. Omit when either factor is deterministic.
   * Requires `credit_curve_id`.
   *
   * Feasibility depends on the mean-reversion settings — see
   * [`Self::hazard_mean_reversion`].
   */
  rate_credit_correlation?: number | null;
  /**
   * Required absolute premium and relative time-value tolerances on the rough Heston Fourier route.
   */
  rough_heston_fourier?: RoughHestonControls | null;
  /**
   * Maximum total kernel-cell visits plus state updates, including both
   * antithetic legs. Required on live rough equity Monte Carlo routes.
   */
  rough_history_budget?: number | null;
  /**
   * Positive count of uniform base intervals for live rough equity Monte Carlo.
   * Rough Bergomi adds interior strip ends before checking the history budget.
   */
  rough_steps?: number | null;
  /**
   * Explicitly select parallel (true) or serial (false) execution for live
   * rough equity Monte Carlo. Either choice uses the same estimator streams.
   */
  rough_use_parallel?: boolean | null;
  /**
   * Explicit Monte Carlo time discretization density (steps per year) for
   * stochastic-volatility Monte Carlo pricers such as Heston QE.
   *
   * Must be finite and strictly positive when supplied. Required explicitly
   * by `EquityOption` Heston Monte Carlo (no implicit `252.0` default).
   */
  steps_per_year?: number | null;
  /**
   * Pool-granularity policy for structured-credit copula default models.
   *
   * Required for copula defaults. `PerName` realizes finite-pool indicators
   * and `ConditionalFraction` applies each name's conditional probability.
   * Ignored for other default models.
   */
  structured_credit_pool_granularity?: PoolGranularity | null;
  /**
   * Explicit positive count `m` of equal subdivisions per civil day for dated
   * rates-credit lattices (`N = d * m`, ACT/365F horizon `d / 365`).
   *
   * When set, every calendar date `k` days from model origin lands on exact
   * node `k * m` without minimum-step rounding. Must be at least 1 when
   * supplied.
   */
  substeps_per_day?: number | null;
  /**
   * Optional discount curve identifier for tree-based option/OAS models.
   *
   * Some vendor OAS screens use a model curve distinct from the bond's pricing
   * or spread curve. When set, tree pricers calibrate to this curve while
   * non-tree spread metrics continue to use the instrument's discount curve.
   */
  tree_discount_curve_id?: Id | null;
  /**
   * Short-rate lattice for the rates-only bond tree (`hull_white`,
   * `black_derman_toy` or `black_karasinski`). Required explicitly for the
   * rates-only bond tree.
   */
  tree_model?: ShortRateTreeModel | null;
  /**
   * Maximum node evaluations per dated equity, commodity or convertible tree. The owner default is 10,000,000.
   */
  tree_node_budget?: number | null;
  /**
   * Tree step count; dated equity, commodity and convertible lattices treat this as the minimum target for exact event alignment.
   */
  tree_steps?: number | null;
  /**
   * Volatility surface extrapolation policy when `implied_volatility` is not set.
   */
  vol_surface_extrapolation?: VolSurfaceExtrapolation;
}
/**
 * How often borrowers call a term loan, as a yearly rate that depends on the
 * loan's value and its time to maturity.
 *
 * The borrower does not call at a fixed cutoff. With `x` the loan's value if
 * held less its call price, in points per 100 of outstanding principal, and
 * `tau` the years to maturity, loans are called at a yearly rate that
 *
 * - equals `base_rate` at the call price;
 * - halves for every `discount_halving_points * tau` points of discount, so a
 *   distressed loan is rarely repaid at par;
 * - gains `(x / premium_scale_points)^2` above the call price, so a loan worth
 *   well above it is almost certain to be refinanced;
 * - rises inside the last two years, so that `maturity_refinanced_share` of the
 *   loans at the call price are refinanced between two years and one year
 *   before maturity, on top of `base_rate`.
 *
 * The four inputs describe the market rather than one borrower, so the same
 * set serves premium, par and distressed loans. All four are required and none
 * has a default. The lender receives the contractual call price. Yearly rates
 * run on actual days over 365. Where calls are allowed only on coupon dates,
 * each date covers the time up to the next one.
 */
export interface CallRateModel {
  /**
   * Share of loans called in a year when the loan is worth its call price,
   * as a decimal in `[0, 1)`: `0.22` means 22% a year. Raise it when
   * acquisition and refinancing activity is high.
   */
  base_rate: number;
  /**
   * Discount to the call price that halves the call rate, in points per 100
   * of outstanding principal **for each year to maturity**. Must be positive.
   */
  discount_halving_points: number;
  /**
   * Share of loans worth their call price that are refinanced between two
   * years and one year before maturity, beyond `base_rate`, as a decimal in
   * `[0, 1)`. The same yearly rate continues to maturity.
   */
  maturity_refinanced_share: number;
  /**
   * Premium over the call price, in points per 100 of outstanding principal,
   * that adds a continuously compounded call rate of 100% a year. Twice the
   * premium adds four times the rate. Must be positive; smaller values move
   * the rule towards an optimal call.
   */
  premium_scale_points: number;
}
/**
 * A finite, right-continuous piecewise-constant curve.
 */
export interface PiecewiseConstantCurve {
  /**
   * @minItems 1
   */
  times: [number, ...number[]];
  /**
   * @minItems 1
   */
  values: [number, ...number[]];
}
/**
 * Checked explicit configuration for LMM Bermudan pricing.
 *
 * Carries no implicit path, seed, basis, displacement, loading-profile, or
 * in-sample defaults. Training and pricing base-group budgets are disjoint:
 * Philox training groups use `[0, train_groups)` and held-out pricing groups
 * use `[train_groups, train_groups + price_groups)`.
 */
export interface LmmBermudanConfig {
  /**
   * Pair each base group as `(Z, -Z)` antithetic legs.
   */
  antithetic: boolean;
  /**
   * Total-degree polynomial regression order (`0..=3`).
   */
  basis_degree: number;
  /**
   * Signed common displacement `d` for shifted-lognormal forwards.
   */
  displacement: number;
  /**
   * Explicit versioned two-factor loading shape.
   */
  loading_profile: LmmLoadingProfile;
  /**
   * Minimum simulation intervals between consecutive critical dates.
   */
  min_steps_between_events: number;
  /**
   * Held-out out-of-sample policy evaluation (required `true`).
   */
  oos_lsmc: boolean;
  /**
   * Disjoint held-out pricing base-group count (must lie in `2..=10_000_000`).
   */
  price_groups: number;
  /**
   * Exact Philox root seed serialized as a decimal string on the wire.
   */
  seed: SeedWire;
  /**
   * Disjoint training base-group count (must lie in `2..=10_000_000`).
   */
  train_groups: number;
}
/**
 * Explicit error controls for a discounted rough Heston premium.
 */
export interface RoughHestonControls {
  /**
   * Positive absolute tolerance in discounted premium per unit.
   */
  price_abs_tol: number;
  /**
   * Relative tolerance strictly between zero and one, applied to time value.
   */
  price_rel_tol: number;
}
/**
 * Metric-time overrides derived from an instrument's pricing metadata.
 */
export interface MetricPricingOverrides {
  /**
   * Breakeven configuration: which parameter to solve for and solve mode.
   */
  breakeven_config?: BreakevenConfig | null;
  /**
   * Bump sizes for finite-difference sensitivities.
   */
  bump_config?: BumpConfig;
  /**
   * Explicit signed opening funding amount `B` used by carry decomposition
   * (`F = B * (1 / D_f(open, H) - 1)`). Absent means unfunded (zero funding
   * cost); never inferred from `base_value` or repo-curve presence.
   */
  carry_funding_amount?: Money | null;
  /**
   * Explicit implied-volatility inversion controls (`max_vol`, `vol_tol`,
   * `max_iterations`, `price_abs_tol`, `price_rel_tol`) required by
   * registered `MetricId::ImpliedVol` on European equity options.
   */
  iv_controls?: IvControls | null;
  /**
   * Day basis for the per-day analytic option theta (`calendar_365` or
   * `trading_252`). `None` uses calendar-day theta (annual theta / 365).
   */
  theta_day_basis?: ThetaDayBasis | null;
  /**
   * Theta / carry horizon over which time decay is measured (for example
   * 1D, 1W, 1M, 3M; wire form `{"count": 1, "unit": "weeks"}`). Day and
   * week tenors roll a fixed number of days, month and year tenors roll
   * calendar months (EOM-aware). `None` uses one day.
   */
  theta_period?: Tenor | null;
  /**
   * Historical VaR / Expected Shortfall configuration override.
   */
  var_config?: VarConfig | null;
}
/**
 * Configuration for the breakeven calculator.
 */
export interface BreakevenConfig {
  /**
   * Solve mode.
   */
  mode: BreakevenMode;
  /**
   * Which valuation parameter to solve for.
   */
  target: BreakevenTarget;
}
/**
 * Bump sizes for finite-difference sensitivity calculations.
 */
export interface BumpConfig {
  /**
   * Custom credit spread bump size override (in basis points, e.g., 1.0 for 1bp).
   *
   * Used by CS01 calculations that bump par spreads / hazard calibration quotes.
   */
  credit_spread_bump_bp?: number | null;
  /**
   * Parallel rate bump in basis points (1.0 = 1bp).
   *
   * Sizes DV01, rho, foreign rho and forward PV01. Results stay reported per
   * 1bp: `(pv_bumped - pv) / rate_bump_bp`. `None` uses the
   * `valuations.sensitivities.v1` value (default 1bp).
   */
  rate_bump_bp?: number | null;
  /**
   * Spot bump as a decimal fraction of spot (0.01 = 1%).
   *
   * Sizes every finite-difference spot greek (delta, gamma, vanna, charm,
   * speed, color, FX delta). When set it also replaces the adaptive spot
   * bump. `None` uses the `valuations.sensitivities.v1` value (default 1%).
   */
  spot_bump_decimal?: number | null;
  /**
   * Explicit opt-in for quote-replay rate DV01 (`ShockBasis::RateQuote`) on
   * calibrated rate curves. `None` or `Some(false)` uses direct zero-rate
   * shocks (`ShockBasis::DirectRate`) without auto-switching on recipe
   * presence (Rec 09 Cl. 7-8).
   */
  use_rate_quote_replay?: boolean | null;
  /**
   * Absolute volatility bump in decimal volatility (0.01 = 1 vol point).
   *
   * Sizes every finite-difference volatility greek (vega, vanna, volga, FX
   * vega). `None` uses the `valuations.sensitivities.v1` value (default
   * 1 vol point). Results stay reported per 1 vol point.
   */
  vol_bump_decimal?: number | null;
  /**
   * Yield bump in basis points (1.0 = 1bp) for numerical yield duration and
   * convexity: InflationLinkedBond `RealDuration` and structured-credit
   * `DurationMod`/`Convexity`.
   *
   * `None` keeps each metric's default shock (1bp for duration, 10bp for
   * structured-credit convexity).
   */
  ytm_bump_bp?: number | null;
}
/**
 * Search interval and paired premium replay tolerances. No defaults are inferred.
 */
export interface IvControls {
  /**
   * Positive budget of Brent updates after endpoint evaluation.
   */
  max_iterations: number;
  /**
   * Inclusive upper bound on annual volatility in model units.
   */
  max_vol: number;
  /**
   * Absolute premium tolerance in the original price units.
   */
  price_abs_tol: number;
  /**
   * Relative tolerance as a fraction of each target premium.
   */
  price_rel_tol: number;
  /**
   * Positive absolute stopping tolerance in annual volatility units.
   */
  vol_tol: number;
}
/**
 * A parsed tenor representing a time period.
 *
 * Tenors are commonly used in financial markets to specify maturities,
 * payment frequencies, and rate fixing periods.
 */
export interface Tenor {
  /**
   * Number of `unit` periods in the tenor. Must be at least 1; `0` is
   * rejected because a zero-length period makes schedule generation loop.
   */
  count: number;
  /**
   * Calendar unit the count is expressed in, such as days, weeks, months,
   * or years.
   */
  unit: TenorUnit;
}
/**
 * Configuration for VaR calculation.
 *
 * Requires explicit `confidence_level` and `method` (no silent defaults).
 * The historical window/observation count is derived from
 * [`crate::metrics::risk::MarketHistory`].
 */
export interface VarConfig {
  /**
   * Opt-in flag allowing the cubic Newton forward volatility-edge stencil
   * at amplitudes `h/3, 2h/3, h` when the negative Taylor step lies outside
   * a volatility `>= 0` boundary and all three positive amplitudes qualify.
   */
  allow_vol_edge_stencil?: boolean;
  /**
   * Confidence level strictly in `(0.5, 1)` (e.g., 0.95 for 95% VaR, 0.99 for 99% VaR)
   */
  confidence_level: TailConfidenceF64Wire;
  /**
   * VaR calculation method
   */
  method: VarMethod;
  /**
   * Optional reporting currency for portfolio aggregation.
   *
   * When omitted, same-currency portfolios use their natural currency.
   * Mixed-currency portfolios must set this explicitly.
   */
  reporting_currency?: Currency | null;
  /**
   * Explicit dimensionless step amplitude `0 < h <= 1` for
   * [`VarMethod::TaylorApproximation`] along each joint scenario vector.
   *
   * Required when `method` is [`VarMethod::TaylorApproximation`]. No
   * automatic normalizing scale or boundary shrinking is applied.
   */
  taylor_step?: number | null;
}
/**
 * Explicit monthly distribution date and calendar rule for an agency MBS.
 *
 * Replaces the retired `stated_delay_days` heuristic and hardcoded `usny`
 * calendar per Rec 13 §2. Every payment rule explicitly binds a positive
 * month offset from the original accrual month, an unclamped day-of-month
 * rule, a business-day adjustment convention, and a qualified holiday
 * calendar identifier.
 */
export interface MbsPaymentRule {
  /**
   * Business-day adjustment convention applied to the unadjusted due date.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Qualified holiday calendar identifier (for example `"usny"` for
   * Federal Reserve New York business days). Never silently defaulted.
   */
  calendar_id: string;
  /**
   * Positive number of calendar months after the accrual month in which
   * distribution occurs (for example `1` for regular M+1 agency remittance).
   */
  month_offset: number;
  /**
   * Unadjusted day-of-month rule within the distribution month.
   */
  payment_day: PaymentDayRule;
}
/**
 * Determined prior-month P&I distribution carried separately from the
 * continuing balance projection (Rec 13 §6).
 *
 * Actual pending distributions are never reconstructed from continuing
 * `current_face`, modeled WAM, or today's PSA. When `reflected_in_current_face`
 * is `true`, the pending principal is already reflected in opening
 * `current_face` and does not reduce the continuing principal track a second
 * time.
 */
export interface PendingDistribution {
  /**
   * Last calendar day of the accrual month that generated this P&I.
   */
  accrual_end: DateWire;
  /**
   * First calendar day of the accrual month that generated this P&I.
   */
  accrual_start: DateWire;
  /**
   * Authorized actual remittance cash date (must not be inferred from a
   * past scheduled date).
   */
  cash_date: DateWire;
  /**
   * Determined investor interest receipt for this distribution (`>= 0`).
   */
  interest: Money;
  /**
   * Determined total principal receipt for this distribution (`>= 0`).
   * Published as total principal repayment without fabricating a
   * scheduled/voluntary split.
   */
  principal: Money;
  /**
   * Record date establishing entitlement to this distribution.
   */
  record_date: DateWire;
  /**
   * Whether `principal` has already been deducted from opening
   * `current_face`.
   */
  reflected_in_current_face: boolean;
  /**
   * Original scheduled payment date under the security's payment rule.
   */
  scheduled_payment_date: DateWire;
  /**
   * Ownership and payment state of this distribution.
   */
  status: PendingDistributionStatus;
}
/**
 * Scenario-only valuation adjustments.
 */
export interface ScenarioPricingOverrides {
  /**
   * Scenario price shock as a decimal fraction (`-0.05` = a -5% price
   * shock).
   *
   * When set, valuation helpers apply it as a multiplier:
   * `price * (1 + scenario_price_shock_decimal)`.
   */
  scenario_price_shock_decimal?: number | null;
  /**
   * Scenario spread shock in basis points (e.g., `150.0` for +150 bp widening).
   *
   * Applied as an additional flat Z-spread during valuation by pricers that
   * support spread-based revaluation. Currently consumed by `Bond::base_value`
   * for bonds without embedded options, without an assigned credit curve, and
   * without a price-pinning quote override other than `quoted_z_spread`
   * (where the shock is additive on the quoted spread). See
   * [`Instrument::scenario_spread_shock_supported`](crate::instruments::Instrument::scenario_spread_shock_supported).
   *
   * Setting this on an unsupported configuration produces a validation error
   * at pricing time rather than a silent no-op. For hazard-priced (credit
   * curve) bonds, shock the hazard curve instead (e.g. a par-CDS curve bump).
   */
  scenario_spread_shock_bp?: number | null;
}
/**
 * Authorized literal terminal principal discharge rule when legal final
 * maturity precedes the modeled WAM depletion (Rec 13 §1).
 *
 * Without this explicit rule, an MBS whose ordinary no-prepayment installments
 * extend past `maturity` fails validation rather than silently truncating
 * projection or forcing `remaining_months = 1`.
 */
export interface TerminalPrincipalRule {
  /**
   * Final accrual month end on which all remaining modeled residual
   * principal is contractually discharged (must be `<= maturity`).
   */
  final_accrual_month_end: DateWire;
  /**
   * Authorized cash remittance date for the terminal discharge (must follow
   * `final_accrual_month_end`).
   */
  payment_date: DateWire;
}
/**
 * CMO waterfall configuration.
 */
export interface CmoWaterfall {
  /**
   * Whether to use pro-rata allocation within same priority
   */
  pro_rata_same_priority: boolean;
  /**
   * Tranches in the deal (ordered by priority for sequential)
   */
  tranches: CmoTranche[];
}
/**
 * CMO tranche definition.
 */
export interface CmoTranche {
  /**
   * Coupon rate (0.0 for PO)
   */
  coupon: number;
  /**
   * Current face amount
   */
  current_face: Money;
  /**
   * Tranche identifier (e.g., "A", "B", "IO")
   */
  id: string;
  /**
   * Original face amount
   */
  original_face: Money;
  /**
   * Original dated PAC principal targets and collar; required only for PAC tranches.
   */
  pac_schedule?: PacSchedule | null;
  /**
   * Payment priority (1 = highest for sequential)
   */
  priority: number;
  /**
   * Tranche type
   */
  tranche_type: CmoTrancheType;
}
/**
 * Original contractual PAC schedule. Pricing never regenerates these targets.
 */
export interface PacSchedule {
  /**
   * PAC collar
   */
  collar: PacCollar;
  /**
   * Strictly increasing dated planned ending balances fixed at construction.
   */
  payments: PacPayment[];
}
/**
 * PAC collar boundaries.
 */
export interface PacCollar {
  /**
   * Lower collar speed as a multiple of the standard PSA curve (`1.0` =
   * 100% PSA).
   */
  lower_speed_multiplier: number;
  /**
   * Upper collar speed as a multiple of the standard PSA curve (`3.0` =
   * 300% PSA).
   */
  upper_speed_multiplier: number;
}
/**
 * Dated contractual PAC planned ending balance, in the tranche currency's
 * major units (Record 18 item 4).
 */
export interface PacPayment {
  /**
   * Contractual payment date, including the collateral's payment delay.
   */
  date: DateWire;
  /**
   * Planned ending principal balance on this distribution date, finite,
   * nonnegative, and non-increasing across dates (`0.0` targets full
   * retirement).
   */
  planned_ending_balance: number;
}
/**
 * TBA (To-Be-Announced) forward trade.
 *
 * Represents a forward contract to buy or sell agency MBS at a specified
 * price for a future settlement date. Requires explicit collateral authority
 * via `assumed_pool`, `generic_assumptions`, or `delivery_allocation` (no
 * embedded default assumptions).
 */
export interface AgencyTba {
  /**
   * Agency program (FNMA, FHLMC, GNMA I, GNMA II).
   */
  agency: AgencyProgram;
  /**
   * Optional representative assumed pool for valuation.
   */
  assumed_pool?: AgencyMbsPassthrough | null;
  /**
   * Attributes for tagging and selection.
   */
  attributes?: Attributes;
  /**
   * Pass-through coupon rate (e.g. `0.04` for 4%).
   */
  coupon: number;
  /**
   * Complete authorized SIFMA Chapter 8 multi-lot delivery allocation
   * (Rec 15 §2).
   */
  delivery_allocation?: TbaDeliveryLot[] | null;
  /**
   * Settlement and DVP delivery lifecycle state (Rec 15 §1).
   */
  delivery_state?: TbaDeliveryState;
  /**
   * Discount curve identifier for the trade invoice leg.
   */
  discount_curve_id: Id;
  /**
   * Expressly authored generic collateral assumptions when no specific
   * `assumed_pool` or `delivery_allocation` is supplied (Rec 15 §2).
   */
  generic_assumptions?: GenericPoolAssumptions | null;
  /**
   * Unique instrument identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Agreed trade current face target, in the trade currency.
   */
  notional: Money;
  /**
   * Optional current/original face factor in `(0, 1]` used to reconcile
   * against `assumed_pool` or `generic_assumptions` when specified.
   */
  pool_factor?: number | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * SIFMA settlement class of the deliverable pools (A/B/C/D).
   */
  settlement_class: SifmaSettlementClass;
  /**
   * Explicit contractual settlement date override.
   */
  settlement_date?: DateWire | null;
  /**
   * Settlement month (`1..=12`).
   */
  settlement_month: number;
  /**
   * Settlement year.
   */
  settlement_year: number;
  /**
   * Original loan term.
   */
  term: TbaTerm;
  /**
   * Optional trade date.
   */
  trade_date?: DateWire | null;
  /**
   * Clean trade price (percentage of par, e.g. `98.5`).
   */
  trade_price: number;
}
/**
 * One SIFMA Chapter 8 delivery lot (standard $1M lot or odd-lot balance).
 *
 * Variance (±0.01% of `target_current_face`) and maximum pool count (up to
 * 3 pools per lot) are enforced independently on every lot so a multi-million
 * aggregate cannot mask a single-lot variance breach.
 */
export interface TbaDeliveryLot {
  /**
   * Allocated pool pieces delivering into this lot (1..=3 pools per lot).
   */
  pools: TbaAllocatedPool[];
  /**
   * Agreed target current face of this lot (for example $1,000,000).
   */
  target_current_face: Money;
}
/**
 * One allocated pool piece within a SIFMA Chapter 8 delivery lot (Rec 15 §2).
 */
export interface TbaAllocatedPool {
  /**
   * Authorized settlement current face delivered from this pool (`B_i`).
   */
  delivered_current_face: Money;
  /**
   * Authorized original face delivered from this pool (`O_i`).
   */
  delivered_original_face: Money;
  /**
   * Applicable published factor reconciling `O_i * factor == B_i`.
   */
  factor: number;
  /**
   * Original loan term of the mortgage pool (must match the TBA term).
   */
  original_term: TbaTerm;
  /**
   * Delivered mortgage pool contract.
   */
  pool: AgencyMbsPassthrough;
  /**
   * Optional exact original-face stipulation for specified-pool trades.
   */
  stipulated_original_face?: Money | null;
  /**
   * Explicit UMBS good-delivery eligibility evidence. Required `true` for
   * FNMA/FHLMC UMBS delivery; issuer alone is insufficient (for example,
   * legacy Freddie Mac Gold PCs are not UMBS-eligible).
   */
  umbs_eligible: boolean;
}
/**
 * Expressly authored generic collateral assumption snapshot for TBA valuation
 * when neither a representative `assumed_pool` nor a `delivery_allocation` is
 * supplied (Rec 15 §2).
 *
 * Replaces the retired embedded `tba_assumptions.v1.json` defaults.
 */
export interface GenericPoolAssumptions {
  /**
   * Optional disclosed annual guarantee fee in basis points (provenance only).
   */
  guarantee_fee_bp?: number | null;
  /**
   * Issue date of the generic collateral snapshot.
   */
  issue_date: DateWire;
  /**
   * Weighted average loan age at issue month start, in whole months.
   */
  issue_loan_age_months: number;
  /**
   * Legal final maturity date of the generic collateral snapshot.
   */
  maturity: DateWire;
  /**
   * Explicit payment and calendar rule under Rec 13 §2.
   */
  payment_rule: MbsPaymentRule;
  /**
   * Current-to-original face factor in `(0, 1]`.
   */
  pool_factor: number;
  /**
   * Optional explicit refinancing-rate response policy under Rec 14 §§2–3.
   */
  prepayment_response?: PrepaymentResponseSpec | null;
  /**
   * Explicit prepayment model specification.
   */
  prepayment_spec: PrepaymentModelSpec;
  /**
   * Optional disclosed annual servicing fee in basis points (provenance only).
   */
  servicing_fee_bp?: number | null;
  /**
   * Gross weighted average mortgage coupon (annual decimal, finite, `>= 0`).
   */
  wac: number;
  /**
   * Remaining weighted average maturity in whole months (`>= 1`).
   */
  wam_months: number;
}
/**
 * Report describing what happened during [`crate::ScenarioEngine::apply`].
 */
export interface ApplicationReport {
  /**
   * Size of every market and instrument shock applied, in application
   * order: one entry per accepted effect, so the entries reconcile with
   * [`changes`](Self::changes) (every market target named there appears
   * here at least once, and the instrument indices here union to
   * `changes.changed_instrument_indices`).
   *
   * Statement-forecast operations, rate bindings and the time roll are not
   * listed. Empty when the scenario applied no market or instrument shock,
   * and on reports deserialized from JSON written before this field
   * existed.
   */
  applied_shocks?: AppliedShock[];
  /**
   * Authoritative metadata describing the state changed by applied effects.
   */
  changes: ScenarioChangeManifest;
  /**
   * Number of direct (non-hierarchy) operations produced after hierarchy
   * expansion and resolution-mode deduplication. Deduplication can make
   * this smaller than `user_operations`. Because
   * `operations_applied` counts effects rather than operations, the two
   * counters are not directly comparable.
   */
  expanded_operations: number;
  /**
   * Audit stamp describing the numeric mode, rounding context, and FX
   * policy under which the scenario was applied.
   */
  meta?: ResultsMeta | null;
  /**
   * Number of effects successfully applied to the execution context.
   *
   * One user-level operation can produce zero, one, or many effects after
   * hierarchy expansion and target resolution. This low-level effect count
   * is therefore not an operation-coverage ratio; inspect `changes` and
   * `warnings` to determine which targets changed or were skipped.
   */
  operations_applied: number;
  /**
   * Roll-forward report from the Phase 0 `TimeRollForward` operation,
   * when the scenario contained one. Carries the per-instrument carry
   * decomposition and the new valuation date; instruments whose valuation
   * failed during the roll are also surfaced as
   * [`Warning::TimeRollInstrumentFailed`] entries in `warnings`.
   */
  time_roll?: RollForwardReport | null;
  /**
   * Number of user-provided `OperationSpec` entries in the scenario
   * (before hierarchy expansion and deduplication).
   */
  user_operations: number;
  /**
   * Structured warnings generated during application (non-fatal).
   */
  warnings: Warning[];
}
/**
 * One shock the engine applied, in application order.
 *
 * [`ScenarioChangeManifest`] says *which* targets changed (deduplicated, for
 * cache invalidation); this says *by how much*. A target shocked by several
 * effects has one entry per effect.
 */
export interface AppliedShock {
  /**
   * Market target or instruments the shock was applied to.
   */
  applies_to: AppliedShockTarget;
  /**
   * Stored level before and after the shock.
   *
   * Present only for scalar price targets
   * ([`ScenarioMarketTarget::EquityPrice`]), where both levels are read
   * from the market context around the mutation. Absent for FX, curves,
   * surfaces and instruments.
   */
  level_change?: LevelChange | null;
  /**
   * Size, unit and shape of the shock.
   */
  shock: ShockMagnitude;
}
/**
 * Level of a scalar market value immediately before and after a shock.
 */
export interface LevelChange {
  /**
   * Stored level after the shock, in the same units.
   */
  after: number;
  /**
   * Stored level before the shock, in the scalar's own units (the amount
   * for a monetary price).
   */
  before: number;
}
/**
 * One requested curve-node shock, as written on the operation.
 */
export interface ShockNode {
  /**
   * Tenor label of the node as supplied on the operation (for example `"5Y"`).
   */
  tenor: string;
  /**
   * Shock size requested at that tenor, in the enclosing
   * [`ShockMagnitude::Nodes`] unit.
   */
  value: number;
}
/**
 * Authoritative change manifest produced while applying a scenario.
 *
 * Readers use the manifest to invalidate only the market factors and
 * instruments that actually changed, while `all_dirty` provides a
 * conservative escape hatch for changes that cannot be represented precisely.
 */
export interface ScenarioChangeManifest {
  /**
   * Whether callers must conservatively treat every dependency as dirty.
   *
   * This is set for effective time rolls because date-sensitive values can
   * change even when no explicit market or instrument target was mutated.
   */
  all_dirty: boolean;
  /**
   * Whether the execution context's effective valuation date changed.
   */
  as_of_changed: boolean;
  /**
   * Zero-based indices of portfolio instruments mutated in place.
   */
  changed_instrument_indices: number[];
  /**
   * Concrete market-data targets changed by applied effects.
   */
  market_targets: ScenarioMarketTarget[];
}
/**
 * Execution facts supplied by the producer. Omitted facts are unknown.
 */
export interface ResultsMeta {
  fx_policy_applied?: string | null;
  numeric_mode: "f64";
  parallel?: boolean | null;
  rounding_applied?: RoundingContext | null;
  /**
   * Timestamp when result was computed (ISO 8601 format).
   * Useful for audit trails and reproducibility.
   */
  timestamp?: string | null;
  version?: string | null;
}
/**
 * Immutable version 2 snapshot of declared IO controls.
 */
export interface RoundingContext {
  /**
   * Validated ingest scale snapshot by currency code, with values in `0..=28`.
   */
  ingest_scale_by_currency: {
    [k: string]: number;
  };
  /**
   * Explicitly selected rounding mode; absent when none was selected.
   */
  mode?: RoundingMode | null;
  /**
   * Validated output scale snapshot by currency code, with values in `0..=28`.
   */
  output_scale_by_currency: {
    [k: string]: number;
  };
  version: 2;
}
/**
 * Report from time roll-forward operation.
 */
export interface RollForwardReport {
  /**
   * Calendar days between `old_date` and `new_date`.
   *
   * Always a calendar-day span, including under
   * [`TimeRollMode::BusinessDays`](crate::TimeRollMode::BusinessDays):
   * the target date is business-day adjusted, but the span back to
   * `old_date` is still calendar days. Downstream ACT/365F annualization
   * depends on this.
   */
  days: number;
  /**
   * Instruments whose carry calculation failed but did not abort the roll.
   */
  failed_instruments: [string, string][];
  /**
   * Carry of each instrument over the roll, as `(instrument id, amount)`
   * in input order, when instruments were supplied.
   *
   * One amount per instrument, in that instrument's PV currency:
   * `PV(new_date) - PV(old_date) + period cash`, the valuations theta over
   * the same window. Cash paid in another currency is converted at its
   * payment-date FX rate. An instrument whose last payment falls inside
   * the roll is valued at that date. The roll records crossed coupon
   * fixings with existing observations taking priority, where theta keeps
   * the opening projection; that is the one input in which the two differ.
   */
  instrument_carry: [string, Money][];
  /**
   * New as-of date after roll.
   */
  new_date: DateWire;
  /**
   * Original as-of date.
   */
  old_date: DateWire;
  /**
   * Sum of `instrument_carry` per PV currency, with no cross-currency
   * conversion.
   */
  total_carry: {
    [k: string]: Money;
  };
}
/**
 * Asian option instrument.
 *
 * Asian options depend on the average price over a period rather than
 * just the terminal price. Supports both call and put options with
 * arithmetic or geometric averaging.
 *
 * # Averaging Methods
 *
 * - **Arithmetic**: `A = (1/n) × Σ S(t_i)` - Market standard, approximated via Turnbull-Wakeman
 * - **Geometric**: `G = [Π S(t_i)]^(1/n)` - Closed-form solution available (Kemna-Vorst)
 *
 * # Fixing Dates and Business Day Conventions
 *
 * **Important**: The `fixing_dates` field expects dates that have already been adjusted
 * for business day conventions. In production use, callers should:
 *
 * 1. Generate the schedule of observation dates (e.g., monthly end-of-month)
 * 2. Apply the appropriate business day convention (typically Modified Following)
 * 3. Adjust for the relevant holiday calendar (based on underlying asset's market)
 *
 * Common conventions by market:
 * - **US Equity (SPX)**: NYSE calendar, Modified Following
 * - **FX Options**: Joint calendar of currency pair, Modified Following
 * - **Commodities**: Exchange-specific calendar
 *
 * The number of fixing dates directly affects the averaging calculation and pricing.
 * Typical configurations:
 * - Daily averaging: ~252 dates per year (trading days)
 * - Weekly averaging: ~52 dates per year
 * - Monthly averaging: 12 dates per year (typically month-end)
 *
 * # Pricing Models
 *
 * | Averaging | Model | Accuracy |
 * |-----------|-------|----------|
 * | Geometric | Kemna-Vorst (1990) | Exact closed-form |
 * | Arithmetic | Turnbull-Wakeman two-moment lognormal fit | Approximate for distinct stochastic times |
 * | Either | Monte Carlo | Configurable accuracy |
 */
export interface AsianOption {
  /**
   * Attributes for scenario selection and grouping
   */
  attributes?: Attributes;
  /**
   * Averaging method (arithmetic or geometric)
   */
  averaging_method: AveragingMethod;
  /**
   * Currency of the strike, premium and present value.
   */
  currency: Currency;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Discount curve ID for present value calculations
   */
  discount_curve_id: Id;
  /**
   * Optional dividend-yield scalar ID
   */
  div_yield_id?: Id | null;
  /**
   * Option expiry (determination) date
   */
  expiry: DateWire;
  /**
   * Publication authority and adjustment basis for recorded `past_fixings`.
   * Required whenever past fixings are supplied or an observation date has elapsed.
   */
  fixing_authority?: SeriesAuthority | null;
  /**
   * Dates on which underlying is observed for averaging.
   *
   * **Note**: These dates should be pre-adjusted for business day conventions.
   * The pricer uses these dates directly without further adjustment.
   * See struct-level documentation for business day convention guidance.
   */
  fixing_dates: DateWire[];
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Explicit estimator election required by `ModelKey::MonteCarloGBM` (plain GBM vs geometric control variate).
   */
  mc_estimator?: AsianMcEstimator | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Option type (call or put)
   */
  option_type: OptionType;
  /**
   * Past fixings for seasoned options (date, observed price pairs).
   *
   * For seasoned options where some averaging observations have already occurred,
   * provide the historical fixings here. Only fixings that match dates in
   * `fixing_dates` and are on or before the valuation date are considered.
   */
  past_fixings?: [DateWire, number][];
  /**
   * Optional contractual cash payment date (must be on or after `expiry`; defaults to `expiry`).
   */
  payment_date?: DateWire | null;
  /**
   * Settlement disposition for the terminal cash claim. Required on and after the payment date.
   */
  payment_status?: PaymentDisposition | null;
  /**
   * Holder position direction (`long` receives the payoff; `short` pays it).
   */
  position: Position;
  /**
   * Number of underlying units the option is written on; PV and Greeks scale linearly with it.
   */
  quantity: number;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Spot price identifier
   */
  spot_id: Id;
  /**
   * Strike price
   */
  strike: number;
  /**
   * Underlying asset ticker symbol
   */
  underlying_ticker: string;
  /**
   * Volatility surface ID
   */
  vol_surface_id: Id;
}
/**
 * Publication identity shared by the observations in an official series.
 */
export interface SeriesAuthority {
  /**
   * Level basis, including any corporate action or quote adjustments.
   */
  basis: string;
  /**
   * Publisher or benchmark administrator.
   */
  source: string;
  /**
   * Approved publication revision.
   */
  version: string;
}
/**
 * Committed asset-backed facility (warehouse line) against a collateral pool.
 *
 * The facility lends `drawn` of a `commitment` against `collateral`; the
 * borrowing base is the advance-rate-weighted eligible collateral after the
 * concentration limits. Each period the structured-credit engine runs a
 * synthetic two-class deal (the facility note and the residual): a
 * borrowing-base deficiency is a mandatory repayment ahead of the residual,
 * collateral principal recycles into new collateral while revolving and
 * repays the facility sequentially afterwards, the undrawn commitment
 * accrues `commitment_fee_bp`, and the residual keeps what is left. See
 * [`Self::synthesized_deal`] for the exact mapping.
 *
 * Rates are decimals (`rate`) or basis points (`*_bp`); `*_pct` fields are
 * percent values (`20.0` = 20%) and loss thresholds are decimal fractions
 * (`max_cumulative_loss`).
 */
export interface AssetBackedFacility {
  /**
   * Events that end revolving early.
   */
  amortization_events?: AmortizationEvent[];
  /**
   * Free-form attributes (tags and metadata).
   */
  attributes?: Attributes;
  /**
   * Advance rates, eligibility and concentration limits that define the
   * borrowing base.
   */
  borrowing_base_rules: BorrowingBaseRules;
  /**
   * Holiday calendar for the payment schedule (e.g. `"nyse"`); required
   * for pricing.
   */
  calendar_id?: Id | null;
  /**
   * Optional credit-card master-trust portfolio model. Asset and rep-line
   * pools only: the pool is the investor interest in the receivables, the
   * spec's payment rate, portfolio yield and charge-off rate replace the
   * prepayment, coupon and default assumptions. See [`CardPortfolioSpec`].
   */
  card?: CardPortfolioSpec | null;
  /**
   * Closing date; the first payment date is one `frequency` later.
   */
  closing_date: DateWire;
  /**
   * Collateral pool the facility lends against (asset rows, rep lines or
   * instrument collateral).
   */
  collateral: AssetPool;
  /**
   * Total commitment in the collateral currency.
   */
  commitment: Money;
  /**
   * Commitment fee on the undrawn commitment, in basis points per annum
   * (`50` = 0.50%). Defaults to zero.
   */
  commitment_fee_bp?: DecimalWire;
  /**
   * Optional correlation structure for stochastic modeling.
   */
  correlation_structure?: CorrelationStructure | null;
  /**
   * Accrual convention of the facility interest and commitment fee.
   */
  day_count?: DayCount;
  /**
   * Required deterministic default model specification.
   */
  default_spec: DefaultModelSpec;
  /**
   * Optional roll-rate delinquency model with servicer advancing and loan
   * modification. Asset and rep-line pools only: the default model then
   * feeds the first delinquency bucket and only the roll out of the last
   * bucket charges off. See [`DelinquencyModel`].
   */
  delinquency?: DelinquencyModel | null;
  /**
   * Discount curve for the facility and residual cashflows.
   */
  discount_curve_id: Id;
  /**
   * Amount drawn at closing, in the collateral currency; non-negative and
   * at most the commitment. Zero drawn principal is admitted against a
   * live positive commitment.
   */
  drawn: Money;
  /**
   * Scheduled draws after closing, ascending by date; each funds on the
   * first payment date at or after its date. The advance buys collateral
   * while the line revolves, so draws need asset or rep-line collateral
   * (instrument collateral is rejected).
   */
  draws?: DrawEvent[];
  /**
   * Explicit annual mean-reversion speed `κ >= 0` for the systematic
   * stochastic factor (`0.0` = persistent single-draw factor across the
   * horizon). Required when running stochastic rate/default/recovery models
   * whose specification does not itself carry a mean-reversion speed
   * (Record 15 item 3).
   */
  factor_mean_reversion?: number | null;
  /**
   * Transaction fees paid through the synthetic deal's waterfall ahead of
   * the facility's interest (trustee, servicing, ...); `None` for none.
   */
  fees?: DealFees | null;
  /**
   * Payment frequency of interest, fees and the borrowing-base test.
   */
  frequency: Tenor;
  /**
   * Stable facility identifier.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Price the collateral realizes when the term-out ends and the
   * remaining collateral is liquidated to repay the facility, as a percent
   * of par. Required whenever a term-out or early repayment liquidation
   * applies; automatic par liquidation is not assumed.
   */
  liquidation_price_pct?: number | null;
  /**
   * Legal final maturity of the facility.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Required deterministic prepayment model specification.
   */
  prepayment_spec: PrepaymentModelSpec;
  /**
   * Quote compounding of the facility's spread (z-spread CS01), stated
   * independently of `frequency` (record CORE-CONVENTIONS-007 #9, O6).
   */
  quote_compounding: Compounding;
  /**
   * Facility coupon: a fixed all-in rate (decimal) or a floating index
   * plus spread.
   */
  rate: RateSpec;
  /**
   * Re-advance the facility each revolving period up to the commitment
   * and the borrowing base; needs asset or rep-line collateral.
   */
  readvance_to_borrowing_base?: boolean;
  /**
   * Required deterministic recovery model specification.
   */
  recovery_spec: RecoveryModelSpec;
  /**
   * Optional explicit reinvestment window while the facility revolves.
   * No reinvestment is synthesized implicitly from collateral type.
   */
  reinvestment?: ReinvestmentPeriod | null;
  /**
   * Optional explicit retained residual capital basis for residual IRR
   * reporting when distinct from `collateral − drawn`.
   */
  residual_capital?: Money | null;
  /**
   * Scheduled end of the revolving period.
   */
  revolving_end: DateWire;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Optional stochastic default model specification.
   */
  stochastic_default_spec?: StochasticDefaultSpec | null;
  /**
   * Optional stochastic prepayment model specification.
   */
  stochastic_prepay_spec?: StochasticPrepaySpec | null;
  /**
   * Optional stochastic recovery model for `price_stochastic`:
   * `LogisticNormal` recoveries move with the systematic factor (and
   * disperse per name), so a path with heavy defaults also recovers
   * less. `None` keeps recoveries constant at the supplied flat recovery.
   */
  stochastic_recovery_spec?: RecoverySpec | null;
  /**
   * Term-out window after revolving; `None` lets the collateral run to
   * `maturity`.
   */
  term_out?: TermOutSpec | null;
}
/**
 * Advance rates and concentration limits that define a borrowing base.
 */
export interface BorrowingBaseRules {
  /**
   * Advance rate per collateral class (first match wins, `"*"` last).
   */
  advance_rates: AdvanceRate[];
  /**
   * Concentration limits applied to the eligible collateral before the
   * advance rates, in order.
   */
  concentration_limits?: ConcentrationLimit[];
}
/**
 * Cap on the eligible collateral any one obligor, industry or asset class
 * may contribute; balance above the cap is excluded from the borrowing base.
 */
export interface ConcentrationLimit {
  /**
   * Maximum share of the eligible collateral, in percent (`20.0` = 20%).
   */
  max_pct: number;
  /**
   * Dimension the cap is measured on.
   */
  scope: ConcentrationScope;
}
/**
 * Portfolio assumptions for a credit-card master trust.
 */
export interface CardPortfolioSpec {
  /**
   * Annual charge-off rate as a decimal of the receivables balance;
   * replaces the default model unless an asset carries `mdr_override`.
   */
  charge_off_rate: number;
  /**
   * Investor allocation of trust collections fixed at the end of the
   * revolving period, as a decimal in `(0, 1]`. `None` freezes the
   * allocation at the investor's floating share
   * `investor_interest / (investor_interest + seller_interest)`.
   */
  fixed_allocation_decimal?: number | null;
  /**
   * Share of the receivables balance paid down each month, as a decimal
   * (`0.15` = 15% monthly payment rate). Drives principal collections in
   * place of the prepayment model.
   */
  monthly_payment_rate: number;
  /**
   * Optional restored frozen investor principal numerator for a seasoned
   * master trust already past its revolving period at the valuation cut
   * (Record 07 item 3).
   */
  opening_frozen_investor_base?: Money | null;
  /**
   * Annual portfolio yield (finance charges, interchange and fees) as a
   * decimal of the receivables balance; replaces the assets' coupons.
   */
  portfolio_yield: number;
  /**
   * Seller's interest in the trust receivables at the deal's valuation
   * date, in the pool currency. The pool is the investor interest; the
   * trust receivables are the two together. `None` means no seller
   * interest.
   */
  seller_interest?: Money | null;
}
/**
 * Main asset pool structure
 */
export interface AssetPool {
  /**
   * Underlying assets
   */
  assets: PoolAsset[];
  /**
   * AssetPool-level accounts
   * Collection account balance (collected but not yet distributed)
   */
  collection_account: Money;
  /**
   * Performance tracking
   * Cumulative defaults to date
   */
  cumulative_defaults: Money;
  /**
   * Cumulative prepayments (voluntary early repayment)
   */
  cumulative_prepayments: Money;
  /**
   * Cumulative recoveries on defaulted assets
   */
  cumulative_recoveries: Money;
  /**
   * Cumulative scheduled amortization (level-pay principal for amortizing assets).
   *
   * Part of the reconstructed original balance
   * ([`AssetPool::original_balance_or_reconstructed`]) when no explicit
   * `original_balance` is supplied.
   */
  cumulative_scheduled_amortization: Money;
  /**
   * Base currency for every asset and pool-level account.
   */
  currency: Currency;
  /**
   * Deal type classification
   */
  deal_type: DealType;
  /**
   * Excess spread account (accumulated excess interest)
   */
  excess_spread_account: Money;
  /**
   * AssetPool identifier
   */
  id: Id;
  /**
   * Real instruments held as collateral (bonds, term loans, revolvers).
   * Must be used with an empty `assets` vector and no `rep_lines`; the
   * simulation engine drives period flows from the instruments' own
   * schedules and materializes them into asset rows for every balance
   * consumer.
   */
  instruments?: InstrumentCollateral | null;
  /**
   * Original (cut-off) pool balance the deal's cumulative-loss triggers,
   * clean-up call factor and cumulative-loss/timing default curves are
   * stated against. `None` reconstructs it as the current balance plus
   * `cumulative_defaults`, `cumulative_prepayments` and
   * `cumulative_scheduled_amortization` (see
   * [`Self::original_balance_or_reconstructed`]); supply it when those
   * tallies are incomplete. Target curves require an explicit positive balance.
   * Current collateral may exceed it following par build.
   */
  original_balance?: Money | null;
  /**
   * Selected dimensionless rating-factor snapshot for performing collateral.
   * A missing selection leaves optional WARF unavailable.
   */
  rating_factor_table?: RatingFactorTable | null;
  /**
   * Reinvestment management
   * Reinvestment period configuration (if applicable)
   */
  reinvestment_period?: ReinvestmentPeriod | null;
  /**
   * Aggregated representative lines (optional optimization)
   * Must be used with an empty `assets` vector; normalized into the same engine.
   */
  rep_lines?: RepLine[] | null;
  /**
   * Reserve account balance (for credit enhancement)
   */
  reserve_account: Money;
  /**
   * Annual simple interest rate (decimal, ACT/360 on the opening balance
   * per legal period) earned by `reserve_account`. Defaults to `0.0`.
   */
  reserve_account_rate?: number;
  /**
   * Where the interest earned on `reserve_account` is paid.
   */
  reserve_interest_destination?: ReserveInterestDestination;
  /**
   * Target reserve balance that revolver repayments replenish toward
   * before counting as principal collections. `None` disables
   * replenishment from repayments.
   */
  reserve_target?: Money | null;
}
/**
 * Individual asset held in a structured-credit collateral pool.
 *
 * Monetary fields use the asset's native currency. Rates are annual decimal
 * rates unless a field explicitly says basis points.
 */
export interface PoolAsset {
  /**
   * Date on which the pool acquired the asset, if known.
   */
  acquisition_date?: DateWire | null;
  /**
   * Opening outstanding servicer advances carried into the simulation for a
   * seasoned delinquent asset, in the asset's currency (Record 04 item 3).
   * `None` initializes opening advances to zero.
   */
  advances?: Money | null;
  /**
   * Amortization schedule length in months from origination
   * (`acquisition_date`, else the deal closing) for level-pay assets, e.g.
   * `360` for a 30-year schedule on a 10-year loan: the level payment is
   * sized over `term − age` and the unamortized balance pays as a balloon
   * at maturity. `None` amortizes fully by maturity. Ignored when
   * `contractual_payment` is set.
   */
  amortization_term_months?: number | null;
  /**
   * Opening accrued borrower interest arrears carried into the simulation
   * for a seasoned delinquent asset, in the asset's currency (Record 04 item 3).
   * `None` initializes opening interest arrears to zero.
   */
  arrears_interest?: Money | null;
  /**
   * Opening unpaid scheduled borrower principal arrears carried into the
   * simulation for a seasoned delinquent asset, in the asset's currency
   * (Record 04 item 3). `None` initializes opening principal arrears to zero.
   */
  arrears_principal?: Money | null;
  /**
   * Economic asset classification used by pool-level assumptions.
   */
  asset_type: AssetType;
  /**
   * Current outstanding principal balance in the asset currency.
   */
  balance: Money;
  /**
   * Balloon maturity behavior (commercial mortgages): the share that does
   * not refinance at maturity is extended instead of paid.
   */
  balloon?: BalloonSpec | null;
  /**
   * Total commitment for revolving or delayed-draw collateral; `balance` is
   * the drawn part. `None` for fully funded assets.
   */
  commitment?: Money | null;
  /**
   * Contractual periodic payment for level-pay assets. Required for exact
   * seasoned-loan amortization; when absent it is inferred once from the
   * current state and the amortization term (or the remaining contractual
   * periods to maturity).
   */
  contractual_payment?: Money | null;
  /**
   * Day-count convention used for coupon and accrual calculations.
   */
  day_count: DayCount;
  /**
   * Economic default date for the outstanding recovery claim; required for defaulted assets.
   */
  default_date?: DateWire | null;
  /**
   * Whether the asset has defaulted (optional on the wire, default `false`).
   */
  defaulted?: boolean;
  /**
   * Delinquent balance per bucket (30, 60, 90 days past due, ...) at the
   * valuation date, in the pool's currency. Requires
   * `credit_model.delinquency` with the same number of buckets; the sum
   * must not exceed `balance`. `None` for a fully current asset.
   */
  delinquency_buckets?: Money[] | null;
  /**
   * Rates forward-curve identifier for floating-rate assets, such as SOFR-3M.
   */
  forward_curve_id?: string | null;
  /**
   * Stable identifier used to match the asset to diagnostics and scenarios.
   */
  id: Id;
  /**
   * Floor on the floating index in basis points (100 = 1%), applied before
   * `spread_bp` is added, matching `FloatingRateSpec::index_floor_bp`;
   * `None` for no floor. Ignored on fixed-rate rows.
   */
  index_floor_bp?: number | null;
  /**
   * Optional industry classification used by concentration checks.
   */
  industry?: string | null;
  /**
   * Interest-only period in months from origination: no scheduled
   * principal while the loan is younger than this, then the level payment
   * over the remaining schedule. `None` for no interest-only period.
   */
  io_months?: number | null;
  /**
   * Non-performing loan resolution: the loan pays nothing until the
   * resolution date, where a share liquidates (a default whose recovery
   * is the net proceeds) and the rest re-performs. The timeline replaces
   * the default flag: `defaulted` stays `false` and
   * `recovery_amount`/`default_date` stay unset.
   */
  liquidation?: LiquidationSpec | null;
  /**
   * Market price as percent of par (`60.0` = 60% of par). Read by the
   * excess-CCC coverage rule; an asset without a price is carried at par.
   */
  market_price_pct?: number | null;
  /**
   * Contractual maturity date of the asset.
   */
  maturity: DateWire;
  /**
   * Optional decimal Monthly Default Rate override.
   */
  mdr_override?: number | null;
  /**
   * Net operating income per annum of the property securing the loan,
   * in the loan's currency. The only NOI input of the CMBS pool
   * debt-service coverage ratio.
   */
  noi?: Money | null;
  /**
   * Optional obligor identifier used for single-name concentration limits.
   */
  obligor_id?: string | null;
  /**
   * Origination date of the loan or receivable, if known: the anchor for
   * the seasoning-dependent prepayment/default curves (PSA, SDA, ABS,
   * vector) and the amortization schedule. Falls back to
   * `acquisition_date`, then to the deal closing date (new collateral).
   */
  origination_date?: DateWire | null;
  /**
   * Prepayment penalty the borrower pays on voluntary prepayment; the
   * premium is collected as interest.
   */
  prepayment_penalty?: PrepaymentPenalty | null;
  /**
   * Acquisition price in the asset currency, used for trading gain/loss.
   */
  purchase_price?: Money | null;
  /**
   * Current all-in coupon as an annual decimal rate.
   */
  rate: number;
  /**
   * Optional agency credit rating of the obligor or asset; drives WARF,
   * the CCC bucket and `CoverageRules.rating_haircuts`.
   */
  rating?: CreditRating | null;
  /**
   * Realized or modeled recovery amount when the asset is defaulted.
   */
  recovery_amount?: Money | null;
  /**
   * Per-asset recovery fraction in [0, 1]; overrides the deal recovery model.
   */
  recovery_rate?: number | null;
  /**
   * Business days before each coupon period start on which the floating
   * index fixes (positive T-minus; `2` for term-SOFR loans, `0` fixes on
   * the period start). Days count on the index's publication calendar, or
   * on a weekends-only calendar for an index without published conventions.
   * Required when `forward_curve_id` is set; must be absent on fixed-rate
   * rows.
   */
  reset_lag_days?: number | null;
  /**
   * Optional decimal Single Monthly Mortality override.
   */
  smm_override?: number | null;
  /**
   * Special-servicing state: an appraisal reduction cuts the interest
   * advanced on the loan, and the special servicing fee accrues on it.
   */
  special_servicing?: SpecialServicingSpec | null;
  /**
   * Spread over the reference index in basis points for floating-rate assets.
   * Weighted-average-spread calculations use this field rather than the
   * all-in coupon because the index component is not a credit spread.
   */
  spread_bp?: number | null;
}
/**
 * Balloon terms of a commercial mortgage at its maturity.
 *
 * The performing balance at maturity splits three ways: `loss_prob` defaults
 * (a workout that recovers `100 − severity_pct` percent after
 * `workout_months`), `extension_prob` is extended `extension_months` at
 * `extension_rate` (the loan's coupon when `None`), and the rest pays as the
 * balloon. An extended level-pay balance keeps its schedule scaled by the
 * extended fraction; a fixed `extension_rate` on a floating loan replaces the
 * index and spread (an all-in modification rate).
 */
export interface BalloonSpec {
  /**
   * Months the extended share is extended.
   */
  extension_months: number;
  /**
   * Share of the balloon balance that fails to refinance and is extended,
   * as a decimal in `[0, 1]`.
   */
  extension_prob: number;
  /**
   * Annual coupon of the extended balance as a decimal; `None` keeps the
   * loan's coupon (index plus spread for a floating loan). A value is an
   * all-in fixed rate that replaces the index and spread.
   */
  extension_rate?: number | null;
  /**
   * Share of the balloon balance that defaults at maturity, as a decimal
   * in `[0, 1]`; `extension_prob + loss_prob ≤ 1`. Defaults to `0.0`.
   */
  loss_prob?: number;
  /**
   * Loss severity on the defaulted share in percent of its balance
   * (`40.0` = a 60% recovery). Defaults to `0.0`.
   */
  severity_pct?: number;
  /**
   * Months from maturity until the workout recovery is received; `0`
   * uses the deal's recovery lag. Defaults to `0`.
   */
  workout_months?: number;
}
/**
 * Resolution timeline of a non-performing loan.
 *
 * The loan pays no interest or principal until its resolution date — either
 * the explicit literal [`Self::resolution_date`] or `months_to_resolution`
 * from [`Self::anchor`]. On that date the share `1 − reperformance_prob` of
 * the balance liquidates: gross proceeds are `proceeds_pct%`, carry costs are
 * `carry_cost_pct%` (`carry_cost_pct <= proceeds_pct`, no silent zero clamp),
 * net recovery is `(proceeds_pct − carry_cost_pct)%`, and net principal
 * shortfall is `(100 − (proceeds_pct − carry_cost_pct))%`. The share
 * `reperformance_prob` re-performs at `modified_rate` (the loan's coupon when
 * `None`) from the following period on.
 */
export interface LiquidationSpec {
  /**
   * Anchor convention for `months_to_resolution` (`acquisition` or `closing`).
   */
  anchor?: NplResolutionAnchor;
  /**
   * Carry costs over the workout (taxes, insurance, legal, servicing
   * advances) as a percent of the liquidated balance, deducted from the
   * proceeds. Must not exceed `proceeds_pct` (Record 05 item 5).
   */
  carry_cost_pct?: number;
  /**
   * Annual coupon the re-performing share pays as a decimal; `None` keeps
   * the loan's coupon.
   */
  modified_rate?: number | null;
  /**
   * Months from [`Self::anchor`] to the resolution date when
   * [`Self::resolution_date`] is `None`.
   */
  months_to_resolution: number;
  /**
   * Gross liquidation proceeds as a percent of the liquidated balance.
   */
  proceeds_pct: number;
  /**
   * Share of the balance that re-performs at resolution instead of
   * liquidating, as a decimal in `[0, 1]`.
   */
  reperformance_prob?: number;
  /**
   * Optional explicit literal resolution date (Record 05 item 1). Takes
   * precedence over `months_to_resolution` when set.
   */
  resolution_date?: DateWire | null;
}
/**
 * One step of a step-down prepayment penalty: `pct` applies to
 * prepayments on or before `through`.
 */
export interface PenaltyStep {
  /**
   * Premium in percent of the prepaid balance (`3.0` = 3%).
   */
  pct: number;
  /**
   * Last date this step applies.
   */
  through: DateWire;
}
/**
 * Special-servicing state of a commercial mortgage.
 *
 * The appraisal reduction cuts eligible interest advances on delinquent
 * loans (an appraisal subordinate entitlement reduction, ASER) without
 * altering borrower contractual dues or gross par. The special servicing fee
 * accrues only on specially serviced balances.
 */
export interface SpecialServicingSpec {
  /**
   * Appraisal reduction in percent of the loan balance (`40.0` = 40%).
   */
  appraisal_reduction_pct: number;
}
/**
 * Real instruments held as pool collateral.
 *
 * Exactly one collateral representation may be populated on an
 * [`super::AssetPool`]: `assets`, `rep_lines` or `instruments`.
 */
export interface InstrumentCollateral {
  /**
   * Bonds in any form: fixed, floating, step-up, amortizing, custom
   * cashflows, with call/put schedules and return floors.
   */
  bonds?: Bond[];
  /**
   * Deal-level call exercise rule.
   */
  call_exercise?: CallExercisePolicy;
  /**
   * Per-instrument exercise overrides.
   */
  overrides?: InstrumentExerciseOverride[];
  /**
   * Deal-level put exercise rule.
   */
  put_exercise?: PutExercisePolicy;
  /**
   * Revolving credit facilities.
   */
  revolvers?: RevolvingCredit[];
  /**
   * Term loans, including delayed-draw commitments, PIK and call schedules.
   */
  term_loans?: TermLoan[];
}
/**
 * Bond instrument with fixed, floating, or amortizing cashflows.
 *
 * Cashflow sign convention (holder view):
 * - All contractual cashflows **received by a long holder** (coupons,
 *   amortization, final redemption) are represented as **positive** amounts.
 * - Cash outflows for the holder (e.g., purchase price, funding, short
 *   positions) are represented as **negative** amounts and are handled at
 *   trade level rather than in the bond's contractual schedule.
 *
 * Supports call/put schedules, quoted prices for yield-to-maturity calculations,
 * and custom cashflow schedule overrides. Uses a clean `CashflowSpec` that wraps
 * the canonical builder coupon specs for maximum flexibility and parity.
 *
 * [`finstack_quant_valuations_core::instruments::Instrument::value`] is the **dirty NPV at `as_of`**,
 * not the market dirty quote at settlement. Quoted YTM, z-spread, and DM
 * remain settlement-anchored.
 */
export interface Bond {
  /**
   * Attributes for scenario selection and tagging.
   */
  attributes?: Attributes;
  /**
   * Optional call/put schedule (dates and redemption prices as % of par amount).
   */
  call_put?: CallPutSchedule | null;
  /**
   * Cashflow specification (fixed, floating, or amortizing).
   */
  cashflow_spec: CashflowSpec;
  /**
   * Optional credit curve identifier (default intensity). When present,
   * credit-rate pricing is enabled.
   */
  credit_curve_id?: Id | null;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * Optional explicit `(down_shock_bp, up_shock_bp)` asymmetric rate-bump
   * widths in basis points for `EffectiveDuration` and `EffectiveConvexity`
   * three-node unequal-grid stencils (VALUATIONS-BONDS-15 §6).
   *
   * Both widths must be finite and strictly positive. When `None`, symmetric
   * bumps from `BumpConfig.rate_bump_bp` are used.
   *
   * @minItems 2
   * @maxItems 2
   */
  effective_shocks_bp?: [number, number] | null;
  /**
   * Whether the offset denotes the last settlement carrying the coupon. For gilts,
   * settlement goes ex on the next eligible business day after this record date.
   */
  ex_coupon_after_record?: boolean;
  /**
   * Calendar identifier for ex-coupon day counting.
   */
  ex_coupon_calendar_id?: Id | null;
  /**
   * Number of ex-coupon days before coupon date.
   */
  ex_coupon_days?: number;
  /**
   * Unique identifier for the bond.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue date of the bond.
   */
  issue_date: DateWire;
  /**
   * Explicit original issue investment binding for issue-to-exit return
   * metrics (`MetricId::Moic`, `MetricId::MoicToWorst`; VALUATIONS-BONDS-20 §1).
   */
  issue_price?: IssuePrice | null;
  /**
   * Maturity date of the bond.
   */
  maturity: DateWire;
  /**
   * Optional Merton Monte Carlo configuration for structural credit PIK/toggle pricing.
   *
   * Used when pricing this bond with the `"merton_mc"` model key.
   */
  merton_mc_config?: MertonMcConfig | null;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Principal amount of the bond.
   */
  notional: Money;
  /**
   * Quote compounding of the z-spread and OAS (spread pricing, quote
   * inversion and CS01), stated independently of the coupon frequency (record
   * CORE-CONVENTIONS-007 #9, O6). Required: there is no default.
   */
  quote_compounding: Compounding;
  /**
   * Optional repo (financing) discount curve for carry cost computation.
   */
  repo_curve_id?: Id | null;
  /**
   * Optional guaranteed minimum-return ("return floor") call protection.
   *
   * When present, the bond is treated as prepayable across the protection
   * window with redemption floored so the investor meets the target MOIC/XIRR.
   * Deterministic pricing lowers it into `call_put`; stochastic
   * rates-credit pricing evaluates it against each simulated distribution
   * and balance path.
   */
  return_floor?: ReturnFloorSpec | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Authoritative frozen ledger of covered settled cash receipts through
   * `through_date` for seasoned return-floor lowering and lifetime MOIC
   * metrics (VALUATIONS-BONDS-05 §4 & VALUATIONS-BONDS-20 §2).
   */
  settled_history?: SettledCashHistory | null;
  /**
   * Calendar for counting the regular-way secondary-market settlement lag.
   * When omitted, settlement uses the coupon schedule's calendar.
   */
  settlement_calendar_id?: Id | null;
  /**
   * Number of settlement days after trade date (e.g., 2 for T+2).
   */
  settlement_days?: number;
  /**
   * Optional rates-only lattice grid admission policy (VALUATIONS-BONDS-04 §4
   * & Owner Decision #29).
   *
   * Defaults to [`TreeGridPolicy::ExactNodes`] (strict `N * d = j * D` on
   * uniform BDT/BK grids, no snapping or cash splitting). Set
   * [`TreeGridPolicy::SnappedSteps`] explicitly only for legacy fixed-step
   * vendor screens.
   */
  tree_grid_policy?: TreeGridPolicy | null;
  /**
   * Optional explicit quoted-yield compounding basis elected for registered
   * yield-risk metrics (`DurationMac`, `DurationMod`, `Convexity`, `YieldDv01`)
   * and constant-yield carry repricing (VALUATIONS-BONDS-14 & -19).
   *
   * When `None`, registered yield-risk metrics use the bond's canonical
   * Street basis (`YieldCompounding::Street`).
   */
  yield_risk_compounding?: YieldCompounding | null;
}
/**
 * Schedule of call and put options for a bond.
 *
 * Contains lists of call and put options that can be exercised during the bond's life.
 * Used for pricing callable/putable bonds and calculating yield-to-worst.
 */
export interface CallPutSchedule {
  /**
   * Call options (issuer can redeem early).
   */
  calls: CallPut[];
  /**
   * Put options (holder can redeem early).
   */
  puts: CallPut[];
}
/**
 * Call or put option on a bond.
 *
 * Represents a single call or put option with an exercise period and redemption price.
 * Call options allow the issuer to redeem early; put options allow the holder to redeem early.
 */
export interface CallPut {
  /**
   * Last date when the option can be exercised, inclusive.
   *
   * Use the same value as `start` for one-day/discrete exercise.
   */
  end: DateWire;
  /**
   * Optional make-whole call specification.
   *
   * When set, the call price is computed as:
   *   `max(clean_floor, PV of remaining cashflows - accrued) + accrued`
   *
   * Here `clean_floor` is notional times `price_pct_of_par / 100`; the
   * reference PV discounts remaining cashflows at the reference curve plus
   * spread, and accrued interest is paid exactly once.
   *
   * This ensures the holder is compensated at treasury + spread for early redemption.
   * Common in investment-grade corporate and convertible bonds.
   */
  make_whole?: MakeWholeSpec | null;
  /**
   * Clean redemption price as percentage of par amount (100 means par).
   * Accrued coupon interest at exercise is added to determine the cash payment.
   */
  price_pct_of_par: number;
  /**
   * First date when the option can be exercised.
   */
  start: DateWire;
}
/**
 * Make-whole call specification.
 *
 * Defines the reference curve and spread used to compute the make-whole redemption
 * price. The issuer pays the holder the greater of par and the present value of
 * remaining cashflows discounted at the reference rate plus a spread.
 *
 * # Industry Practice
 *
 * - Investment-grade corporates: typically Treasury + 25-50 bp
 * - High-yield: typically Treasury + 50-100 bp
 * - Convertibles: typically Treasury + 50 bp
 */
export interface MakeWholeSpec {
  /**
   * Reference curve identifier (e.g., "USD-TREASURY").
   */
  reference_curve_id: Id;
  /**
   * Spread over the reference curve in basis points (e.g., 50.0 = T+50bps).
   */
  spread_bp: number;
}
/**
 * Fixed-rate coupon specification.
 *
 * This type combines the coupon quote, payment behavior, and schedule
 * conventions required to emit a fixed-rate leg.
 */
export interface FixedCouponSpec {
  /**
   * Coupon settlement behavior: cash, PIK, or an explicit split of the
   * coupon amount.
   */
  coupon_type: CouponType;
  /**
   * Coupon rate as a decimal (e.g., 0.05 for 5%). Uses Decimal for exact representation.
   */
  rate: DecimalWire;
  /**
   * Accrual and payment schedule conventions.
   */
  schedule: ScheduleParams;
}
/**
 * Validated contractual schedule conventions for coupons and periodic fees.
 */
export interface ScheduleParams {
  /**
   * Apply the payment adjustment rule to each shared accrual boundary.
   */
  adjust_accrual_dates: boolean;
  /**
   * Adjustment applied to payment dates and, if selected, accrual dates.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Registered schedule calendar. Required for adjustments, positive payment lags and Bus/252.
   */
  calendar_id?: Id | null;
  /**
   * Contractual basis for coupon year fractions.
   */
  day_count: DayCount;
  /**
   * Positive interval between nominal coupons.
   */
  frequency: Tenor;
  /**
   * Natural tenor, calendar month-end or quarterly IMM roll.
   */
  grid: GridMode;
  /**
   * Nonnegative business days added after payment adjustment. Defaults to zero on the wire.
   */
  payment_lag_days?: number;
  /**
   * Which endpoint may depart from a regular grid and how to handle the stub.
   */
  stub: StubKind;
}
/**
 * Floating coupon specification (composes FloatingRateSpec).
 *
 * Used by the cashflow builder for instruments with floating rate coupons.
 * Embeds the canonical `FloatingRateSpec` for rate projection and adds
 * coupon-specific settings like payment frequency and PIK behavior.
 */
export interface FloatingCouponSpec {
  /**
   * Coupon type (Cash/PIK/Split).
   */
  coupon_type: CouponType;
  /**
   * Floating rate specification (contains index, spread, floor, cap, etc).
   */
  rate_spec: FloatingRateSpec;
  /**
   * Accrual and payment schedule conventions.
   */
  schedule: ScheduleParams;
}
/**
 * Floating coupon benchmark and exact controls. Simple term requests use
 * the registered benchmark tenor, independently of the payment frequency.
 */
export interface FloatingRateSpec {
  /**
   * Cap on all-in rate in basis points (applied after spread and gearing).
   *
   * Example: all_in_cap_bp = Some(1000.0) ensures all-in rate <= 10%.
   */
  all_in_cap_bp?: DecimalWire | null;
  /**
   * Floor on all-in rate in basis points (Min Coupon).
   *
   * Applied to the final calculated rate after gearing and spread.
   */
  all_in_floor_bp?: DecimalWire | null;
  /**
   * One term fixing (`Simple`) or an explicit overnight aggregation method.
   */
  compounding: FloatingLegCompounding;
  /**
   * Calendar on which the reset lag is counted and overnight rates are
   * observed.
   *
   * When omitted, a registered index uses its own fixing calendar (`sofr`
   * for `USD-SOFR`) and any other index uses weekends only. The coupon
   * schedule's calendar never supplies it.
   */
  fixing_calendar_id?: Id | null;
  /**
   * Associated projection factor curve, required only for unpublished observations.
   */
  forward_curve_id?: Id | null;
  /**
   * Gearing/leverage multiplier, applied before the all-in
   * floor and cap; [`Self::gearing_includes_spread`] sets whether it also
   * scales the spread.
   *
   * Example: gearing = 2.0 with `gearing_includes_spread = true`
   * doubles `index + spread`.
   *
   * **Restriction:** gearing must be strictly positive (`gearing > 0`);
   * projection rejects zero or negative gearing, so inverse floaters
   * (negative gearing) are not currently expressible with this field.
   */
  gearing: DecimalWire;
  /**
   * Whether gearing includes the spread.
   *
   * - `true`: `rate = (index + spread) * gearing`
   * - `false`: `rate = (index * gearing) + spread` (Affine model)
   */
  gearing_includes_spread: boolean;
  /**
   * Cap on index rate in basis points (applied to index component).
   */
  index_cap_bp?: DecimalWire | null;
  /**
   * Annualization convention for a custom term benchmark. Registered indices
   * require the registered day count if this is supplied. Custom variable-term
   * observations require an explicit day count for their own index interval.
   */
  index_day_count?: DayCount | null;
  /**
   * Floor on index rate in basis points (applied to index component).
   *
   * Example: index_floor_bp = Some(0.0) ensures index rate >= 0%.
   */
  index_floor_bp?: DecimalWire | null;
  /**
   * Contractual index in the selected annual-decimal fixing snapshot.
   */
  index_id: Id;
  /**
   * Day-count basis for the overnight compounding denominator.
   *
   * This controls the annualization factor used when compounding daily
   * overnight fixings: 360 for SOFR and €STR, 365 for SONIA and TONA. It
   * belongs to the index and never comes from the coupon's accrual day count.
   *
   * When `None` and `compounding` is an overnight variant, a registered index
   * supplies its own day count. An index that is not registered needs an
   * explicit `Act360` or `Act365F`. A value that contradicts the registered
   * index is an error. Forbidden for term coupons.
   */
  overnight_basis?: DayCount | null;
  /**
   * Index floor/cap application policy for overnight-compounded coupons.
   *
   * With changing principal, the builder retains daily compounded-rate
   * increments. Any bound applied to the final period index or all-in
   * rate contributes a uniform annual-rate adjustment over the coupon's
   * contractual accrual time; interim cumulative prefixes are not bounded.
   */
  overnight_index_constraints?: OvernightIndexConstraintApplication | null;
  /**
   * Term reset lag in business days before the actual parent start. Overnight methods require zero.
   */
  reset_lag_days: number;
  /**
   * Spread/margin over index in basis points. Uses Decimal for exact representation.
   */
  spread_bp: DecimalWire;
}
/**
 * Step-up/step-down coupon specification.
 *
 * Defines a coupon that changes rate at specified dates, commonly used
 * in bank capital instruments (AT1/Tier 2) and some agency bonds.
 *
 * The rate for each coupon period is determined by the last step date
 * that falls on or before the period start date. If no step has occurred,
 * the initial rate is used.
 */
export interface StepUpCouponSpec {
  /**
   * Coupon type (Cash/PIK/Split).
   */
  coupon_type: CouponType;
  /**
   * Initial coupon rate (annual, decimal). Used until the first step date.
   */
  initial_rate: DecimalWire;
  /**
   * Accrual and payment schedule conventions.
   */
  schedule: ScheduleParams;
  /**
   * Step schedule: (effective_date, new_rate). Must be sorted by date.
   * Each entry sets the rate from that date forward until the next step.
   *
   * **Date convention:** `effective_date` is compared against each
   * accrual period's *unadjusted* `accrual_start`. Specify dates as
   * unadjusted accrual-period boundaries (typically the issue date plus
   * integer multiples of `frequency`); business-day adjustment is not
   * applied here. An off-cycle change waits for the next raw period start.
   */
  step_schedule: [DateWire, DecimalWire][];
}
/**
 * Couponless (zero-coupon) principal-only bond specification
 * (VALUATIONS-BONDS-01 §1–§2).
 *
 * Compiles only the contractual principal exchange (initial draw and literal
 * maturity redemption) without synthesizing a `0.0` fixed coupon schedule.
 */
export interface ZeroCouponSpec {
  /**
   * Business-day convention for settlement / exercise date adjustments.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Optional holiday calendar identifier for business-day adjustments.
   */
  calendar_id?: Id | null;
  /**
   * Day count convention used for yield and quote-time measurement.
   */
  day_count: DayCount;
  /**
   * Nominal yield compounding reference frequency (e.g., `Tenor::annual()`).
   */
  frequency: Tenor;
}
/**
 * Supplied validated cashflow schedule (single tagged election replacing the
 * competing `Bond::custom_cashflows` override per VALUATIONS-BONDS-01 §1, §3).
 */
export interface CustomCashflowSpec {
  /**
   * Optional explicit schedule conventions (day count, nominal frequency,
   * BDC, calendar) for downstream quote/yield/settlement consumers. Never
   * inferred from modal payment gaps.
   */
  conventions?: ScheduleParams | null;
  /**
   * Pre-built validated contractual cashflow schedule.
   */
  schedule: CashFlowSchedule;
}
/**
 * Immutable classified events, their source context and optional principal history.
 *
 * Both construction and deserialization go through [`Self::from_flows`].
 * Keeping the fields private preserves schedule validation for all readers.
 */
export interface CashFlowSchedule {
  flows: CashFlow[];
  meta: CashFlowMeta;
  opening?: Opening | null;
}
/**
 * A single dated cash-flow (payment or reset).
 *
 * Represents a monetary flow at a specific date with metadata
 * for proper classification and risk calculation.
 *
 * Deserialization validates the row (record CORE-CONVENTIONS-015 #10).
 */
export interface CashFlow {
  /**
   * Optional contractual accrual metadata owned by this flow.
   */
  accrual?: CashFlowAccrual | null;
  /**
   * Accrual factor used for coupon amount and sensitivity.
   */
  accrual_factor: number;
  /**
   * Monetary amount including its currency.
   */
  amount: Money;
  /**
   * Payment date (or payment date for principal/fee, or reset date for `CFKind::Floating`).
   */
  date: DateWire;
  /**
   * Category/kind of cash-flow.
   */
  kind: CFKind;
  /**
   * Economic date of the principal movement, independent of cash payment.
   * Required with `principal_delta` on every principal-like row and absent
   * otherwise; there is no payment-date fallback. PIK and write-down rows
   * are dated at it (record CORE-CONVENTIONS-015 #6).
   */
  principal_date?: DateWire | null;
  /**
   * Explicit change in outstanding principal, in the cashflow currency.
   * Positive increases outstanding. Required on every principal-like row
   * (zero included) and absent on every other kind; nothing is inferred
   * from the amount or kind (record CORE-CONVENTIONS-015 #4, #5).
   */
  principal_delta?: Money | null;
  /**
   * Effective rate used to calculate this cashflow (None if not rate-based or unknown).
   *
   * For interest/fees: the annual rate used in the calculation
   * For notional/amortization/PIK: typically None
   *
   * This is stored at cashflow creation time when available.
   * For instruments with intra-period events (e.g., revolving credit with draws/repays),
   * this may represent a time-weighted average rate across sub-periods.
   * Serialization rejects non-finite rates instead of encoding them as absent.
   */
  rate?: number | null;
  /**
   * Optional index reset date (for floating coupons).
   */
  reset_date?: DateWire | null;
  /**
   * Optional fixing provenance for derivative settlements.
   */
  settlement_source?: SettlementSource | null;
}
/**
 * Contractual accrual metadata attached to one cashflow.
 *
 * Deserialization validates the slice (record CORE-CONVENTIONS-015 #10).
 */
export interface CashFlowAccrual {
  /**
   * The complete day-count context the accrual factor was calculated with
   * (record CORE-CONVENTIONS-015 #7): the calendar for calendar-dependent
   * conventions (BUS/252 requires it; joint calendars use `+`), the coupon
   * frequency and the regular ICMA reference period or full ACT/365L coupon
   * bounds (`coupon_period`, retained for every subinterval of that
   * coupon), and whether `end` is the instrument termination date for the
   * 30E/360 ISDA February exception (`None` is unspecified, which that
   * convention rejects).
   */
  context: DayCountContextState;
  /**
   * Original payment-period accrual when this row represents only a component.
   */
  coupon_period?: CashFlowAccrual | null;
  /**
   * Day-count convention used for the accrual factor.
   */
  day_count: DayCount;
  /**
   * Contractual accrual-period end date.
   */
  end: DateWire;
  /**
   * Consecutive nominal boundaries for a coupon spanning multiple ICMA reference periods.
   *
   * @minItems 3
   */
  nominal_dates?: [DateWire, DateWire, DateWire, ...DateWire[]];
  /**
   * Projected index rate before spread, gearing, caps, or floors.
   * Serialization rejects non-finite rates instead of encoding them as absent.
   */
  projected_index_rate?: number | null;
  /**
   * Contractual accrual-period start date.
   */
  start: DateWire;
}
/**
 * Serializable snapshot of [`DayCountContext`] state for persistence and interchange.
 *
 * This struct captures the optional context parameters (calendar, frequency, business-day basis)
 * needed to reconstruct a [`DayCountContext`] at runtime using the built-in calendar lookup.
 * `Default` is the empty context (no calendar, frequency, basis, coupon
 * period or termination status), the snapshot of
 * [`DayCountContext::default`].
 */
export interface DayCountContextState {
  /**
   * Optional custom business-day divisor (defaults to 252 when `None`).
   */
  bus_basis?: number | null;
  /**
   * Optional calendar code (e.g. "target2").
   */
  calendar_id?: string | null;
  /**
   * Optional unadjusted regular ICMA reference period or ACT/365L enclosing
   * coupon `(start, end)`, serialized as two ISO dates.
   *
   * Required for exact ICMA accrual on round-trip. `None` selects the
   * frequency-only ICMA calculation path; ACT/365L requires these dates.
   *
   * @minItems 2
   * @maxItems 2
   */
  coupon_period?: [DateWire, DateWire] | null;
  /**
   * Whether the later accrual endpoint is the contractual termination
   * date; `None` (omitted or `null` on the wire) means unspecified, which
   * 30E/360 ISDA rejects.
   */
  end_is_termination_date?: boolean | null;
  /**
   * Optional coupon frequency, required for ACT/ACT ISMA.
   */
  frequency?: Tenor | null;
}
/**
 * Official observations supporting a fixed derivative settlement.
 */
export interface SettlementSource {
  /**
   * Publication authority and level adjustments for the observed values.
   */
  authority: SeriesAuthority;
  /**
   * Information cutoff for the observation set.
   */
  cutoff: DateWire;
  /**
   * Contract identifier for the observed payoff.
   */
  id: string;
}
/**
 * Metadata shared by an entire cashflow schedule.
 *
 * Carries the representation tag, the issue and maturity dates, projected
 * fixings for time rolls, and two informational fields (`calendar_ids`,
 * `commitment`) that no Rust engine reads.
 */
export interface CashFlowMeta {
  /**
   * Holiday calendar IDs used for schedule adjustments.
   *
   * Informational: carried through merge and host views, but no Rust
   * engine reads it; accrual uses each flow's `accrual.calendar_id`.
   */
  calendar_ids?: string[];
  /**
   * Total facility commitment for revolving and delayed-draw facilities;
   * `None` for instruments without one.
   *
   * Informational: carried through merge and host views, but no Rust
   * engine reads it.
   */
  commitment?: Money | null;
  /**
   * Owner-resolved coupon parents, preserving source identity across payment splits.
   */
  coupon_calculations?: CouponCalculation[];
  /**
   * Issue date of the instrument.
   */
  issue_date?: DateWire | null;
  /**
   * Contractual maturity date, distinct from an adjusted final payment date.
   */
  maturity?: DateWire | null;
  /**
   * Original overnight parents used to replay earned interest at an exercise cutoff.
   */
  overnight_coupons?: OvernightCoupon[];
  /**
   * Raw index observations used by projected floating coupons, before spread,
   * gearing, caps and floors; retained for deterministic time-roll fixings.
   */
  projected_fixings?: ProjectedFixing[];
  /**
   * Meaning of the schedule relative to waterfall policy.
   */
  representation: CashflowRepresentation;
  /**
   * Exact history used by a single-index schedule that has no ordinary coupon parents.
   * Prior hypothetical rows retain their model provenance separately from actual rows.
   */
  retained_fixings?: ScalarTimeSeries | null;
}
/**
 * Whole contractual coupon retained independently of its settlement rows.
 * The observation blocks of overnight coupons are retained in the schedule's
 * overnight parents. Composite cash rows deliberately omit single-slice context.
 */
export interface CouponCalculation {
  /**
   * Original contractual accrual, including any nominal reference intervals.
   */
  accrual: CashFlowAccrual;
  /**
   * Nominal schedule anchor.
   */
  anchor: DateWire;
  /**
   * Signed cash settled at the payment date.
   */
  cash: Money;
  /**
   * Ordered contributions covering the complete coupon.
   */
  contributions: CouponContribution[];
  /**
   * Contractual payment election.
   */
  coupon_type: CouponType;
  /**
   * Additional interest deferred by scheduled debt service, if any.
   */
  deferral?: CouponDeferral | null;
  /**
   * Publication adjustment after the reset lag. Absence means no adjustment.
   */
  fixing_convention?: BusinessDayConvention | null;
  /**
   * Floating controls, absent for fixed and step-selected rates.
   */
  floating?: FloatingRateSpec | null;
  /**
   * Whether the original accrual period is a stub.
   */
  is_stub: boolean;
  /**
   * Original accrual end if an explicit early termination cut this period short.
   */
  original_end?: DateWire | null;
  /**
   * True for the opposite side of a cash-only contract. Rates, growth
   * and principal remain in their original contractual convention.
   */
  payer?: boolean;
  /**
   * Parent cash date, independent of capitalization.
   */
  payment_date: DateWire;
  /**
   * Increase of principal from the coupon election at the accrual end.
   */
  pik: Money;
  /**
   * All-in annual decimal quote before cash or PIK allocation.
   */
  rate: DecimalWire;
  /**
   * Genuine single term observation before and after controls.
   */
  term?: TermObservation | null;
  /**
   * Signed amount before allocation, including the contractual side.
   */
  total: Money;
  /**
   * Unadjusted end of the contractual period.
   */
  unadjusted_end: DateWire;
  /**
   * Unadjusted start used to select the contractual rate.
   */
  unadjusted_start: DateWire;
}
/**
 * One constant economic balance over a contiguous part of an original coupon.
 * The first part starts on the parent start, and each following part starts on
 * the preceding end. The signed contribution is balance times unit growth.
 */
export interface CouponContribution {
  /**
   * Nonnegative principal held throughout the interval.
   */
  balance: Money;
  /**
   * Exclusive end of this interval.
   */
  end: DateWire;
  /**
   * Admitted year fraction from the original parent start through this end.
   */
  prefix: DecimalWire;
  /**
   * Signed exact rate-times-time or allocated overnight growth per unit of principal.
   */
  unit_growth: string;
}
/**
 * A scheduled payment below the contractual cash interest.
 */
export interface CouponDeferral {
  /**
   * Principal after intervening economic events and before the deferral.
   */
  opening: Money;
  /**
   * Extra capitalization in the amortization phase.
   */
  posted: Money;
}
/**
 * One admitted quote for one contractual reset, before and after exact controls.
 */
export interface TermObservation {
  /**
   * Positive year fraction in the index convention.
   */
  alpha: number;
  /**
   * Information date of the selected snapshot.
   */
  as_of: DateWire;
  /**
   * Principal denomination.
   */
  currency: Currency;
  /**
   * Exclusive end of the underlying index deposit.
   */
  end: DateWire;
  /**
   * Exact series observation key.
   */
  fixing_date: DateWire;
  /**
   * Contractual index independent of projection source.
   */
  index_id: Id;
  /**
   * Prior projection explicitly retained as a scenario observation.
   */
  model?: ProjectedFixing | null;
  /**
   * True only when this quote was taken from published history.
   */
  published: boolean;
  /**
   * Final contractual annual decimal rate.
   */
  rate: DecimalWire;
  /**
   * Annual decimal benchmark quote before controls.
   */
  raw_rate: number;
  /**
   * Selected projection curve, absent for observed values or external model quotes.
   */
  source?: Id | null;
  /**
   * Effective date of the underlying index deposit.
   */
  start: DateWire;
}
/**
 * A raw hypothetical observation frozen by a particular projection source.
 * Publication data never uses this representation.
 */
export interface ProjectedFixing {
  as_of: DateWire;
  date: DateWire;
  index_id: Id;
  source: string;
  value: number;
}
/**
 * An original overnight coupon retained for cutoff-specific exercise claims.
 */
export interface OvernightCoupon {
  /**
   * Original accrual period with its complete contractual day-count context.
   */
  accrual: CashFlowAccrual;
  /**
   * Currency of the funded balance to which the overnight rate applies.
   */
  currency: Currency;
  /**
   * Frozen observed and projected inputs used by this coupon.
   */
  observations: OvernightFixing[];
  /**
   * Cash settlement date for this parent; PIK capitalizes on its accrual end.
   */
  payment_date: DateWire;
  /**
   * Effective contractual rate, observation conventions and cash/PIK split.
   */
  spec: FloatingCouponSpec;
}
/**
 * One overnight fixing and what it adds to a coupon.
 */
export interface OvernightFixing {
  /**
   * Index return from the start of the period through this fixing, as a decimal.
   */
  accrued_return: number;
  /**
   * Simple growth over this fixing's days: `1 + rate * weight_days / basis`.
   */
  growth_factor: number;
  /**
   * Original projection of a model fixing materialized on an earlier roll.
   */
  model?: ProjectedFixing | null;
  /**
   * Business date whose benchmark rate is used.
   */
  observation_date: DateWire;
  /**
   * Exclusive end of the actual benchmark loan, independent of coupon clipping.
   */
  observation_end: DateWire;
  /**
   * Whether this quote was actually published, excluding materialized model history.
   */
  published: boolean;
  /**
   * Annual rate that accrues, as a decimal, after any daily index floor or cap.
   */
  rate: number;
  /**
   * Cumulative raw return before daily index controls.
   */
  raw_growth: number;
  /**
   * Decimal annual quote before daily index controls.
   */
  raw_rate: number;
  /**
   * Calendar days in `weight_start..weight_end`; three for a normal Friday.
   */
  weight_days: number;
  /**
   * Exclusive end of the days that supply this fixing's weight.
   */
  weight_end: DateWire;
  /**
   * Inclusive start of the days that supply this fixing's weight. Under
   * observation shift these are the shifted days, not the coupon days.
   */
  weight_start: DateWire;
}
/**
 * Date-indexed time series with flexible interpolation.
 *
 * Provides lightweight storage for historical or forecast data with step or
 * linear interpolation. Unlike full term structures, this is optimized for
 * sparse, irregularly-spaced observations.
 *
 * # Storage
 *
 * Uses columnar format with parallel arrays:
 * - Dates stored as i32 (days since Unix epoch) for compact size
 * - Values stored as f64
 * - Binary search for O(log n) lookup
 *
 * # Interpolation
 *
 * - **Step**: Last observation carried forward (LOCF)
 * - **Linear**: Linear interpolation between observations
 *
 * # Use Cases
 *
 * - **Economic indicators**: GDP, unemployment rate, PMI
 * - **Credit metrics**: Historical credit spreads, CDS levels
 * - **Commodity fundamentals**: Inventory levels, production data
 * - **Any sparse time series**: Where full curve infrastructure is overkill
 */
export interface ScalarTimeSeries {
  /**
   * Optional publisher, revision and level basis.
   */
  authority?: SeriesAuthority | null;
  /**
   * Optional currency
   */
  currency?: Currency | null;
  /**
   * Right-tail extrapolation policy
   */
  extrapolation: SeriesExtrapolation;
  /**
   * Series identifier
   */
  id: string;
  /**
   * Interpolation method
   */
  interpolation: SeriesInterpolation;
  /**
   * Hypothetical observations are disjoint from published observations.
   */
  model_fixings?: ProjectedFixing[];
  /**
   * Observations as (date, value) pairs
   */
  observations: [DateWire, number][];
}
/**
 * Principal immediately before all modeled movements on the opening date.
 */
export interface Opening {
  /**
   * Exact nonnegative opening principal in the tracked currency.
   */
  balance: Money;
  /**
   * First day of modeled activity, including movements on this date.
   */
  opening_date: DateWire;
  /**
   * Last economic date covered by the supplied history, inclusive.
   */
  through_date: DateWire;
}
/**
 * Configuration for Monte Carlo PIK bond pricing.
 */
export interface MertonMcConfig {
  /**
   * Barrier-crossing policy used for `MertonBarrierType::FirstPassage`.
   *
   * Default: `BrownianBridge` when the Merton model uses `FirstPassage`,
   * otherwise `Discrete`.
   */
  barrier_crossing: BarrierCrossing;
  /**
   * Deterministic cash or PIK elections for toggle dates in the no-default
   * benchmark only. Fixed cash, PIK and split dates keep their contract.
   * Without these elections a live toggle leaves loss and spread unavailable.
   */
  benchmark_pik_schedule?: PikSchedule | null;
  /**
   * Optional market-calibration specification.
   *
   * When set, the pricer first calibrates a structural parameter
   * (barrier or asset vol) to match a market quote using low-path MC
   * with common random numbers, then re-prices with full paths.
   */
  calibration?: MertonMcCalibrationSpec | null;
  /**
   * Optional explicit absolute PV tolerance (in native currency at `as_of`)
   * for the independent out-of-sample cash-validation stage after
   * calibration (VALUATIONS-BONDS-09 §7).
   *
   * Required whenever [`Self::calibration`] is `Some`: `|J_val(θ) − F·Q| <=
   * calibration_validation_tolerance_pv` is enforced directly. Must be
   * finite and strictly positive when supplied.
   */
  calibration_validation_tolerance_pv?: number | null;
  /**
   * Pre-computed discount factors for term-structure cashflow discounting.
   *
   * Each entry is `(year_fraction, discount_factor)`, sorted by time.
   * When set, cashflows are discounted using log-linear interpolation of
   * these factors instead of the flat `discount_rate`. The model's own
   * risk-free rate drives asset drift on either discount basis.
   */
  cashflow_dfs?: [number, number][] | null;
  /**
   * Optional dynamic (notional-dependent) recovery rate model.
   *
   * Recovery on default is evaluated pathwise as
   * `DynamicRecoverySpec::recovery_at_notional(N(τ))` with the selected
   * base plateau and contractual floor. A failed evaluation rejects pricing.
   */
  dynamic_recovery?: DynamicRecoverySpec | null;
  /**
   * Optional explicit decimal spread bracket `(lo, hi)` with `lo < hi`
   * required to solve `MertonMcResult::effective_spread_bp`
   * (VALUATIONS-BONDS-08 §10).
   *
   * When `None`, `effective_spread_bp` is reported as `None` without
   * auto-expanding a synthetic bracket.
   *
   * @minItems 2
   * @maxItems 2
   */
  effective_spread_bracket?: [number, number] | null;
  /**
   * Explicit annual leverage-intensity map required by a hazard toggle.
   * This map does not drive structural default.
   */
  endogenous_hazard?: EndogenousHazardSpec | null;
  /**
   * Merton structural credit model.
   */
  merton: MertonModel;
  /**
   * PIK schedule controlling per-coupon cash/PIK/toggle behavior.
   */
  pik_schedule: PikSchedule;
  /**
   * Recovery on default as a decimal fraction in `[0, 1]`.
   *
   * `dynamic_recovery`, when set, takes precedence over this flat rate.
   */
  recovery_rate: number;
  /**
   * Time steps per year for the simulation grid.
   */
  steps_per_year: number;
  /**
   * Required whenever [`PikSchedule`] includes [`PikMode::Toggle`].
   * Each equity comparison advances the configured PCG stream by
   * `(path * leg_count + leg) * coupon_count + coupon`, all zero-based.
   * Nonzero volatility requires streams disjoint from the outer simulation
   * when seeds match. A distance trigger requires positive remaining maturity.
   */
  toggle_model?: ToggleExerciseModel | null;
}
/**
 * Calibration settings for MC-to-market matching.
 *
 * When set on [`MertonMcConfig::calibration`], the pricer runs a low-path
 * bisection to solve for a structural parameter so that the cash base-case
 * MC price matches the target market quote, then re-prices with full paths.
 */
export interface MertonMcCalibrationSpec {
  /**
   * Search bracket for the calibrated parameter (low, high).
   * When `None`, auto-brackets based on the calibration parameter type.
   *
   * @minItems 2
   * @maxItems 2
   */
  bracket?: [number, number] | null;
  /**
   * Number of independent MC estimators used during calibration iterations (low paths).
   */
  low_paths: number;
  /**
   * Maximum bisection iterations.
   */
  max_iterations: number;
  /**
   * Which structural parameter to solve for.
   */
  parameter: CalibrationParameter;
  /**
   * Optional seed override used for the calibration run.
   */
  seed?: SeedWire | null;
  /**
   * Target market quote to match (interpreted at quote/settlement date).
   */
  target: BondQuoteInput;
  /**
   * Absolute tolerance on the **PV residual** (currency units at `as_of`).
   */
  tolerance_pv: number;
}
/**
 * Specification for dynamic (notional-dependent) recovery rate.
 *
 * Models the relationship between the accreted notional and the recovery
 * rate in default. As PIK accrual increases the notional relative to the
 * original base, recovery declines according to the chosen [`DynamicRecoveryModel`].
 * Deserialization enforces the same parameter invariants as the constructors.
 */
export interface DynamicRecoverySpec {
  /**
   * Base (reference) notional `N_0`.
   */
  base_notional?: number | null;
  /**
   * Base (reference) recovery rate `R_0`.
   */
  base_recovery: number;
  /**
   * Recovery model governing the notional-to-recovery mapping.
   */
  model: DynamicRecoveryModel;
}
/**
 * Specification for endogenous (leverage-dependent) hazard rate.
 *
 * Models the relationship between a firm's leverage and its instantaneous
 * hazard rate, allowing PIK accretion to change the hazard through the
 * updated debt balance.
 * Deserialization validates the parameters and rejects incomplete or
 * inconsistent tabular calibrations before they can be evaluated.
 */
export interface EndogenousHazardSpec {
  /**
   * Base (reference) hazard rate `lambda_0`.
   */
  base_hazard_rate?: number | null;
  /**
   * Base (reference) leverage level `L_0`.
   */
  base_leverage?: number | null;
  /**
   * Mapping function from leverage to hazard rate.
   */
  leverage_hazard_map: LeverageHazardMap;
}
/**
 * Merton structural credit model.
 *
 * Models a firm's equity as a call option on its assets, where default
 * occurs when asset value falls below the debt barrier.
 *
 * # Fields
 *
 * - `asset_value` (V_0): Current market value of the firm's assets.
 * - `asset_vol` (sigma_V): Annualized volatility of asset returns.
 * - `debt_barrier` (B): Face value of debt / default point.
 * - `risk_free_rate` (r): Continuous risk-free rate.
 * - `payout_rate` (q): Continuous dividend / payout yield on assets.
 * - `barrier_type`: Terminal or first-passage barrier monitoring.
 * - `dynamics`: Asset return dynamics specification.
 *
 * # Wire format
 *
 * Deserialization is routed through [`MertonModel::new`] via
 * `RawMertonModel`, so a model loaded from JSON satisfies exactly the same
 * invariants as one built in Rust. Unknown fields are rejected.
 */
export interface MertonModel {
  /**
   * Current firm asset value `V_0`, in the issuer's reporting currency.
   * Strictly positive.
   */
  asset_value: number;
  /**
   * Asset volatility `sigma_V`, annualized and expressed as a decimal
   * fraction (`0.25` is 25%). Strictly positive.
   */
  asset_vol: number;
  /**
   * Whether default is tested only at maturity or continuously over the
   * life of the debt.
   */
  barrier_type: MertonBarrierType;
  /**
   * Default barrier `B`, the debt face value the asset value is compared
   * against. Strictly positive and in the same currency as `asset_value`.
   */
  debt_barrier: number;
  /**
   * Stochastic process governing the asset value.
   */
  dynamics: AssetDynamics;
  /**
   * Continuous payout (dividend) rate on assets, as a decimal fraction.
   * Reduces the drift of the asset process under the risk-neutral measure.
   */
  payout_rate: number;
  /**
   * Continuously compounded risk-free rate `r`, as a decimal fraction.
   */
  risk_free_rate: number;
}
/**
 * Hard threshold toggle configuration.
 */
export interface ThresholdToggle {
  direction: ThresholdDirection;
  state_variable: CreditStateVariable;
  threshold: number;
}
/**
 * Logistic toggle configuration.
 */
export interface StochasticToggle {
  intercept: number;
  sensitivity: number;
  state_variable: CreditStateVariable;
}
/**
 * Validated comparison of two actions under a common discretely monitored GBM.
 */
export interface EquityComparison {
  /**
   * Nonnegative annual decimal volatility of assets.
   */
  asset_vol: number;
  /**
   * Positive horizon in model years.
   */
  horizon: number;
  /**
   * Positive number of paired paths.
   */
  paths: number;
  /**
   * Finite continuously compounded annual decimal risk-free rate.
   */
  risk_free_rate: number;
  /**
   * Exact PCG seed, serialized as a decimal string.
   */
  seed: SeedWire;
  /**
   * Positive number of discrete observation intervals including maturity.
   */
  steps: number;
  /**
   * Exact PCG stream, serialized as a decimal string.
   */
  stream: SeedWire;
  /**
   * Maximum admitted path-step pairs per decision, a positive safe integer.
   */
  work_budget: number;
}
/**
 * Guaranteed minimum-return call protection on a bond or loan.
 *
 * Attaching this spec declares that on any early issuer-called or prepaid
 * redemption within the protection window, the redemption price will be
 * floored so the investor's realized return meets the target. This is the
 * standard private-credit loan model (often called a "prepayment premium" or
 * "call protection" in credit agreements). The floor is anchored at the issue
 * date and issue price `V0`. The spec is lowered into a concrete call schedule
 * deterministically or evaluated path by path by the rates-credit LSMC engine.
 *
 * **Call-protection only**: the floor applies to EARLY issuer redemptions
 * within the [`ProtectionWindow`] and never at maturity. The held-to-maturity
 * path is unfloored. [`finstack_quant_valuations_core::metrics::MetricId::MoicToWorst`] is the
 * worst multiple of the issue price across all paths, the unfloored maturity path included.
 * The `xirr` metrics start from today's price, not from the issue price, so they do not
 * measure this floor.
 *
 * # Mathematical Foundation
 *
 * Let:
 * - `V0` = invested capital (issue price).
 * - `t` = early-redemption date.
 * - `cash_through(t)` = sum of positive cashflows received by the holder in
 *   the half-open interval `(issue, t]` (coupons and amortization; excludes
 *   the redemption itself).
 * - `yf(a, b)` = year fraction from date `a` to date `b` under `Act/365F`.
 *
 * **MOIC floor** — minimum money-on-invested-capital multiple `m`:
 *
 * ```text
 * dirty_required(t) = m · V0 − cash_through(t)
 * ```
 *
 * The clean redemption amount is `dirty_required(t) − accrued(t)`, floored by
 * the contractual clean call amount and par. The exercise engine adds
 * `accrued(t)` exactly once, so the holder's total cash meets the target when
 * the return floor binds.
 *
 * **XIRR floor** — minimum annualized IRR `r`:
 *
 * ```text
 * dirty_required(t) = (1 + r)^yf(issue, t)
 *                     · (V0 − Σ_{q ≤ t} coupon_q / (1 + r)^yf(issue, q))
 * ```
 *
 * The day-count convention for `yf` defaults to `Act/365F`, matching
 * [`finstack_quant_core::cashflow::xirr`] so the verification metrics
 * reproduce the floor target exactly.
 *
 * For both floors, accrued interest is subtracted before the clean redemption
 * is clamped at par and divided by outstanding notional. Accrued is added once
 * to the exercise proceeds by the pricing kernel.
 *
 * # Pricing behavior
 *
 * - Deterministic pricing produces a daily concrete call schedule.
 * - Stochastic factors use pathwise cash and PIK state in the bond LSMC engine,
 *   including term-reset and overnight floating coupons.
 * - Contractual make-whole calls compose with the floor: every issuer exercise
 *   amount is the greater of the return floor and that call's effective amount.
 * - Call-protection window and issue price must be supplied explicitly on
 *   every [`ReturnFloorSpec`] (no implicit par or full-window defaults per
 *   VALUATIONS-BONDS-05 §1–§2).
 *
 * # Invariants
 *
 * - MOIC multiple must be positive (`> 0`).
 * - XIRR rate must be finite and greater than `-1` (i.e., `-100%`).
 * - A [`ProtectionWindow::Between`] window must have `start <= end`.
 *
 * # References
 *
 * - **MOIC**: Standard private-equity and private-credit return metric.
 *   MOIC = total distributions / invested capital. See e.g. Rosenbaum, J. &
 *   Pearl, J. (2013). *Investment Banking: Valuation, Leveraged Buyouts, and
 *   Mergers & Acquisitions* (2nd ed.). Wiley Finance. `docs/REFERENCES.md#rosenbaum-pearl-2020`
 * - **XIRR / IRR**: Internal rate of return. See Brealey, R. A., Myers, S.
 *   C. & Allen, F. (2023). *Principles of Corporate Finance* (14th ed.).
 *   McGraw-Hill. Chapter 5 ("Net Present Value and Other Investment Criteria").
 * - **Call-protection / prepayment premiums**: Standard private-credit
 *   agreement term. LSTA (Loan Syndications and Trading Association).
 *   *The Handbook of Loan Syndications and Trading* (2nd ed.). Chapter on
 *   loan documentation and call protection.
 * - **Act/365F day count**: ISDA 2006 Definitions, Section 4.16(f). `docs/REFERENCES.md#isda-2006-definitions`
 */
export interface ReturnFloorSpec {
  /**
   * Issue price = invested capital `V0` (amount funded at issue; required per VALUATIONS-BONDS-05 §2).
   */
  issue_price: IssuePrice;
  /**
   * Which return metric is guaranteed, and its target.
   */
  kind: ReturnFloorKind;
  /**
   * Protection window (required per VALUATIONS-BONDS-05 §1).
   */
  window: ProtectionWindow;
}
/**
 * Authoritative frozen ledger of settled cash receipts through `through_date`
 * (VALUATIONS-BONDS-05 §4 & VALUATIONS-BONDS-20 §2).
 *
 * Empty `flows` with a valid `through_date >= as_of` explicitly documents
 * zero settled receipts through the valuation cut.
 */
export interface SettledCashHistory {
  /**
   * Authoritative dated settled cash receipts on or before `through_date`.
   */
  flows?: SettledCashflow[];
  /**
   * Inclusive date through which settled cash receipts are covered.
   */
  through_date: DateWire;
}
/**
 * One dated settled cash receipt in a [`SettledCashHistory`] ledger.
 */
export interface SettledCashflow {
  /**
   * Signed settled cash amount in the bond's native currency.
   */
  amount: Money;
  /**
   * Actual cash settlement date of the receipt.
   */
  date: DateWire;
}
/**
 * Per-instrument override of the deal-level exercise policies.
 */
export interface InstrumentExerciseOverride {
  /**
   * Call policy for this instrument; `None` keeps the deal-level policy.
   */
  call?: CallExercisePolicy | null;
  /**
   * Identifier of the bond or term loan the override applies to.
   */
  id: Id;
  /**
   * Put policy for this instrument; `None` keeps the deal-level policy.
   */
  put?: PutExercisePolicy | null;
}
/**
 * Revolving credit facility instrument.
 *
 * Models a credit facility with draws/repayments, interest payments on drawn
 * amounts, and fees (commitment, usage, facility, upfront). Supports both
 * deterministic schedules and stochastic utilization via Monte Carlo.
 *
 * See unit tests and `examples/` for usage.
 */
export interface RevolvingCredit {
  /**
   * Attributes for scenario selection and tagging
   */
  attributes?: Attributes;
  /**
   * Optional corporate ABL borrowing-base cap (`Schedule` or `Collateral`).
   *
   * When present, borrowing availability, draw checks, overadvance cure,
   * `available_capacity`, and stochastic utilization caps use
   * `effective_limit = min(commitment, borrowing_base)`. Contractual
   * commitment and facility fees continue accruing on `commitment`.
   */
  borrowing_base?: CorporateBorrowingBaseSpec | null;
  /**
   * Business-day convention applied to payment dates (interest, fees and
   * principal) and to the fixing-date roll. Accrual boundaries stay
   * unadjusted.
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Holiday calendar identifier (for example `"usny"`) used to adjust
   * payment dates and count settlement days. `None` adjusts for weekends
   * only. Validation rejects an unknown identifier. Fixing dates use
   * `FloatingRateSpec::fixing_calendar_id`, or the index's own calendar.
   */
  calendar_id?: Id | null;
  /**
   * Opening commitment of the facility, in force from `issue_date`
   * until the first entry of `commitment_steps`.
   */
  commitment: Money;
  /**
   * Scheduled commitment changes (amortizing commitments, availability
   * expiries, accordions), each in force from its date until the next.
   * Dates must be strictly increasing, after `issue_date` and on or
   * before `maturity`; the drawn balance plus outstanding letters of
   * credit must never exceed the commitment in force. A step down pays its
   * `reduction_fee_bp` on the reduced amount. Empty by default.
   */
  commitment_steps?: CommitmentStep[];
  /**
   * Optional credit curve identifier for credit risk modeling.
   *
   * When provided, survival probabilities from the hazard curve are applied
   * to discount cashflows, adjusting for default risk.
   */
  credit_curve_id?: Id | null;
  /**
   * Day count convention for interest accrual.
   */
  day_count: DayCount;
  /**
   * Discount curve identifier for pricing.
   */
  discount_curve_id: Id;
  /**
   * Draw and repayment schedule (deterministic or stochastic).
   */
  draw_repay_spec: DrawRepaySpec;
  /**
   * Opening funded drawn balance.
   *
   * In deterministic mode, `drawn` is the opening balance at `issue_date`
   * (or the seasoned snapshot at `as_of` when no historical events in
   * `(issue_date, as_of]` are present); historical events dated in
   * `(issue_date, as_of]` are replayed from `issue_date` to establish the
   * elapsed balance path in open coupon periods and the opening balance at
   * `as_of`. In stochastic mode, `drawn` is the funded balance at the
   * simulation anchor `max(issue_date, as_of)`.
   */
  drawn: Money;
  /**
   * Fee structure for the facility.
   */
  fees: RevolvingCreditFees;
  /**
   * Payment frequency for interest and fees.
   */
  frequency: Tenor;
  /**
   * Unique identifier for the facility.
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Date when the facility becomes available.
   */
  issue_date: DateWire;
  /**
   * Letter-of-credit sub-facility. Outstanding letters of credit reduce
   * availability and the commitment-fee base, count as usage for fee
   * tiers, accrue the LC fee (the floating margin unless `fee_bp` is set)
   * plus the fronting fee, and are contingent exposure at default through
   * their own `leq`. `None` (the default) means no LC sublimit.
   */
  lc?: LetterOfCreditSpec | null;
  /**
   * Loan-equivalent exposure: the fraction of the undrawn commitment assumed
   * to be drawn at default (Basel credit conversion factor), as a decimal in
   * `[0, 1]`.
   *
   * Enters the default leg as additional exposure that the lender funds at
   * par and recovers at `recovery_rate`, so each unit of LEQ draw costs
   * `(1 − recovery_rate)` at default. Typical values are 0.3–0.75 depending
   * on rating and covenant protection. Defaults to `0.0` (no draw at
   * default), which reproduces the plain recovery leg.
   */
  leq?: number;
  /**
   * Dated margin changes, cumulative from their dates: a leverage or
   * ratings grid the analyst has forecast, a scheduled step-up or a
   * default-rate margin. `delta_bp` shifts the floating spread or the fixed
   * rate. Dates must be strictly increasing and strictly inside the
   * facility life. Empty by default.
   */
  margin_steps?: MarginStep[];
  /**
   * Date when the facility expires.
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Effective-interest-rate reporting switch for the `oid_eir_rate` and
   * `effective_interest_adjustment` metrics. `None` (the default) excludes fees,
   * matching `Some(OidEirSpec::default())` where `integral_fees` is empty.
   */
  oid_eir?: OidEirSpec | null;
  /**
   * Policy applied when a commitment step-down, borrowing-base contraction,
   * or LC issuance causes `drawn + lc_outstanding > effective_limit`.
   * Defaults to [`OveradvancePolicy::Error`].
   */
  overadvance_policy?: OveradvancePolicy;
  /**
   * Business days between an accrual end and its payment date, on
   * `calendar_id`. `0` (the default) pays on the adjusted accrual end.
   */
  payment_lag_days?: number;
  /**
   * Quote compounding of the discount margin and z-spread (pricing,
   * quote inversion and CS01), stated independently of `frequency`
   * (record CORE-CONVENTIONS-007 #9, O6). Required: there is no default.
   */
  quote_compounding: Compounding;
  /**
   * Base rate specification (fixed or floating).
   */
  rate: RateSpec;
  /**
   * Recovery rate on default (used when credit_curve_id is present).
   *
   * Represents the fraction of exposure recovered in the event of default.
   * Typical values: 0.30-0.50 for senior secured facilities.
   * Callers must provide the value explicitly; zero recovery remains valid.
   */
  recovery_rate: number;
  /**
   * Independent term reset grid. Omit for one reset per payment period.
   */
  reset_frequency?: Tenor | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Dated fixed fees (amendment, waiver, extension, consent), each paid on
   * its date and emitted as a generic fee flow. Dates must lie after the
   * commitment date and on or before maturity. Empty by default.
   */
  scheduled_fees?: ScheduledFee[];
  /**
   * Business days from the valuation date to the settlement date used by
   * quote metrics (discount margin, yield, accrued interest). `0` (the
   * default) settles on the valuation date. The base present value is
   * always anchored at the valuation date.
   */
  settlement_days?: number;
  /**
   * Stub rule for schedule generation when dates don't align with frequency.
   *
   * Determines how to handle partial periods at the start or end of the schedule:
   * - `ShortFront`: Short stub at the beginning (most common for RCFs)
   * - `ShortBack`: Short stub at the end
   * - `LongFront`: Long stub at the beginning
   * - `LongBack`: Long stub at the end
   * - `None`: No stub allowed (dates must align exactly)
   *
   * Defaults to `ShortFront` for maximum flexibility with unaligned dates.
   */
  stub?: StubKind;
  /**
   * Optional term-out conversion turning the revolver into an amortizing
   * term loan on `conversion_date`.
   */
  term_out?: RevolverTermOutSpec | null;
  /**
   * Annual basis of this loan's yield quotes (yield to maturity, call and
   * worst) and of its effective-interest-rate accretion, separate from the
   * coupon accrual `day_count` (resolution O11, record
   * CORE-CONVENTIONS-017 #12). Required: there is no default basis.
   */
  yield_basis: YieldBasis;
}
/**
 * A scheduled change of a facility's commitment.
 *
 * The commitment equals `amount` from `date` forward until the next step.
 * Steps down are amortizing commitments, availability expiries and voluntary
 * reductions; steps up are accordion exercises. Utilization is always drawn
 * balance over the commitment in force, so a stochastic revolving facility
 * books the implied principal change at the step.
 *
 * A delayed-draw term loan (`DdtlSpec::commitment_steps`) accepts only
 * non-increasing steps inside its availability window and no reduction fee
 * (`reduction_fee_bp` must be zero).
 */
export interface CommitmentStep {
  /**
   * Commitment in force from `date`, in the facility currency (zero ends
   * availability, as at a term-out). The drawn balance plus outstanding
   * letters of credit must not exceed it.
   */
  amount: Money;
  /**
   * Date the new commitment takes effect (strictly after the commitment
   * date, on or before maturity).
   */
  date: DateWire;
  /**
   * One-off reduction or cancellation fee, in basis points of the reduced
   * amount (not per annum), paid by the borrower on `date` when the
   * commitment steps down. Ignored on a step up. Defaults to zero.
   */
  reduction_fee_bp?: DecimalWire;
}
/**
 * A single draw or repayment event.
 */
export interface DrawRepayEvent {
  /**
   * Amount being drawn or repaid (absolute value).
   */
  amount: Money;
  /**
   * Date of the draw or repayment.
   */
  date: DateWire;
  /**
   * True if this is a draw, false if it's a repayment.
   */
  is_draw: boolean;
}
/**
 * Specification for stochastic utilization modeling.
 *
 * Defines the stochastic process for Monte Carlo pricing with uncertain
 * draw/repayment patterns. Credit risk is incorporated via hazard-rate
 * survival weighting (no explicit default events). The estimator count,
 * antithetic flag and seed label are pricing settings, read from
 * `instrument_pricing_overrides.model_config` (`mc_paths`, `mc_antithetic`,
 * `mc_seed_scenario`); see [`RevolvingCreditMcRun::resolve`].
 */
export interface StochasticUtilizationSpec {
  /**
   * Advanced Monte Carlo configuration (optional).
   *
   * When present, enables multi-factor modeling with credit spread
   * and interest rate dynamics, correlation, and default modeling.
   */
  mc_config?: McConfig | null;
  /**
   * Utilization process specification.
   */
  utilization_process: UtilizationProcess;
}
/**
 * Advanced Monte Carlo configuration for revolving credit facilities.
 *
 * Enables multi-factor modeling with credit risk, interest rate dynamics,
 * correlation between factors, and default modeling.
 */
export interface McConfig {
  /**
   * Correlation matrix (3x3) between [utilization, rate, credit].
   *
   * Must be symmetric, positive definite, with ones on diagonal.
   * If None, factors are assumed independent.
   *
   * @minItems 3
   * @maxItems 3
   */
  correlation_matrix?: [[number, number, number], [number, number, number], [number, number, number]] | null;
  /**
   * Credit spread process specification. Recovery on default is the
   * facility's `recovery_rate`; the hazard-to-spread mapping reads it there.
   */
  credit_spread_process: CreditSpreadProcessSpec;
  /**
   * Interest rate process specification (for floating rates).
   *
   * If absent, floating facilities use deterministic index forwards.
   */
  interest_rate_process?: InterestRateProcessSpec | null;
  /**
   * Optional utilization–credit correlation used when `correlation_matrix` is None.
   *
   * If provided, builds a 3×3 matrix with:
   *   [ [1, 0, rho], [0, 1, 0], [rho, 0, 1] ]
   * representing correlation between utilization and credit, with the rate
   * factor uncorrelated (kept fixed in 2‑factor mode).
   */
  util_credit_corr?: number | null;
}
/**
 * Fee structure for a revolving credit facility.
 *
 * Contains the various fees charged on the facility:
 * - Upfront: one-time fee at commitment
 * - Commitment: annual fee on undrawn amount (can be tiered by utilization)
 * - Usage: annual fee on drawn amount (can be tiered by utilization)
 * - Facility: annual fee on total commitment
 *
 * Flat fees can be represented as single-tier vectors.
 */
export interface RevolvingCreditFees {
  /**
   * Commitment fee tiers (utilization-based). Empty vector means no commitment fee.
   * Tiers should be sorted by threshold ascending.
   */
  commitment_fee_tiers?: FeeTier[];
  /**
   * Annual facility fee rate on total commitment (basis points).
   * Facility fee is not tiered (applies to total commitment regardless of utilization).
   */
  facility_fee_bp: number;
  /**
   * Dated fee changes, cumulative from their dates, each shifting every
   * tier of the corresponding fee in basis points per annum. Dates must be
   * strictly increasing and strictly inside the facility life. Empty by
   * default.
   */
  steps?: FeeStep[];
  /**
   * One-time upfront (arrangement or OID) fee paid by the borrower to the
   * lender on the commitment date, as an absolute amount or a fraction of
   * the opening commitment. Enters the present value only while the
   * commitment date lies after the valuation date, and the effective-rate
   * metrics always.
   */
  upfront_fee?: UpfrontFee | null;
  /**
   * Usage fee tiers (utilization-based). Empty vector means no usage fee.
   * Tiers should be sorted by threshold ascending.
   */
  usage_fee_tiers?: FeeTier[];
}
/**
 * Fee tier for utilization-based fee structures.
 *
 * The tier with the highest threshold not exceeding utilization applies, so
 * a higher utilization moves into a higher tier; below the lowest threshold
 * no tier applies. Tiers must be sorted by threshold (strictly ascending);
 * [`evaluate_fee_tiers`] rejects unordered tiers.
 */
export interface FeeTier {
  /**
   * Fee rate in basis points for this tier.
   */
  bp: DecimalWire;
  /**
   * Utilization threshold (0.0 to 1.0). Fee applies when utilization >= this threshold.
   */
  threshold: DecimalWire;
}
/**
 * A dated change of a revolving facility's running fees.
 *
 * Each delta shifts every tier of the corresponding fee, in basis points per
 * annum, from `date` forward. A leverage or ratings grid the analyst has
 * forecast is entered as one step per grid change.
 */
export interface FeeStep {
  /**
   * Change to the commitment fee on the undrawn commitment, in basis
   * points per annum. Defaults to `0.0`.
   */
  commitment_delta_bp?: number;
  /**
   * Date the deltas take effect (strictly inside the facility life).
   */
  date: DateWire;
  /**
   * Change to the facility fee on the total commitment, in basis points
   * per annum. Defaults to `0.0`.
   */
  facility_delta_bp?: number;
  /**
   * Change to the usage fee on the drawn balance, in basis points per
   * annum. Defaults to `0.0`.
   */
  usage_delta_bp?: number;
}
/**
 * Letter-of-credit sub-facility of a revolving credit facility.
 *
 * Outstanding letters of credit reduce availability and the commitment-fee
 * base, count as usage for fee tiers, accrue an LC fee plus a fronting fee,
 * and are contingent exposure at default. LC usage is deterministic in both
 * pricing modes; a stochastic utilization process is capped at
 * `1 − LC(t) / C(t)`.
 */
export interface LetterOfCreditSpec {
  /**
   * Future issuances and expiries, replayed on top of `outstanding`.
   */
  events?: LcEvent[];
  /**
   * LC fee on the outstanding face, in basis points per annum. `None`
   * accrues the facility's floating margin (the market convention for
   * standby letters of credit); a fixed-rate facility must supply it.
   */
  fee_bp?: number | null;
  /**
   * Fronting fee paid to the issuing bank on the outstanding face, in
   * basis points per annum. Defaults to `0.0`.
   */
  fronting_fee_bp?: number;
  /**
   * Fraction of the outstanding face assumed drawn at default (credit
   * conversion factor), as a decimal in `[0, 1]`; funded at par and
   * recovered at the facility recovery rate. Defaults to `0.0`.
   */
  leq?: number;
  /**
   * LC face outstanding at the simulation anchor, in the facility currency.
   */
  outstanding: Money;
  /**
   * Maximum LC face outstanding at any time, in the facility currency.
   */
  sublimit: Money;
}
/**
 * Issuance or expiry of a letter of credit under a facility's LC sublimit.
 */
export interface LcEvent {
  /**
   * Face amount issued or expiring, in the facility currency (positive).
   */
  amount: Money;
  /**
   * Date the letter of credit is issued or expires (strictly after the
   * simulation anchor, on or before maturity).
   */
  date: DateWire;
  /**
   * `true` for an issuance (LC outstanding rises), `false` for an expiry
   * or cancellation.
   */
  is_issue: boolean;
}
/**
 * Dated margin step (covenant penalty, scheduled change or pricing-grid move).
 *
 * Shifts the interest margin by `delta_bp` from `date` onward (effective-from
 * date). Steps are cumulative. A negative `delta_bp` steps the margin down (a
 * leverage-grid improvement); term loans accept only non-negative steps.
 */
export interface MarginStep {
  /**
   * Effective-from date of the margin change.
   */
  date: DateWire;
  /**
   * Change in margin, in basis points (`100` = 1%); negative steps down.
   */
  delta_bp: DecimalWire;
}
/**
 * Optional configuration for effective interest rate (EIR) amortization schedules.
 *
 * When enabled, EIR amortization schedules are computed for reporting using
 * the loan's full cashflow schedule (including OID effects) and only the fee
 * categories explicitly authorized in [`Self::integral_fees`].
 */
export interface OidEirSpec {
  /**
   * Explicit fee categories authorized as integral to the effective
   * interest rate (record VALUATIONS-OTHER-FIXED-INCOME-06 §7).
   *
   * Empty by default: no fee category enters EIR or discount amortization
   * unless explicitly elected.
   */
  integral_fees?: IntegralFeeKind[];
}
/**
 * A dated fixed fee under a facility: amendment, waiver, extension or
 * consent fees the borrower pays on a known date.
 */
export interface ScheduledFee {
  /**
   * Fee amount in the facility currency (non-negative).
   */
  amount: Money;
  /**
   * Payment date (strictly after the commitment date, on or before
   * maturity).
   */
  date: DateWire;
}
/**
 * Term-out conversion specification turning a revolving credit facility into
 * an amortizing term loan on [`conversion_date`](Self::conversion_date).
 *
 * On `conversion_date`:
 * - Revolving availability terminates (no further draws; undrawn commitment
 *   and facility fees cease).
 * - A one-off conversion fee (`term_out_fee_bp` × converted balance) is
 *   emitted if positive.
 * - `term_out_margin_step_bp` is added cumulatively to the coupon margin for
 *   the post-conversion amortizing leg.
 * - Remaining drawn balance amortizes from `conversion_date` to `maturity`
 *   under [`amortization`](Self::amortization) through `CashFlowBuilder`.
 */
export interface RevolverTermOutSpec {
  /**
   * Amortization schedule applied to the converted balance over
   * `[conversion_date, maturity]`.
   */
  amortization: AmortizationSpec;
  /**
   * Date the revolving period ends and the drawn balance converts to an
   * amortizing term loan (strictly inside `(issue_date, maturity)`).
   */
  conversion_date: DateWire;
  /**
   * One-off term-out conversion fee in basis points of the converted drawn
   * balance (non-negative; `50` = 0.50%). Defaults to zero.
   */
  term_out_fee_bp?: DecimalWire;
  /**
   * Cumulative margin step in basis points applied from `conversion_date`
   * onward (`100` = +1.00%). Defaults to zero.
   */
  term_out_margin_step_bp?: DecimalWire;
}
/**
 * Term loan instrument with covenant and DDTL support.
 *
 * Represents a fully-validated institutional term loan with support for:
 * - Fixed or floating interest rates
 * - Delayed-draw term loan (DDTL) features
 * - Payment-in-kind (PIK) interest
 * - Flexible amortization schedules
 * - Covenant-driven events (margin step-ups, cash sweeps, PIK toggles)
 * - Original issue discount (OID) handling
 * - Borrower call schedules
 *
 * # Construction
 *
 * Build with [`TermLoan::builder()`]; `build()` validates the complete
 * contract (dates, currencies, DDTL draws against the commitment in force,
 * covenant and call schedules):
 *
 * # Cashflow Generation
 *
 * Uses the [`CashflowProvider`](finstack_quant_cashflows::CashflowProvider) trait:
 * - `dated_cashflows()` returns signed canonical schedule flows (coupons, amortization, redemptions)
 * - `cashflow_schedule()` returns the signed canonical schedule with `CFKind` metadata
 *
 * # Pricing
 *
 * Implements [`Instrument::value()`](finstack_quant_valuations_core::instruments::Instrument::value)
 * using deterministic cashflow discounting. PIK interest is capitalized and excluded from PV.
 *
 * # Invariants
 *
 * - `issue < maturity`
 * - `notional_limit.currency() == currency`
 * - All monetary amounts are in the same currency
 * - Amortization does not exceed outstanding principal
 *
 * # Thread Safety
 *
 * This type is `Send + Sync` as all fields are thread-safe.
 */
export interface TermLoan {
  /**
   * Scheduled principal amortization (the shared cashflows
   * `AmortizationSpec`). All variants are supported; original-balance rules
   * (`LinearTo`, `PercentOfOriginalPerPeriod`, `WeightedSchedule`) and
   * `LinearBetween` / `LevelPayment` apply per funded draw.
   */
  amortization: AmortizationSpec;
  /**
   * Attributes for tagging and scenarios
   */
  attributes?: Attributes;
  /**
   * Business day convention
   */
  business_day_convention: BusinessDayConvention;
  /**
   * Optional calendar id for adjustments
   */
  calendar_id?: Id | null;
  /**
   * Optional call schedule (borrower callability)
   */
  call_schedule?: LoanCallSchedule | null;
  /**
   * Coupon split type (Cash/PIK/Split)
   */
  coupon_type?: CouponType;
  /**
   * Optional covenant spec
   */
  covenants?: TermLoanCovenantEvents | null;
  /**
   * Optional credit curve identifier (explicit opt-in only; no fallback to `discount_curve_id`)
   */
  credit_curve_id?: Id | null;
  /**
   * Currency for all cashflows
   */
  currency: Currency;
  /**
   * Day count convention
   */
  day_count: DayCount;
  /**
   * Optional DDTL parameters; None => plain term loan
   */
  ddtl?: DdtlSpec | null;
  /**
   * Discount curve identifier
   */
  discount_curve_id: Id;
  /**
   * Payment frequency for coupons and fees. Simple term resets may be more
   * frequent, with their interest settling together on the payment date.
   */
  frequency: Tenor;
  /**
   * Unique instrument identifier
   */
  id: Id;
  /**
   * Instrument-owned pricing inputs.
   */
  instrument_pricing_overrides?: InstrumentPricingOverrides;
  /**
   * Issue (effective) date
   */
  issue_date: DateWire;
  /**
   * Maturity date
   */
  maturity: DateWire;
  /**
   * Metric-time pricing configuration.
   */
  metric_pricing_overrides?: MetricPricingOverrides;
  /**
   * Maximum commitment / notional limit
   */
  notional_limit: Money;
  /**
   * Optional EIR amortization settings for reporting schedules
   */
  oid_eir?: OidEirSpec | null;
  /**
   * Policy controlling how unscheduled prepayments (cash sweeps, proceeds
   * sweeps, or external waterfall postings) reduce future scheduled
   * amortization installments. Defaults to
   * [`PrepaymentApplicationOrder::InverseOrder`].
   */
  prepayment_application_order?: PrepaymentApplicationOrder;
  /**
   * Quote compounding of the discount margin, z-spread and OAS (pricing,
   * quote inversion and CS01), stated independently of `frequency`.
   * Required: there is no default.
   */
  quote_compounding: Compounding;
  /**
   * Rate specification (fixed or floating)
   */
  rate: RateSpec;
  /**
   * Separate earning cadence for term coupons settling on each payment date.
   * Omit for one observation per payment period.
   */
  reset_frequency?: Tenor | null;
  /**
   * Scenario-only pricing adjustments.
   */
  scenario_pricing_overrides?: ScenarioPricingOverrides;
  /**
   * Settlement days (T+n) used as the valuation/accrued anchor. Default is 2.
   *
   * Note: the LSTA target settlement for par/near-par secondary loan trades
   * is T+7 (with delayed compensation beyond T+7, and T+20 for distressed).
   * The T+2 default here is a pricing-anchor choice, not an LSTA
   * convention; set `settlement_days: 7` to anchor at the LSTA par-trade
   * target.
   */
  settlement_days?: number;
  /**
   * Stub rule
   */
  stub?: StubKind;
  /**
   * Upfront (arrangement or OID) fee paid on `issue_date`, as an amount or
   * a fraction of the commitment (the DDTL `commitment`, else
   * `notional_limit`).
   */
  upfront_fee?: UpfrontFee | null;
  /**
   * Annual basis of this loan's yield quotes (yield to maturity, call and
   * worst) and of its effective-interest-rate accretion, separate from the
   * coupon accrual `day_count`. Required: there is no default basis.
   */
  yield_basis: YieldBasis;
}
/**
 * Complete call schedule for callable term loans.
 *
 * Aggregates all borrower call provisions, typically with step-down
 * premiums as the loan ages (e.g., 103% in year 1, 102% in year 2, par thereafter).
 */
export interface LoanCallSchedule {
  /**
   * Ordered call provisions (typically sorted by date with descending premiums)
   */
  calls: LoanCall[];
}
/**
 * Borrower call option on term loan.
 *
 * Represents the borrower's right to prepay the loan at a specified
 * redemption price (typically at premium to par for early calls,
 * approaching par near maturity).
 *
 * # Call Types
 *
 * The `call_type` field determines how the call is exercised:
 * - `Hard`: Standard call at `price_pct_of_par` on or after `date`
 * - `Soft`: Premium call during protection period
 * - `MakeWhole`: PV-based redemption at the reference curve plus spread
 *
 * For `MakeWhole` calls, `price_pct_of_par` serves as the minimum
 * (floor) redemption price. The actual price is the greater of
 * `price_pct_of_par` and the make-whole amount.
 */
export interface LoanCall {
  /**
   * Type of call provision. Defaults to `Hard` when unspecified.
   */
  call_type?: LoanCallType;
  /**
   * Call date (earliest prepayment date for this call provision)
   */
  date: DateWire;
  /**
   * Redemption price as percentage of par (e.g., 102.0 = 102% of par).
   * For make-whole calls, this is the minimum (floor) price.
   */
  price_pct_of_par: number;
}
/**
 * Covenant-driven events for term loans.
 *
 * Aggregates all covenant-triggered or scheduled events that modify
 * loan terms, including margin increases, PIK toggles, cash sweeps,
 * and draw restrictions.
 */
export interface TermLoanCovenantEvents {
  /**
   * Cash sweep (mandatory prepayment) schedule
   */
  cash_sweeps: CashSweepEvent[];
  /**
   * Dates on which draws are prohibited (covenant breach or scheduled)
   */
  draw_stop_dates: DateWire[];
  /**
   * Margin steps, each a non-negative cumulative bp change effective on an
   * original coupon period start date (off-grid dates are rejected per Rec 07 §5).
   */
  margin_steps: MarginStep[];
  /**
   * PIK toggle schedule
   */
  pik_toggles: PikToggle[];
  /**
   * Dated extraordinary proceeds events evaluated against `proceeds_rules`
   * to emit mandatory `CFKind::PrePayment` sweeps.
   */
  proceeds_events?: ProceedsEvent[];
  /**
   * Event-driven mandatory prepayment rules keyed by proceeds source
   * (asset sales, debt/equity issuances, insurance/condemnation recoveries,
   * extraordinary receipts). Each `ProceedsSource` may appear at most once.
   */
  proceeds_rules?: ProceedsSweepRule[];
}
/**
 * Cash sweep event (mandatory prepayment from excess cash flow).
 *
 * Represents scheduled or covenant-triggered prepayment from borrower's
 * excess cash flow, reducing outstanding principal.
 */
export interface CashSweepEvent {
  /**
   * Amount of mandatory prepayment
   */
  amount: Money;
  /**
   * Date of cash sweep prepayment
   */
  date: DateWire;
}
/**
 * Payment-in-kind (PIK) toggle event.
 *
 * When enabled, whole coupons are capitalized instead of paid in cash, from the
 * first interest period starting on or after the date.
 */
export interface PikToggle {
  /**
   * Date from which the change is effective. A date inside an interest period
   * applies from the start of the next one.
   */
  date: DateWire;
  /**
   * True to enable PIK, false to disable
   */
  enable_pik: boolean;
}
/**
 * Dated realization of extraordinary proceeds subject to a
 * [`ProceedsSweepRule`] on a standalone [`TermLoan`](crate::term_loan::TermLoan).
 */
export interface ProceedsEvent {
  /**
   * Economic date on which net cash proceeds were received.
   */
  date: DateWire;
  /**
   * Net cash proceeds received after expenses and taxes, in the loan
   * currency (non-negative).
   */
  net_proceeds: Money;
  /**
   * Optional portion reinvested within the rule's reinvestment window, in
   * the loan currency (`0 <= reinvested_amount <= net_proceeds`).
   */
  reinvested_amount?: Money | null;
  /**
   * Proceeds source category matching a configured [`ProceedsSweepRule`].
   */
  source: ProceedsSource;
}
/**
 * Contractual rule sizing and timing an event-driven mandatory prepayment
 * sweep from extraordinary cash proceeds (asset sales, debt/equity issuance,
 * insurance/condemnation recoveries, extraordinary receipts).
 *
 * Eligible net proceeds are `(net_proceeds - reinvested_amount).max(0)`.
 * When `de_minimis_threshold` is configured, only the net excess strictly
 * above the basket is swept:
 * `sweep = (eligible - threshold).max(0) * sweep_fraction`.
 */
export interface ProceedsSweepRule {
  /**
   * Optional prepayment application order override (`InverseOrder`,
   * `ProRata`, or `ForwardOrder`) for this source; `None` inherits the
   * loan's `prepayment_application_order`.
   */
  application_order?: PrepaymentApplicationOrder | null;
  /**
   * Optional de-minimis threshold basket in the facility or waterfall
   * currency; only eligible proceeds strictly exceeding this threshold are
   * swept.
   */
  de_minimis_threshold?: Money | null;
  /**
   * Optional reinvestment window in calendar days. When set, un-reinvested
   * proceeds sweep on `event_date + reinvestment_window_days` (capped at
   * effective maturity on a standalone loan).
   */
  reinvestment_window_days?: number | null;
  /**
   * Triggering proceeds source category (unique per rule list).
   */
  source: ProceedsSource;
  /**
   * Fraction of eligible excess net proceeds swept to mandatory prepayment,
   * as a decimal in `[0, 1]` (for example `1.0` for 100%).
   */
  sweep_fraction: number;
}
/**
 * Delayed-draw term loan (DDTL) specification.
 *
 * Models a term loan with commitment period during which borrower may draw
 * down funds, subject to availability dates, step-downs, and fees.
 *
 * # Industry Practice
 *
 * DDTLs are common in:
 * - **Construction financing**: Funds released as construction milestones are met
 * - **Acquisition financing**: Delayed funding for earn-outs or contingent payments
 * - **Working capital facilities**: Drawn as needed within commitment period
 *
 * Typical features:
 * - Commitment period: 6-24 months
 * - Commitment fees: 25-50 bp on undrawn amounts
 * - Usage fees: 0-25 bp on drawn amounts
 * - Step-downs: Commitment reduces at milestones (e.g., construction completion)
 *
 * # Fee Conventions
 *
 * - **Commitment fee**: Paid on undrawn commitment (compensates lender for availability)
 * - **Usage fee**: Paid on drawn amounts (additive to interest margin)
 * - **OID**: May be withheld at each draw or tracked separately
 */
export interface DdtlSpec {
  /**
   * Last date draws are permitted (commitment expiry)
   */
  availability_end: DateWire;
  /**
   * First date draws are permitted
   */
  availability_start: DateWire;
  /**
   * Total commitment available for draws, in the loan currency.
   */
  commitment: Money;
  /**
   * Commitment fee on the undrawn commitment, in basis points per annum
   * (non-negative; `50` = 0.50%).
   */
  commitment_fee_bp: DecimalWire;
  /**
   * Commitment steps, each effective from its date: strictly increasing
   * dates inside the availability window, non-increasing `amount`s in the
   * loan currency, and a zero `reduction_fee_bp` (term loans carry no
   * reduction fee).
   */
  commitment_steps: CommitmentStep[];
  /**
   * Scheduled or actual draw events
   */
  draws: DrawEvent[];
  /**
   * Basis for commitment fee calculation
   */
  fee_base: CommitmentFeeBase;
  /**
   * Original issue discount policy, if applicable
   */
  oid_policy?: OidPolicy | null;
  /**
   * Usage fee on drawn amounts, in basis points per annum (non-negative;
   * `25` = 0.25%).
   */
  usage_fee_bp: DecimalWire;
}
/**
 * A scheduled draw `{date, amount}` on a committed facility.
 *
 * A delayed-draw term loan funds on `date` (inside its availability
 * window); an asset-backed facility funds on the first payment date on or
 * after `date`.
 */
export interface DrawEvent {
  /**
   * Amount drawn from the available commitment, in the facility currency
   * (positive).
   */
  amount: Money;
  /**
   * Date of the draw.
   */
  date: DateWire;
}
/**
 * Ordered factors for one explicitly selected methodology.
 */
export interface RatingFactorTable {
  methodology: string;
  rows: RatingFactorRow[];
  snapshot: CalibrationSnapshot;
  units: string;
}
/**
 * One supplied source-to-canonical mapping and dimensionless factor.
 */
export interface RatingFactorRow {
  /**
   * Finite nonnegative factor, in the selected methodology's units.
   */
  factor: number;
  /**
   * Rated, non-default grade.
   */
  rating: CreditRating;
  /**
   * Source symbol mapped explicitly to the canonical rating.
   */
  source_symbol: string;
}
/**
 * Caller-selected immutable calibration identity and intended use.
 */
export interface CalibrationSnapshot {
  /**
   * Population, purpose and restrictions on use.
   */
  applicability: string;
  /**
   * Effective date of this version.
   */
  effective_date: DateWire;
  /**
   * Scale or table identifier, trimmed and normalized to ASCII lowercase on admission.
   */
  id: string;
  /**
   * Citation or provenance of the supplied data.
   */
  source: string;
  /**
   * Explicit source revision.
   */
  version: string;
}
/**
 * Deal-level reinvestment period and rules.
 *
 * While the period is active (`is_active` and the payment date is on or
 * before `end_date`), principal proceeds are recycled into collateral
 * instead of repaying the notes. Every note is held flat except those listed
 * in `amortizing_tranches`, which are paid down first; only the principal
 * left after their paydown is reinvested.
 */
export interface ReinvestmentPeriod {
  /**
   * Notes paid down from principal proceeds during the period, in the
   * principal waterfall's order; every other note is held flat. Must name
   * non-equity tranches of the deal.
   */
  amortizing_tranches?: string[];
  /**
   * Terms of the replacement collateral. `None` clones the surviving pool
   * pro rata; `Some` books each period's purchases as a synthetic
   * `REINVEST-{n}` first-lien row with these terms.
   */
  assumptions?: ReinvestmentAssumptions | null;
  /**
   * Eligibility criteria for purchases.
   */
  criteria: ReinvestmentCriteria;
  /**
   * Inclusive end date of the reinvestment period.
   */
  end: DateWire;
  /**
   * Whether reinvestment is currently active.
   */
  is_active: boolean;
}
