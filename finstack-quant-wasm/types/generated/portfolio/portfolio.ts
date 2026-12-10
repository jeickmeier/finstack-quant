// Generated from the finstack-quant-portfolio JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as valuations from '../valuations/index.js';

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
  | "hazard_rate";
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
 * Strategy allocation scheme.
 */
export type AllocationScheme = "equal" | "fixed" | "inverse_volatility" | "risk_budget";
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
 * reaches the market object — interpolation splits across neighbouring
 * knots, solve-to-par recalibration, first-order hazard shifts, clamping —
 * are reported in [`ApplicationReport::warnings`], not here.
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
       * Bump size delivered at that knot, in `unit`. For an off-knot tenor
       * matched by interpolation this is the knot's calibrated share of
       * the requested shock.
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
       * Surface grid expiries the shock was restricted to, in years, after
       * snapping the requested tenors to the grid. Absent when every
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
 * Finite JSON number that is strictly greater than zero.
 *
 * This type is used by serde field adapters so runtime deserialization and
 * generated schemas enforce the same positive-number contract.
 */
export type PositiveF64Wire = number;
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
 * ISO 8601 calendar date encoded as a `YYYY-MM-DD` JSON string.
 */
export type DateWire = string;
/**
 * A single warning emitted by an adapter, the engine, or a downstream helper.
 *
 * New variants will be added over time; pattern matches on `Warning` should
 * always include a wildcard arm.
 */
export type Warning =
  | {
      /**
       * The discount curve selected by the heuristic.
       */
      chosen_discount: string;
      /**
       * Curve identifier the heuristic was applied to.
       */
      for_curve: string;
      kind: "discount_curve_heuristic";
      /**
       * Reason text describing the heuristic path.
       */
      reason: string;
      [k: string]: unknown;
    }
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
      /**
       * Detail string describing what was clamped.
       */
      detail: string;
      /**
       * Instrument identifier.
       */
      instrument_id: string;
      kind: "correlation_clamped";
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
       * Curve identifier.
       */
      curve_id: string;
      /**
       * Free-text describing the tenor and adjacent pillars.
       */
      detail: string;
      kind: "interpolated_node_bump_first_order";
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
 * Comparison operator for attribute-based filtering.
 *
 * For [`AttributeValue::Text`] attributes, only [`ComparisonOp::Eq`] and
 * [`ComparisonOp::Ne`] are meaningful; ordering comparisons on text return
 * `false`.  For [`AttributeValue::Number`] attributes, all six operators
 * apply.
 */
export type ComparisonOp = "eq" | "ne" | "lt" | "le" | "gt" | "ge";
/**
 * Value stored in a position or candidate attribute.
 *
 * Positions carry key/value attributes for grouping, filtering, and
 * optimization constraints.  Text values represent categorical data
 * (rating, sector), while numeric values represent continuous data
 * (credit score, ESG score) usable in metric expressions.
 */
export type AttributeValue = string | number;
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
 * Unit of position measurement.
 *
 * The unit describes how the `quantity` on a [`Position`] should be interpreted.
 * Callers should treat it as part of the valuation contract, not display-only
 * metadata.
 *
 * # Scaling contract
 *
 * Position value is ``scale_factor(unit) * instrument.value()``. The instrument
 * is already built with its deal notional (or face, or one share). Each variant
 * defines the scale factor explicitly:
 *
 * | Variant       | Scale factor              | Quantity interpretation              |
 * |---------------|---------------------------|--------------------------------------|
 * | `Units`       | `quantity`                | Number of instrument units/shares    |
 * | `Notional(_)` | `quantity`                | Lot multiplier (`1` = one deal)      |
 * | `FaceValue`   | `quantity`                | Held face-value multiplier           |
 * | `Percentage`  | `quantity / 100`          | Percentage points of the instrument  |
 *
 * ## `Notional` semantics
 *
 * `Notional(ccy)` means the instrument stores the deal notional and
 * `quantity` is a lot multiplier: `1` is one deal, `2` is two deals.
 * Position PV is ``quantity × instrument.value()``. Do not build the
 * instrument with unit notional of 1 and put the dollar notional in
 * `quantity`.
 *
 * Optional `Notional(Some(ccy))` only validates currency against the
 * instrument's native PV currency. It does not change the scale factor.
 * A warning is emitted when it disagrees with the instrument's valuation
 * currency.
 */
export type PositionUnit =
  | "units"
  | {
      notional: Currency | null;
    }
  | "face_value"
  | "percentage";
/**
 * How [`PortfolioCashflows::collapse_to_base_by_date_kind`] converts
 * foreign-currency flows into the reporting currency.
 *
 * This is not [`finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate`]:
 * that policy names a spot-equivalent provider lookup on the payment date.
 * Collapse uses spot at `as_of` for due-or-past flows and CIP forwards for
 * later dates.
 */
export type CashflowFxPolicy = "cip_forward";
/**
 * Meaning of the emitted schedule relative to pricing and waterfall policy.
 */
export type CashflowRepresentation = "contractual" | "projected" | "placeholder" | "no_residual";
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
 * Declarative constraint specification.
 */
export type Constraint =
  | {
      metric_bound: {
        /**
         * Name the bound's slack is reported under. Unlabeled bounds report
         * as `metric_bound[<index>]` (their index in the constraint list);
         * two constraints reporting under one name (including `budget` and
         * the turnover cap's name) are rejected.
         */
        label?: string | null;
        /**
         * Metric expression on the left‑hand side.
         */
        metric: MetricExpr;
        /**
         * Operator (<=, >=, ==).
         */
        op: Inequality;
        /**
         * Right‑hand side constant.
         */
        rhs: number;
      };
    }
  | {
      weight_bounds: {
        /**
         * Filter to select positions for this constraint.
         */
        filter: PositionFilter;
        /**
         * Human‑readable label for debugging/diagnostics.
         */
        label?: string | null;
        /**
         * Inclusive maximum weight.
         */
        max: number;
        /**
         * Inclusive minimum weight.
         */
        min: number;
      };
    }
  | {
      max_turnover: {
        /**
         * Human‑readable label for debugging/diagnostics.
         */
        label?: string | null;
        /**
         * Maximum allowed turnover (sum of absolute weight changes).
         */
        max_turnover: number;
      };
    }
  | {
      budget: {
        /**
         * Right‑hand side constant (typically 1.0 for normalization).
         */
        rhs: number;
      };
    };
/**
 * Portfolio‑level scalar metric expressed in terms of position metrics + weights.
 *
 * These expressions are intentionally restricted to linear or linearized forms
 * so they can be represented by the LP-based optimizer.
 */
export type MetricExpr =
  | {
      weighted_sum: {
        /**
         * Optional filter restricting which positions contribute.
         */
        filter?: PositionFilter | null;
        /**
         * Per‑position metric to aggregate.
         */
        metric: PerPositionMetric;
      };
    }
  | {
      value_weighted_average: {
        /**
         * Optional filter restricting which positions contribute.
         */
        filter?: PositionFilter | null;
        /**
         * Per‑position metric to average.
         */
        metric: PerPositionMetric;
      };
    };
/**
 * Filters for selecting which positions are included in a rule.
 */
export type PositionFilter =
  | "all"
  | {
      by_entity_id: Id;
    }
  | {
      by_attribute: AttributeTest;
    }
  | {
      by_position_ids: Id[];
    }
  | {
      not: PositionFilter;
    }
  | {
      and: PositionFilter[];
    }
  | {
      or: PositionFilter[];
    };
/**
 * Where a per‑position scalar metric comes from.
 */
export type PerPositionMetric =
  | {
      metric: MetricId;
    }
  | {
      custom_key: string;
    }
  | "pv_base"
  | {
      attribute: string;
    }
  | {
      attribute_indicator: AttributeTest;
    }
  | {
      constant: number;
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
 * Inequality/equality operator.
 */
export type Inequality = "le" | "ge" | "eq";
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
export type ImMethodology = "haircut" | "simm" | "schedule" | "internal_model" | "clearing_house";
/**
 * Margin call frequency.
 *
 * Determines how often margin calls are made and collateral is exchanged.
 * Industry standard for OTC derivatives is daily under BCBS-IOSCO rules.
 */
export type MarginTenor = "daily" | "weekly" | "monthly" | "on_demand";
/**
 * Seniority level for credit exposures.
 *
 * Order is **not** total — `SeniorSecured` is strictly senior to `Senior`,
 * `Subordinated`, and `Junior`, but the relative ordering of `Subordinated`
 * vs. `Junior` is jurisdiction-dependent. Do not rely on `Ord` semantics.
 */
export type Seniority = "senior_secured" | "senior" | "subordinated" | "junior";
/**
 * DRC sector classification.
 */
export type DrcSector = "sovereign" | "corporate" | "local_government";
/**
 * DRC seniority for LGD assignment.
 */
export type DrcSeniority = "covered_bond" | "senior_unsecured" | "subordinated" | "equity";
/**
 * Classification of a curve dependency's role.
 */
export type CurveType = "discount" | "forward" | "hazard" | "inflation" | "base_correlation";
/**
 * Stage of persisted artifact loading that produced a diagnostic.
 */
export type LoadPhase = "parse" | "version" | "structure" | "semantic" | "canonicalize" | "hash" | "build";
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
 * Coarse classification of an [`Error`] for host-language exception mapping.
 *
 * Language bindings map this three-way split onto their native exception
 * types (Python `KeyError` / `ValueError` / `RuntimeError`; JS error
 * `kind` of `"not_found"` / `"validation"` / `"computation"`), so the
 * partition is defined once here, by variant, never by message text.
 */
export type ErrorKind = "not_found" | "validation" | "computation";
/**
 * Mapping from an admitted simulation state component to an exact market target.
 */
export type ExposureFactor =
  | {
      /**
       * Exact market curve identifier.
       */
      curve_id: Id;
      /**
       * Discount or forward curve selected for the parallel move.
       */
      curve_kind: CurveKind;
      /**
       * Explicit discount dependency when the curve's shock recipe requires it.
       */
      discount_curve_id?: Id | null;
      kind: "rate";
      /**
       * Index into the selected process state vector.
       */
      state: number;
    }
  | {
      /**
       * Base currency in the simulation quote.
       */
      base: Currency;
      kind: "fx";
      /**
       * Quote currency in the simulation quote.
       */
      quote: Currency;
      /**
       * Index into the selected process state vector.
       */
      state: number;
    }
  | {
      kind: "equity";
      /**
       * Exact market price identifier.
       */
      price_id: Id;
      /**
       * Index into the selected process state vector.
       */
      state: number;
    };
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
       * CCP identifier (also used as the counterparty id)
       */
      ccp_id: string;
      kind: "cleared";
    };
/**
 * Generator of the fractional increments consumed by `rough_bergomi` and
 * `cheyette_rough`.
 *
 * Serialized as an internally tagged object: `{"type": "volterra"}`. The
 * Hurst exponent always comes from the process parameters.
 *
 * Only `volterra` reproduces the published models: both are defined on the
 * Riemann-Liouville Volterra process, whose increments are not stationary.
 * `cholesky` and `windowed_conditional` drive the same recursion with true
 * fractional Brownian motion instead. Forwards are unchanged. Exact
 * fractional Brownian motion has the same marginal variance `t^(2H)`, so the
 * expected variance is unchanged too, but its autocovariance differs, so
 * smiles and path statistics differ. The windowed generator only
 * approximates the level variance once the path is longer than its window,
 * which biases the expected variance.
 *
 * The variants without settings are written `FbmSpec::Volterra {}` so that
 * the tagged object rejects unknown keys.
 *
 * # References
 *
 * - Hybrid scheme: `docs/REFERENCES.md#bennedsen-lunde-pakkanen-2017`
 * - Rough Bergomi: `docs/REFERENCES.md#bayer-friz-gatheral-2016`
 */
export type FbmSpec =
  | {
      type: "volterra";
    }
  | {
      type: "cholesky";
    }
  | {
      /**
       * Positive window length in steps, capped at the number of steps.
       * Omitted selects `min(max(10, √n), 50)`.
       */
      near_field_size?: number | null;
      type: "windowed_conditional";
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
       * ex-dividend time in years: strictly positive and distinct, in any
       * order. A cash dividend is a non-negative amount in spot units and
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
       * Mean reversion speed (κ)
       */
      kappa: number;
      /**
       * Volatility of volatility (σ)
       */
      sigma: number;
      /**
       * Long-term mean (θ)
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
       * Strictly increasing shift start times in years. Times before the
       * first entry use the first shift value.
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
       * Mean reversion speed for short-term deviation (κ_X)
       */
      kappa: number;
      /**
       * Constant risk-premium drift shift for the short-term factor (λ_X).
       *
       * Under the risk-neutral measure the short-term factor follows
       * `dX = (−κ_X X − λ_X) dt + σ_X dW*` (Schwartz & Smith 2000): a constant
       * drift shift at unchanged κ_X. Defaults to 0 (physical measure).
       */
      lambda_x?: number;
      /**
       * Drift of long-term trend (μ_Y)
       */
      mu_y: number;
      /**
       * Correlation between X and Y (ρ)
       */
      rho_xy: number;
      /**
       * Volatility of short-term component (σ_X)
       */
      sigma_x: number;
      /**
       * Volatility of long-term component (σ_Y)
       */
      sigma_y: number;
      type: "schwartz_smith";
    }
  | {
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
       * simulation start, strike axis in spot price units. Flat outside its
       * grid.
       */
      surface: LocalVolSurface;
      type: "local_vol";
    }
  | {
      /**
       * Accrual factors τ_i = T_{i+1} − T_i (length N).
       */
      accrual_factors: number[];
      /**
       * Displacement per forward for negative-rate support (length N).
       */
      displacements: number[];
      /**
       * Initial forward rates F_i(0) from the curve (length N).
       */
      initial_forwards: number[];
      /**
       * Number of Brownian factors (2 or 3).
       */
      num_factors: number;
      /**
       * Number of forward rates (N).
       */
      num_forwards: number;
      /**
       * Tenor dates T_0, T_1, ..., T_N (N+1 dates, year fractions).
       */
      tenors: number[];
      type: "lmm";
      /**
       * Piecewise-constant vol breakpoints (ascending, length M).
       */
      vol_times: number[];
      /**
       * Factor loadings λ_{i,k}(t) per forward, per time period.
       *
       * Outer: M+1 time periods.
       * Inner: N forwards, each with up to 3 factor loadings.
       */
      vol_values: [number, number, number][][];
    }
  | {
      /**
       * Vol-of-vol scaling (η > 0).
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
  | (CheyetteRoughVolParams & {
      type: "cheyette_rough";
      [k: string]: unknown;
    });
/**
 * Origin and time interpretation of a local volatility grid.
 */
export type LocalVolGridKind = "explicit" | "pointwise" | "calibrated";
export type Interpolation = "linear" | "constant_intervals";
/**
 * Time-discretization scheme used to advance the process.
 */
export type SchemeSpec = "default" | "euler" | "log_euler" | "milstein";
/**
 * Simulation dates, as year fractions from the simulation start.
 */
export type TimeGridSpec =
  | {
      /**
       * Finite positive horizon in years.
       */
      expiry: number;
      /**
       * Positive number of steps.
       */
      num_steps: number;
      type: "uniform";
    }
  | {
      /**
       * Strictly increasing finite times in years, starting at exactly
       * `0.0`, with at least two entries.
       */
      times: number[];
      type: "times";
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
 * Availability reason for a position that contributes no supported ordinary quote rows.
 */
export type OrdinaryDeltaStatus = "unsupported_instrument" | "zero_quantity" | "missing_csr_bridge";
/**
 * The held and rebuilt views of an ordinary GIRR yield curve.
 */
export type GirrQuoteSource =
  | {
      /**
       * Exact discount-curve identifier.
       */
      curve_id: Id;
      kind: "discount";
    }
  | {
      /**
       * Exact term projection-curve identifier.
       */
      curve_id: Id;
      kind: "projection";
    }
  | {
      /**
       * Discount representation of the OIS curve.
       */
      discount_curve_id: Id;
      /**
       * Projection representation of the same OIS curve.
       */
      forward_curve_id: Id;
      kind: "linked_ois";
    };
/**
 * Normalized market factor key for portfolio-level dependency tracking.
 */
export type MarketFactorKey =
  | {
      curve: {
        /**
         * Curve identifier matching [`CurveId`] in market data.
         */
        id: Id;
        /**
         * Curve kind (discount, forward, credit, or inflation).
         */
        kind: RatesCurveKind;
      };
    }
  | {
      base_correlation: Id;
    }
  | {
      credit_index: Id;
    }
  | {
      spot: string;
    }
  | {
      vol_surface: string;
    }
  | {
      fx: {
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
      series: string;
    };
/**
 * Identifies a rate curve's market role for risk calculations.
 */
export type RatesCurveKind = "discount" | "forward" | "credit" | "inflation";
/**
 * Lightweight position referencing a unique instrument artifact.
 */
export type MaterializedPosition = PercentageMaterializedPositionWire | NonPercentageMaterializedPositionWire;
/**
 * Finite percentage-position quantity in the closed interval `[-100, 100]`.
 */
export type PercentageQuantityWire = number;
export type PercentagePositionUnitWire = "percentage";
export type NonPercentagePositionUnitWire =
  | NonPercentagePositionUnitName
  | {
      notional: Currency | null;
    };
export type NonPercentagePositionUnitName = "units" | "face_value";
/**
 * How to handle missing metrics for a position.
 */
export type MissingMetricPolicy = "zero" | "exclude" | "strict";
/**
 * Unit of a [`SensitivityStep`] market move; the sensitivity is a currency
 * amount per one such unit.
 */
export type MoveUnit = "basis_point" | "vol_point" | "percent" | "price_unit";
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
 * Risk classes for SIMM categorization.
 */
export type SimmRiskClass =
  "interest_rate" | "credit_qualifying" | "credit_non_qualifying" | "equity" | "commodity" | "fx";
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
 * Optimization direction and target.
 */
export type Objective =
  | {
      maximize: MetricExpr;
    }
  | {
      minimize: MetricExpr;
    };
/**
 * Status of an optimization run.
 */
export type OptimizationStatus =
  | "optimal"
  | "infeasible"
  | "unbounded"
  | {
      error: {
        /**
         * Error message describing what went wrong.
         */
        message: string;
        [k: string]: unknown;
      };
    };
/**
 * Sole supported portfolio-materialization contract marker.
 */
export type PortfolioMaterializationSchema = "finstack_quant.portfolio_materialization/1";
/**
 * Numeric schema revision for contracts whose sole supported revision is v1.
 */
export type SchemaVersion = number;
/**
 * Direction of a trade.
 */
export type TradeDirection = "buy" | "sell" | "hold";
/**
 * Whether a trade is for an existing position or a new candidate.
 */
export type TradeType = "existing" | "new_position" | "close_out";
/**
 * How optimization weights are defined.
 *
 * # Conventions
 *
 * `ValueWeight` and `NotionalWeight` are normalized portfolio shares, whereas
 * `UnitScaling` is a direct multiplier on current quantity for existing
 * positions.
 */
export type WeightingScheme = "value_weight" | "notional_weight" | "unit_scaling";
/**
 * Which metric set to offer every position in the portfolio.
 *
 * # A portfolio metric list is a menu
 *
 * Whichever variant is used, the resulting list is a **menu**, not a request
 * made of each position individually. It is chosen once for a book whose
 * positions have different instrument types, and there is no way to say
 * "`delta` for the options, `cs01` for the credit" — so a mixed book is only
 * valuable at all if each position takes the part of the list that applies to
 * it. Each position is therefore asked for exactly the entries its own
 * instrument type has a calculator for.
 *
 * Narrowing is confined to structural inapplicability, and it is reported,
 * not silent:
 *
 * - The entries skipped for a position are listed on
 *   [`PositionValue::inapplicable_metrics`].
 * - An identifier the standard metric registry does not know is still
 *   rejected when the request is parsed, by [`Self::try_from_metric_names`],
 *   so a typo fails loudly instead of narrowing away everywhere.
 * - A composite position is asked for the additive entries at least one of
 *   its legs supports (see `Instrument::applicable_metrics`).
 * - A metric an instrument type *does* support but fails to compute is
 *   governed by
 *   [`PortfolioValuationOptions::strict_risk`](PortfolioValuationOptions::strict_risk),
 *   which determines whether the valuation aborts or retains the admitted
 *   mark and model measures. [`PortfolioValuation::degraded_positions`]
 *   lists positions whose enrichment batch was withheld.
 *
 * Single-instrument pricing keeps the opposite contract: it rejects any
 * requested metric its instrument type has no calculator for, because there
 * the caller chose the list against that one instrument.
 *
 * Deserialization resolves every listed name against the standard metric
 * registry, exactly as [`Self::try_from_metric_names`] does, so a misspelled
 * metric in serialized options fails to parse instead of becoming a custom
 * metric that no instrument computes.
 */
export type RequestedMetrics =
  | {
      mode: "standard";
      [k: string]: unknown;
    }
  | {
      metrics: MetricId[];
      mode: "standard_plus";
      [k: string]: unknown;
    }
  | {
      metrics: MetricId[];
      mode: "only";
      [k: string]: unknown;
    };
/**
 * Position edits supported by `FactorModel::position_what_if`.
 */
export type PositionChange =
  | {
      kind: "remove";
      /**
       * Position identifier to remove from the scenario.
       */
      position_id: Id;
    }
  | {
      kind: "resize";
      /**
       * Replacement quantity for the position.
       */
      new_quantity: number;
      /**
       * Position identifier to resize.
       */
      position_id: Id;
    };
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
 * What to compute at each replay step.
 */
export type ReplayMode = "pv_only" | "pv_and_pnl" | "full_attribution";
/**
 * What to do when a single snapshot fails to revalue.
 */
export type ReplayErrorPolicy = "strict" | "best_effort";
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
 * One ordered sum of compatible contributions to a named metric.
 * Native money is translated at valuation FX. Named factor quantities
 * retain their original units. Incompatible risk experiments and horizons
 * are reported separately in [`PortfolioMetrics::subtotals`].
 */
export interface AggregatedMetric {
  /**
   * Owner-declared unit family and economic shock for this group.
   */
  basis: MetricBasis;
  /**
   * Aggregated values by entity
   */
  by_entity: {
    [k: string]: number;
  };
  /**
   * Reporting currency for money measures. Factor quantities have no currency.
   */
  currency?: Currency | null;
  /**
   * Metric identifier
   */
  metric_id: string;
  /**
   * Applicable holdings without qualified contributions. Empty for a complete group.
   */
  missing_positions?: Id[];
  /**
   * Realized calendar-day horizon for a theta total.
   */
  theta_period_days?: number | null;
  /**
   * Signed sum for this basis and horizon, subject to the stated coverage.
   */
  total: number;
  [k: string]: unknown;
}
/**
 * Unit and shock declaration for one emitted metric key. The key carries
 * the factor coordinates, and theta's companion supplies its horizon.
 */
export interface MetricBasis {
  /**
   * How signed holding size and reporting FX apply to this output.
   */
  aggregation: MetricAggregation;
  /**
   * Financial experiment that must agree before amounts can be combined.
   */
  shock: ShockBasis;
}
/**
 * Portfolio-level allocation diagnostics.
 */
export interface AllocationDiagnostics {
  /**
   * Gross leverage, equal to sum of absolute weights.
   */
  leverage: number;
  /**
   * Sum of allocation weights.
   */
  weights_sum: number;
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
   * expansion and resolution-mode deduplication. No-match expansion and
   * deduplication can make this smaller than `user_operations`. Because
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
 * Metadata bundle that accompanies valuation outputs.
 *
 * The metadata is intentionally small so it can be attached to reports and
 * downstream data stores for reproducibility and audit trails.
 */
export interface ResultsMeta {
  /**
   * Optional FX policy applied by the computing layer (human-readable key).
   */
  fx_policy_applied?: string | null;
  /**
   * Numeric engine mode used to produce the results.
   *
   * Always [`NUMERIC_MODE_F64`] today; a plain string so result
   * envelopes stay wire-compatible across host languages.
   */
  numeric_mode: string;
  /**
   * Whether the producing computation ran in parallel.
   *
   * Serial results omit the field entirely so existing payloads and golden
   * files stay byte-identical.
   */
  parallel?: boolean;
  /**
   * Rounding context snapshot applied to IO boundaries.
   */
  rounding: RoundingContext;
  /**
   * Timestamp when result was computed (ISO 8601 format).
   * Useful for audit trails and reproducibility.
   */
  timestamp?: string | null;
  /**
   * Finstack Quant library version used to produce the result.
   */
  version?: string | null;
  [k: string]: unknown;
}
/**
 * Snapshot of active rounding settings used for result stamping.
 *
 * Instances are produced from a [`FinstackConfig`] via `RoundingContext::from` and persisted
 * alongside valuation results.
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
  /**
   * Tolerance settings snapshot for floating-point comparisons.
   */
  tolerances?: ToleranceConfig;
  /**
   * Schema version for forward compatibility.
   */
  version: number;
  [k: string]: unknown;
}
/**
 * Numerical tolerance configuration for floating-point comparisons.
 *
 * Provides the configurable epsilon for generic floating-point zero-checks.
 * The default is chosen to balance numerical stability with practical
 * precision requirements.
 */
export interface ToleranceConfig {
  /**
   * Epsilon for generic floating-point comparisons (default: 1e-10).
   *
   * Used for general numerical comparisons where higher tolerance is acceptable.
   */
  generic_epsilon?: PositiveF64Wire;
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
  [k: string]: unknown;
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
 * One asset's contribution to the specific (selection) effect.
 */
export interface AssetSpecificContribution {
  /**
   * Active weight `h_p,i − h_b,i`.
   */
  active_weight: number;
  /**
   * Asset identifier (mirrors [`FactorBrinsonInput::asset_ids`]).
   */
  asset: string;
  /**
   * Contribution `(h_p,i − h_b,i) * ε_b,i`.
   */
  contribution: number;
  /**
   * Specific return implied by the supplied factor returns,
   * `ε_b,i = r_i − (X f_b)_i`.
   */
  specific_return: number;
}
/**
 * Predicate that tests a single position attribute against a value.
 *
 * Reusable building block for [`crate::optimization::PositionFilter::ByAttribute`]
 * and [`crate::optimization::PerPositionMetric::AttributeIndicator`].
 */
export interface AttributeTest {
  /**
   * Attribute key to test.
   */
  key: string;
  /**
   * Comparison operator.
   */
  op: ComparisonOp;
  /**
   * Value to compare against.
   */
  value: AttributeValue;
}
/**
 * Attribution metadata.
 *
 * Records methodology, dates, repricing count, and residual statistics.
 */
export interface AttributionMeta {
  /**
   * Execution policy the attribution ran under (workspace
   * policy-visibility invariant: results stamp the parallel flag).
   * `None` for methods without a policy knob (metrics-based).
   */
  execution_policy?: ExecutionPolicy | null;
  /**
   * FX policy metadata (if FX conversions were applied).
   */
  fx_policy?: FxPolicyMeta | null;
  /**
   * Instrument identifier.
   */
  instrument_id: string;
  /**
   * Attribution method used.
   */
  method: AttributionMethod;
  /**
   * Diagnostic notes and warnings.
   */
  notes: string[];
  /**
   * Number of top-level valuation calls, including attempted carry-helper
   * metric, flat-yield and funding valuations. Internal risk-metric bump
   * valuations are not counted separately.
   */
  num_repricings: number;
  /**
   * Residual as a percentage of total P&L (`25.0` = 25%). `None` when
   * total P&L is effectively zero under the rounding context, so the
   * share is undefined (the absolute residual still applies), or when the
   * residual could not be computed.
   */
  residual_pct?: number | null;
  /**
   * Rounding context used for calculations.
   */
  rounding: RoundingContext;
  /**
   * Start date (T₀).
   */
  t0: DateWire;
  /**
   * End date (T₁).
   */
  t1: DateWire;
  /**
   * Absolute tolerance for residual validation, in the currency of
   * `total_pnl`; finite and non-negative.
   */
  tolerance_abs: number;
  /**
   * Relative tolerance for residual validation in **percent** of
   * `|total_pnl|` (`0.1` means 0.1%); finite and non-negative.
   */
  tolerance_pct: number;
}
/**
 * Metadata describing the policy applied by the provider.
 *
 * Attach [`FxPolicyMeta`] to valuation results so auditors can understand how
 * FX conversions were sourced.
 */
export interface FxPolicyMeta {
  /**
   * Free-form provenance or audit notes supplied by the provider.
   */
  notes: string;
  /**
   * Strategy the provider actually applied or was instructed to apply.
   */
  strategy: FxConversionPolicy;
  /**
   * Optional target currency stamped onto the resulting valuation.
   */
  target_currency?: Currency | null;
}
/**
 * Configuration for Taylor-based P&L attribution.
 */
export interface TaylorAttributionConfig {
  /**
   * Credit spread bump size for CS01 computation (basis points).
   */
  credit_spread_bump_bp?: number;
  /**
   * Include second-order (gamma/convexity) terms.
   */
  include_gamma?: boolean;
  /**
   * Rate bump size for DV01 computation (basis points).
   */
  rate_bump_bp?: number;
  /**
   * Vol bump size for vega computation (absolute vol points, e.g. 0.01 = 1%).
   */
  vol_bump?: number;
}
/**
 * A book represents a folder-like organizational unit within a portfolio.
 *
 * Books can contain positions and/or child books, forming a hierarchical tree.
 * This allows multi-level aggregation (e.g., Americas > Credit > Investment Grade).
 *
 * # Design
 *
 * - Flat position list is default; books are optional
 * - Parent-child relationships tracked via `parent_id` field
 * - Positions reference books via optional `book_id` field
 * - Positions without `book_id` are not in any book
 * - Book hierarchies are expected to be acyclic trees or forests; aggregation
 *   helpers reject cycles and excessively deep nesting instead of recursing
 *   indefinitely. A portfolio supports at most 100,000 books and 512 levels
 *   of ancestry, including the root.
 * - [`Book::child_book_ids`] drives rollup in [`crate::grouping::aggregate_by_book`];
 *   [`crate::Portfolio::validate`] checks parent/child consistency
 *   between child lists and [`Book::parent_id`]
 */
export interface Book {
  /**
   * Child book IDs (for hierarchical organization)
   */
  child_book_ids: Id[];
  /**
   * Unique identifier for this book
   */
  id: Id;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Human-readable name
   */
  name?: string | null;
  /**
   * Parent book identifier (None for root books)
   */
  parent_id?: Id | null;
  /**
   * Position IDs directly assigned to this book (non-recursive)
   */
  position_ids: Id[];
  /**
   * Book-level tags for grouping and filtering
   */
  tags?: {
    [k: string]: string;
  };
}
/**
 * Single-period Brinson-Fachler result.
 */
export interface BrinsonPeriodResult {
  /**
   * Benchmark total return for the period, `Σ_i w_b,i · r_b,i`.
   */
  benchmark_return: number;
  /**
   * Portfolio total return for the period, `Σ_i w_p,i · r_p,i`.
   */
  portfolio_return: number;
  /**
   * Per-sector effects, in the order supplied.
   */
  sectors: SectorEffect[];
  /**
   * Sum of allocation effects across sectors.
   */
  total_allocation: number;
  /**
   * Active return, `portfolio_return − benchmark_return`.
   * Equals `total_allocation + total_selection + total_interaction`.
   */
  total_excess_return: number;
  /**
   * Sum of interaction effects across sectors.
   */
  total_interaction: number;
  /**
   * Sum of selection effects across sectors.
   */
  total_selection: number;
}
/**
 * Per-sector attribution effects (Brinson-Fachler three-way split).
 */
export interface SectorEffect {
  /**
   * Allocation effect `(w_p − w_b) · (r_b,i − r_b)`.
   */
  allocation: number;
  /**
   * Interaction effect `(w_p − w_b) · (r_p,i − r_b,i)`.
   */
  interaction: number;
  /**
   * Sector identifier (mirrors [`SectorPeriod::sector`]).
   */
  sector: string;
  /**
   * Selection effect `w_b · (r_p,i − r_b,i)`.
   */
  selection: number;
  /**
   * Sum of the three effects — equal to the sector's contribution to
   * active return.
   */
  total: number;
}
/**
 * An exact resolved market quote in a recorded calibration recipe.
 */
export interface CalibrationQuoteCoordinate {
  /**
   * Contractual pillar of the original execution, after holiday adjustments.
   */
  pillar_date: DateWire;
  /**
   * Identifier of the authored market quote, without tenor normalization.
   */
  quote_id: string;
}
/**
 * A candidate instrument that could be added to the portfolio.
 *
 * This represents an instrument not currently held but available for trading.
 * The optimizer can allocate weight to candidates (up to `max_weight`).
 */
export interface CandidatePosition {
  attributes?: {
    [k: string]: AttributeValue;
  };
  entity_id: Id;
  id: Id;
  instrument_spec: valuations.InstrumentJson;
  max_weight: number;
  min_weight: number;
  unit: PositionUnit;
}
/**
 * Compounded portfolio vs.
 */
export interface CarinoLinkedAttribution {
  /**
   * Geometrically compounded benchmark return.
   */
  benchmark_return_compounded: number;
  /**
   * Sum of per-sector linked allocation effects.
   */
  linked_allocation: number;
  /**
   * Sum of per-sector linked interaction effects.
   */
  linked_interaction: number;
  /**
   * Per-sector Carino-smoothed effects summed across periods.
   * `sum(linked_allocation + linked_selection + linked_interaction)`
   * reconstructs the active compounded return exactly.
   */
  linked_sectors: SectorEffect[];
  /**
   * Sum of per-sector linked selection effects.
   */
  linked_selection: number;
  /**
   * Per-period decompositions in chronological order.
   */
  periods: BrinsonPeriodResult[];
  /**
   * Geometrically compounded portfolio return,
   * `∏_t (1 + r_p,t) − 1`.
   */
  portfolio_return_compounded: number;
  [k: string]: unknown;
}
/**
 * Detailed carry decomposition.
 *
 * When available, breaks carry into sub-components:
 * - **coupon_income**: Net cashflows (coupons, interest) received during the period
 * - **pull_to_par**: PV convergence toward par (time effect at flat yield)
 * - **roll_down**: Curve shape benefit from aging along a sloped curve
 * - **funding_cost**: Cost of financing the position
 *
 * Carry and endpoint P&L are both gross of financing:
 * `coupon_income + pull_to_par + roll_down = total`. Funding remains a
 * separately identified overlay; net financed carry is `total - funding_cost`.
 * Metrics-based attribution adds FundingCost back to the net CarryTotal metric.
 *
 * In metrics-based attribution, these fields are populated from pre-computed
 * carry decomposition metrics when available. In repricing-based attribution
 * methods, pull-to-par uses a flat curve that inverts the instrument's YTM
 * compounding convention, and `funding_cost` is isolated when a funding/repo
 * curve is configured and present on the carry market.
 *
 * `coupon_income` and `roll_down` are typed as [`SourceLine`] so that
 * callers with a `CreditFactorModel` may further split them into rates and
 * credit components.
 *
 * # Reference
 *
 * Bloomberg PORT decomposes carry into Carry (coupon/funding), Curve Roll-Down,
 * and Shift as distinct P&L components. `docs/REFERENCES.md#campisi-2000`
 */
export interface CarryDetail {
  /**
   * Coupon/interest income received during the period (with optional
   * rates / credit split).
   */
  coupon_income?: SourceLine | null;
  /**
   * Cost of financing the position. Pure rates, never split.
   */
  funding_cost?: Money | null;
  /**
   * PV convergence toward par (time effect at flat yield).
   *
   * The wire field is a single unsplit `Money` (v1 schema). When a
   * `CreditFactorModel` drives the carry split, its rates / credit shares
   * (same `s / (r + s)` ratio as `coupon_income`) enter
   * [`CreditCarryDecomposition::rates_carry_total`] and
   * [`CreditCarryDecomposition::credit_carry_total`], so those two totals
   * partition [`CarryDetail::total`] exactly.
   */
  pull_to_par?: Money | null;
  /**
   * Curve shape benefit from aging along a sloped curve, with optional
   * rates / credit split.
   *
   * This field includes slide/rolldown effects separate from pure pull-to-par.
   * On repricing paths where the full split is unavailable, the price-carry
   * residual is folded here so the partition invariant always holds.
   */
  roll_down?: SourceLine | null;
  /**
   * Gross carry P&L. Equals `CarryTotal + FundingCost` on the metrics-based
   * path, or the repricing-based time drift plus coupons paid on the
   * reprice paths. The populated sub-lines always partition this total.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * One source-line of carry, optionally split into rates / credit components.
 *
 * Used for `CarryDetail.coupon_income` and `CarryDetail.roll_down`. When no
 * `CreditFactorModel` is supplied to attribution, `rates_part` and
 * `credit_part` are both `None` and `total` carries the canonical scalar
 * value. When a model is supplied, the two parts sum to `total` at
 * 1e-8 absolute tolerance.
 */
export interface SourceLine {
  /**
   * Credit-only contribution (populated only when a credit factor model
   * drove the split).
   */
  credit_part?: Money | null;
  /**
   * Rates-only contribution (populated only when a credit factor model
   * drove the split).
   */
  rates_part?: Money | null;
  /**
   * Total signed amount for this line (always populated).
   */
  total: Money;
}
/**
 * Options for `aggregate_full_cashflows`.
 */
export interface CashflowAggregationOptions {
  /**
   * When `false` (default), a non-empty [`PortfolioCashflows::issues`]
   * list fails the call. When `true`, remaining positions still
   * contribute to the ladder and issues are returned on the result.
   */
  allow_partial: boolean;
}
/**
 * A position whose instrument could not build its contractual cashflow
 * schedule, so it contributed no classified cashflows to the ladder.
 */
export interface CashflowExtractionIssue {
  /**
   * Underlying instrument identifier.
   */
  instrument_id: string;
  /**
   * Underlying instrument type key.
   */
  instrument_type: InstrumentType;
  /**
   * Human-readable failure detail.
   */
  message: string;
  /**
   * Position whose cashflow extraction was attempted.
   */
  position_id: Id;
  [k: string]: unknown;
}
/**
 * Configuration for `cell_returns_from_reference`.
 */
export interface CellConfig {
  /**
   * Width of each duration cell, in years. Must be finite and positive.
   */
  width: number;
}
/**
 * One duration cell's base return, observed or filled.
 *
 * This type is *input-reachable*: later stages of duration-matched excess
 * return attribution consume [`DurationCellTable`] values, and the
 * Python/WASM bindings deserialize them from JSON. It therefore denies
 * unknown fields like the other inbound types in this crate, so a
 * misspelled or stale key fails closed instead of being silently dropped.
 */
export interface CellReturn {
  /**
   * Cell base return: simple average of member reference returns, or
   * interpolated/extrapolated when the cell has no members.
   */
  base_return: number;
  /**
   * Human-readable duration-cell label, e.g. `"5.0-5.5"`.
   * In an inbound [`DurationCellTable`] consumed
   * by [`excess_returns`], labels must be non-empty and unique.
   */
  label: string;
  /**
   * Cell lower bound (inclusive), in years.
   */
  lower: number;
  /**
   * `true` if at least one reference instrument fell in this cell,
   * `false` if the value was filled by interpolation or flat
   * extrapolation.
   */
  observed: boolean;
  /**
   * Cell upper bound (exclusive), in years.
   *
   * One exception: the *top* cell (the cell containing the largest
   * reference duration) folds a reference instrument whose duration is
   * numerically equal to `upper` into this cell instead of raising `upper`
   * to start a new, empty cell. This only happens for the single top cell
   * of the table, and only when the largest reference duration is an
   * exact multiple of the configured cell width (e.g. a duration of
   * `2.0` with `width = 0.5` is folded into the `1.5-2.0` cell rather
   * than opening an empty `2.0-2.5` cell). Every other cell boundary is
   * strictly half-open.
   */
  upper: number;
}
/**
 * Cheyette + rough stochastic volatility model parameters.
 *
 * Encapsulates all inputs required to define the Cheyette dynamics with a
 * rough vol driver. Serialization preserves both the base-volatility curve
 * and initial-forward curve; deserialization validates the complete model
 * through the same constructor used for market inputs.
 */
export interface CheyetteRoughVolParams {
  /**
   * Vol-of-vol scaling (η > 0).
   */
  eta: number;
  /**
   * Hurst exponent H ∈ (0, 0.5) for the rough vol driver.
   */
  hurst: HurstExponent;
  /**
   * Mean reversion of the short rate (κ > 0).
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
  [k: string]: unknown;
}
/**
 * Validated Hurst exponent H ∈ (0, 1).
 *
 * The Hurst exponent determines the roughness of fractional Brownian motion:
 *
 * - H < 0.5 — rough (anti-persistent increments)
 * - H = 0.5 — standard Brownian motion
 * - H > 0.5 — more regular paths with persistent increments
 */
export interface HurstExponent {
  h: number;
}
/**
 * CIR process parameters.
 */
export interface CirParams {
  /**
   * Mean reversion speed (κ)
   */
  kappa: number;
  /**
   * Volatility of volatility (σ)
   */
  sigma: number;
  /**
   * Long-term mean (θ)
   */
  theta: number;
}
/**
 * Single collateral eligibility entry.
 *
 * Defines eligibility criteria and haircut for a specific type of collateral.
 */
export interface CollateralEligibility {
  /**
   * Asset class
   */
  asset_class: CollateralAssetClass;
  /**
   * Concentration limit as fraction of total collateral (optional)
   *
   * E.g., 0.30 means max 30% of collateral can be this type.
   */
  concentration_limit?: number | null;
  /**
   * Additional FX haircut for currency mismatch (decimal)
   *
   * Applied when collateral currency differs from settlement currency.
   */
  fx_haircut_addon?: number;
  /**
   * Haircut as decimal (e.g., 0.02 = 2%)
   */
  haircut: number;
  /**
   * Remaining maturity constraints
   */
  maturity_constraints?: MaturityConstraints | null;
  /**
   * Minimum credit rating requirement (e.g., "A-", "BBB")
   *
   * If None, no rating constraint applies.
   */
  min_rating?: string | null;
}
/**
 * Maturity constraints for eligible collateral.
 *
 * Some CSAs restrict collateral based on remaining maturity to limit
 * duration risk in the collateral portfolio.
 */
export interface MaturityConstraints {
  /**
   * Maximum remaining years to maturity (if any)
   */
  max_remaining_years?: number | null;
  /**
   * Minimum remaining years to maturity (if any)
   */
  min_remaining_years?: number | null;
}
/**
 * Detailed attribution for base correlation curves.
 *
 * Used for structured credit products (CDO tranches, synthetic credit).
 */
export interface CorrelationsAttribution {
  /**
   * P&L by correlation curve ID.
   */
  by_curve: {
    [k: string]: Money;
  };
  [k: string]: unknown;
}
/**
 * Per-factor breakdown of credit carry.
 */
export interface CreditCarryByLevel {
  /**
   * Optional per-issuer adder breakdown (gated by
   * `CreditFactorDetailOptions.include_per_issuer_adder`).
   */
  adder_by_issuer?: {
    [k: string]: Money;
  } | null;
  /**
   * Sum of issuer-specific adder carry contributions.
   */
  adder_total: Money;
  /**
   * Generic (PC) factor contribution to credit carry.
   */
  generic: Money;
  /**
   * One entry per hierarchy level, in spec order.
   */
  levels: LevelCarry[];
  [k: string]: unknown;
}
/**
 * Carry contribution from a single hierarchy level.
 */
export interface LevelCarry {
  /**
   * Optional per-bucket breakdown keyed by dotted bucket path.
   */
  by_bucket?: {
    [k: string]: Money;
  };
  /**
   * Human-readable level name (e.g. `"rating"`, `"region"`).
   */
  level_name: string;
  /**
   * Aggregate carry for this level across all buckets.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * Factor-cut decomposition of carry under a calibrated `CreditFactorModel`.
 * Populated only when an `AttributionSpec.credit_factor_model` was supplied.
 * Purely additive — does not modify any existing field.
 *
 * # Reconciliation invariants (§7.4, all at 1e-8 absolute tolerance)
 *
 * With `w = s / (r + s)` the credit share used for the coupon split
 * (see `compute_carry_credit_split_and_decomposition`):
 *
 * - `rates_carry_total + credit_carry_total ≡ carry_detail.total` — the two
 *   legs partition the full carry, **including `pull_to_par`**, which is
 *   split on the same `w` (its wire field stays a single unsplit `Money`)
 * - `credit_carry_total ≡ Σ_lines SourceLine.credit_part + w × pull_to_par`
 *   (lines = coupon + roll)
 * - `credit_carry_total ≡ generic + Σ_levels(level.total) + adder_total`
 * - `rates_carry_total ≡ Σ_lines SourceLine.rates_part
 *   + (1 − w) × pull_to_par`
 * - `funding_cost` is a separate financing overlay outside both gross totals.
 *
 * # Attribution method coverage
 *
 * All four methods populate `carry_detail`: Parallel, Waterfall and Taylor
 * via `apply_total_return_carry` (theta + period economic cash, with financing
 * identified separately when configured), MetricsBased from the carry
 * decomposition metrics. `credit_carry_decomposition` is therefore emitted
 * on any path whose `carry_detail.coupon_income` is populated when a
 * `CreditFactorModel` is supplied — the decomposition logic is
 * method-agnostic.
 */
export interface CreditCarryDecomposition {
  /**
   * Per-factor breakdown of `credit_carry_total`.
   */
  credit_by_level: CreditCarryByLevel;
  /**
   * Sum of credit components across split source lines.
   */
  credit_carry_total: Money;
  /**
   * Deterministic traceability id of the model used (matches
   * `CreditFactorAttribution.model_id`).
   */
  model_id: string;
  /**
   * Sum of rates components across split source lines, minus funding cost.
   */
  rates_carry_total: Money;
  [k: string]: unknown;
}
/**
 * Detailed attribution for credit hazard curves.
 *
 * Provides per-curve and per-tenor breakdown for credit spread risk.
 */
export interface CreditCurvesAttribution {
  /**
   * P&L by curve ID.
   */
  by_curve: {
    [k: string]: Money;
  };
  /**
   * P&L by (curve_id, tenor), serialized with `"{curve_id}|{tenor}"` keys.
   */
  by_tenor?: {
    [k: string]: Money;
  };
  [k: string]: unknown;
}
/**
 * Hierarchy-level decomposition of credit P&L, opt-in via
 * `AttributionSpec.credit_factor_model`.
 *
 * The reconciliation invariant
 *
 * ```text
 * generic_pnl + Σ_levels(level.total) + adder_pnl_total + curve_shape_pnl ≡ credit_curves_pnl
 * ```
 *
 * holds at absolute tolerance `1e-8` for both metrics-based and Taylor methods.
 * `curve_shape_pnl` is the non-parallel hazard-curve residual;
 * for a purely parallel credit move it is zero and the invariant reduces to
 * the historical `generic + Σ levels + adder` form.
 *
 * **Single-instrument scope**: when produced via the valuations-layer
 * per-instrument attribution wire (`metrics_based`, `taylor`), each call
 * processes a single instrument. Therefore `LevelPnl.by_bucket` will contain
 * at most one entry per call (the issuer's bucket at that level).
 * Portfolio-level multi-bucket aggregation is provided at the portfolio layer.
 */
export interface CreditFactorAttribution {
  /**
   * Diagnostic: absolute magnitude of the per-issuer adder step P&L
   * (`|adder_pnl_total|`). Surfaced so downstream consumers can detect
   * when the adder is absorbing significant non-parallel curve moves.
   * A `tracing::warn!` is also emitted by the cascade builder when the
   * adder magnitude exceeds `credit_cascade::ADDER_MAGNITUDE_WARN_RATIO`
   * of total credit P&L.
   */
  adder_magnitude?: Money | null;
  /**
   * Optional per-issuer adder breakdown (gated by
   * `CreditFactorDetailOptions.include_per_issuer_adder`, default off).
   */
  adder_pnl_by_issuer?: {
    [k: string]: Money;
  } | null;
  /**
   * Total adder P&L: `Σ_i CS01_i × Δadder_i` (canonical signed CS01).
   * This is the **parallel** issuer-idiosyncratic move only; non-parallel
   * curve-shape risk is reported separately in [`Self::curve_shape_pnl`].
   *
   * **Degenerate (no factor observations) semantics**: when the market
   * carries no scalar series for any credit factor, nothing about the
   * issuer's spread move is identifiably systematic, so the entire
   * parallel ΔS is routed here (generic and level components are zero).
   */
  adder_pnl_total: Money;
  /**
   * P&L attributed to the **non-parallel** part of the hazard-curve move
   * (steepening / twist / term-structure roll) — the curve-shape residual.
   *
   * On the linear (MetricsBased / Taylor) wire the parallel steps are
   * single-CS01 × Δbp products, so this closing residual also absorbs
   * **spread convexity** of large parallel moves — read it as
   * "non-parallel + higher-order", not pure curve shape, on that path.
   * The reprice-based parallel/waterfall cascades distribute convexity
   * into the steps via cumulative bumps.
   *
   * The reconciliation invariant is:
   * `generic + Σ levels + adder + curve_shape ≡ credit_curves_pnl`.
   */
  curve_shape_pnl: Money;
  /**
   * P&L attributed to the generic (PC) credit factor:
   * `Σ_i CS01_i × β_i^PC × ΔF_PC` (canonical signed CS01 = ∂PV/∂s,
   * negative for long credit — no extra negation).
   */
  generic_pnl: Money;
  /**
   * One entry per [`finstack_quant_factor::credit::hierarchy::HierarchyDimension`]
   * in the spec order recorded by the model's hierarchy.
   */
  levels: LevelPnl[];
  /**
   * Deterministic traceability ID for the calibrated model. Format:
   * `format!("{}/{:016x}", model.as_of, fnv1a64(serde_json::to_string(model)))`.
   */
  model_id: string;
  [k: string]: unknown;
}
/**
 * P&L contribution from a single hierarchy level.
 */
export interface LevelPnl {
  /**
   * Optional per-bucket breakdown keyed by dotted bucket path
   * (e.g. `"IG.EU.FIN"`). Empty when
   * `CreditFactorDetailOptions.include_per_bucket_breakdown == false`.
   */
  by_bucket?: {
    [k: string]: Money;
  };
  /**
   * Human-readable level name (e.g. `"rating"`, `"region"`, `"sector"`,
   * or a custom dimension key).
   */
  level_name: string;
  /**
   * Aggregate P&L for this level across all buckets.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * Aggregated credit risk grouped by hierarchy level.
 */
export interface CreditVolReport {
  /**
   * Per-hierarchy-level rollups.
   */
  by_level: LevelVolContribution[];
  /**
   * Position-level breakdown; `None` unless requested.
   */
  by_position?: PositionVolContribution[] | null;
  /**
   * Contribution from the generic credit factor.
   */
  generic: number;
  /**
   * Portfolio idiosyncratic contribution.
   */
  idiosyncratic_total: number;
  /**
   * Risk measure used by the underlying decomposition.
   */
  measure: RiskMeasure;
  /**
   * Total risk under the selected measure.
   */
  total: number;
  [k: string]: unknown;
}
/**
 * Aggregated risk contribution for one hierarchy level.
 */
export interface LevelVolContribution {
  /**
   * Contributions keyed by canonical bucket path.
   */
  by_bucket: {
    [k: string]: number;
  };
  /**
   * Hierarchy level name: the level's dimension key (`"rating"`,
   * `"region"`, `"sector"` or a custom dimension's own key), matching
   * `CreditFactorModel::level_names` and the issuer-tag keys.
   */
  level_name: string;
  /**
   * Total contribution across the level's buckets.
   */
  total: number;
  [k: string]: unknown;
}
/**
 * Position-level credit risk breakdown.
 */
export interface PositionVolContribution {
  /**
   * Systematic factor contribution.
   */
  factor_total: number;
  /**
   * Idiosyncratic contribution.
   */
  idiosyncratic: number;
  /**
   * Portfolio position identifier.
   */
  position_id: Id;
  /**
   * Sum of systematic and idiosyncratic contributions.
   */
  total: number;
  [k: string]: unknown;
}
/**
 * Detailed attribution for cross-factor interaction terms.
 */
export interface CrossFactorDetail {
  /**
   * P&L by human-readable factor-pair label.
   */
  by_pair?: {
    [k: string]: Money;
  };
  /**
   * Total cross-factor P&L across all populated pairs.
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * Credit Support Annex specification (ISDA standard).
 *
 * The CSA governs the exchange of collateral between counterparties
 * for OTC derivatives. This specification captures all key commercial
 * terms needed for margin calculation and management.
 *
 * # ISDA Documentation
 *
 * This type represents terms from:
 * - ISDA 2016 Credit Support Annex for Variation Margin (VM CSA)
 * - ISDA 2018 Credit Support Annex for Initial Margin (IM CSA)
 *
 * # References
 *
 * - ISDA 2016 VM CSA: `docs/REFERENCES.md#isda-vm-csa-2016`
 * - ISDA 2018 IM CSA: `docs/REFERENCES.md#isda-im-csa-2018`
 * - BCBS-IOSCO uncleared margin framework: `docs/REFERENCES.md#bcbs-iosco-uncleared-margin`
 */
export interface CsaSpec {
  /**
   * Base currency for margin calculations.
   *
   * All exposures and collateral values are converted to this currency
   * for netting and comparison with thresholds.
   */
  base_currency: Currency;
  /**
   * Contractual business-day calendar for calls and settlements.
   */
  calendar_id: string;
  /**
   * Margin call timing parameters.
   */
  call_timing: MarginCallTiming;
  /**
   * Discount curve ID for collateral valuation.
   *
   * Cash collateral is typically discounted at OIS/RFR rates.
   * This curve should match the CSA's collateral interest rate.
   */
  collateral_curve_id: Id;
  /**
   * Eligible collateral schedule.
   *
   * Defines what collateral types are acceptable and associated haircuts.
   */
  eligible_collateral: EligibleCollateralSchedule;
  /**
   * CSA identifier (e.g., "USD-CSA-STANDARD", "COUNTERPARTY-XYZ-CSA")
   */
  id: string;
  /**
   * Initial margin parameters (optional).
   *
   * If None, no IM is exchanged (either not in scope for regulations
   * or trade is cleared).
   */
  im_params?: ImParameters | null;
  /**
   * Variation margin parameters.
   *
   * Governs daily mark-to-market collateral exchange.
   */
  vm_params: VmParameters;
}
/**
 * Margin call timing parameters.
 *
 * Specifies the operational timing for margin calls including
 * notification and dispute resolution windows.
 */
export interface MarginCallTiming {
  /**
   * Grace period for collateral delivery (business days)
   */
  delivery_grace_days: number;
  /**
   * Dispute resolution window (business days)
   */
  dispute_resolution_days: number;
  /**
   * Notification deadline (hours after valuation, e.g., 13:00 local time)
   */
  notification_deadline_hours: number;
  /**
   * Response deadline (hours after notification)
   */
  response_deadline_hours: number;
}
/**
 * Eligible collateral schedule with haircuts.
 *
 * Defines the complete set of collateral types accepted under a CSA
 * or margin agreement, along with associated haircuts and constraints.
 */
export interface EligibleCollateralSchedule {
  /**
   * Default haircut for unlisted collateral (if accepted)
   *
   * If None, only explicitly listed collateral types are accepted.
   */
  default_haircut?: number | null;
  /**
   * List of eligible collateral types with haircuts
   */
  eligible: CollateralEligibility[];
  /**
   * Whether rehypothecation of posted collateral is permitted
   *
   * For IM under BCBS-IOSCO rules, rehypothecation is prohibited.
   * For VM, rehypothecation may be permitted by bilateral agreement.
   */
  rehypothecation_allowed?: boolean;
}
/**
 * Initial margin parameters.
 *
 * Initial margin is collateral posted to cover potential future exposure (PFE)
 * during the close-out period following a default. IM is required for
 * non-centrally cleared derivatives under BCBS-IOSCO rules.
 *
 * # Margin Period of Risk (MPOR)
 *
 * The MPOR determines the horizon over which PFE is calculated:
 * - Standard: 10 business days for bilateral derivatives
 * - Reduced: 5 days for certain liquid products
 */
export interface ImParameters {
  /**
   * IM calculation methodology.
   *
   * Options include SIMM, regulatory schedule, or CCP methodology.
   */
  methodology: ImMethodology;
  /**
   * Margin Period of Risk in business days.
   *
   * Standard is 10 days under BCBS-IOSCO. CCPs may use shorter periods.
   */
  mpor_days: number;
  /**
   * Minimum Transfer Amount for IM.
   *
   * Combined IM+VM MTA must not exceed €500,000 under BCBS-IOSCO.
   */
  mta: Money;
  /**
   * Whether IM must be held in a segregated account.
   *
   * Under BCBS-IOSCO, IM must be segregated with a third-party custodian
   * to protect it in case of the collecting party's insolvency.
   */
  segregated: boolean;
  /**
   * Group-level IM threshold allocated to this CSA by the caller.
   *
   * BCBS-IOSCO permits €50M aggregate threshold at group level.
   * Many large dealers operate with zero threshold by agreement.
   */
  threshold: Money;
}
/**
 * Variation margin parameters.
 *
 * These parameters govern the daily (or periodic) exchange of variation margin
 * under a CSA agreement. VM is exchanged to eliminate mark-to-market exposure.
 *
 * # ISDA CSA Standard Terms
 *
 * The 2016 VM CSA introduced standardized terms for variation margin:
 * - Zero threshold for in-scope entities
 * - Daily exchange with T+1 settlement
 * - Cash or highly liquid securities as collateral
 */
export interface VmParameters {
  /**
   * Margin call frequency.
   *
   * Under BCBS-IOSCO, daily margin exchange is required.
   */
  frequency: MarginTenor;
  /**
   * Independent Amount (IA) / Additional Margin.
   *
   * Fixed collateral amount required regardless of exposure.
   * Often used for credit enhancement or as a buffer.
   */
  independent_amount: Money;
  /**
   * Minimum Transfer Amount (MTA).
   *
   * Margin calls below MTA are not made. BCBS-IOSCO permits combined
   * IM+VM MTA up to €500,000 equivalent.
   */
  mta: Money;
  /**
   * Rounding increment for margin amounts.
   *
   * Margin calls are typically rounded to the nearest multiple of this amount.
   */
  rounding: Money;
  /**
   * Settlement lag in business days (T+n).
   *
   * Standard is T+1 for VM under 2016 VM CSA.
   */
  settlement_lag: number;
  /**
   * Threshold amount below which no margin is exchanged.
   *
   * Under BCBS-IOSCO rules for covered entities, VM threshold must be zero.
   * Legacy bilateral CSAs may have non-zero thresholds.
   */
  threshold: Money;
}
/**
 * Dated issuer identity and approved ordinary CSR risk bucket.
 */
export interface CsrQuoteClassification {
  /**
   * Information cut of the supplied issuer, bucket and seniority assignment.
   */
  as_of: DateWire;
  /**
   * One-based prescribed non-securitisation CSR bucket.
   */
  bucket: number;
  /**
   * Payment currency of the CDS spread and contractual claims.
   */
  currency: Currency;
  /**
   * Authoritative issuer identifier matching the executed calibration quotes.
   */
  issuer: string;
  /**
   * Seniority of the funded reference claim.
   */
  seniority: Seniority;
  /**
   * Identifier of the classification evidence admitted for this date.
   */
  source_id: string;
}
/**
 * Ordinary non-securitisation CSR sensitivities and signed issuer CDS quote reprices.
 */
export interface CsrQuoteDelta {
  /**
   * Portfolio valuation date for the classification and pricing.
   */
  as_of: DateWire;
  /**
   * Immutable original market fingerprint, before center or quote replay.
   */
  market_hash: string;
  /**
   * Trading book to which all positions and reporting FX belong.
   */
  portfolio_id: string;
  /**
   * Fingerprint of the configuration shared by every center and shocked price.
   */
  pricing_hash: string;
  /**
   * Signed position-level changes before summing by regulated CSR factor.
   */
  quote_risk: CsrQuoteRisk[];
  /**
   * Ordinary non-securitisation credit spread aggregation inputs.
   */
  sensitivities: FrtbSensitivities;
  /**
   * Qualified issuer, currency, seniority, curve and exact quote evidence.
   */
  sources: CsrQuoteSource[];
  [k: string]: unknown;
}
/**
 * Position reprices at an exact issuer credit spread vertex.
 */
export interface CsrQuoteRisk {
  /**
   * Issuer spread curve that was rebuilt on the selected quote.
   */
  curve_id: Id;
  /**
   * Position changes with the held reporting FX evidence.
   */
  positions: RegulatoryQuoteReprice[];
  /**
   * Exact admitted CSR non-securitisation vertex.
   */
  vertex: string;
  [k: string]: unknown;
}
/**
 * One signed position-level repricing difference for an exact regulatory quote vertex.
 */
export interface RegulatoryQuoteReprice {
  /**
   * Baseline value on the held valuation basis in the instrument's currency.
   */
  center_native: Money;
  /**
   * Owner of the position within the trading book.
   */
  entity_id: Id;
  /**
   * Held reporting FX rate in units of reporting currency per native unit.
   * Absent when the currencies match.
   */
  fx_rate?: number | null;
  /**
   * Whether the held FX rate was triangulated through the market pivot.
   * Absent when the currencies match.
   */
  fx_triangulated?: boolean | null;
  /**
   * Signed upward reprice difference in portfolio currency per one percentage point.
   */
  pnl_base_per_pp: number;
  /**
   * Signed upward reprice difference in instrument currency per basis point.
   */
  pnl_native_per_bp: Money;
  /**
   * Position whose risk is represented, after applying its signed quantity.
   */
  position_id: Id;
  /**
   * Signed scaling from the instrument price to the held position.
   */
  position_scale: number;
  /**
   * Value on the same basis after an upward one-basis-point quote replay.
   */
  shocked_native: Money;
  [k: string]: unknown;
}
/**
 * FRTB sensitivity inputs organized by risk class.
 *
 * Compared to `SimmSensitivities`, this struct adds:
 * - GIRR inflation and cross-currency basis risk factors
 * - CSR securitization sub-type separation
 * - Curvature shock direction (up/down) per risk factor
 * - Bucket assignment metadata required for FRTB aggregation
 */
export interface FrtbSensitivities {
  base_currency: Currency;
  commodity_curvature: [string, number, number, number][];
  commodity_delta: [string, number, string, string, number][];
  commodity_vega: [string, number, string, number][];
  csr_nonsec_curvature: [string, number, number, number][];
  csr_nonsec_delta: [string, number, string, string, number][];
  csr_nonsec_vega: [string, number, string, number][];
  csr_sec_ctp_curvature: [string, number, number, number][];
  csr_sec_ctp_delta: [string, number, string, string, number][];
  csr_sec_ctp_vega: [string, number, string, number][];
  csr_sec_nonctp_curvature: [string, number, number, number][];
  csr_sec_nonctp_delta: [string, number, string, string, number][];
  csr_sec_nonctp_vega: [string, number, string, number][];
  drc_positions: DrcPosition[];
  equity_curvature: [string, number, number, number][];
  equity_delta: [string, number, number][];
  equity_repo_delta: [string, number, number][];
  equity_vega: [string, number, string, number][];
  fx_curvature: [Currency, Currency, number, number][];
  fx_delta: [Currency, Currency, number][];
  fx_vega: [Currency, Currency, string, number][];
  girr_curvature: [Currency, number, number][];
  girr_delta: [Currency, Id, string, number][];
  girr_inflation_delta: [Currency, number][];
  girr_vega: [Currency, string, string, number][];
  girr_xccy_basis_delta: [Currency, number][];
  rrao_exotic_notionals: RraoPosition[];
}
/**
 * A position subject to the Default Risk Charge.
 *
 * Per MAR22.9, gross JTD for a position is:
 *
 * ```text
 * long:  gross = max(LGD * notional + P&L, 0)
 * short: gross = min(LGD * notional + P&L, 0)
 * ```
 *
 * where the `P&L` term captures any mark-to-market adjustment already
 * reflected in the trading-book valuation (e.g. an underwater long bond
 * has a small negative `P&L` that reduces the exposed JTD). `jtd_amount`
 * represents the signed *notional* (positive = long, negative = short);
 * `FrtbSbaEngine` multiplies by [`DrcSeniority`]
 * LGD and then applies the `pnl_adjustment` and the sign-preserving floor.
 */
export interface DrcPosition {
  /**
   * Issuer identifier.
   */
  issuer: string;
  /**
   * Signed JTD *notional* (positive = long, negative = short). Does
   * **not** include the LGD multiplier — `FrtbSbaEngine` applies LGD.
   */
  jtd_amount: number;
  /**
   * Residual contractual maturity in years; scaled into [0.25, 1.0] for JTD.
   * Cash equities use the elected three-month or greater-than-one-year horizon.
   */
  maturity_years: number;
  /**
   * Mark-to-market / P&L adjustment from MAR22.9. Default 0. Add a
   * negative value for a long position with unrealised loss so the
   * gross JTD is correctly floored at zero when the mark-down already
   * exceeds `LGD * notional`.
   */
  pnl_adjustment?: number;
  /**
   * Credit rating bucket (1-based per FRTB specification).
   */
  rating_bucket: number;
  /**
   * Sector for DRC bucket assignment.
   */
  sector: DrcSector;
  /**
   * Seniority for LGD determination.
   */
  seniority: DrcSeniority;
}
/**
 * A position subject to the Residual Risk Add-On.
 *
 * RRAO applies to exotic instruments whose risks are not adequately
 * captured by the delta/vega/curvature framework -- instruments with
 * gap risk, correlation risk, or behavioral risk.
 */
export interface RraoPosition {
  /**
   * Instrument identifier.
   */
  instrument_id: string;
  /**
   * Whether the instrument bears exotic underlying risk (1.0% weight)
   * or other residual risk (0.1% weight).
   */
  is_exotic: boolean;
  /**
   * Gross notional amount.
   */
  notional: number;
  [k: string]: unknown;
}
/**
 * Exact market source and quote grid for one classified issuer CDS curve.
 */
export interface CsrQuoteSource {
  /**
   * Authoritative, dated identity and CSR bucket for the source.
   */
  classification: CsrQuoteClassification;
  /**
   * Exact hazard curve in the issuer market.
   */
  curve_id: Id;
  /**
   * One executed coordinate per prescribed CSR vertex.
   */
  vertices: {
    [k: string]: CalibrationQuoteCoordinate;
  };
}
/**
 * A dated cashflow amount for money-weighted return calculations.
 */
export interface DatedCashflow {
  /**
   * Signed amount from the investor's cash account: contributions are
   * negative; terminal value or distributions back to the investor are
   * positive. Opposite of [`DietzFlow::amount`].
   */
  amount: number;
  /**
   * Cashflow date.
   */
  date: DateWire;
}
export interface DegradedPosition {
  message: string;
  position_id: string;
  [k: string]: unknown;
}
/**
 * One structured finding produced while loading a persisted artifact.
 *
 * Field names and enum representations are a persisted JSON contract. Unknown
 * fields are rejected during deserialization.
 */
export interface Diagnostic {
  /**
   * Version found in the payload, when one was present.
   */
  actual_version?: number | null;
  /**
   * Canonical artifact digest, including its algorithm prefix, when available.
   */
  artifact_hash?: string | null;
  /**
   * Stable machine-readable code, such as `"contract/version-unsupported"`.
   */
  code: string;
  /**
   * Stable persisted contract identifier, when the finding is contract-specific.
   */
  contract?: string | null;
  /**
   * Version expected by the loader, when version context is available.
   */
  expected_version?: number | null;
  /**
   * Instrument identifier associated with the finding, when available.
   */
  instrument_id?: string | null;
  /**
   * Human-readable explanation with source details such as parse line and column.
   */
  message: string;
  /**
   * Loading stage that produced the finding.
   */
  phase: LoadPhase;
  /**
   * JSON Pointer locating the finding in the source document, when known.
   */
  pointer?: string | null;
  /**
   * Portfolio-position identifier associated with the finding, when available.
   */
  position_id?: string | null;
  /**
   * Storage revision identifier associated with the artifact, when available.
   */
  revision_id?: string | null;
  /**
   * Whether the finding is fatal or recoverable.
   */
  severity: Severity;
}
/**
 * A single external cashflow within a TWRR sub-period.
 */
export interface DietzFlow {
  /**
   * Signed flow amount from the portfolio's books: positive = contribution
   * into the portfolio; negative = withdrawal. Opposite of
   * [`DatedCashflow::amount`].
   */
  amount: number;
  /**
   * Day-weighted fraction of the period from the flow to period end,
   * `w = (T − t_flow) / T ∈ [0, 1]`. Flow at period start has `w = 1`;
   * flow at period end has `w = 0`.
   */
  fraction_of_period_remaining: number;
}
/**
 * A full duration-cell base-return curve built from a reference universe.
 */
export interface DurationCellTable {
  /**
   * Label identifying the reference universe this curve was built from
   * (e.g. `"UST"`, `"SWAP"`).
   */
  base_label: string;
  /**
   * Cells in ascending duration order, spanning
   * `[0, ceil(max_duration / width) * width)` for tables generated by this
   * module. Inbound tables consumed by [`excess_returns`] may contain gaps,
   * but must remain sorted and non-overlapping.
   */
  cells: CellReturn[];
}
/**
 * An entity that can hold positions.
 *
 * Entities represent companies, funds, or other legal entities that
 * own instruments. For standalone instruments (derivatives, FX), use
 * the dummy entity.
 */
export interface Entity {
  /**
   * Unique identifier for the entity
   */
  id: Id;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Human-readable name
   */
  name?: string | null;
  /**
   * Entity-level tags for grouping and filtering
   */
  tags?: {
    [k: string]: string;
  };
}
/**
 * One position's beginning-of-period duration, weight and realized total return, the input to `excess_returns`.
 */
export interface ExcessReturnPosition {
  /**
   * Beginning-of-period duration in years, used to look up the
   * duration-matched cell in the [`DurationCellTable`]. Must be finite,
   * non-negative, and fall inside one of the table's cells; durations in a
   * valid gap are rejected like any other unmatched duration.
   */
  duration: number;
  /**
   * Position identifier, used to name the position in any validation
   * error and echoed onto the matching [`PositionExcess::id`].
   */
  id: string;
  /**
   * Realized period total return (decimal, e.g. `0.0225` = 2.25%). Must
   * be finite.
   */
  total_return: number;
  /**
   * Portfolio weight (decimal, e.g. `0.2` = 20%). Across all positions
   * passed to [`excess_returns`] these must sum to `1.0` within
   * `WEIGHT_TOLERANCE`. Must be finite.
   */
  weight: number;
}
/**
 * Per-position and portfolio-level duration-matched credit excess return result, produced by `excess_returns`.
 */
export interface ExcessReturnResult {
  /**
   * Label of the base curve the excess returns were measured against
   * (mirrors [`DurationCellTable::base_label`]).
   */
  base_label: string;
  /**
   * Weight-weighted portfolio base return `Σ w_i · base_return_i`.
   */
  portfolio_base_return: number;
  /**
   * Weight-weighted portfolio excess return `Σ w_i · excess_return_i`,
   * accumulated independently from `portfolio_total_return` and
   * `portfolio_base_return` — not computed as their difference. The
   * identity `portfolio_excess_return == portfolio_total_return −
   * portfolio_base_return` holds algebraically for any correct
   * implementation of [`excess_returns`], but computing
   * `portfolio_excess_return` *as* that difference would subtract two
   * large, nearly-equal weighted sums whenever positions' total and base
   * returns share a large common component — exactly the shape of
   * catastrophic cancellation. Accumulating the already-small
   * per-position excesses directly avoids that precision loss; see
   * [`excess_returns`]'s
   * `portfolio_excess_return_avoids_catastrophic_cancellation` test,
   * which constructs such a case and shows the two computations
   * measurably diverge (~3e-9 absolute, against sums of order 1e8).
   */
  portfolio_excess_return: number;
  /**
   * Weight-weighted portfolio total return `Σ w_i · total_return_i`.
   */
  portfolio_total_return: number;
  /**
   * Per-position results, in input order.
   */
  positions: PositionExcess[];
}
/**
 * One position's duration-matched credit excess return.
 *
 * This type is *input-reachable*: the Python/WASM bindings deserialize
 * [`ExcessReturnResult`] (which embeds a `Vec` of these) from JSON, so it
 * denies unknown fields like the other inbound types in this module.
 */
export interface PositionExcess {
  /**
   * The matched cell's base return.
   */
  base_return: number;
  /**
   * Label of the duration cell the position was matched to (mirrors
   * [`CellReturn::label`]).
   */
  cell: string;
  /**
   * `total_return − base_return` for this position.
   */
  excess_return: number;
  /**
   * Position identifier (mirrors [`ExcessReturnPosition::id`]).
   */
  id: string;
}
/**
 * Cash variation margin terms and signed settled balance at exposure valuation.
 */
export interface ExposureCashVm {
  /**
   * Settled cash at the valuation cut before the first modeled call.
   * Positive means held and negative means posted.
   */
  opening_settled: Money;
  /**
   * Terms of the named bilateral agreement in the reporting currency.
   */
  terms: CsaSpec;
}
/**
 * Dated simulated market states, factor mappings, legal scope and optional cash collateral.
 */
export interface ExposureSimulationConfig {
  /**
   * Elected cash variation margin with scheduled calls, settlements and
   * collateral interest. Omit for an uncollateralized calculation.
   */
  cash_vm?: ExposureCashVm | null;
  /**
   * Observation calendar dates, including the portfolio valuation date.
   */
  dates: DateWire[];
  /**
   * Explicit selection and units of each market factor to simulate.
   */
  factors: ExposureFactor[];
  /**
   * Structural counterparty and agreement scope for the supplied positions.
   */
  netting_set: NettingSetId;
  /**
   * Identifier of the authoritative record admitting the supplied book.
   */
  netting_source_id: string;
  /**
   * Exact position IDs in that netting record, qualified as one eligible set.
   */
  position_ids: string[];
  /**
   * Process initialized against the held market. Its explicit grid must equal
   * the ACT/365 Fixed observation dates. Unmapped state channels remain
   * internal to the process, such as variance driving the equity spot.
   */
  simulation: PathSimulationSpec;
}
/**
 * Complete, serializable description of one path simulation.
 */
export interface PathSimulationSpec {
  /**
   * Emit an antithetic partner after each path, driven by the negated
   * normal draws of the same stream.
   */
  antithetic?: boolean;
  /**
   * Fractional-noise generator for `rough_bergomi` and `cheyette_rough`;
   * omitted selects `volterra`, the generator the pricers use. Setting it
   * for any other process is a validation error.
   */
  fbm?: FbmSpec | null;
  /**
   * State at time zero, in the layout documented on the [`ProcessSpec`]
   * variant. Heston and rough Heston take only spot here and use their
   * own `v0` for the starting variance.
   */
  initial_state: number[];
  /**
   * Number of independent random streams, in `1..=100_000`. Each stream
   * yields one path, or two when `antithetic` is set.
   */
  num_paths: number;
  /**
   * Process and parameters.
   */
  process: ProcessSpec;
  /**
   * Discretization scheme; defaults to the process's canonical scheme.
   */
  scheme?: SchemeSpec;
  /**
   * Root seed of the Philox generator. The same spec always reproduces the
   * same paths bit for bit.
   */
  seed: number;
  /**
   * Simulation dates.
   */
  time_grid: TimeGridSpec;
}
/**
 * Geometric Brownian Motion parameters.
 */
export interface GbmParams {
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
}
/**
 * Validated Hull-White one-factor process parameters.
 */
export interface HullWhite1FParams {
  kappa: number;
  theta_curve: number[];
  theta_times: number[];
  volatility: PiecewiseConstantCurve;
  [k: string]: unknown;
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
 * Local volatility surface `σ_loc(T, K)` on a rectangular expiry-by-strike
 * grid. Explicit and pointwise grids interpolate bilinearly. Premium-calibrated
 * rows are constant across each preceding tenor interval and linear in strike.
 * Outside the grid the nearest boundary value applies.
 *
 * # Invariants
 *
 * - Expiries and strikes are finite and strictly increasing; expiries are
 *   non-negative and strikes positive.
 * - There is one finite, non-negative local volatility per grid node, stored
 *   row-major with the expiry as the slow axis.
 *
 * Deserialization enforces the same invariants.
 */
export interface LocalVolSurface {
  /**
   * Calibration carry basis indexed by time: inception spot followed by one outright forward per tenor.
   */
  calibration_forwards?: number[] | null;
  /**
   * Expiry axis in years, strictly increasing and non-negative.
   */
  expiries: number[];
  /**
   * Source and time interpolation policy.
   */
  kind: LocalVolGridKind;
  /**
   * Local volatilities as annualized decimals, finite and non-negative,
   * row-major: `local_vols[expiry_index * strikes.len() + strike_index]`.
   */
  local_vols: number[];
  /**
   * Strike axis in price units of the underlying, strictly increasing and
   * positive.
   */
  strikes: number[];
}
/**
 * Forward variance curve ξ₀(t) for rough volatility models.
 *
 * Represents `ξ₀(t) = E^Q[V_t | F₀]`, expected instantaneous variance under
 * the consuming model's pricing measure. Values are supplied or calibrated by
 * the caller. The integral sets the model's expected accumulated variance.
 *
 * Differencing ATM implied total variance is an optional proxy, not an exact
 * variance-swap bootstrap. This type interpolates the supplied curve; it does
 * not perform market calibration.
 */
export interface ForwardVarianceCurve {
  /**
   * Interpolation contract used by the constructor.
   */
  interpolation: Interpolation;
  /**
   * Point times or interval ends (strictly increasing year fractions).
   */
  times: number[];
  /**
   * Point samples or constant interval variances (all nonnegative).
   */
  values: number[];
}
/**
 * Assignment results for a portfolio-level factor mapping pass.
 */
export interface FactorAssignmentReport {
  /**
   * Per-position matched dependencies and factor identifiers.
   */
  assignments: PositionAssignment[];
  /**
   * Dependencies that did not match any configured factor.
   */
  unmatched: UnmatchedEntry[];
  [k: string]: unknown;
}
/**
 * Matched factor assignments for a single portfolio position.
 *
 * Every factor matched for a dependency is recorded — hierarchical matchers
 * (e.g. the credit matcher) emit one `(dependency, factor_id, beta)` triple
 * per level, so a single dependency may appear in several mappings.
 */
export interface PositionAssignment {
  /**
   * Matched `(dependency, factor_id, beta)` triples for this position.
   */
  mappings: [MarketDependency, Id, number][];
  /**
   * Portfolio position identifier.
   */
  position_id: Id;
  [k: string]: unknown;
}
/**
 * Single unmatched dependency surfaced during assignment.
 */
export interface UnmatchedEntry {
  /**
   * Dependency that could not be matched.
   */
  dependency: MarketDependency;
  /**
   * Portfolio position identifier.
   */
  position_id: Id;
  [k: string]: unknown;
}
/**
 * One factor's contribution to the factor (allocation) effect.
 */
export interface FactorBrinsonContribution {
  /**
   * Active factor loading `w_k = Σ_i X_ik (h_p,i − h_b,i)`.
   */
  active_loading: number;
  /**
   * Contribution `w_k * f_k` (undemeaned; see module docs).
   */
  contribution: number;
  /**
   * Factor name (mirrors [`FactorBrinsonInput::factor_names`]).
   */
  factor: string;
  /**
   * Benchmark factor return `f_k` supplied by the caller.
   */
  factor_return: number;
}
/**
 * Inputs to `factor_brinson_attribution`: per-asset returns, a factor exposure matrix, and portfolio/benchmark weights.
 */
export interface FactorBrinsonInput {
  /**
   * Asset identifiers, length `n_assets`.
   */
  asset_ids: string[];
  /**
   * Realized asset returns (decimal, e.g. `0.02` = 2%), length `n_assets`.
   */
  asset_returns: number[];
  /**
   * Benchmark weight per asset, length `n_assets`. Must sum to `1.0`.
   */
  benchmark_weights: number[];
  /**
   * Row-major factor exposure matrix, `n_assets x n_factors`: asset `i`'s
   * exposure to factor `j` is `exposures[i * n_factors + j]`.
   */
  exposures: number[];
  /**
   * Factor names, length `n_factors` (defines `n_factors`).
   */
  factor_names: string[];
  /**
   * Portfolio weight per asset, length `n_assets`. Must sum to `1.0`.
   */
  portfolio_weights: number[];
}
/**
 * Factor-Brinson unified attribution result.
 */
export interface FactorBrinsonResult {
  /**
   * Active return, `portfolio_return − benchmark_return`.
   */
  active_return: number;
  /**
   * Factor (allocation) contribution, `FC = w'f_b` where
   * `w = X'(h_p − h_b)`.
   */
  allocation: number;
  /**
   * Per-asset breakdown of `selection`, in `asset_ids` order.
   */
  asset_contributions: AssetSpecificContribution[];
  /**
   * Benchmark total return, `h_b'r`.
   */
  benchmark_return: number;
  /**
   * Per-factor breakdown of `allocation`, in `factor_names` order.
   */
  factor_contributions: FactorBrinsonContribution[];
  /**
   * Portfolio total return, `h_p'r`.
   */
  portfolio_return: number;
  /**
   * Specific (selection) contribution, `SC = (h_p − h_b)'ε_b`.
   */
  selection: number;
}
/**
 * Contribution of a single factor to portfolio risk.
 *
 * See [`RiskDecomposition`] for the sign convention applied to each field.
 */
export interface FactorContribution {
  /**
   * Absolute contribution of the factor to the chosen risk measure.
   * Sign follows the measure's convention.
   */
  absolute_risk: number;
  /**
   * Identifier of the factor being reported.
   */
  factor_id: Id;
  /**
   * Marginal sensitivity of portfolio risk to the factor. Same sign
   * convention as `absolute_risk`.
   */
  marginal_risk: number;
  /**
   * Contribution expressed as a share of total portfolio risk. Dimensionless,
   * non-negative for standard long-risk portfolios (signs of numerator and
   * denominator cancel).
   */
  relative_risk: number;
}
/**
 * Base/after delta for a single factor contribution.
 */
export interface FactorContributionDelta {
  /**
   * Absolute change in the reported risk contribution.
   */
  absolute_change: number;
  /**
   * Factor identifier whose contribution changed.
   */
  factor_id: Id;
  /**
   * Relative change in the reported risk contribution.
   */
  relative_change: number;
  [k: string]: unknown;
}
/**
 * P&L profile for one factor across a scenario grid.
 */
export interface FactorPnlProfile {
  /**
   * Reporting currency of all per-position P&L amounts.
   */
  base_currency: Currency;
  /**
   * Identifier of the shocked factor.
   */
  factor_id: Id;
  /**
   * Ordered position identifiers indexing the inner `position_pnls` axis.
   */
  position_ids: string[];
  /**
   * Per-shift P&L vectors indexed as `[shift_idx][position_idx]`.
   */
  position_pnls: number[][];
  /**
   * Scenario shift coordinates in bump-size units.
   */
  shifts: number[];
}
/**
 * Configuration for `campisi_attribution`.
 */
export interface FiAttributionConfig {
  /**
   * Declared common observation, price, FX and fee basis.
   */
  basis: FiReportingBasis;
  /**
   * Reporting currency of returns, opening marks and annual cash coupon income.
   */
  currency: Currency;
  /**
   * Closing valuation date strictly after the opening date.
   */
  end: DateWire;
  /**
   * Unique, explicitly ordered sector labels. Include any cash and financing buckets.
   */
  sectors: string[];
  /**
   * Opening valuation date whose observable holdings and rates set the attribution basis.
   */
  start: DateWire;
}
/**
 * The common return, valuation, FX and fee conventions for the two sides.
 */
export interface FiReportingBasis {
  /**
   * Identifier of the benchmark realized return series.
   */
  benchmark_series_id: string;
  /**
   * Identifier of the common fee treatment.
   */
  fees: string;
  /**
   * Identifier of the common FX conversion policy.
   */
  fx: string;
  /**
   * Identifier of the portfolio realized return series.
   */
  portfolio_series_id: string;
  /**
   * Identifier of the common total-return policy, including reinvestment.
   */
  return_policy: string;
  /**
   * Identifier of the common valuation clock, settlement and price basis.
   */
  valuation: string;
}
/**
 * Single-period Campisi benchmark-relative attribution result.
 *
 * Replays the recorded position inputs when restored through serde, rejecting
 * any change to dates, basis or computed output that fails native reconciliation.
 */
export interface FiAttributionResult {
  /**
   * Active return `portfolio_return − benchmark_return`.
   */
  active_return: number;
  /**
   * Benchmark-side absolute Campisi split.
   */
  benchmark_components: FiComponents;
  /**
   * Benchmark total return `Σ w_b,j r_b,j`.
   */
  benchmark_return: number;
  /**
   * Portfolio-side absolute Campisi split.
   */
  portfolio_components: FiComponents;
  /**
   * Portfolio total return `Σ w_p,j r_p,j`.
   */
  portfolio_return: number;
  /**
   * Per-sector effects in the declared sector order.
   */
  sectors: FiSectorEffect[];
  /**
   * Source observations and reporting basis used to produce the result.
   */
  source: FiAttributionSource;
  /**
   * Sum of sector active carry effects.
   */
  total_active_carry: number;
  /**
   * Sum of sector active spread effects.
   */
  total_active_spread: number;
  /**
   * Sum of sector active treasury effects.
   */
  total_active_treasury: number;
  /**
   * Sum of sector allocation effects.
   */
  total_allocation: number;
  /**
   * Sum of sector residual effects.
   */
  total_residual: number;
}
/**
 * Absolute Campisi component contributions for one side (portfolio or
 * benchmark), each `Σ_j w_j × component_j`.
 */
export interface FiComponents {
  /**
   * Coupon income effect `Σ w · (coupon / opening mark) · elapsed days / 365`.
   */
  carry: number;
  /**
   * Unexplained return `Σ w · (r − explained)`.
   */
  residual: number;
  /**
   * Spread effect `Σ w · (−SD · Δs)`.
   */
  spread: number;
  /**
   * Sum of the four components — equals the side's total return.
   */
  total: number;
  /**
   * Treasury/duration effect `Σ w · (−MD · Δy)`.
   */
  treasury: number;
}
/**
 * Per-sector benchmark-relative effects.
 */
export interface FiSectorEffect {
  /**
   * Active income effect `w_p (carry_p,i − carry_b,i)`.
   */
  active_carry: number;
  /**
   * Active spread positioning `w_p (spread_p,i − spread_b,i)`.
   */
  active_spread: number;
  /**
   * Active duration positioning `w_p (treasury_p,i − treasury_b,i)`.
   */
  active_treasury: number;
  /**
   * Brinson-Fachler allocation `(w_p − w_b)(r_b,i − r_b)`.
   */
  allocation: number;
  /**
   * Benchmark sector comparator or whole-benchmark return for an off-benchmark sector.
   */
  benchmark_comparator: number;
  /**
   * Observed benchmark sector return per unit of signed sector weight, when held.
   */
  benchmark_return?: number | null;
  /**
   * Benchmark weight in the sector.
   */
  benchmark_weight: number;
  /**
   * Observed portfolio sector return per unit of signed sector weight, when held.
   */
  portfolio_return?: number | null;
  /**
   * Portfolio weight in the sector.
   */
  portfolio_weight: number;
  /**
   * Unexplained active return `w_p (residual_p,i − residual_b,i)`.
   */
  residual: number;
  /**
   * Sector label (mirrors [`FiPositionSnapshot::sector`]).
   */
  sector: string;
  /**
   * Sum of the five effects — the sector's contribution to active return.
   */
  total_active: number;
}
/**
 * Dated source observations retained to check a persisted single-period result.
 */
export interface FiAttributionSource {
  /**
   * Benchmark holdings and observed realized returns.
   */
  benchmark: FiPositionSnapshot[];
  /**
   * Common dated reporting basis and sector axis.
   */
  config: FiAttributionConfig;
  /**
   * Portfolio holdings and observed realized returns.
   */
  portfolio: FiPositionSnapshot[];
}
/**
 * Opening holding and realized period return for one position.
 */
export interface FiPositionSnapshot {
  /**
   * Opening annual cash coupon income in the same currency as the positive mark.
   */
  annual_coupon: Money;
  /**
   * Position identifier unique on its side of the report.
   */
  id: string;
  /**
   * Positive magnitude of the opening market value in reporting currency.
   */
  opening_market_value: Money;
  /**
   * Sector label on the declared sector axis.
   */
  sector: string;
  /**
   * Qualified settlement Z-spread experiment. Omit for an inapplicable leg.
   */
  spread?: FiQuoteLeg | null;
  /**
   * Realized total return over the request interval on the declared basis, in decimals.
   */
  total_return: number;
  /**
   * Opening-selected Treasury or government tenor experiment. Omit for an inapplicable leg.
   */
  treasury?: FiQuoteLeg | null;
  /**
   * Exact signed fraction of net opening capital, summing to one per side.
   */
  weight: DecimalWire;
}
/**
 * Matched observations and opening normalized price sensitivity for one Campisi leg.
 */
export interface FiQuoteLeg {
  /**
   * Closing level under the opening experiment's unchanged definition.
   */
  closing: FiQuote;
  /**
   * Opening normalized sensitivity per decimal annual yield or spread change, in years.
   */
  duration: number;
  /**
   * Opening level of the relevant yield or spread experiment.
   */
  opening: FiQuote;
  /**
   * Stable matching basis of the shock used to measure opening duration.
   */
  sensitivity_basis: string;
}
/**
 * Observation used to identify an opening or closing yield or spread quote.
 */
export interface FiQuote {
  /**
   * Identifier of the quote experiment including the qualified curve, tenor or claim,
   * clock, compounding, and settlement convention.
   */
  basis: string;
  /**
   * Absolute annual decimal yield or spread observed on the request's endpoint date.
   */
  rate: number;
}
/**
 * Multi-period Carino-linked Campisi attribution.
 */
export interface FiCarinoLinkedResult {
  /**
   * Independently compounded active return, computed before projecting the two side returns.
   */
  active_return_compounded: number;
  /**
   * Geometrically compounded benchmark return.
   */
  benchmark_return_compounded: number;
  /**
   * Sum of linked active carry effects.
   */
  linked_active_carry: number;
  /**
   * Sum of linked active spread effects.
   */
  linked_active_spread: number;
  /**
   * Sum of linked active treasury effects.
   */
  linked_active_treasury: number;
  /**
   * Sum of linked allocation effects.
   */
  linked_allocation: number;
  /**
   * Sum of linked residual effects.
   */
  linked_residual: number;
  /**
   * Per-sector linked effects; their grand total reconstructs the
   * compounded active return exactly.
   */
  linked_sectors: FiLinkedSectorEffect[];
  /**
   * Per-period single-period results, in chronological order.
   */
  periods: FiAttributionResult[];
  /**
   * Geometrically compounded portfolio return `∏(1 + r_p,t) − 1`.
   */
  portfolio_return_compounded: number;
}
/**
 * Carino-linked per-sector FI effects summed across periods.
 */
export interface FiLinkedSectorEffect {
  /**
   * Linked active carry effect.
   */
  active_carry: number;
  /**
   * Linked active spread effect.
   */
  active_spread: number;
  /**
   * Linked active treasury effect.
   */
  active_treasury: number;
  /**
   * Linked allocation effect.
   */
  allocation: number;
  /**
   * Linked residual effect.
   */
  residual: number;
  /**
   * Sector label.
   */
  sector: string;
  /**
   * Sum of the five linked effects.
   */
  total_active: number;
  [k: string]: unknown;
}
/**
 * Position reported outside the admitted ordinary delta grids.
 */
export interface FrtbUnmappedPosition {
  /**
   * Original position identifier in the portfolio.
   */
  position_id: Id;
  /**
   * Classification of why this position supplies no rows.
   */
  reason: OrdinaryDeltaStatus;
  [k: string]: unknown;
}
/**
 * Detailed attribution for FX rate changes.
 *
 * Provides per-currency-pair breakdown.
 */
export interface FxAttribution {
  /**
   * P&L by (from_currency, to_currency) pair, serialized with
   * `"{FROM}/{TO}"` keys (e.g. `"EUR/USD"`).
   */
  by_pair?: {
    [k: string]: Money;
  };
  [k: string]: unknown;
}
/**
 * FX pair identifier using base/quote currency ordering.
 */
export interface FxPair {
  /**
   * Base currency (numerator).
   */
  base: Currency;
  /**
   * Quote currency (denominator).
   */
  quote: Currency;
}
/**
 * Ordinary GIRR regulatory inputs and their signed position-level quote reprices.
 */
export interface GirrQuoteDelta {
  /**
   * Valuation date held fixed across all reprices.
   */
  as_of: DateWire;
  /**
   * Content fingerprint of the center market, including its calibration evidence.
   */
  market_hash: string;
  /**
   * Identifier of the trading book whose positions and sign were priced.
   */
  portfolio_id: string;
  /**
   * Content fingerprint of the chosen pricing configuration.
   */
  pricing_hash: string;
  /**
   * Position-level signed differences in input target order.
   */
  quote_risk: GirrQuoteRisk[];
  /**
   * Aggregation inputs for the ordinary yield-curve component of GIRR.
   */
  sensitivities: FrtbSensitivities;
  [k: string]: unknown;
}
/**
 * Signed FRTB GIRR contributions for one qualified quote and their position reprices.
 */
export interface GirrQuoteRisk {
  /**
   * Position basis and signed contributions before aggregation.
   */
  positions: RegulatoryQuoteReprice[];
  /**
   * Exact regulatory target and source binding for every included reprice.
   */
  target: GirrQuoteTarget;
  [k: string]: unknown;
}
/**
 * Source and grouping for one qualified ordinary GIRR delta vertex.
 */
export interface GirrQuoteTarget {
  /**
   * Recorded quote ID and exact contractual pillar of the target source.
   */
  quote: CalibrationQuoteCoordinate;
  /**
   * Risk currency used to bucket the factor, independent of PV currency.
   */
  risk_currency: Currency;
  /**
   * Exact grouping ID for this yield curve, preserving the regulated subcurve.
   */
  risk_curve_id: Id;
  /**
   * Curve representation, roles, and dependency replay basis.
   */
  source: GirrQuoteSource;
  /**
   * Qualified regulatory vertex, matching an admitted ordinary GIRR label.
   */
  vertex: string;
}
/**
 * Single-period hierarchical grid attribution result.
 *
 * This type is *input-reachable*: multi-period linking (Task 5) consumes a
 * slice of these, and the Python/WASM bindings deserialize them from JSON.
 * It therefore denies unknown fields, like the other inbound types in this
 * module, so a misspelled or stale key fails closed instead of being
 * silently dropped.
 */
export interface GridAttributionResult {
  /**
   * Active return `r^P − r^B`.
   */
  active_return: number;
  /**
   * Benchmark total return `r^B = Σ_t x_t^B r_t^B`.
   */
  benchmark_return: number;
  /**
   * Per-cell curve effects, in first-appearance order.
   */
  curve_effects: GridCellEffect[];
  /**
   * Portfolio total return `r^P = Σ_t x_t^P r_t^P`.
   */
  portfolio_return: number;
  /**
   * Per-(cell, sector) allocation and selection effects, in first-appearance order
   * (cells, then sectors within each cell).
   */
  sector_effects: GridSectorEffect[];
  /**
   * Sum of the curve effects.
   */
  total_curve: number;
  /**
   * Sum of the sector allocation effects.
   */
  total_sector: number;
  /**
   * Sum of the selection effects.
   */
  total_selection: number;
}
/**
 * Per-cell curve (duration-cell positioning) effect.
 */
export interface GridCellEffect {
  /**
   * Benchmark cell return, `r_t^B`. For a cell absent from the benchmark
   * this is the out-of-benchmark fallback (`r_t^P`); see the module docs.
   */
  benchmark_cell_return: number;
  /**
   * Benchmark net weight in the cell, `x_t^B`.
   */
  benchmark_weight: number;
  /**
   * Duration-cell label.
   */
  cell: string;
  /**
   * Curve effect `(x_t^P − x_t^B)(r_t^B − r^B)`.
   */
  curve_effect: number;
  /**
   * Portfolio net weight in the cell, `x_t^P`.
   */
  portfolio_weight: number;
}
/**
 * Allocation and selection effects for one (cell, sector).
 */
export interface GridSectorEffect {
  /**
   * Allocation effect `x_t^P (z_st^P − z_st^B)(r_st^B − r_t^B)`.
   */
  allocation_effect: number;
  /**
   * Duration-cell label.
   */
  cell: string;
  /**
   * Sector label within the cell.
   */
  sector: string;
  /**
   * Selection effect `y_st^P (r_st^P − r_st^B)`.
   */
  selection_effect: number;
}
/**
 * Multi-period Carino-linked hierarchical grid attribution.
 */
export interface GridCarinoLinkedResult {
  /**
   * Geometrically compounded benchmark return, `∏_t (1 + r_b,t) − 1`.
   */
  benchmark_return_compounded: number;
  /**
   * Sum of per-period Carino-scaled curve effects.
   *
   * `linked_curve + linked_sector + linked_selection` reconstructs
   * `portfolio_return_compounded − benchmark_return_compounded` exactly.
   */
  linked_curve: number;
  /**
   * Sum of per-period Carino-scaled sector allocation effects.
   */
  linked_sector: number;
  /**
   * Sum of per-period Carino-scaled selection effects.
   */
  linked_selection: number;
  /**
   * Per-period single-period grid attribution results, in chronological
   * order.
   */
  periods: GridAttributionResult[];
  /**
   * Geometrically compounded portfolio return, `∏_t (1 + r_p,t) − 1`.
   */
  portfolio_return_compounded: number;
  [k: string]: unknown;
}
/**
 * One position (or pre-aggregated bucket) in a duration-cell x sector grid, for one period and one side (portfolio or benchmark).
 */
export interface GridPosition {
  /**
   * Duration-cell label, such as `"5.0-5.5"` for a duration bucket.
   * Any string key is accepted independently of how cells were built.
   */
  cell: string;
  /**
   * Sector bucket label within the cell.
   */
  sector: string;
  /**
   * Realized total return for the period (decimal).
   */
  total_return: number;
  /**
   * Weight as a fraction of the whole side at period start (decimal).
   */
  weight: number;
}
/**
 * One-way IM collateral account after applying the CSA's allocated threshold.
 *
 * IM remains separate from VM. Segregation determines the custody requirement;
 * it does not discount gross model risk or allow the account to offset VM.
 */
export interface ImCollateralResult {
  /**
   * Existing nonnegative collateral balance in this one-way IM account.
   */
  current_collateral: Money;
  /**
   * Gross model IM after MPOR adjustment, before contractual thresholds.
   */
  gross_initial_margin: Money;
  /**
   * Target collateral balance, max(gross IM minus allocated CSA threshold, 0).
   */
  required_collateral: Money;
  /**
   * True requires separate custody with no reuse to satisfy VM obligations.
   */
  segregated: boolean;
  /**
   * Signed transfer: positive posts additional IM, negative returns excess.
   * Absolute transfers strictly below MTA are zero; equality triggers transfer.
   */
  transfer: Money;
}
/**
 * Detailed attribution for inflation curves.
 *
 * Provides per-curve breakdown with optional tenor detail for
 * term-structured inflation curves.
 */
export interface InflationCurvesAttribution {
  /**
   * P&L by curve ID.
   */
  by_curve: {
    [k: string]: Money;
  };
  /**
   * P&L by (curve_id, tenor) for term-structured inflation curves,
   * serialized with `"{curve_id}|{tenor}"` keys.
   */
  by_tenor?: {
    [k: string]: Money;
  } | null;
  [k: string]: unknown;
}
/**
 * One unique, content-addressed instrument artifact.
 */
export interface InstrumentArtifact {
  /**
   * Immutable producer revision ID or content-addressed artifact ID.
   */
  artifact_id: string;
  /**
   * Optional claimed canonical digest, verified before decoding.
   */
  content_hash?: string | null;
  /**
   * Optional producer dependency claim, checked against runtime extraction.
   */
  dependencies?: MarketDependencies | null;
  /**
   * Full typed, strict instrument envelope.
   */
  envelope: valuations.InstrumentEnvelope;
}
/**
 * Unified dependency container for instrument market data requirements.
 */
export interface MarketDependencies {
  /**
   * Credit-index aggregates resolved through `MarketContext::get_credit_index`.
   *
   * These identifiers are distinct from direct hazard-curve IDs because a
   * credit index also carries base correlation and optional issuer curves.
   */
  credit_index_ids?: Id[];
  /**
   * Curve dependencies grouped by type.
   */
  curves: InstrumentCurves;
  /**
   * FX pairs required for pricing (spot matrices).
   */
  fx_pairs: FxPair[];
  /**
   * Scalar market-value identifiers resolved through `MarketContext::get_price`.
   *
   * This includes tradable spots and non-price unitless scalars such as
   * continuous dividend yields. [`Self::series_ids`] is reserved for
   * `MarketContext::get_series` dependencies.
   */
  market_scalar_ids: string[];
  /**
   * Scalar time series identifiers (e.g., OHLC price series for realized variance).
   */
  series_ids: string[];
  /**
   * Typed volatility dependencies in deterministic insertion order.
   */
  volatility_dependencies: VolatilityDependency[];
}
/**
 * Collection of curves used by an instrument, categorized by market role.
 */
export interface InstrumentCurves {
  /**
   * Credit/hazard curves used by the instrument.
   */
  credit_curves: Id[];
  /**
   * Discount curves used by the instrument (including primary and foreign).
   */
  discount_curves: Id[];
  /**
   * Forward/projection curves used by the instrument.
   */
  forward_curves: Id[];
  /**
   * Inflation curves or published inflation indices used by the instrument.
   */
  inflation_curves: Id[];
}
/**
 * A volatility-surface dependency with the context needed for diagnostics.
 */
export interface VolatilityDependency {
  /**
   * Optional contractual strike used by local volatility diagnostics.
   */
  reference_strike?: number | null;
  /**
   * Optional market-scalar id of the underlying spot paired with the surface.
   */
  spot_id?: Id | null;
  /**
   * Volatility surface identifier.
   */
  vol_surface_id: Id;
}
/**
 * Result of geometrically linking sub-period returns.
 */
export interface LinkedReturn {
  /**
   * Annualised return assuming the supplied `horizon_years` covers
   * the full sequence of periods; equal to `cumulative` when
   * `is_annualised` is false.
   */
  annualised: number;
  /**
   * Cumulative return over the full horizon: `Π(1 + r_i) − 1`.
   */
  cumulative: number;
  /**
   * Whether `annualised` was annualised: true when `horizon_years` is at
   * least one year. Shorter (or non-positive) horizons are reported
   * cumulatively per GIPS 2020, so `annualised` then mirrors `cumulative`.
   */
  is_annualised: boolean;
  /**
   * Number of sub-periods linked.
   */
  num_periods: number;
  [k: string]: unknown;
}
/**
 * Nanoseconds spent in each sequential materialization phase.
 *
 * Native values retain `std::time::Instant` precision. On WASM, values are
 * derived from the host's monotonic `performance.now()` clock and rounded to
 * nanoseconds, so their effective precision remains host-defined and a phase
 * shorter than the host clock resolution may legitimately report zero.
 */
export interface MaterializationPhases {
  /**
   * Ordered runtime position construction time.
   */
  build_positions: number;
  /**
   * Unique instrument decoding and dependency extraction time.
   */
  decode_instruments: number;
  /**
   * Portfolio index rebuilding and final invariant validation time.
   */
  index_build: number;
  /**
   * Outer bundle parsing time.
   */
  parse: number;
  /**
   * Post-parse count-limit, contract, reference, dependency-shape, and
   * content-hash validation time.
   */
  validate_versions: number;
}
/**
 * Outcome metadata for one successful portfolio materialization.
 */
export interface MaterializationReport {
  /**
   * Number of unique artifacts served from the shared decode cache.
   */
  cache_hits: number;
  /**
   * Sum of normalized market-dependency keys over unique artifacts.
   */
  dependencies: number;
  /**
   * Number of encoded bytes in the input bundle.
   */
  input_bytes: number;
  /**
   * Sequential phase timings in nanoseconds.
   */
  phase_nanos: MaterializationPhases;
  /**
   * Number of ordered positions materialized.
   */
  positions: number;
  /**
   * Bounded non-fatal diagnostics retained during loading.
   */
  report: ValidationReport;
  /**
   * Whether the host supplied a monotonic clock for every phase.
   *
   * When false, unavailable phase values are represented as zero in
   * `phase_nanos` and must not be interpreted as measured durations.
   */
  timing_available: boolean;
  /**
   * Number of unique instrument artifacts in the input bundle.
   */
  unique_instruments: number;
}
/**
 * Bounded collection of diagnostics produced by a validation operation.
 */
export interface ValidationReport {
  /**
   * Individual findings retained up to the configured diagnostic limit.
   */
  diagnostics: Diagnostic[];
  /**
   * Whether one or more additional findings were omitted due to the limit.
   *
   * A truncated report with no retained diagnostics is treated as fatal
   * because the wire format cannot distinguish omitted warnings from errors.
   */
  truncated: boolean;
}
export interface PercentageMaterializedPositionWire {
  /**
   * Identifier of the compiled artifact the instrument was resolved from.
   */
  artifact_id: string;
  /**
   * Typed classification tags used for grouping and scenario selection.
   */
  attributes?: {
    [k: string]: AttributeValue;
  };
  /**
   * Legal entity or book the position belongs to, used for rollups.
   */
  entity_id: string;
  /**
   * Position identifier, unique within the materialized portfolio.
   */
  id: string;
  /**
   * Identifier of the instrument this position holds.
   */
  instrument_id: string;
  /**
   * Free-form metadata carried through unchanged; not interpreted here.
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Holding size expressed as a percentage of the referenced notional.
   */
  quantity: PercentageQuantityWire;
  /**
   * Unit discriminator; always `percentage` for this variant.
   */
  unit: PercentagePositionUnitWire;
}
export interface NonPercentageMaterializedPositionWire {
  /**
   * Identifier of the compiled artifact the instrument was resolved from.
   */
  artifact_id: string;
  /**
   * Typed classification tags used for grouping and scenario selection.
   */
  attributes?: {
    [k: string]: AttributeValue;
  };
  /**
   * Legal entity or book the position belongs to, used for rollups.
   */
  entity_id: string;
  /**
   * Position identifier, unique within the materialized portfolio.
   */
  id: string;
  /**
   * Identifier of the instrument this position holds.
   */
  instrument_id: string;
  /**
   * Free-form metadata carried through unchanged; not interpreted here.
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Holding size in the unit named by `unit`. Negative values are short
   * positions.
   */
  quantity: number;
  /**
   * Unit `quantity` is expressed in, such as notional, shares, or contracts.
   */
  unit: NonPercentagePositionUnitWire;
}
/**
 * Producer and compiler version stamps for reproducibility.
 */
export interface MaterializerInfo {
  /**
   * Optional version of the artifact compiler used by the producer.
   */
  compiler_version?: string | null;
  /**
   * Finstack version targeted by the compiled artifacts.
   */
  finstack_version: string;
  /**
   * Stable producer implementation name.
   */
  producer: string;
  /**
   * Version of the producer that assembled the bundle.
   */
  producer_version: string;
}
/**
 * An isolated risk calculation failed after the canonical model admitted PV.
 *
 * The failed batch publishes none of its measures. Values already supplied
 * by the base pricer remain in [`ValuationResult::measures`].
 */
export interface MetricFailure {
  /**
   * Typed error category, including the cause of a failed dependency.
   */
  cause: ErrorKind;
  /**
   * Diagnostic from the selected pricer and the failing calculation.
   */
  message: string;
  /**
   * Calculator or dependency that failed, absent for a batch-wide failure.
   */
  metric_id?: MetricId | null;
  /**
   * Other requested keys withheld atomically, in original request order.
   */
  withheld_metrics: MetricId[];
}
/**
 * One decoded portfolio risk coordinate with basis, coverage and per-entity totals.
 */
export interface MetricSeriesEntry {
  /**
   * Owner-declared financial basis of the contributions.
   */
  basis: MetricBasis;
  /**
   * Per-entity sums on the same financial basis, in holding order.
   */
  by_entity: {
    [k: string]: number;
  };
  /**
   * True when the full metric key has one complete, unambiguous total.
   */
  complete: boolean;
  /**
   * Decoded key components after the base metric, e.g. `["USD-OIS", "10y"]`
   * for `bucketed_dv01::USD-OIS::10y`.
   */
  components: string[];
  /**
   * Reporting currency for monetary values, absent for factor quantities.
   */
  currency?: Currency | null;
  /**
   * Holdings whose missing contributions prevent complete coverage.
   */
  missing_positions: Id[];
  /**
   * Calendar-day horizon for theta, absent for non-period measures.
   */
  theta_period_days?: number | null;
  /**
   * Signed portfolio sum on this series point's reported basis.
   */
  total: number;
  [k: string]: unknown;
}
/**
 * Detailed attribution for model-specific parameters.
 *
 * Extensible structure for instrument-specific model parameters
 * (prepayment speeds, default rates, recovery rates, etc.).
 */
export interface ModelParamsAttribution {
  /**
   * Conversion ratio changes (for convertible bonds).
   */
  conversion_ratio?: Money | null;
  /**
   * Default rate changes (for structured credit).
   */
  default_rate?: Money | null;
  /**
   * Other model-specific parameters.
   */
  other?: {
    [k: string]: Money;
  };
  /**
   * Prepayment speed changes (for MBS/ABS).
   */
  prepayment?: Money | null;
  /**
   * Recovery rate changes (for credit instruments).
   */
  recovery_rate?: Money | null;
  [k: string]: unknown;
}
/**
 * Margin results for a single netting set.
 */
export interface NettingSetMargin {
  as_of: DateWire;
  csa_id?: string | null;
  degraded_position_ids?: Id[];
  im_breakdown: {
    [k: string]: Money;
  };
  im_methodology: ImMethodology;
  initial_margin: Money;
  is_approximate: boolean;
  netting_set_id: NettingSetId;
  position_count: number;
  sensitivities?: SimmSensitivitiesJson | null;
  total_margin: Money;
  variation_margin: Money;
  [k: string]: unknown;
}
/**
 * JSON-friendly representation of [`SimmSensitivities`].
 *
 * Tuple-keyed maps cannot be represented directly as JSON object keys, so this
 * DTO stores each bucket as an array of tuples. It is the canonical JSON shape
 * used by language bindings and examples.
 */
export interface SimmSensitivitiesJson {
  /**
   * Base currency for the sensitivities.
   */
  base_currency: Currency;
  /**
   * Commodity delta buckets as `(bucket, amount)`.
   */
  commodity_delta?: [string, number][];
  /**
   * Commodity vega buckets as `(bucket, amount)`.
   */
  commodity_vega?: [string, number][];
  /**
   * Credit non-qualifying delta buckets as `(name, tenor, amount)`.
   */
  credit_non_qualifying_delta?: [string, string, number][];
  /**
   * Credit non-qualifying vega buckets as `(name, tenor, amount)`.
   */
  credit_non_qualifying_vega?: [string, string, number][];
  /**
   * Credit qualifying deltas as `(sector, name, tenor, amount)`.
   */
  credit_qualifying_delta?: [SimmCreditSector, string, string, number][];
  /**
   * Credit qualifying vegas as `(sector, name, tenor, amount)`.
   */
  credit_qualifying_vega?: [SimmCreditSector, string, string, number][];
  /**
   * Expiry-resolved volatility-weighted vega inputs before curvature scaling.
   */
  curvature?: SimmCurvatureSensitivity[];
  /**
   * Equity delta buckets as `(underlier, amount)`.
   */
  equity_delta?: [string, number][];
  /**
   * Equity vega buckets as `(underlier, amount)`.
   */
  equity_vega?: [string, number][];
  /**
   * FX delta buckets as `(currency, amount)`.
   */
  fx_delta?: [Currency, number][];
  /**
   * FX vega buckets as `(ccy1, ccy2, amount)`.
   */
  fx_vega?: [Currency, Currency, number][];
  /**
   * Interest-rate delta buckets as `(currency, tenor, amount)`.
   */
  ir_delta?: [Currency, string, number][];
  /**
   * Interest-rate vega buckets as `(currency, tenor, amount)`.
   */
  ir_vega?: [Currency, string, number][];
}
/**
 * One volatility-weighted vega input before SIMM curvature scaling.
 *
 * The amount is `sigma * dPV/dsigma` in the sensitivity container's base
 * currency, before HVR, vega risk weights or concentration. For equity, FX
 * and commodity, `sigma` is the paragraph 10(b) prescribed volatility proxy;
 * for rates and credit it is the matching quoted ATM volatility. Preserve
 * separate expiries until `SF(t) = 0.5 * min(1, 14/t_days)` has been applied.
 */
export interface SimmCurvatureSensitivity {
  /**
   * Currency code for IR, credit sector for qualifying credit, numeric
   * commodity bucket, `fx` for FX, or `residual` for equity/non-qualifying credit.
   */
  bucket: string;
  /**
   * Option-expiry tenor from [`SIMM_TENORS`]. Two weeks means 14 calendar
   * days; months use 365/12 days and years use 365 days.
   */
  expiry_tenor: string;
  /**
   * IR subcurve name, credit issuer, equity underlier, commodity name,
   * or an FX currency pair such as `EUR/USD`; must be nonempty.
   */
  factor: string;
  /**
   * SIMM risk class selecting the prescribed bucket and correlation rules.
   */
  risk_class: SimmRiskClass;
  /**
   * IR or credit risk-factor tenor. Required for IR and credit; absent for
   * equity, commodity and FX. This is distinct from the option expiry.
   */
  risk_tenor?: string | null;
  /**
   * Signed base-currency `sigma * dPV/dsigma` before SF, HVR, VRW or concentration.
   */
  volatility_weighted_vega: number;
}
/**
 * Complete P&L attribution result for a single instrument.
 *
 * Decomposes total P&L into constituent factors with optional detailed
 * breakdowns by curve, tenor, FX pair, etc.
 */
export interface PnlAttribution {
  /**
   * Carry P&L (theta + accruals).
   */
  carry: Money;
  /**
   * Detailed carry decomposition (theta + roll-down).
   */
  carry_detail?: CarryDetail | null;
  /**
   * Detailed correlations attribution (by curve).
   */
  correlations_detail?: CorrelationsAttribution | null;
  /**
   * Base correlation curves P&L.
   */
  correlations_pnl: Money;
  /**
   * Optional credit-factor-hierarchy decomposition of carry.
   *
   * Populated only when an `AttributionSpec.credit_factor_model` was
   * supplied.
   */
  credit_carry_decomposition?: CreditCarryDecomposition | null;
  /**
   * Credit hazard curves P&L.
   */
  credit_curves_pnl: Money;
  /**
   * Detailed credit curves attribution (by curve and tenor).
   */
  credit_detail?: CreditCurvesAttribution | null;
  /**
   * Optional credit-factor-hierarchy decomposition of `credit_curves_pnl`.
   *
   * Populated only when an `AttributionSpec.credit_factor_model` was supplied
   * to the attribution call. When present, this is purely additive detail —
   * `credit_curves_pnl` itself is unchanged.
   */
  credit_factor_detail?: CreditFactorAttribution | null;
  /**
   * Detailed cross-factor attribution (by factor-pair label).
   */
  cross_factor_detail?: CrossFactorDetail | null;
  /**
   * Cross-factor interaction P&L (rates×credit, spot×vol, FX×rates, etc.).
   *
   * Stored as the **additive contribution to the attributed sum**: for the
   * parallel method this is the negated mixed second difference
   * `V(a@T₀) + V(b@T₀) − V(all-T₁) − V(ab@T₀)` summed over factor pairs,
   * so that extracting cross terms drives the residual toward zero; for
   * the metrics-based method it is the Taylor cross-gamma term, which is
   * additive by construction. A positive value means factor co-movement
   * added P&L beyond the sum of the isolated factor effects.
   */
  cross_factor_pnl: Money;
  /**
   * Detailed FX attribution (by currency pair).
   */
  fx_detail?: FxAttribution | null;
  /**
   * FX rate changes P&L — the **pricing-impact** component of FX moves on
   * cross-currency instruments (the FX matrix feeding into the instrument's
   * own pricer). For pure single-currency instruments this is zero.
   */
  fx_pnl: Money;
  /**
   * FX translation P&L — the **reporting-currency** component of FX moves.
   *
   * Populated only when the attribution call passed an explicit
   * `target_currency` that differs from the instrument's native pricing currency
   * (`val_t1.currency()`). In that case the native-currency P&L is
   * translated into `target_currency` using `market_t0`'s FX at T₀ and
   * `market_t1`'s FX at T₁; the difference between those two translated
   * totals lands here.
   *
   * For attribution calls that report in native currency (the default —
   * `target_currency = None`), this is always zero in the `total_pnl` currency.
   *
   * The field is always constructed in the same currency as `total_pnl`.
   */
  fx_translation_pnl: Money;
  /**
   * Inflation curves P&L.
   */
  inflation_curves_pnl: Money;
  /**
   * Detailed inflation curves attribution (by curve, optional tenor).
   */
  inflation_detail?: InflationCurvesAttribution | null;
  /**
   * Pure mark-to-market change: `val_t1 − val_t0` with **no** intra-period
   * cashflow adjustment.
   *
   * Separates the raw user-input price change from
   * the total-return view stamped on `total_pnl`. When the attribution path
   * added period economic cash to `total_pnl` (the standard total-return convention
   * in parallel / waterfall / taylor attribution), this field still reports
   * the raw `val_t1 − val_t0` so a downstream consumer that computed their
   * own total from the underlying valuations can reconcile cleanly.
   *
   * Attribution paths that cannot provide the raw mark-to-market change use
   * `None`.
   */
  mark_to_market_pnl?: Money | null;
  /**
   * Market scalars P&L.
   */
  market_scalars_pnl: Money;
  /**
   * Attribution metadata.
   */
  meta: AttributionMeta;
  /**
   * Detailed model parameters attribution.
   */
  model_params_detail?: ModelParamsAttribution | null;
  /**
   * Model parameters P&L.
   */
  model_params_pnl: Money;
  /**
   * Present value at T₀ on the T₀ market: the opening endpoint of the
   * attribution, in the `total_pnl` currency.
   *
   * `mark_to_market_pnl == pv_t1 − pv_t0`, and `total_pnl` adds the period
   * cash receipts the method documents. After a target-currency
   * translation this is the opening value converted at T₀ FX.
   *
   * Absent when the result was not produced from two endpoint valuations in
   * the `total_pnl` currency: a bare [`Self::new`] result, a payload
   * written before this field existed, or an opening value quoted in a
   * different currency from the closing value.
   */
  pv_t0?: Money | null;
  /**
   * Present value at T₁ on the T₁ market: the closing endpoint of the
   * attribution, in the `total_pnl` currency.
   *
   * After a target-currency translation this is the closing value
   * converted at T₁ FX. Absent under the same conditions as
   * [`Self::pv_t0`].
   */
  pv_t1?: Money | null;
  /**
   * Interest rate curves P&L.
   */
  rates_curves_pnl: Money;
  /**
   * Detailed rates curves attribution (by curve and tenor).
   */
  rates_detail?: RatesCurvesAttribution | null;
  /**
   * Residual P&L (total - sum of attributed factors).
   */
  residual: Money;
  /**
   * True if residual computation encountered non-finite (NaN/Inf) inputs,
   * or if any factor P&L value is non-finite. When `true`, `residual` and
   * `meta.residual_pct` are not meaningful and downstream callers should
   * treat the attribution as invalid.
   */
  result_invalid: boolean;
  /**
   * Detailed market scalars attribution.
   */
  scalars_detail?: ScalarsAttribution | null;
  /**
   * The working behind each factor of a sensitivity-based attribution, in
   * the order computed: sensitivity, observed market move, first-order
   * P&L and second-order P&L (or the repriced value for factors isolated
   * by a reprice).
   *
   * Populated by the Taylor and metrics-based methods. Each factor bucket
   * equals the sum of `explained_pnl + gamma_pnl` over its rows, with two
   * metrics-based exceptions that have no rows: `carry` is read directly
   * from the T₀ carry metrics (see `carry_detail`), and `cross_factor_pnl`
   * is itemized by pair in `cross_factor_detail`. Empty for
   * the parallel and waterfall methods, for a composite aggregate, and for
   * payloads written before this field existed.
   */
  sensitivity_steps?: SensitivityStep[];
  /**
   * Total P&L *as reported by this attribution*.
   *
   * In the standard total-return convention (the default carry path uses
   * the internal total-return carry helper), this is
   * `(val_t1 − val_t0) + economic_cash_between(T0, T1)`. Cashflows received
   * during the period are added back so that
   * `total_pnl == carry + factor_sum + residual` holds: the `carry` field
   * includes income and principal receipts, and reconciliation against the user's
   * observed val_t1 − val_t0 must subtract the economic cash out of
   * `total_pnl` to recover the pure mark-to-market move.
   *
   * **For a raw mark-to-market view that excludes intra-period cashflows,
   * read [`Self::mark_to_market_pnl`].** That field, when present, is the
   * untouched `val_t1 − val_t0` and never absorbs cash receipts.
   */
  total_pnl: Money;
  /**
   * Detailed volatility attribution (by surface).
   */
  vol_detail?: VolAttribution | null;
  /**
   * Implied volatility changes P&L.
   */
  vol_pnl: Money;
  /**
   * Ordered repricing steps of a waterfall attribution: the running
   * present value before and after each factor, in the order applied.
   *
   * The step P&Ls chain from [`Self::pv_t0`] to the fully rolled value and
   * sum to `mark_to_market_pnl − residual`. After a target-currency
   * translation every step value is converted at T₁ FX, so the first
   * `pv_before` equals `pv_t0 + fx_translation_pnl`.
   *
   * Empty for every other method, for a composite aggregate, and for
   * payloads written before this field existed.
   */
  waterfall_steps?: WaterfallStep[];
}
/**
 * Detailed attribution for interest rate curves.
 *
 * Provides aggregate and per-curve/per-tenor breakdown for discount
 * and forward curves.
 */
export interface RatesCurvesAttribution {
  /**
   * P&L by curve ID.
   */
  by_curve: {
    [k: string]: Money;
  };
  /**
   * P&L by (curve_id, tenor), serialized with `"{curve_id}|{tenor}"` keys.
   */
  by_tenor?: {
    [k: string]: Money;
  };
  /**
   * Total discount curves P&L.
   */
  discount_total: Money;
  /**
   * Total forward curves P&L.
   */
  forward_total: Money;
  [k: string]: unknown;
}
/**
 * Detailed attribution for market scalars.
 *
 * Includes dividends, equity/commodity prices, inflation indices, etc.
 */
export interface ScalarsAttribution {
  /**
   * Commodity price changes.
   */
  commodity_prices?: {
    [k: string]: Money;
  };
  /**
   * Dividend changes by equity ID.
   */
  dividends?: {
    [k: string]: Money;
  };
  /**
   * Equity price changes.
   */
  equity_prices?: {
    [k: string]: Money;
  };
  /**
   * Inflation index changes.
   */
  inflation?: {
    [k: string]: Money;
  };
  [k: string]: unknown;
}
/**
 * The working behind one factor of a sensitivity-based (Taylor or
 * metrics-based) attribution.
 *
 * Rows are stored on [`crate::PnlAttribution::sensitivity_steps`] in the
 * order the method computed them. A row's contribution to its factor bucket
 * is `explained_pnl + gamma_pnl`. Exactly one of four shapes applies:
 *
 * - **Scalar** (`sensitivity` and `market_move` present, `buckets` empty):
 *   `explained_pnl = sensitivity × market_move`.
 * - **Key-rate** (`buckets` non-empty): `explained_pnl = Σ bucket
 *   sensitivity × bucket market_move`.
 * - **Second-order only** (`market_move` present, no `sensitivity`, no
 *   `buckets`): `explained_pnl` is zero and `gamma_pnl` is the second-order
 *   term the metrics-based method computed from the T₀ convexity / gamma
 *   metric of the supplied valuation and this `market_move`.
 * - **Repriced** (`repriced_pv` present): the factor was isolated by a full
 *   reprice instead of a sensitivity. For the Taylor `Theta` row
 *   `repriced_pv` is the value at the T₁ date on the T₀ market and
 *   `explained_pnl = (repriced_pv − pv_t0) + period cash receipts`. For every
 *   other repriced row `repriced_pv` is the T₁ value with that factor
 *   restored to its T₀ state and `explained_pnl = pv_t1 − repriced_pv`.
 *
 * When a sensitivity or move is not finite the working is omitted (the row
 * keeps only `factor`, `explained_pnl` and `gamma_pnl`), a note records it
 * and the attribution is flagged invalid.
 *
 * After a target-currency translation every amount on a row is converted at
 * T₁ FX, so these identities still hold with one substitution: in the
 * `Theta` identity `pv_t0 + fx_translation_pnl` stands in for `pv_t0`
 * (which is converted at T₀ FX).
 *
 * # Factor labels
 *
 * | Method | Labels | Bucket |
 * |---|---|---|
 * | Taylor | `Rates:{curve}`, `Forward:{curve}` | `rates_curves_pnl` |
 * | Taylor | `Credit:{curve}` | `credit_curves_pnl` |
 * | Taylor | `Vol:{surface}`, `Vol:scalars` | `vol_pnl` |
 * | Taylor | `Fx`, `Inflation`, `Correlations`, `MarketScalars`, `ModelParameters` | the bucket of the same name |
 * | Taylor | `Theta` | `carry` |
 * | Metrics-based | `Rates:{curve}`, `Rates`, `RatesConvexity` | `rates_curves_pnl` |
 * | Metrics-based | `Credit:{curve}`, `Credit`, `CreditGamma` | `credit_curves_pnl` |
 * | Metrics-based | `Vol`, `Volga` | `vol_pnl` |
 * | Metrics-based | `Fx`, `FxGamma` | `fx_pnl` |
 * | Metrics-based | `Spot`, `SpotGamma` | `market_scalars_pnl` |
 * | Metrics-based | `Inflation`, `InflationConvexity` | `inflation_curves_pnl` |
 * | Metrics-based | `ModelParameters` | `model_params_pnl` |
 *
 * A label without a curve id (`Rates`, `Credit`) is the aggregate fallback:
 * one parallel sensitivity times the average move across the instrument's
 * curves.
 */
export interface SensitivityStep {
  /**
   * Per-tenor sensitivities and moves for key-rate factors; empty
   * otherwise.
   */
  buckets?: SensitivityBucket[];
  /**
   * First-order (or fully repriced) P&L of this factor, in the attribution
   * currency.
   */
  explained_pnl: Money;
  /**
   * Factor label, including its market-data id where one applies
   * (`"Rates:USD-OIS"`, `"Credit:ACME-HZD"`, `"Vol:SPX"`, `"Fx"`,
   * `"Theta"`).
   */
  factor: string;
  /**
   * Second-order (gamma / convexity / volga) P&L of this factor, in the
   * attribution currency. Absent when no second-order term was computed.
   */
  gamma_pnl?: Money | null;
  /**
   * Observed T₀ → T₁ market move in `move_unit`. For a second-order-only
   * row this is the (averaged) move the convexity term was applied to.
   * Absent for key-rate and repriced rows.
   */
  market_move?: number | null;
  /**
   * Unit of `market_move` and of the sensitivity denominator: basis points
   * for rates, credit and inflation rows, volatility points
   * for volatility rows, percent for the metrics-based `Fx` row and price
   * units for `Spot` rows. Absent for repriced rows.
   */
  move_unit?: MoveUnit | null;
  /**
   * Repriced present value used to isolate this factor, in the attribution
   * currency. Absent for sensitivity rows.
   */
  repriced_pv?: Money | null;
  /**
   * Scalar sensitivity: currency amount per one `move_unit`. Absent for
   * key-rate and repriced rows.
   */
  sensitivity?: Money | null;
  [k: string]: unknown;
}
/**
 * One tenor bucket of a key-rate [`SensitivityStep`].
 *
 * The bucket's first-order P&L is `sensitivity × market_move`; the bucket
 * products of one step sum to that step's `explained_pnl`.
 */
export interface SensitivityBucket {
  /**
   * Observed T₀ → T₁ market move at this tenor, in the step's `move_unit`.
   */
  market_move: number;
  /**
   * Bucket sensitivity: currency amount per one unit of the step's
   * `move_unit` (per basis point for key-rate DV01 / CS01).
   */
  sensitivity: Money;
  /**
   * Bucket tenor in years from the T₀ curve base date.
   */
  tenor_years: number;
  [k: string]: unknown;
}
/**
 * Detailed attribution for implied volatility changes.
 *
 * Provides per-surface breakdown.
 */
export interface VolAttribution {
  /**
   * P&L by volatility surface ID.
   */
  by_surface: {
    [k: string]: Money;
  };
  [k: string]: unknown;
}
/**
 * One sequential repricing step of a waterfall attribution.
 *
 * Rows are stored on [`crate::PnlAttribution::waterfall_steps`] in the order
 * the waterfall applied them, so the present values chain:
 * `steps[0].pv_before` is the opening value, each `pv_after` is the next
 * row's `pv_before`, and the last `pv_after` is the value with every listed
 * factor moved to T₁.
 *
 * `step_pnl == pv_after − pv_before` for every row. The factor bucket on
 * [`crate::PnlAttribution`] equals `step_pnl`, except
 * [`AttributionFactor::Carry`]: the `carry` bucket is the carry row's
 * `step_pnl` plus the period cash receipts (`total_pnl −
 * mark_to_market_pnl`).
 *
 * A factor the instrument does not use is not repriced and appears with
 * `pv_after == pv_before`. When a credit-factor model replaces the single
 * credit step with a hierarchy cascade, the cascade is one
 * [`AttributionFactor::CreditCurves`] row spanning all of its sub-steps; the
 * per-level amounts are in `credit_factor_detail`.
 */
export interface WaterfallStep {
  /**
   * Factor moved from its T₀ state to its T₁ state in this step.
   */
  factor: AttributionFactor;
  /**
   * Running present value after this step, in the attribution currency.
   */
  pv_after: Money;
  /**
   * Running present value before this step, in the attribution currency.
   */
  pv_before: Money;
  /**
   * Zero-based position of this step in the applied factor order.
   */
  step_index: number;
  /**
   * P&L of this step, `pv_after − pv_before`, in the attribution currency.
   */
  step_pnl: Money;
  [k: string]: unknown;
}
/**
 * Portfolio-level P&L attribution result.
 *
 * Aggregates P&L attribution across all positions with currency conversion
 * to portfolio base currency.
 *
 * # FX Translation Effects
 *
 * For positions denominated in currencies other than the portfolio's base currency,
 * the attribution includes FX translation effects. The `total_pnl` field represents
 * the **all-in P&L** including both:
 *
 * 1. **Instrument-level P&L** converted to base currency at T₁ FX rates
 * 2. **FX translation P&L** from the revaluation of opening principal
 *
 * The decomposition is:
 *
 * ```text
 * total_pnl = sum(factor_pnl_at_T1_FX) + fx_translation_pnl + residual
 * ```
 *
 * Where each factor bucket (carry, rates, credit, vol, etc.) is converted to
 * base currency using the T₁ FX rate. This means the implicit FX translation
 * of the P&L *flow* (i.e., `PnL_native × (FX_T1 - FX_T0)`) is absorbed into
 * each factor bucket rather than isolated in `fx_translation_pnl`.
 *
 * `fx_translation_pnl` captures **only** the revaluation of the opening
 * principal:
 *
 * ```text
 * fx_translation_pnl = Val_T0_native × (FX_T1 - FX_T0)
 * ```
 *
 * This convention is consistent with systems that convert factor P&L at
 * closing rates and report principal revaluation separately.
 *
 * # Note on by_position Attribution
 *
 * The `by_position` map contains instrument-currency attribution before FX
 * translation effects are applied. To reconcile with `total_pnl`, apply the
 * FX rates and add the principal revaluation effect.
 *
 * # Conventions
 *
 * The portfolio-level aggregates are reported in portfolio base currency,
 * while `by_position` remains in each instrument's native currency so callers
 * can inspect raw instrument attribution before FX translation.
 */
export interface PortfolioAttribution {
  /**
   * Attribution by position in instrument-native currency.
   *
   * Note: These values are in each instrument's native currency and do not
   * include FX translation effects. Use the portfolio-level aggregates for
   * base-currency totals.
   */
  by_position: {
    [k: string]: PnlAttribution;
  };
  /**
   * Carry P&L (theta + accruals) in base currency.
   */
  carry: Money;
  /**
   * Base correlation curves P&L in base currency.
   */
  correlations_pnl: Money;
  /**
   * Credit hazard curves P&L in base currency.
   */
  credit_curves_pnl: Money;
  /**
   * Cross-factor interaction P&L in base currency.
   *
   * Aggregated from each position's native-currency `cross_factor_pnl`
   * after conversion to portfolio base currency.
   */
  cross_factor_pnl: Money;
  /**
   * FX rate changes P&L in base currency.
   *
   * This captures FX exposure within instruments (e.g., cross-currency swaps),
   * not the translation effect from converting instrument P&L to base currency.
   */
  fx_pnl: Money;
  /**
   * FX policy applied translating positions into the base currency
   * (factors at T1 FX, opening principal's FX move in
   * `fx_translation_pnl`). `None` when every position is in the base
   * currency.
   */
  fx_policy?: FxPolicyMeta | null;
  /**
   * FX translation P&L from revaluing opening principal to base currency.
   *
   * For cross-currency positions, this captures the effect of FX rate changes
   * on the T₀ position value:
   *
   * ```text
   * fx_translation_pnl = Val_T0_native × (FX_T1 - FX_T0)
   * ```
   *
   * Note: The implicit FX translation of each factor's P&L flow
   * (converting native-currency factor P&L at T₁ FX rather than T₀ FX) is
   * absorbed into the respective factor buckets (carry, rates, etc.) and is
   * **not** included here.
   *
   * This is separate from `fx_pnl` which captures FX exposure within instruments.
   */
  fx_translation_pnl: Money;
  /**
   * Inflation curves P&L in base currency.
   */
  inflation_curves_pnl: Money;
  /**
   * Market scalars P&L in base currency.
   */
  market_scalars_pnl: Money;
  /**
   * Model parameters P&L in base currency.
   */
  model_params_pnl: Money;
  /**
   * Diagnostic notes merged from the position attributions.
   */
  notes?: string[];
  /**
   * Interest rate curves P&L in base currency.
   */
  rates_curves_pnl: Money;
  /**
   * Residual P&L (unexplained) in base currency.
   */
  residual: Money;
  /**
   * True if any constituent position's attribution was flagged invalid
   * (for example, a non-finite factor sensitivity — see
   * [`PnlAttribution::result_invalid`]). When `true`, the portfolio
   * aggregates and [`PortfolioAttribution::reconciliation_check`] are not
   * trustworthy and must not be relied on for reporting.
   */
  result_invalid: boolean;
  /**
   * Total portfolio P&L in base currency.
   *
   * This is the **all-in P&L** that includes:
   * - All factor attributions converted to base currency at T₁ rates
   * - FX translation effects from opening principal revaluation
   *
   * Note: This differs from a simple sum of factor attributions because
   * cross-currency positions include FX translation P&L on the principal.
   */
  total_pnl: Money;
  /**
   * Implied volatility changes P&L in base currency.
   */
  vol_pnl: Money;
}
/**
 * One scaled portfolio cash settlement derived from an instrument schedule.
 *
 * The ladder is a cash view: only cash-settlement rows become events, so PIK
 * capitalization and default write-downs (noncash balance events) are not
 * exported as amounts (record CORE-CONVENTIONS-015 #11).
 */
export interface PortfolioCashflowEvent {
  /**
   * Accrual factor used to compute the event when available.
   */
  accrual_factor: number;
  /**
   * Position-scaled amount.
   */
  amount: Money;
  /**
   * Payment date.
   */
  date: DateWire;
  /**
   * Underlying instrument identifier.
   */
  instrument_id: string;
  /**
   * Underlying instrument type key.
   */
  instrument_type: InstrumentType;
  /**
   * Cashflow classification preserved from the instrument schedule.
   */
  kind: CFKind;
  /**
   * Position contributing the event.
   */
  position_id: Id;
  /**
   * Effective rate used to compute the event when available.
   */
  rate?: number | null;
  /**
   * Optional reset date for floating coupons.
   */
  reset_date?: DateWire | null;
  [k: string]: unknown;
}
/**
 * Per-position cashflow summary, including empty-schedule intent metadata.
 */
export interface PortfolioCashflowPositionSummary {
  /**
   * Number of emitted cash-settlement events after schedule construction.
   */
  event_count: number;
  /**
   * Underlying instrument identifier.
   */
  instrument_id: string;
  /**
   * Underlying instrument type key.
   */
  instrument_type: InstrumentType;
  /**
   * Position identifier.
   */
  position_id: Id;
  /**
   * Schedule representation carried by the instrument.
   */
  representation: CashflowRepresentation;
  [k: string]: unknown;
}
/**
 * Rich portfolio cashflow ladder preserving event classifications.
 */
export interface PortfolioCashflows {
  /**
   * Aggregated totals by date, currency, and `CFKind`.
   */
  by_date: {
    [k: string]: {
      [k: string]: {
        [k: string]: Money;
      };
    };
  };
  /**
   * Per-position event drill-down keyed by position ID.
   */
  by_position: {
    [k: string]: PortfolioCashflowEvent[];
  };
  /**
   * Scaled cashflow events for all supported positions, sorted by payment date.
   */
  events: PortfolioCashflowEvent[];
  /**
   * FX policy applied by [`Self::collapse_to_base_by_date_kind`].
   *
   * Stamped so callers do not infer a spot-on-payment-date conversion from
   * [`finstack_quant_core::money::fx::FxConversionPolicy::CashflowDate`].
   */
  fx_collapse_policy: CashflowFxPolicy;
  /**
   * Extraction issues for unsupported instruments and provider failures.
   */
  issues: CashflowExtractionIssue[];
  /**
   * Per-position schedule metadata, including placeholder/no-residual intent.
   */
  position_summaries: {
    [k: string]: PortfolioCashflowPositionSummary;
  };
  [k: string]: unknown;
}
/**
 * Exact sources for ordinary portfolio GIRR yield and single-name CDS CSR delta.
 */
export interface PortfolioFrtbConfig {
  /**
   * Admitted single-name CDS issuer classifications and their original spread quotes.
   */
  csr_sources: CsrQuoteSource[];
  /**
   * One admitted rate quote coordinate per required ordinary GIRR vertex and curve role.
   */
  girr_targets: GirrQuoteTarget[];
}
/**
 * Qualified ordinary portfolio delta grids, evidence and position coverage.
 */
export interface PortfolioFrtbSensitivitiesResult {
  /**
   * Exact single-name spread reprices and the dated issuer classification.
   */
  csr: CsrQuoteDelta;
  /**
   * Exact rate reprices and the unchanged pricing and FX basis.
   */
  girr: GirrQuoteDelta;
  /**
   * Active positions considered for at least one supported ordinary delta family.
   */
  positions_mapped: number;
  /**
   * Positions with a delta family missing from this result, in portfolio
   * order: positions outside the workflow entirely, and admitted bonds whose
   * CSR delta has no source ([`OrdinaryDeltaStatus::MissingCsrBridge`];
   * these are also counted in `positions_mapped` for GIRR).
   */
  positions_unmapped: FrtbUnmappedPosition[];
  /**
   * Ordinary GIRR and non-securitisation CSR deltas in reporting currency per percentage point.
   */
  sensitivities: FrtbSensitivities;
  [k: string]: unknown;
}
/**
 * Portfolio fields shared by every materialized position.
 */
export interface PortfolioHeader {
  /**
   * Valuation date for the materialized portfolio.
   */
  as_of: DateWire;
  /**
   * Reporting currency used for portfolio aggregation.
   */
  base_currency: Currency;
  /**
   * Optional book hierarchy keyed by stable book IDs.
   */
  books?: {
    [k: string]: Book;
  };
  /**
   * Entities keyed by their stable IDs in deterministic order.
   */
  entities: {
    [k: string]: Entity;
  };
  /**
   * Stable portfolio identifier.
   */
  id: string;
  /**
   * Extension metadata retained as part of the persisted bundle.
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Optional human-readable portfolio name.
   */
  name?: string | null;
  /**
   * Portfolio-level grouping and classification tags.
   */
  tags?: {
    [k: string]: string;
  };
}
/**
 * Portfolio-wide margin calculation results.
 */
export interface PortfolioMarginResult {
  as_of: DateWire;
  base_currency: Currency;
  by_csa: {
    [k: string]: ImCollateralResult;
  };
  degraded_positions: DegradedPosition[];
  netting_sets: NettingSetMargin[];
  notes?: DegradedPosition[];
  positions_without_margin: number;
  total_im_transfer: Money;
  total_initial_margin: Money;
  total_margin: Money;
  total_positions: number;
  total_required_im_collateral: Money;
  total_segregated_im: Money;
  total_variation_margin: Money;
  [k: string]: unknown;
}
/**
 * Strict, versioned, content-addressed portfolio materialization bundle.
 */
export interface PortfolioMaterializationEnvelope {
  /**
   * Unique strict instrument envelopes referenced by positions.
   */
  instruments: InstrumentArtifact[];
  /**
   * Optional producer and compiler version provenance.
   */
  materializer?: MaterializerInfo | null;
  /**
   * Portfolio fields that do not contain runtime instrument trait objects.
   */
  portfolio: PortfolioHeader;
  /**
   * Positions in the order required by the reconstructed portfolio.
   */
  positions: MaterializedPosition[];
  /**
   * Exact materialization contract marker.
   */
  schema: PortfolioMaterializationSchema;
}
/**
 * Complete portfolio metrics results.
 *
 * Holds both aggregated metrics and per-position values returned
 * by `aggregate_metrics`.
 *
 * Only complete, unambiguous totals are exposed through the key-only
 * accessors. Inspect [`Self::subtotals`] for separate shock bases, theta
 * horizons and incomplete groups. A position with no applicable measure
 * does not contribute a zero or prevent a complete total.
 */
export interface PortfolioMetrics {
  /**
   * Aggregated metrics (summable only)
   */
  aggregated: {
    [k: string]: AggregatedMetric;
  };
  /**
   * Metrics by position with signed sizing and native currency context.
   *
   * Size-linear measures (sensitivities and the unqualified Greeks
   * `delta`, `gamma`, `vega`, ...) are position-sized: multiplied by the
   * position's signed quantity scale. Ratios and levels (`ytm`,
   * `duration`, prices) stay per unit.
   */
  by_position: {
    [k: string]: PositionMetrics;
  };
  /**
   * Positions with an admitted PV but a failed risk batch. Affected
   * sums are labeled with the actual missing positions in [`Self::subtotals`].
   */
  degraded_positions?: Id[];
  /**
   * Positions each requested metric was not computed for, because their
   * instrument type has no calculator for it, keyed by metric.
   *
   * Mirrored from every
   * [`PositionValue::inapplicable_metrics`](crate::valuation::PositionValue::inapplicable_metrics).
   * Such a position contributes nothing to that metric's total. That is
   * complete when the instrument truly has no such exposure, but not when it
   * does and simply lacks a calculator (a basket of bonds asked for `dv01`),
   * so a total should be read together with this list.
   */
  inapplicable_positions?: {
    [k: string]: Id[];
  };
  /**
   * Positions whose non-finite metric values were excluded from aggregation.
   *
   * Each entry records the position and metric that was skipped, allowing
   * callers to detect incomplete aggregation (analogous to
   * [`crate::valuation::PortfolioValuation::degraded_positions`]).
   */
  skipped_metrics?: SkippedMetric[];
  /**
   * Distinct financial bases or incomplete sums grouped by the original key.
   * A key appears here or in [`Self::aggregated`], never both. A group
   * requires at least one successful contribution, including an actual zero.
   */
  subtotals?: {
    [k: string]: AggregatedMetric[];
  };
  /**
   * Metric identifiers present in [`by_position`](Self::by_position) that
   * were not aggregated into a portfolio total because they are not
   * summable across positions (for example `ytm`, `duration`, or any
   * measure lacking a compatible owner declaration).
   *
   * Sorted and de-duplicated. The per-position values remain available in
   * `by_position` in their native currency.
   */
  unaggregated_metrics?: string[];
  [k: string]: unknown;
}
/**
 * Position-level metrics with explicit native currency context.
 */
export interface PositionMetrics {
  /**
   * Native currency for this position's valuation and non-summable metrics.
   */
  currency: Currency;
  /**
   * Producer metadata keyed by the complete factor coordinate.
   */
  metric_bases?: {
    [k: string]: MetricBasis;
  };
  /**
   * Failed calculator or dependency and the requested keys withheld with it.
   * Present even if this position published no measures.
   */
  metric_failure?: MetricFailure | null;
  /**
   * Metric values for the position: size-linear measures position-sized,
   * ratios and levels per unit.
   */
  metrics: {
    [k: string]: number;
  };
  /**
   * Measures whose signed native value is outside binary64 range.
   * Their converted value may still be representable in a monetary total.
   */
  unrepresentable_metrics?: MetricId[];
  [k: string]: unknown;
}
/**
 * A metric value that was excluded from portfolio aggregation because it was
 * non-finite (NaN or ±Inf).
 */
export interface SkippedMetric {
  /**
   * Metric identifier that was skipped.
   */
  metric_id: string;
  /**
   * Position that produced the non-finite value.
   */
  position_id: Id;
  /**
   * Non-finite value spelled `NaN`, `inf` or `-inf` so JSON preserves the diagnostic.
   */
  value: string;
  [k: string]: unknown;
}
/**
 * Canonical typed v1 output from portfolio optimization.
 */
export interface PortfolioOptimizationResult {
  /**
   * Names of the approximately binding constraints (slack ≈ 0), in slack
   * order; empty for an infeasible solve.
   */
  binding_constraints: string[];
  /**
   * Constraint slack values (positive = slack, zero ≈ binding); undefined
   * averages use the `"nan"` sentinel.
   *
   * Keyed by the constraint's label; an unlabeled metric bound reports as
   * `metric_bound[<index>]` (its index in the problem's constraint list),
   * the budget as `budget` and an unlabeled turnover cap as `turnover`.
   */
  constraint_slacks: {
    [k: string]: NonFiniteF64Wire;
  };
  /**
   * Pre‑trade weights (current portfolio state).
   */
  current_weights: {
    [k: string]: number;
  };
  /**
   * Positions whose pricing failed, so that their PV came from the PV-only
   * fallback and they reported no metrics: any metric the problem reads
   * entered as missing (see [`Self::missing_metric_positions`]). Only under
   * the `Zero` and `Exclude` policies; `Strict` fails instead.
   */
  degraded_positions?: Id[];
  /**
   * Implied target quantities for each position (units / face / notional).
   *
   * Reconstruction depends on the weighting scheme and is always written
   * in `Position::quantity` units (lots, shares, face multiplier, or
   * percentage points):
   * - `ValueWeight`: convert the target PV share through `pv_per_unit`
   *   (base PV per 1.0 of `scale_factor()`) and map scale back to quantity
   * - `NotionalWeight`: convert the target notional share through
   *   `|instrument.notional().amount()|` and map scale back to quantity
   * - `UnitScaling`: treat the optimized weight as a quantity multiplier of
   *   the existing position (the scheme admits no candidates)
   *
   * Held existing positions retain their exact current quantity under every
   * scheme, including positions with zero or negligible present value.
   */
  implied_quantities: {
    [k: string]: number;
  };
  /**
   * Optional user-supplied problem label.
   */
  label?: string | null;
  /**
   * Configuration and numerical provenance from the solve.
   */
  meta: ResultsMeta;
  /**
   * Positions missing an input the objective or a metric bound reads, in
   * decision order: under `Zero` the coefficient was filled with 0, under
   * `Exclude` the position was frozen at its current weight. A position on
   * [`Self::degraded_positions`] is listed here when it lacks such an input.
   */
  missing_metric_positions?: Id[];
  /**
   * Objective value at the solution.
   *
   * `NaN` when the solve is not feasible; non-finite values travel as the
   * string sentinels `"nan"`, `"inf"` and `"-inf"` so the result round-trips.
   */
  objective_value: NonFiniteF64Wire;
  /**
   * Optimal weights per position (for positions in the universe).
   * Non‑universe positions implicitly keep weight = current_weight.
   */
  optimal_weights: {
    [k: string]: number;
  };
  /**
   * Required numeric v1 marker.
   */
  schema_version: SchemaVersion;
  /**
   * Solver outcome; see [`OptimizationStatus::is_feasible`].
   */
  status: OptimizationStatus;
  /**
   * Executable trade list, largest absolute quantity change first.
   *
   * Covers existing positions and candidate additions whose weight change
   * is materially non-zero. Empty for an infeasible solve, which is not the
   * same as "nothing to trade"; check [`Self::is_feasible`] first.
   */
  trades: TradeSpec[];
  /**
   * Gross turnover (sum of absolute weight changes).
   *
   * `NaN` when the solve is not feasible — there is no solution, so "no
   * turnover" would be indistinguishable from "already optimal"; encoded
   * like `objective_value`.
   */
  turnover: NonFiniteF64Wire;
  /**
   * Weight changes (`optimal - current`).
   */
  weight_deltas: {
    [k: string]: number;
  };
}
/**
 * Trade specification for a single position.
 */
export interface TradeSpec {
  /**
   * Pre‑trade quantity.
   */
  current_quantity: number;
  /**
   * Pre‑trade weight.
   */
  current_weight: number;
  /**
   * Quantity change (`target - current`).
   */
  delta_quantity: number;
  /**
   * Buy / Sell / Hold classification from the sign of `delta_quantity`.
   */
  direction: TradeDirection;
  /**
   * Underlying instrument identifier (or candidate id).
   */
  instrument_id: string;
  /**
   * Position identifier in the optimized portfolio.
   */
  position_id: Id;
  /**
   * Post‑trade quantity.
   */
  target_quantity: number;
  /**
   * Post‑trade weight.
   */
  target_weight: number;
  /**
   * Trade type (existing, new position, close‑out).
   */
  trade_type: TradeType;
}
/**
 * JSON-serializable specification for a portfolio optimization problem.
 */
export interface PortfolioOptimizationSpec {
  /**
   * Constraints on the optimized portfolio. Without an explicit budget the
   * optimizer applies a sum-of-weights budget of one, except under
   * `unit_scaling` weighting, which requires an explicit budget; duplicate
   * explicit budgets are rejected.
   */
  constraints?: Constraint[];
  /**
   * Optional label for auditability.
   */
  label?: string | null;
  /**
   * Policy for handling positions missing required metrics.
   */
  missing_metric_policy?: MissingMetricPolicy;
  /**
   * Optimization objective.
   */
  objective: Objective;
  /**
   * Portfolio specification (same format as `value_portfolio`).
   */
  portfolio: PortfolioSpec;
  /**
   * Optional trade universe (tradeable/held filters and candidate
   * additions). `None` means every existing position is tradeable and no
   * candidates are considered.
   */
  trade_universe?: TradeUniverse | null;
  /**
   * How weights are defined.
   */
  weighting?: WeightingScheme;
}
/**
 * Serializable portfolio specification.
 *
 * This struct allows portfolios to be serialized and deserialized by storing
 * positions as `PositionSpec` rather than `Position` (which contains non-serializable
 * `Arc<dyn Instrument>`).
 */
export interface PortfolioSpec {
  /**
   * Valuation date
   */
  as_of: DateWire;
  /**
   * Base currency for aggregation
   */
  base_currency: Currency;
  /**
   * Optional hierarchical book organization
   */
  books?: {
    [k: string]: Book;
  };
  /**
   * Entities that own positions
   */
  entities: {
    [k: string]: Entity;
  };
  /**
   * Portfolio identifier
   */
  id: string;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Human-readable name
   */
  name?: string | null;
  /**
   * Positions as serializable specs
   */
  positions: PositionSpec[];
  /**
   * Portfolio-level tags
   */
  tags?: {
    [k: string]: string;
  };
}
/**
 * Serializable position specification (without `Arc<dyn Instrument>`).
 *
 * This struct allows positions to be serialized and deserialized by storing
 * the instrument definition as JSON rather than a trait object.
 */
export interface PositionSpec {
  /**
   * Position-level attributes for grouping, filtering, and constraints
   */
  attributes?: {
    [k: string]: AttributeValue;
  };
  /**
   * Optional book identifier
   */
  book_id?: Id | null;
  /**
   * Entity identifier
   */
  entity_id: Id;
  /**
   * Instrument identifier (for reference/lookup)
   */
  instrument_id: string;
  /**
   * Instrument definition for full serialization (optional)
   *
   * If `None`, the position can still be serialized but cannot be
   * reconstructed without an external instrument registry.
   */
  instrument_spec?: valuations.InstrumentJson | null;
  /**
   * Additional metadata
   */
  meta?: {
    [k: string]: unknown;
  };
  /**
   * Position identifier
   */
  position_id: Id;
  /**
   * Signed quantity. For [`PositionUnit::Notional`], a lot multiplier.
   */
  quantity: number;
  /**
   * Unit of measurement
   */
  unit: PositionUnit;
}
/**
 * Defines which instruments the optimizer can trade.
 *
 * The trade universe consists of:
 *
 * 1. **Tradeable positions**: existing portfolio positions that can be adjusted
 * 2. **Held positions**: existing positions locked at current weight and exact quantity
 * 3. **Candidate positions**: new instruments that could be added
 *
 * Serializes with serde; candidate instruments travel as their canonical
 * tagged JSON payload (see [`CandidatePosition`]).
 */
export interface TradeUniverse {
  /**
   * Whether candidates can receive negative weights (short selling).
   * Default: false (long‑only for new positions).
   */
  allow_short_candidates?: boolean;
  /**
   * Candidate instruments not currently in the portfolio.
   * These start with weight 0 and can be added by the optimizer. Their IDs
   * must be unique among candidates and absent from existing positions.
   */
  candidates?: CandidatePosition[];
  /**
   * Filter for existing positions that are held constant.
   * Positions matching this filter keep their current weight and exact
   * quantity under every weighting scheme, including zero-PV holdings.
   * Takes precedence over `tradeable_filter` if both match.
   */
  held_filter?: PositionFilter | null;
  /**
   * Filter for existing positions that can be traded.
   * Positions matching this filter have their weights optimized.
   * Default: all positions are tradeable.
   */
  tradeable_filter?: PositionFilter;
}
/**
 * Net and gross portfolio exposure for one primitive instrument identifier.
 */
export interface PortfolioPrimitiveAggregate {
  /**
   * Sum of absolute additive risk by metric.
   */
  gross_measures: {
    [k: string]: number;
  };
  /**
   * Sum of absolute primitive path quantities.
   */
  gross_quantity: number;
  /**
   * Sum of absolute primitive path values in portfolio base currency.
   */
  gross_value: Money;
  /**
   * Primitive instrument identifier.
   */
  instrument_id: Id;
  /**
   * Canonical primitive instrument type discriminator.
   */
  instrument_type: string;
  /**
   * Algebraic additive risk by metric.
   */
  net_measures: {
    [k: string]: number;
  };
  /**
   * Algebraic primitive quantity across all positions and paths.
   */
  net_quantity: number;
  /**
   * Algebraic primitive value in portfolio base currency.
   */
  net_value: Money;
}
/**
 * Portfolio primitive decomposition retaining both path and concentration views.
 */
export interface PortfolioPrimitiveExposureReport {
  /**
   * Net and gross aggregates ordered by primitive identifier.
   */
  aggregates: PortfolioPrimitiveAggregate[];
  /**
   * Reporting currency for PV and monetary risk. Quantities retain their factor units.
   */
  base_currency: Currency;
  /**
   * Position-aware primitive paths before overlap netting.
   */
  paths: PortfolioPrimitivePath[];
}
/**
 * One primitive exposure path traced back to its owning portfolio position.
 */
export interface PortfolioPrimitivePath {
  /**
   * Primitive instrument identifier.
   */
  instrument_id: Id;
  /**
   * Canonical primitive instrument type discriminator.
   */
  instrument_type: string;
  /**
   * Additive measures, with money in base currency and quantities in factor units.
   */
  measures: {
    [k: string]: number;
  };
  /**
   * Composite and leg identifiers ending at the primitive instrument.
   */
  path: string[];
  /**
   * Portfolio position containing the direct instrument or root composite.
   */
  position_id: Id;
  /**
   * Signed primitive quantity after position and nested-leg scaling.
   */
  quantity: number;
  /**
   * Signed primitive value in portfolio base currency.
   */
  value: Money;
}
/**
 * Complete results from portfolio evaluation.
 */
export interface PortfolioResult {
  /**
   * Metadata about the calculation
   */
  meta: ResultsMeta;
  /**
   * Aggregated metrics
   */
  metrics: PortfolioMetrics;
  /**
   * Required wire-format schema version. Only numeric `1` is accepted.
   */
  schema_version: SchemaVersion;
  /**
   * Portfolio valuation results
   */
  valuation: PortfolioValuation;
  [k: string]: unknown;
}
/**
 * Complete portfolio valuation results.
 *
 * Provides per-position valuations, totals by entity, and the grand total.
 */
export interface PortfolioValuation {
  /**
   * Valuation date carried through from the portfolio.
   */
  as_of: DateWire;
  /**
   * Aggregated values by entity
   */
  by_entity: {
    [k: string]: Money;
  };
  /**
   * Positions with an admitted PV but an incomplete risk batch.
   */
  degraded_positions?: Id[];
  /**
   * FX policy applied when collapsing position values to the base currency.
   *
   * Base-currency rollups use an explicit spot-equivalent conversion at
   * [`as_of`](Self::as_of) through the market FX matrix; this records the
   * applied [`FxConversionPolicy`] so the result envelope satisfies the
   * policy-visibility invariant (the FX strategy is stamped, not implied).
   */
  fx_collapse_policy: FxConversionPolicy;
  /**
   * Values for each position
   */
  position_values: {
    [k: string]: PositionValue;
  };
  /**
   * Total portfolio value in base currency
   */
  total_base_currency: Money;
  [k: string]: unknown;
}
/**
 * Result of valuing a single position.
 *
 * Holds both native-currency and base-currency valuations along with
 * the underlying [`ValuationResult`].
 */
export interface PositionValue {
  /**
   * Entity that owns this position
   */
  entity_id: Id;
  /**
   * Spot FX rate applied to collapse [`value_native`](Self::value_native)
   * into [`value_base`](Self::value_base): units of the portfolio base
   * currency per one unit of the native currency, observed at the
   * valuation date, so `value_native × fx_rate = value_base` (up to the
   * base currency's `Money` rounding).
   *
   * Absent when the native currency is the base currency (no FX lookup is
   * made).
   */
  fx_rate?: number | null;
  /**
   * Whether [`fx_rate`](Self::fx_rate) was built by triangulating through
   * the FX matrix's pivot currency (`true`) or read from a direct or
   * inverse quote (`false`).
   *
   * Absent exactly when `fx_rate` is absent.
   */
  fx_triangulated?: boolean | null;
  /**
   * Metrics on the portfolio menu that this position's instrument type has
   * no calculator for, and which were therefore never requested of it.
   *
   * A portfolio metric list is a menu offered to a heterogeneous book (see
   * [`RequestedMetrics`]), so this records the per-position narrowing that
   * makes such a list usable. It is not a failure report: unlike
   * [`PortfolioValuation::degraded_positions`] and
   * [`PortfolioMetrics::skipped_metrics`](crate::metrics::PortfolioMetrics::skipped_metrics),
   * nothing here could have been computed and was not. An entry means the
   * model gives this instrument type no such exposure, so the position
   * contributes nothing to that metric's portfolio total by construction.
   *
   * Listed in menu order. Empty for a position that supports the whole menu.
   */
  inapplicable_metrics?: MetricId[];
  /**
   * Owner-declared scaling, units and shock basis for each emitted measure.
   * Monetary contributions use the valuation's frozen FX rate, while factor
   * quantities retain their units. Undeclared values stay per holding.
   */
  metric_bases?: {
    [k: string]: MetricBasis;
  };
  /**
   * Linear scaling factor to apply to summable risk measures.
   *
   * This mirrors the economic position size and sign used for PV scaling,
   * but is kept separate so ratios and levels such as YTM remain unscaled
   * at the position drill-down level. Size-linear measures, including the
   * unqualified Greeks, are multiplied by it.
   */
  metric_scale: number;
  /**
   * Position identifier
   */
  position_id: Id;
  /**
   * Original failure message for an incomplete risk batch.
   */
  risk_error?: string | null;
  /**
   * Whether every risk metric requested *of this position* was computed
   * successfully.
   *
   * The requested set is the portfolio metric menu narrowed to what this
   * position's instrument type supports, so structural narrowing does not
   * clear this flag; the narrowed-away entries are listed on
   * [`inapplicable_metrics`](Self::inapplicable_metrics). `false` means a
   * supported metric failed and the canonical PV was retained.
   */
  risk_metrics_complete: boolean;
  /**
   * Full valuation result with metrics (including computed risk measures).
   */
  valuation_result?: valuations.ValuationResult | null;
  /**
   * Value converted to portfolio base currency
   */
  value_base: Money;
  /**
   * Value in the instrument's native currency
   */
  value_native: Money;
  [k: string]: unknown;
}
/**
 * Options controlling portfolio valuation behaviour.
 *
 * The default is a risk run: [`strict_risk`](Self::strict_risk) is `true`
 * and [`metrics`](Self::metrics) is [`RequestedMetrics::Standard`]. A
 * failed requested risk metric aborts the valuation. Set `strict_risk` to
 * `false` to retain admitted base results after isolated metric failures.
 */
export interface PortfolioValuationOptions {
  /**
   * Which metric set to request. See [`RequestedMetrics`].
   */
  metrics?: RequestedMetrics;
  /**
   * When `true` (default), any failure to compute the risk metrics
   * requested of a position causes the entire portfolio valuation to fail.
   *
   * When `false`, an isolated metric failure retains the admitted base PV
   * and model details and withholds the failed enrichment batch. Inspect
   * [`ValuationResult::metric_failure`] on the affected positions listed in
   * [`PortfolioValuation::degraded_positions`]. Either policy aborts on
   * failures in base pricing, required details, sizing or FX conversion.
   *
   * This governs computation failures only. A metric the position's
   * instrument type has no calculator for is never requested of it in the
   * first place (see [`RequestedMetrics`]) and so fails neither mode; it is
   * reported on [`PositionValue::inapplicable_metrics`].
   */
  strict_risk?: boolean;
}
/**
 * Contribution of a single position to a specific factor bucket.
 */
export interface PositionFactorContribution {
  /**
   * Identifier of the contributing factor.
   */
  factor_id: Id;
  /**
   * Portfolio position identifier.
   */
  position_id: string;
  /**
   * Risk attributed to this position-factor pair.
   */
  risk_contribution: number;
}
/**
 * Annualized residual variance contributed by a single position.
 *
 * `residual_variance` is reported in variance units (not vol) so that
 * per-position residuals add linearly into a portfolio-level total. Callers
 * that want per-position residual *vol* should take the square root of this
 * field after summing the relevant subset.
 */
export interface PositionResidualContribution {
  /**
   * Portfolio position identifier.
   */
  position_id: string;
  /**
   * Annualized variance allocated to this position's idiosyncratic risk.
   * A hedge sharing another position's issuer shock may receive a negative
   * allocation; the total residual variance must remain non-negative.
   */
  residual_variance: number;
  /**
   * Where the residual variance came from.
   */
  source: ResidualContributionSource;
}
/**
 * Report from reconciling an attribution's effect buckets against its total.
 */
export interface ReconciliationReport {
  /**
   * Whether the reconciliation passes within tolerance.
   */
  is_reconciled: boolean;
  /**
   * Tolerance used for the check.
   */
  tolerance: number;
  /**
   * Total minus the sum of its effect buckets: `total_pnl - (factor buckets
   * + fx_translation_pnl)` for P&L attribution, `active_return - (allocation
   * + carry + treasury + spread + selection)` for Campisi attribution.
   *
   * `NaN` when the buckets cannot be summed (an overflowing bucket total);
   * non-finite values travel as the string sentinels `"nan"`, `"inf"` and
   * `"-inf"` so the report round-trips.
   */
  total_residual: NonFiniteF64Wire;
  [k: string]: unknown;
}
/**
 * One reference (e.g.
 */
export interface ReferenceReturn {
  /**
   * Duration in years at period start. Must be finite and non-negative.
   */
  duration: number;
  /**
   * Realized total return for the period (decimal, e.g. `0.01` = 1%).
   * Must be finite.
   */
  total_return: number;
}
/**
 * Configuration for a replay run.
 */
export interface ReplayConfig {
  /**
   * Attribution method (only used in `FullAttribution` mode).
   */
  attribution_method?: AttributionMethod;
  /**
   * What to compute at each step.
   */
  mode: ReplayMode;
  /**
   * Strict-vs-best-effort handling of per-snapshot failures.
   */
  on_error?: ReplayErrorPolicy;
  /**
   * Valuation options compiled into each replay evaluation profile.
   */
  valuation_options?: PortfolioValuationOptions;
}
/**
 * Full output of a replay run.
 */
export interface ReplayResult {
  /**
   * Steps that valued but whose step-over-step attribution failed, with
   * the failure, under [`ReplayErrorPolicy::BestEffort`]. Each such step
   * keeps its valuation and P&L with `attribution: None`. Empty in strict
   * mode (the run would have aborted instead).
   */
  skipped_attributions?: [DateWire, string][];
  /**
   * Snapshots that were skipped because their valuation failed and the
   * run was configured for [`ReplayErrorPolicy::BestEffort`]. Empty in
   * strict mode (the run would have aborted instead).
   */
  skipped_dates?: [DateWire, string][];
  /**
   * Per-step output.
   */
  steps: ReplayStep[];
  /**
   * Aggregate statistics.
   */
  summary: ReplaySummary;
  [k: string]: unknown;
}
/**
 * Output for a single replay step.
 */
export interface ReplayStep {
  /**
   * Factor attribution between prior step and this step. `None` at step 0
   * and in non-attribution modes.
   */
  attribution?: PortfolioAttribution | null;
  /**
   * Cumulative mark-to-market P&L, excluding paid cashflows (this PV minus initial PV). `None` at step 0.
   */
  cumulative_mtm_pnl?: Money | null;
  /**
   * Daily mark-to-market P&L, excluding paid cashflows (this PV minus prior PV). `None` at step 0.
   */
  daily_mtm_pnl?: Money | null;
  /**
   * Valuation date.
   */
  date: DateWire;
  /**
   * Full portfolio valuation at this date.
   */
  valuation: PortfolioValuation;
  [k: string]: unknown;
}
/**
 * Aggregate statistics across the full replay.
 */
export interface ReplaySummary {
  /**
   * Last date in the timeline.
   */
  end_date: DateWire;
  /**
   * Portfolio value at the last step.
   */
  end_value: Money;
  /**
   * Maximum mark-to-market drawdown from peak to trough, selected on the largest
   * base-currency (dollar) decline from a running high-water mark.
   */
  max_mtm_drawdown: Money;
  /**
   * Maximum percentage mark-to-market drawdown, selected independently of
   * [`max_mtm_drawdown`](Self::max_mtm_drawdown) as the largest `decline / peak`
   * ratio over positive peaks. The dollar-largest and percentage-largest
   * drawdowns can come from different peak/trough pairs (a small early
   * peak can host the deepest relative loss). `0.0` when no positive peak
   * ever existed: a percentage decline from a non-positive portfolio value
   * is not meaningful.
   */
  max_mtm_drawdown_pct: number;
  /**
   * Date of the peak before the maximum percentage-selected drawdown.
   * `None` when no positive peak ever produced a decline.
   */
  max_mtm_drawdown_pct_peak_date?: DateWire | null;
  /**
   * Date of the trough of the maximum percentage-selected drawdown.
   * `None` when no positive peak ever produced a decline.
   */
  max_mtm_drawdown_pct_trough_date?: DateWire | null;
  /**
   * Date of the peak before the maximum (dollar-selected) drawdown.
   */
  max_mtm_drawdown_peak_date: DateWire;
  /**
   * Date of the trough of the maximum (dollar-selected) drawdown.
   */
  max_mtm_drawdown_trough_date: DateWire;
  /**
   * Number of steps (including step 0).
   */
  num_steps: number;
  /**
   * First date in the timeline.
   */
  start_date: DateWire;
  /**
   * Portfolio value at step 0.
   */
  start_value: Money;
  /**
   * Total mark-to-market P&L (end PV minus start PV), excluding paid cashflows.
   */
  total_mtm_pnl: Money;
  [k: string]: unknown;
}
/**
 * Portfolio-level decomposition of total risk across common factors and residuals.
 *
 * # Sign convention
 *
 * The sign of [`RiskDecomposition::total_risk`], [`FactorContribution::absolute_risk`],
 * [`FactorContribution::marginal_risk`], and [`RiskDecomposition::residual_risk`]
 * depends on the selected [`RiskMeasure`]:
 *
 * * [`RiskMeasure::Variance`] and [`RiskMeasure::Volatility`] — non-negative.
 * * [`RiskMeasure::VaR`] and [`RiskMeasure::ExpectedShortfall`] — **non-positive**
 *   (losses reported as negative numbers; see [`RiskMeasure`] for details).
 *
 * [`FactorContribution::relative_risk`] is always a dimensionless share and
 * stays non-negative for a long-risk portfolio because numerator and denominator
 * carry the same sign.
 */
export interface RiskDecomposition {
  /**
   * Aggregate factor-level contributions to portfolio risk.
   */
  factor_contributions: FactorContribution[];
  /**
   * Risk measure used to aggregate and report the decomposition.
   */
  measure: RiskMeasure;
  /**
   * Per-position, per-factor contributions that roll up into the portfolio view.
   */
  position_factor_contributions: PositionFactorContribution[];
  /**
   * Per-position residual (idiosyncratic) variance contributions.
   *
   * Populated only by credit-aware position decomposers that have access to
   * per-issuer idiosyncratic vol estimates. Empty when the decomposer has no
   * position-level residual allocation.
   */
  position_residual_contributions: PositionResidualContribution[];
  /**
   * Unattributed or idiosyncratic risk left after factor aggregation.
   * Same sign convention as `total_risk`.
   */
  residual_risk: number;
  /**
   * Total portfolio risk under the selected `measure`. Sign follows the
   * measure's convention (see struct-level docs).
   */
  total_risk: number;
  /**
   * Risk the decomposition leaves out, per position, and why.
   *
   * Each entry is exposure the model could not measure: a dependency no
   * factor matched, a factor the matcher named that the model does not
   * declare (both only under `UnmatchedPolicy::Warn`; `Strict` fails), or a
   * credit position whose issuer has no calibrated idiosyncratic vol, whose
   * specific risk is therefore absent from `residual_risk`. Empty when the
   * decomposition covers every position completely.
   */
  unmodelled_risk?: UnmodelledRisk[];
}
/**
 * One position's risk that a decomposition leaves out.
 */
export interface UnmodelledRisk {
  /**
   * Portfolio position identifier.
   */
  position_id: string;
  /**
   * Which part of the position's risk is missing.
   */
  reason: UnmodelledReason;
}
/**
 * Ordered portfolio scenario attribution and stressed revaluation.
 */
export interface ScenarioAttributionView {
  /**
   * Incremental mark from changes to the positions or contracts, measured on the stressed market.
   */
  contract_pnl: ScenarioPnl;
  /**
   * Change in marked PV from opening to the fully stressed portfolio.
   */
  mark_pnl: ScenarioPnl;
  /**
   * Factor attribution of the original contracts on the stressed market and date.
   */
  market_attribution: PortfolioAttribution;
  /**
   * Stressed portfolio valuation and complete scenario application report.
   */
  revaluation: ScenarioRevalueView;
  /**
   * Economic attribution including the selected market method's carry and the contract change.
   */
  total_pnl: Money;
  [k: string]: unknown;
}
/**
 * Scenario-attributable profit and loss, in the portfolio base currency.
 *
 * Produced by [`scenario_pnl`] as the difference between the stressed and the
 * unstressed [`PortfolioValuation`](crate::valuation::PortfolioValuation).
 * Every amount is a [`Money`] in the portfolio's base currency — the
 * computation never leaves `Money`, so the Decimal rounding contract of
 * [`crate::valuation::value_portfolio`] carries through to the P&L unchanged.
 *
 * # Reconciliation
 *
 * `by_position` sums to `total` in the base currency: both sides are derived
 * from the same per-position `value_base` amounts, so a desk-style
 * "does the drill-down foot to the headline" check passes.
 *
 * # Ordering
 *
 * `by_position` is deterministically ordered: positions present in the
 * stressed valuation come first, in stressed-valuation order, followed by any
 * position that only exists in the base valuation, in base-valuation order.
 */
export interface ScenarioPnl {
  /**
   * Per-position scenario P&L in the portfolio base currency.
   */
  by_position: {
    [k: string]: Money;
  };
  /**
   * Total scenario P&L in the portfolio base currency
   * (`stressed.total_base_currency - base.total_base_currency`).
   */
  total: Money;
  [k: string]: unknown;
}
/**
 * Scenario-and-revalue view returned by binding surfaces.
 *
 * This pre-1.0 API intentionally has no alias under its former
 * persistence-implying name:
 */
export interface ScenarioRevalueView {
  /**
   * Scenario application report.
   */
  report: ApplicationReport;
  /**
   * Stressed portfolio valuation.
   */
  valuation: PortfolioValuation;
  [k: string]: unknown;
}
/**
 * One scenario's P&L with its provenance: one entry of `scenario_pnl`.
 */
export interface ScenarioPnlBatchItem {
  /**
   * Scenario-attributable portfolio P&L.
   */
  pnl: ScenarioPnl;
  /**
   * Application provenance and warnings for this scenario.
   */
  report: ApplicationReport;
  /**
   * Identifier copied from the input scenario.
   */
  scenario_id: string;
  [k: string]: unknown;
}
/**
 * Per-sector portfolio and benchmark weights and returns for a single attribution period.
 */
export interface SectorPeriod {
  /**
   * Benchmark return for the sector over the period.
   *
   * Ignored when [`benchmark_weight`](Self::benchmark_weight) is zero:
   * [`brinson_fachler`] substitutes the benchmark total `r_b` (Campisi
   * off-benchmark convention).
   */
  benchmark_return: number;
  /**
   * Benchmark weight in the sector at period start.
   */
  benchmark_weight: number;
  /**
   * Portfolio return for the sector over the period.
   *
   * Ignored when [`portfolio_weight`](Self::portfolio_weight) is zero:
   * [`brinson_fachler`] substitutes the sector's benchmark return, so an
   * unheld sector has no selection or interaction effect and any
   * placeholder value is harmless.
   */
  portfolio_return: number;
  /**
   * Portfolio weight in the sector at period start.
   */
  portfolio_weight: number;
  /**
   * Sector identifier (industry / country / any grouping).
   */
  sector: string;
}
/**
 * Canonical wire form of a factor-sensitivity matrix, shared by both hosts.
 */
export interface SensitivityMatrixJson {
  /**
   * Reporting currency of every monetary sensitivity.
   */
  base_currency: Currency;
  /**
   * Sensitivities as nested rows, `data[position][factor]`.
   */
  data: number[][];
  /**
   * Ordered factor identifiers, one per column of `data`.
   */
  factor_ids: Id[];
  /**
   * Ordered position identifiers, one per row of `data`.
   */
  position_ids: string[];
}
/**
 * Per-strategy allocation output row.
 */
export interface StrategyAllocation {
  /**
   * Rounded capital allocation with the sign of total capital. Fractional
   * minor units are assigned by largest remainder, breaking ties by input order.
   */
  capital: number;
  /**
   * Strategy identifier.
   */
  id: string;
  /**
   * Risk contribution fraction, when covariance diagnostics are available.
   */
  risk_contribution?: number | null;
  /**
   * Sample volatility used by inverse-volatility allocation, when applicable.
   */
  volatility?: number | null;
  /**
   * Fully invested allocation weight.
   */
  weight: number;
}
/**
 * Per-strategy allocation input row.
 */
export interface StrategyAllocationInput {
  /**
   * Fixed weight for `fixed` scheme.
   */
  fixed_weight?: number | null;
  /**
   * Stable strategy identifier.
   */
  id: string;
  /**
   * Historical returns for `inverse_volatility`.
   */
  returns?: number[];
  /**
   * Target risk budget fraction for `risk_budget`.
   */
  risk_budget?: number | null;
}
/**
 * P&L-only result of a factor-stress scenario.
 */
export interface StressPnl {
  /**
   * Per-position P&L contributions.
   */
  position_pnl: [Id, number][];
  /**
   * Total portfolio P&L under the stressed market.
   */
  total_pnl: number;
  [k: string]: unknown;
}
/**
 * Result of a factor-stress scenario.
 */
export interface StressResult {
  /**
   * Per-position P&L contributions.
   */
  position_pnl: [Id, number][];
  /**
   * Risk decomposition recomputed under the stressed market.
   */
  stressed_decomposition: RiskDecomposition;
  /**
   * Total portfolio P&L under the stressed market.
   */
  total_pnl: number;
  [k: string]: unknown;
}
/**
 * A single sub-period of a portfolio, with the information needed to compute a Modified-Dietz return.
 */
export interface TwrrPeriod {
  /**
   * PV at period start.
   */
  beginning_market_value: number;
  /**
   * External cashflows during the period.
   *
   * Sign convention: **positive** = contribution into the portfolio
   * (capital added by the client); **negative** = withdrawal. This
   * matches `ReplaySummary.total_pnl` conventions already in use in
   * `portfolio::replay` and is the **opposite** of [`DatedCashflow`] /
   * [`mwr_xirr`]. See the module-level Dietz vs XIRR table. Empty (the
   * wire default when omitted) for a period with no external flows.
   */
  cashflows?: DietzFlow[];
  /**
   * PV at period end.
   */
  ending_market_value: number;
}
/**
 * Strategy allocation result.
 */
export interface WeightAllocationResult {
  /**
   * Per-strategy allocation rows.
   */
  allocations: StrategyAllocation[];
  /**
   * Portfolio-level diagnostics.
   */
  diagnostics: AllocationDiagnostics;
  /**
   * Allocation scheme applied.
   */
  scheme: AllocationScheme;
}
/**
 * JSON specification for strategy-level allocation.
 */
export interface WeightAllocationSpec {
  /**
   * Optional covariance matrix for `risk_budget`, row-major as nested lists.
   */
  covariance?: number[][] | null;
  /**
   * Number of decimal places for capital rounding, default 10 and at most 12.
   * Rounded minor units must remain finite and representable by the
   * floating-point output.
   */
  money_decimal_places?: number;
  /**
   * Allocation scheme to apply.
   */
  scheme: AllocationScheme;
  /**
   * Strategy input rows.
   */
  strategies: StrategyAllocationInput[];
  /**
   * Finite signed capital to allocate across strategies. Rounded allocations
   * retain this sign and sum to the total rounded at `money_decimal_places`.
   */
  total_capital: number;
}
/**
 * Result of a position what-if scenario.
 */
export interface WhatIfResult {
  /**
   * Decomposition after applying the requested position changes.
   */
  after: RiskDecomposition;
  /**
   * Baseline decomposition used as the comparison point.
   */
  before: RiskDecomposition;
  /**
   * Per-factor changes between `before` and `after`.
   */
  delta: FactorContributionDelta[];
  [k: string]: unknown;
}
