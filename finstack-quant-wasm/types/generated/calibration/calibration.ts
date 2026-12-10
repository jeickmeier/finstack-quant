// Generated from the finstack-quant-calibration JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type * as valuations from '../valuations/index.js';

/**
 * Policy for weighting residuals in global solve calibration.
 *
 * Determines how the objective function weights individual instrument fitting
 * errors (residuals) during optimization.
 *
 * # Variants
 * - `Equal`: Every instrument contributes equally to the objective.
 * - `LinearTime`: Weights increase linearly with time to maturity.
 * - `SqrtTime`: Weights increase with the square root of time (market-standard).
 * - `InverseDuration`: Weights based on inverse DV01 approximation.
 */
export type ResidualWeightingScheme = "equal" | "linear_time" | "sqrt_time" | "inverse_duration";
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
      id: valuations.Id;
      kind: "discount_curve";
      [k: string]: unknown;
    }
  | {
      id: valuations.Id;
      kind: "forward_curve";
      [k: string]: unknown;
    }
  | {
      id: valuations.Id;
      kind: "parametric_curve";
      [k: string]: unknown;
    }
  | {
      id: valuations.Id;
      kind: "hazard_curve";
      [k: string]: unknown;
    }
  | {
      id: valuations.Id;
      kind: "inflation_curve";
      [k: string]: unknown;
    }
  | {
      id: valuations.Id;
      kind: "price_curve";
      [k: string]: unknown;
    }
  | {
      id: valuations.Id;
      kind: "vol_index_curve";
      [k: string]: unknown;
    }
  | {
      id: valuations.Id;
      kind: "base_correlation";
      [k: string]: unknown;
    }
  | {
      id: valuations.Id;
      kind: "vol_surface";
      [k: string]: unknown;
    }
  | {
      id: valuations.Id;
      kind: "price_scalar";
      [k: string]: unknown;
    }
  | {
      id: valuations.Id;
      kind: "unitless_scalar";
      [k: string]: unknown;
    }
  | {
      id: valuations.Id;
      kind: "series";
      [k: string]: unknown;
    };
/**
 * Selected side of the market snapshot.
 */
export type MarketQuoteSide = "mid" | "bid" | "ask";
/**
 * How `CalibrationConfig` obtains rate bounds.
 *
 * Market-standard bounds depend on currency/market regime. `AutoCurrency` makes this choice
 * explicit and avoids relying on `RateBounds::default()` as an implicit assumption.
 */
export type RateBoundsPolicy = "auto_currency" | "explicit";
/**
 * Runtime validation behavior for arbitrage/consistency checks.
 */
export type ValidationMode = "warn" | "error";
/**
 * A single id-addressable input to the calibrator.
 *
 * Each variant is tagged via serde as `{"kind": "<snake_case_variant>", ...}`
 * so callers can author flat heterogeneous lists in JSON/YAML.
 */
export type MarketDatum =
  | (
      | {
          kind: "rate_quote";
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Rate index identifier (e.g. "USD-SOFR-3M").
           */
          index: valuations.Id;
          /**
           * Maturity pillar; on the wire `{"tenor": {"count": 3, "unit": "months"}}`
           * or `{"date": "2024-01-01"}`.
           */
          pillar: Pillar;
          /**
           * Rate value (decimal).
           */
          rate: number;
          type: "deposit";
          [k: string]: unknown;
        }
      | {
          kind: "rate_quote";
          /**
           * End date pillar.
           */
          end: Pillar;
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Rate index identifier.
           */
          index: valuations.Id;
          /**
           * Rate value (decimal).
           */
          rate: number;
          /**
           * Start date pillar.
           */
          start: Pillar;
          type: "fra";
          [k: string]: unknown;
        }
      | {
          kind: "rate_quote";
          /**
           * Future contract identifier (e.g. "CME:SR3").
           */
          contract: IrFutureContractId;
          /**
           * Convexity adjustment as a decimal rate (Hull convention).
           *
           * The implied forward is
           * `forward = (100 - price) / 100 − convexity_adjustment`.
           * A positive adjustment lowers the futures-implied rate toward the true
           * forward. The wire field is required; the host authoring
           * constructor ([`RateQuote::futures`]) fills an omitted value
           * with [`RateQuote::DEFAULT_CONVEXITY_ADJUSTMENT`].
           */
          convexity_adjustment: number;
          /**
           * Last trading date of the future.
           *
           * The convention registry derives the underlying reference period from
           * this date. For in-arrears IMM contracts such as `CME:SR3`, pass the
           * business day before the ending IMM Wednesday, not the named contract
           * month's starting IMM date.
           */
          expiry: valuations.DateWire;
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Price of the future (e.g. 98.50).
           */
          price: number;
          type: "futures";
          [k: string]: unknown;
        }
      | {
          kind: "rate_quote";
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Rate index identifier (floating leg).
           */
          index: valuations.Id;
          /**
           * Maturity pillar of the swap.
           */
          pillar: Pillar;
          /**
           * Fixed rate (decimal) making the swap PV=0.
           */
          rate: number;
          /**
           * Optional spread over the index in decimal format (e.g., 0.0010 for 10 basis points).
           *
           * This spread is added to the floating leg rate. The value is in decimal format
           * and will be converted to basis points internally (multiplied by 10,000).
           */
          spread_decimal?: number | null;
          type: "swap";
          [k: string]: unknown;
        }
    )
  | (
      | {
          kind: "cds_quote";
          /**
           * Convention key (currency + doc clause).
           */
          convention: CdsConventionKey;
          /**
           * Reference entity name.
           */
          entity: string;
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Maturity pillar.
           */
          pillar: Pillar;
          /**
           * Recovery rate assumption (e.g. 0.40).
           */
          recovery_rate: number;
          /**
           * Par spread in basis points (e.g. 100.0).
           */
          spread_bp: number;
          type: "cds_par_spread";
          [k: string]: unknown;
        }
      | {
          kind: "cds_quote";
          /**
           * Convention key.
           */
          convention: CdsConventionKey;
          /**
           * Contractual running coupon in basis points (25.0, 100.0, 500.0 or 1000.0).
           */
          coupon_bp: number;
          /**
           * Reference entity name.
           */
          entity: string;
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Maturity pillar.
           */
          pillar: Pillar;
          /**
           * Recovery rate assumption.
           */
          recovery_rate: number;
          type: "cds_upfront";
          /**
           * Whether the fraction is a clean quote or actual buyer cash at settlement.
           */
          upfront_basis: CdsUpfrontBasis;
          /**
           * Signed upfront fraction of notional (0.01 is 1%).
           */
          upfront_pct: number;
          [k: string]: unknown;
        }
    )
  | {
      /**
       * Attachment point (decimal, e.g. 0.03).
       */
      attachment: number;
      /**
       * Convention key (currency + doc clause).
       */
      convention: CdsConventionKey;
      /**
       * Contractual running coupon of the tranche, in basis points.
       */
      coupon_bp: number;
      /**
       * Recognized credit events as of the quote close, in original pool units.
       */
      credit_events: TrancheCreditEvent[];
      /**
       * Detachment point (decimal, e.g. 0.07).
       */
      detachment: number;
      /**
       * Maximum accepted absolute repricing error as a fraction of original tranche notional.
       */
      fit_tolerance: number;
      /**
       * Unique identifier.
       */
      id: QuoteId;
      /**
       * Index identifier (e.g. CDX.NA.HY).
       */
      index: string;
      /**
       * Published version of this index series, starting at one.
       */
      index_version: number;
      kind: "cds_tranche_quote";
      /**
       * Maturity date.
       */
      maturity: valuations.DateWire;
      /**
       * CDS index series number.
       */
      series: number;
      /**
       * Contractual buyer cash settlement date for this quote.
       */
      settlement_date: valuations.DateWire;
      /**
       * Whether the signed upfront is clean or actual buyer settlement cash.
       */
      upfront_basis: CdsUpfrontBasis;
      /**
       * Upfront payment as a decimal fraction of tranche notional (e.g., -0.025 for -2.5%).
       */
      upfront_pct: number;
    }
  | (
      | {
          kind: "inflation_quote";
          inflation_swap: {
            /**
             * Per-instrument conventions
             */
            convention: InflationSwapConventionId;
            /**
             * Unique identifier for the quote.
             */
            id: QuoteId;
            /**
             * Inflation index identifier
             */
            index: string;
            /**
             * Swap maturity
             */
            maturity: valuations.DateWire;
            /**
             * Fixed rate (decimal)
             */
            rate: number;
          };
          [k: string]: unknown;
        }
      | {
          kind: "inflation_quote";
          yoy_inflation_swap: {
            /**
             * Instrument-wide conventions
             */
            convention: InflationSwapConventionId;
            /**
             * Payment frequency
             */
            frequency: valuations.Tenor;
            /**
             * Unique identifier for the quote.
             */
            id: QuoteId;
            /**
             * Inflation index identifier
             */
            index: string;
            /**
             * Swap maturity
             */
            maturity: valuations.DateWire;
            /**
             * Fixed rate (decimal)
             */
            rate: number;
          };
          [k: string]: unknown;
        }
    )
  | (
      | {
          kind: "vol_quote";
          option_vol: {
            /**
             * Option expiry
             */
            expiry: valuations.DateWire;
            /**
             * Unique identifier for the quote.
             */
            id: QuoteId;
            /**
             * Option type (Call or Put).
             */
            option_type: OptionType;
            /**
             * Strike
             */
            strike: number;
            /**
             * Underlying identifier
             */
            underlying: valuations.Id;
            /**
             * Implied volatility in decimal units (for example, `0.20` for 20%).
             */
            vol: number;
          };
          [k: string]: unknown;
        }
      | {
          kind: "vol_quote";
          swaption_vol: {
            /**
             * Option exercise conventions
             */
            convention: SwaptionConventionId;
            /**
             * Option expiry
             */
            expiry: valuations.DateWire;
            /**
             * Unique identifier for the quote.
             */
            id: QuoteId;
            /**
             * Underlying swap maturity date
             */
            maturity: valuations.DateWire;
            /**
             * Volatility quoting convention. Shifted Black quotes require a
             * `ShiftedLognormal` calibration plan supplying their displacement;
             * Hull-White calibration rejects them because its quote contract
             * carries no displacement.
             */
            quote_type: VolQuoteType;
            /**
             * Strike rate
             */
            strike: number;
            /**
             * Implied volatility in canonical decimal units: absolute rate
             * volatility for normal quotes and Black volatility for lognormal quotes.
             */
            vol: number;
          };
          [k: string]: unknown;
        }
      | {
          kind: "vol_quote";
          cap_floor_vol: {
            /**
             * Cap/floor maturity or caplet expiry.
             */
            expiry: valuations.DateWire;
            /**
             * Unique identifier for the quote.
             */
            id: QuoteId;
            /**
             * `true` for cap, `false` for floor.
             */
            is_cap: boolean;
            /**
             * Volatility quoting convention. Hull-White calibration accepts
             * normal and unshifted Black quotes; it rejects shifted Black
             * because this quote does not carry a displacement.
             */
            quote_type: VolQuoteType;
            /**
             * Strike rate.
             */
            strike: number;
            /**
             * Implied volatility in canonical decimal units: absolute rate
             * volatility for normal quotes and Black volatility for lognormal quotes.
             */
            vol: number;
          };
          [k: string]: unknown;
        }
    )
  | {
      /**
       * Basis spread in basis points on the base-currency leg.
       */
      basis_spread_bp: number;
      /**
       * XCCY pair convention identifier (e.g., `EUR/USD-XCCY`).
       */
      convention: XccyConventionId;
      /**
       * Far-leg maturity pillar; near leg is the convention spot date.
       */
      far_pillar: Pillar;
      /**
       * Unique identifier for the quote.
       */
      id: QuoteId;
      kind: "xccy_quote";
      /**
       * Optional spot FX quote (quote currency per 1 unit of base currency).
       */
      spot_fx?: number | null;
    }
  | {
      /**
       * Base currency (e.g. `EUR` in `EUR/USD`).
       */
      from: valuations.Currency;
      /**
       * Stable identifier for this datum.
       */
      id: string;
      kind: "fx_spot";
      /**
       * Rate such that `1 from = rate to`.
       */
      rate: number;
      /**
       * Quote currency (e.g. `USD` in `EUR/USD`).
       */
      to: valuations.Currency;
    }
  | {
      /**
       * Stable identifier (e.g., asset ticker).
       */
      id: string;
      kind: "price";
      /**
       * Scalar value (unitless or monetary).
       */
      scalar: MarketScalar;
    }
  | {
      currency: valuations.Currency;
      events: DividendEvent[];
      id: valuations.Id;
      kind: "dividend_schedule";
      share_basis: string;
      underlying: valuations.Id;
    }
  | {
      /**
       * Optional currency
       */
      currency?: valuations.Currency | null;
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
      kind: "fixing_series";
      /**
       * Observations as (date, value) pairs
       */
      observations: [valuations.DateWire, number][];
    }
  | {
      /**
       * Reporting currency association.
       */
      currency: valuations.Currency;
      /**
       * Distinct strictly ascending monthly expected-release schedule assumptions.
       */
      expected_releases?: InflationExpectedRelease[];
      /**
       * Unique identifier.
       */
      id: string;
      kind: "inflation_fixings";
      /**
       * Inclusive end-of-day snapshot knowledge cutoff date `K`.
       */
      knowledge_date: valuations.DateWire;
      /**
       * Strictly ascending canonical monthly fixing observations.
       */
      observations: InflationObservation[];
      series?: InflationSeries | null;
    }
  | {
      /**
       * ID of the base correlation curve (must exist in context curves)
       */
      base_correlation_curve_id: string;
      /**
       * Exact dated correlation sources for calibrated tranches of this index.
       */
      correlation_bindings?: TrancheCorrelationBinding[];
      /**
       * Unique identifier for this credit index
       */
      id: string;
      /**
       * ID of the index hazard curve (must exist in context curves)
       */
      index_credit_curve_id: string;
      /**
       * Optional map of issuer ID → hazard curve ID
       */
      issuer_credit_curve_ids?: {
        [k: string]: string;
      } | null;
      /**
       * Optional map of issuer ID → recovery rate
       */
      issuer_recovery_rates?: {
        [k: string]: number;
      } | null;
      /**
       * Optional map of issuer ID → weight
       */
      issuer_weights?: {
        [k: string]: number;
      } | null;
      kind: "credit_index";
      /**
       * Number of constituents
       */
      num_constituents: number;
      /**
       * Recovery rate
       */
      recovery_rate: number;
    }
  | {
      /**
       * At-the-money strike convention.
       */
      atm_convention: FxAtmConvention;
      /**
       * ATM delta-neutral straddle vols per expiry.
       */
      atm_vols: number[];
      /**
       * Optional 10-delta arithmetic smile butterfly per expiry.
       */
      bf_10d?: number[] | null;
      /**
       * 25-delta arithmetic smile butterfly per expiry.
       */
      bf_25d: number[];
      /**
       * Butterfly quote convention.
       */
      butterfly_convention: FxButterflyConvention;
      /**
       * Delta convention governing wing delta-to-strike conversion.
       */
      delta_convention: FxSurfaceDeltaConvention;
      /**
       * Expiry times in years.
       */
      expiries: number[];
      /**
       * Optional volatility clock translating calendar expiry dates to `expiries`.
       */
      expiry_clock?: VolatilityClock | null;
      /**
       * Surface identifier.
       */
      id: valuations.Id;
      kind: "fx_vol_surface";
      /**
       * Currency pair (`base/quote`) matching quoted FX forward orientation.
       */
      pair: CurrencyPair;
      /**
       * Optional 10-delta risk reversal per expiry.
       */
      rr_10d?: number[] | null;
      /**
       * 25-delta risk reversal per expiry.
       */
      rr_25d: number[];
    }
  | {
      /**
       * Option expiries in years, strictly increasing. Indexes the first axis.
       */
      expiries: number[];
      expiry_clock?: VolatilityClock | null;
      /**
       * Row-major: forwards[expiry_idx * n_tenors + tenor_idx]
       */
      forwards: number[];
      /**
       * Identifier the cube is registered and looked up under.
       */
      id: string;
      /**
       * How volatilities are interpolated between the cube's grid points.
       */
      interpolation_mode: VolInterpolationMode;
      kind: "vol_cube";
      /**
       * Row-major: params[expiry_idx * n_tenors + tenor_idx]
       */
      params: SabrParameterData[];
      /**
       * Underlying swap tenors in years, strictly increasing. Indexes the
       * second axis.
       */
      tenors: number[];
    };
/**
 * A stable identifier for a market quote (e.g., "USD-OIS-SWAP-5Y").
 *
 * This ID is used for human readability, logging, and potentially matching against external
 * data sources. Quote IDs should be unique within a calibration set and follow a consistent
 * naming convention (e.g., "{currency}-{index}-{type}-{pillar}").
 *
 * [`QuoteId::new`] is infallible, including for empty strings. Empty or
 * whitespace-only IDs are rejected when this type is deserialized from the
 * wire, and again by [`MarketQuote::validate`](super::market_quote::MarketQuote::validate).
 */
export type QuoteId = string;
/**
 * The maturity pillar of a quote.
 *
 * The pillar represents the maturity of the instrument referenced by the quote. OTC instruments
 * (swaps, deposits) typically use `Tenor` (e.g., "5Y") to allow rolling headers that automatically
 * adjust as the valuation date changes. Futures or bespoke runs may use `Date` to pin a specific
 * maturity date.
 *
 * The JSON wire form is externally tagged: `{"tenor": {"count": 5, "unit": "years"}}`
 * or `{"date": "2029-06-20"}`. A bare string such as `"5Y"` is rejected.
 */
export type Pillar =
  | {
      tenor: valuations.Tenor;
    }
  | {
      date: valuations.DateWire;
    };
/**
 * Stable identifier for an Interest Rate Future contract (e.g., "CME:SR3").
 *
 * Used to look up [`IrFutureConventions`](crate::market::conventions::IrFutureConventions)
 * from the convention registry.
 */
export type IrFutureContractId = string;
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
 * Representation of a single-name CDS upfront quote.
 */
export type CdsUpfrontBasis = "clean" | "actual_cash";
/**
 * Identifier for Inflation Swap market conventions (e.g., "USD-CPI", "UK-RPI").
 *
 * Used to look up [`InflationSwapConventions`](crate::market::conventions::InflationSwapConventions)
 * from the convention registry.
 */
export type InflationSwapConventionId = string;
/**
 * Option payoff direction used by analytical and numerical model engines.
 */
export type OptionType = "call" | "put";
/**
 * Identifier for Swaption market conventions (e.g., "USD", "EUR").
 *
 * Used to look up [`SwaptionConventions`](crate::market::conventions::SwaptionConventions)
 * from the convention registry.
 */
export type SwaptionConventionId = string;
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
 * Identifier for cross-currency swap market conventions (e.g., "EUR/USD-XCCY").
 */
export type XccyConventionId = string;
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
      price: valuations.Money;
    };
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
 * At-the-money strike convention on [`FxDeltaVolSurface`].
 */
export type FxAtmConvention = "delta_neutral_straddle";
/**
 * Butterfly quote convention on [`FxDeltaVolSurface`].
 */
export type FxButterflyConvention = "smile";
/**
 * Delta convention governing how [`FxDeltaVolSurface`] maps wing deltas onto strikes.
 */
export type FxSurfaceDeltaConvention = "forward_unadjusted";
/**
 * Interpolation contract for vol surfaces.
 */
export type VolInterpolationMode = "vol" | "total_variance";
/**
 * A single step in the calibration process.
 *
 * Each step targets the construction or update of a specific market object
 * (e.g., a yield curve) using a specified set of quotes.
 */
export type CalibrationStep =
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Base date for the curve.
       */
      base_date: valuations.DateWire;
      /**
       * Step-level conventions for pricing and curve time axis.
       */
      conventions?: RatesStepConventions;
      /**
       * Currency of the curve.
       */
      currency: valuations.Currency;
      /**
       * Identifier for the discount curve being built.
       */
      curve_id: valuations.Id;
      /**
       * Extrapolation policy for the curve.
       */
      extrapolation?: ExtrapolationPolicy;
      /**
       * Interpolation style for the constructed discount curve.
       *
       * Defaults to log-linear discount factors, preserving positive discount
       * factors and piecewise-constant continuously compounded forwards.
       * `Linear` remains available only when explicitly requested.
       */
      interpolation?: InterpStyle;
      kind: "discount";
      /**
       * Calibration method to use.
       */
      method?: CalibrationMethod;
      /**
       * Optional shared overnight projection role; mutually exclusive with an independent projection curve.
       */
      overnight_projection?: OvernightProjection | null;
      /**
       * Optional forward curve ID for pricing (if needed).
       */
      pricing_forward_id?: valuations.Id | null;
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Base date for the curve.
       */
      base_date: valuations.DateWire;
      /**
       * Step-level conventions for pricing and curve time axis.
       */
      conventions?: RatesStepConventions;
      /**
       * Currency of the curve.
       */
      currency: valuations.Currency;
      /**
       * Identifier for the forward curve being built.
       */
      curve_id: valuations.Id;
      /**
       * Identifier for the discount curve to use.
       */
      discount_curve_id: valuations.Id;
      /**
       * Policy controlling queries beyond the final calibrated pillar time.
       */
      extrapolation?: ExtrapolationPolicy;
      /**
       * Contractual index tenor metadata attached to the calibrated forward curve.
       */
      index_tenor?: valuations.Tenor | null;
      /**
       * Interpolation style for the constructed forward curve's projection factors.
       *
       * Defaults to log-linear factor interpolation (`log_linear`). All five
       * [`InterpStyle`] variants (`linear`, `log_linear`, `cubic_hermite`,
       * `piecewise_quadratic_forward`, `monotone_convex`) are supported on the
       * underlying positive projection-factor evaluator.
       */
      interpolation?: InterpStyle;
      kind: "forward";
      /**
       * Calibration method to use.
       *
       * Forward curves require [`CalibrationMethod::GlobalSolve`], which is the
       * default (finite-difference Jacobian). Sequential bootstrap is rejected
       * because contractual off-grid reset intervals couple adjacent rates
       * through projection discount factors.
       */
      method?: CalibrationMethod;
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Base date for the curve.
       */
      base_date: valuations.DateWire;
      /**
       * Optional CDS valuation convention used by synthetic CDS instruments
       * during hazard calibration and rebootstrap.
       */
      cds_valuation_convention?: CdsValuationConvention | null;
      /**
       * Currency of the curve.
       */
      currency: valuations.Currency;
      /**
       * Identifier for the hazard curve being built.
       */
      curve_id: valuations.Id;
      /**
       * Identifier for the discount curve to use.
       */
      discount_curve_id: valuations.Id;
      /**
       * Optional CDS documentation-clause assertion.
       *
       * Hazard schedule conventions come from the quote `CdsConventionKey`. When
       * this field is set, it must be consistent with those quote-derived
       * conventions (the exact clause, including its restructuring terms).
       */
      doc_clause?: string | null;
      /**
       * Entity name.
       */
      entity: string;
      kind: "hazard";
      /**
       * Calibration method to use.
       */
      method?: CalibrationMethod;
      /**
       * Notional used to price synthetic CDS instruments during calibration.
       *
       * Calibration normalizes residuals by notional, so this is typically left as
       * the unit-notional default unless you have a specific reason to change it.
       */
      notional?: number;
      /**
       * Required recovery-rate assumption as a decimal fraction in `[0, 1]`.
       */
      recovery_rate: number;
      /**
       * Seniority of the debt. Authoring defaults to senior unsecured.
       */
      seniority: Seniority;
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Explicit contractual reference CPI at the start date, after lag and interpolation.
       * This denominator is independent of the projection source's origin CPI.
       */
      base_cpi: number;
      /**
       * Valuation and calibration-instrument start date, independent of the source origin.
       */
      base_date: valuations.DateWire;
      /**
       * Source-clock holiday calendar; required for business-day clocks.
       */
      calendar_id?: string | null;
      /**
       * Currency of the curve.
       */
      currency: valuations.Currency;
      /**
       * Identifier for the inflation curve being built.
       */
      curve_id: valuations.Id;
      /**
       * Complete source-clock convention used for every projected anchor.
       */
      day_count: valuations.DayCount;
      /**
       * Identifier for the discount curve to use.
       */
      discount_curve_id: valuations.Id;
      /**
       * Explicit scalar CPI tail policy, applied without lag or normalization.
       */
      extrapolation: ExtrapolationPolicy;
      /**
       * Reference index (e.g. "USA-CPI-U").
       */
      index: string;
      /**
       * Interpolation style for the curve.
       */
      interpolation: InterpStyle;
      kind: "inflation";
      /**
       * Calibration method to use.
       */
      method?: CalibrationMethod;
      /**
       * Notional used to price synthetic inflation swaps during calibration.
       *
       * Calibration normalizes residuals by notional, so this is typically left as
       * the unit-notional default unless you have a specific reason to change it.
       */
      notional?: number;
      /**
       * Explicit contractual month observation lag (e.g. "3M"); "none" means zero months.
       * Overrides the quote convention's lag without changing the projection source origin.
       */
      observation_lag: string;
      /**
       * Finite positive absolute CPI level at the projection source's origin.
       */
      source_base_cpi: number;
      /**
       * Explicit original date of the absolute CPI projection source.
       */
      source_base_date: valuations.DateWire;
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Base date for the surface.
       */
      base_date: valuations.DateWire;
      /**
       * SABR Beta parameter.
       */
      beta?: number;
      /**
       * Discount curve ID.
       */
      discount_curve_id?: valuations.Id | null;
      /**
       * Optional dividend yield override.
       */
      dividend_yield_override?: number | null;
      /**
       * Required fitted-slice tail policy for materializing expiry nodes beyond the quoted range.
       */
      expiry_extrapolation: FittedExpiryExtrapolation;
      kind: "vol_surface";
      /**
       * Optional spot price override.
       */
      spot_override?: number | null;
      /**
       * Target expiries for calibration.
       */
      target_expiries?: number[];
      /**
       * Target strikes for calibration.
       */
      target_strikes?: number[];
      /**
       * Identifier for the underlying instrument.
       */
      underlying_ticker: string;
      /**
       * Identifier for the volatility surface being built.
       */
      vol_surface_id: string;
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Allow deterministic fallbacks when SABR grid corners are missing during interpolation.
       *
       * If `false` (default), missing corner buckets are treated as an error instead of
       * silently substituting a nearby bucket.
       */
      allow_sabr_missing_bucket_fallback?: boolean;
      /**
       * Base date for the calibration.
       */
      base_date: valuations.DateWire;
      /**
       * Optional calendar identifier for date adjustments.
       */
      calendar_id?: string | null;
      /**
       * Currency for the swaption surface.
       */
      currency: valuations.Currency;
      /**
       * Discount curve identifier for pricing.
       */
      discount_curve_id: valuations.Id;
      /**
       * Optional day count convention for fixed-leg coupon accrual only.
       * Option expiry and variance always use ACT/365F.
       */
      fixed_day_count?: valuations.DayCount | null;
      /**
       * Optional forward curve identifier (if different from discount curve).
       */
      forward_id?: string | null;
      kind: "swaption_vol";
      /**
       * SABR beta parameter (typically 0.0 for normal, 1.0 for lognormal).
       */
      sabr_beta?: number;
      /**
       * Extrapolation policy used when interpolating SABR parameters across the
       * expiry–tenor grid for target points that do not have a directly calibrated bucket.
       */
      sabr_extrapolation?: SurfaceExtrapolationPolicy;
      /**
       * Optional floating index identifier used to resolve market swap conventions.
       *
       * Swaption forward/par rate calculations require swap schedule conventions (fixed frequency,
       * day count, calendar, BDC) that are now indexed off a rate index conventions registry.
       *
       * If omitted, individual swaption quotes must provide `float_leg_conventions.index`.
       */
      swap_index?: valuations.Id | null;
      /**
       * Target option expiry times in ACT/365F years from `base_date`, independent
       * of the fixed-leg coupon day-count convention.
       */
      target_expiries?: number[];
      /**
       * Target tenor times (in years) for the surface grid.
       */
      target_tenors?: number[];
      /**
       * Volatility quoting convention (normal or lognormal).
       */
      vol_convention?: SwaptionVolConvention;
      /**
       * Identifier for the volatility surface.
       */
      vol_surface_id: string;
      /**
       * Maximum absolute error of any fitted volatility quote; defaults to 0.0015.
       *
       * This is distinct from `plan.settings.tolerance` (solver tolerance). For swaption-vol
       * calibration, success should reflect whether the fitted smile residuals are within a
       * market-appropriate tolerance (e.g., 10–20 normal vol bp), not machine epsilon.
       * Normal quotes use decimal rate per square-root year; Black quotes use
       * dimensionless annual volatility. Errors are never scaled by vega.
       */
      vol_tolerance?: number | null;
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Base date for the calibration.
       */
      base_date: valuations.DateWire;
      /**
       * Business day convention for synthetic tranche schedule adjustments.
       */
      business_day_convention?: valuations.BusinessDayConvention | null;
      /**
       * Optional calendar identifier for schedule generation and date adjustments.
       */
      calendar_id?: string | null;
      /**
       * Fixed dependence law used to infer all detachment correlations.
       */
      copula: CopulaSpec;
      /**
       * Currency used for synthetic tranche pricing.
       */
      currency: valuations.Currency;
      /**
       * Explicit output ID, unique to this fitted index series, version and maturity.
       */
      curve_id: valuations.Id;
      /**
       * Contractual date regime of the synthetic tranches (record
       * CALIBRATION-FRAMEWORK-007, O7): `standard` CDS roll dates (20th of
       * Mar/Jun/Sep/Dec) or `bespoke` for a schedule from the convention
       * frequency and stub. Required; there is no default regime.
       */
      date_regime: CdsDateRegime;
      /**
       * Day count convention for synthetic tranche premium accrual.
       */
      day_count?: valuations.DayCount | null;
      /**
       * Expected tranche detachment points as decimals in `(0, 1]` (e.g. `0.03`
       * for 3%), the same unit as `CdsTrancheQuote.detachment`. When non-empty,
       * every quote must match one point and every point must be quoted.
       */
      detachment_points?: number[];
      /**
       * Discount curve identifier for pricing.
       */
      discount_curve_id: valuations.Id;
      /**
       * Payment frequency for synthetic tranches (e.g., quarterly).
       */
      frequency?: valuations.Tenor | null;
      /**
       * Credit index identifier (e.g., CDX, iTraxx).
       */
      index_id: string;
      /**
       * Published version of the series, starting at one.
       */
      index_version: number;
      kind: "base_correlation";
      /**
       * Literal contractual maturity of every calibration tranche.
       */
      maturity: valuations.DateWire;
      /**
       * Notional used to price synthetic tranches during calibration.
       *
       * Calibration can be expressed in upfront % terms, so this is typically left
       * as unit-notional unless you have a specific reason to change it.
       */
      notional?: number;
      /**
       * Series number of the credit index.
       */
      series: number;
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Valuation close used for quote accrual and protection.
       */
      base_date: valuations.DateWire;
      /**
       * Market-implied flat correlation for the tranche.
       */
      correlation: number;
      /**
       * Contractual tranche schedule, matching the terms of the observed quote.
       */
      date_regime: CdsDateRegime;
      /**
       * Feasible domain for `df` as `(lower_bound, upper_bound)`.
       *
       * Both bounds must be in `(2, 1e8]` and the lower bound must be strictly
       * smaller than the upper bound. A typical range is `(2.1, 50.0)`.
       *
       * @minItems 2
       * @maxItems 2
       */
      df_bounds?: [number, number];
      /**
       * Discounting source for settlement, premium and protection cashflows.
       */
      discount_curve_id: valuations.Id;
      /**
       * Authored market ID for the fitted degrees of freedom and companion correlation basis.
       */
      fit_id: string;
      /**
       * Starting guess for degrees of freedom (typically 4-10).
       */
      initial_df?: number;
      kind: "student_t";
      /**
       * Positive original pool notional in the tranche quote currency.
       */
      notional: number;
      /**
       * Identifier for the reference tranche instrument.
       */
      tranche_instrument_id: string;
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Base date for the calibration.
       */
      base_date: valuations.DateWire;
      /**
       * Currency for conventions.
       */
      currency: valuations.Currency;
      /**
       * Discount curve ID (must already exist in market context).
       */
      curve_id: valuations.Id;
      /**
       * Required positive maximum implied-quote error in quoted volatility units.
       * Normal quotes use decimal rate volatility; Black quotes use relative volatility.
       * This acceptance budget is independent of the numerical solver tolerance.
       */
      fit_tolerance: number;
      /**
       * Optional initial guess for mean reversion κ.
       */
      initial_kappa?: number | null;
      /**
       * Optional initial guess for short rate vol σ.
       */
      initial_sigma?: number | null;
      kind: "hull_white";
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Base date for the calibration.
       */
      base_date: valuations.DateWire;
      /**
       * Currency for conventions.
       */
      currency: valuations.Currency;
      /**
       * Discount curve ID (must already exist in market context).
       */
      discount_curve_id: valuations.Id;
      /**
       * Required positive maximum implied-quote error in quoted volatility units.
       * Normal quotes use decimal rate volatility; Black quotes use relative volatility.
       * This acceptance budget is independent of the numerical solver tolerance.
       */
      fit_tolerance: number;
      /**
       * Optional source mean reversion κ. Required for one-quote calibration.
       */
      fixed_kappa?: number | null;
      /**
       * Forward/projection curve ID. If equal to `discount_curve_id`, the
       * discount curve is used as the single-curve projection proxy.
       */
      forward_curve_id: valuations.Id;
      /**
       * Term-rate index defining settlement, reset tenor, accrual day count,
       * calendar, business-day adjustments, and payment lag for caplets.
       * Its currency must match `currency`; overnight indices are unsupported.
       */
      index_id: valuations.Id;
      /**
       * Optional initial guess for mean reversion κ when solving both κ and σ.
       */
      initial_kappa?: number | null;
      /**
       * Optional initial guess for short-rate volatility σ when solving both κ and σ.
       */
      initial_sigma?: number | null;
      kind: "cap_floor_hull_white";
      /**
       * Scalar short-rate volatility or a term structure bootstrapped across the dated strips.
       */
      volatility_mode?: HullWhiteVolatilityMode;
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Base date for the surface.
       */
      base_date: valuations.DateWire;
      /**
       * Discount curve ID (optional).
       */
      discount_curve_id?: valuations.Id | null;
      /**
       * Optional continuous dividend yield in decimal units. Without an override,
       * uses the unitless market scalar `"<underlying_ticker>-DIVYIELD"`. When a
       * discount curve is supplied, a matching cash-dividend schedule may supply
       * carry instead; otherwise an explicit yield is required.
       */
      dividend_yield_override?: number | null;
      /**
       * Required fitted-slice tail policy for materializing expiry nodes beyond the quoted range.
       */
      expiry_extrapolation: FittedExpiryExtrapolation;
      kind: "svi_surface";
      /**
       * Maximum absolute annual Black volatility error on each original fitted-slice quote.
       * Must be finite and nonnegative. Zero requires exact agreement.
       */
      slice_vol_tolerance: number;
      /**
       * Optional spot price override.
       */
      spot_override?: number | null;
      /**
       * Target expiries for calibration.
       */
      target_expiries?: number[];
      /**
       * Target strikes for calibration.
       */
      target_strikes?: number[];
      /**
       * Underlying instrument ticker.
       */
      underlying_ticker: string;
      /**
       * Identifier for the volatility surface being built.
       */
      vol_surface_id: string;
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Base date for the curve.
       */
      base_date: valuations.DateWire;
      /**
       * Step-level conventions for pricing and curve time axis.
       */
      conventions?: RatesStepConventions;
      /**
       * Foreign currency being calibrated.
       */
      currency: valuations.Currency;
      /**
       * Identifier for the foreign discount curve being built.
       */
      curve_id: valuations.Id;
      /**
       * Identifier for the pre-calibrated domestic discount curve.
       */
      domestic_discount_id: valuations.Id;
      /**
       * Extrapolation policy for the foreign curve.
       */
      extrapolation?: ExtrapolationPolicy;
      /**
       * T+0 cash FX rate (domestic per foreign), used when a quote omits `spot_fx`.
       *
       * Covered-interest parity from today needs the cash FX, not the screen
       * "spot". Market spot is T+2 for most G10 pairs and T+1 for USD/CAD;
       * convert to T+0 using ON/TN points before passing the rate here.
       * Mixing T+2 screen spot with T+0 discounting biases long-tenor basis
       * by roughly 1–2 bp.
       */
      fx_spot: number;
      /**
       * Interpolation style for the constructed foreign discount curve.
       *
       * Defaults to log-linear discount factors. `Linear` remains available
       * only when explicitly requested.
       */
      interpolation?: InterpStyle;
      kind: "xccy_basis";
      /**
       * Sequential bootstrap method. `GlobalSolve` is unsupported and rejected.
       */
      method?: CalibrationMethod;
      /**
       * Collateral currency of each supplementary foreign rate quote, keyed by exact quote ID.
       * Each deposit or swap must be collateralized in the domestic currency of the XCCY pair.
       */
      rate_anchor_collateral?: {
        [k: string]: valuations.Currency;
      };
    }
  | {
      /**
       * Unique identifier for the object being calibrated in this step.
       */
      id: string;
      /**
       * Reference to a named quote set in the parent plan.
       */
      quote_set: string;
      /**
       * Base date for the curve.
       */
      base_date: valuations.DateWire;
      /**
       * Currency shared by the source and all calibration instruments.
       */
      currency: valuations.Currency;
      /**
       * Identifier of the analytical discount source being fitted.
       */
      curve_id: valuations.Id;
      /**
       * Independent index projection for swaps. When absent, eligible overnight
       * observations project from the fitted discount factors.
       */
      forward_curve_id?: valuations.Id | null;
      /**
       * Optional initial parameter guesses.
       */
      initial_params?: NelsonSiegelModel | null;
      kind: "parametric";
      /**
       * Nelson-Siegel variant (NS or NSS). Authoring defaults to NS.
       */
      model: NsVariant;
    };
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
 * | `compounded_with_observation_shift` | as above, observations and weights shifted | ISDA 2021 observation shift |
 * | `compounded_with_rate_cutoff` | as above, last fixings frozen | ARRC lockout / SWPM "Rate Cut-Off Days" |
 *
 * Day counts are business days and must be non-negative.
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
         * Business days to shift both observation dates and weights.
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
 * Enum of supported interpolation styles. The default is `Linear`.
 */
export type InterpStyle = "linear" | "log_linear" | "monotone_convex" | "cubic_hermite" | "piecewise_quadratic_forward";
/**
 * Calibration method selection (bootstrap vs global solve).
 *
 * Defines the numerical approach used to solve for curve/surface parameters.
 * Bootstrap is the traditional sequential approach, while GlobalSolve
 * solves all parameters simultaneously.
 *
 * # Variants
 * - `Bootstrap`: Traditional sequential bootstrap where each knot is solved
 *   independently based on the previous knots.
 * - `GlobalSolve`: Simultaneous optimization of all knots using Levenberg-Marquardt
 *   or Newton-Raphson.
 */
export type CalibrationMethod =
  | "bootstrap"
  | {
      global_solve: {
        /**
         * Use analytical Jacobian if available (otherwise finite-difference).
         */
        use_analytical_jacobian: boolean;
        [k: string]: unknown;
      };
    };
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
 * Seniority level for credit exposures.
 *
 * Order is **not** total — `SeniorSecured` is strictly senior to `Senior`,
 * `Subordinated`, and `Junior`, but the relative ordering of `Subordinated`
 * vs. `Junior` is jurisdiction-dependent. Do not rely on `Ord` semantics.
 */
export type Seniority = "senior_secured" | "senior" | "subordinated" | "junior";
/**
 * Tail used when sampling fitted equity smile slices outside their expiry range.
 */
export type FittedExpiryExtrapolation = "error" | "flat_total_variance";
/**
 * Extrapolation policy for volatility surface construction.
 */
export type SurfaceExtrapolationPolicy = "error" | "clamp";
/**
 * Volatility quoting convention for swaptions.
 */
export type SwaptionVolConvention =
  | "normal"
  | "lognormal"
  | {
      shifted_lognormal: {
        /**
         * Finite signed additive shift in decimal rate units, applied to
         * both forwards and strikes and retained in calibrated artifacts.
         * The effective forward and strikes must be positive.
         */
        shift: number;
        [k: string]: unknown;
      };
    };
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
       * Volatility of the factor loading (correlation vol proxy)
       */
      loading_volatility: number;
      type: "random_factor_loading";
    }
  | {
      type: "multi_factor";
    };
/**
 * Named contractual date regime of a CDS product.
 *
 * The regime owns how the premium grid, its stub and its endpoints are
 * derived; no regime is inferred and none is a default.
 */
export type CdsDateRegime = "standard" | "bespoke";
/**
 * Parameters for Hull-White 1-factor calibration to cap/floor volatility quotes.
 */
export type HullWhiteVolatilityMode = "scalar" | "piecewise";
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
 * Nelson-Siegel model variant selector.
 */
export type NsVariant = "ns" | "nss";
/**
 * A pre-built calibrated market object.
 *
 * Variants are tagged via serde as `{"kind": "<snake_case_variant>", ...}` so
 * callers can author flat heterogeneous lists in JSON/YAML. Each wrapped
 * curve or surface contributes its own derived JSON Schema.
 */
export type PriorMarketObject =
  | {
      /**
       * Valuation date at which the volatility clock starts.
       */
      base_date: valuations.DateWire;
      /**
       * Mean reversion in inverse model years, finite and positive.
       */
      kappa: number;
      /**
       * Market roles identifying the fitted strip.
       */
      key: CapFloorHullWhiteKey;
      kind: "cap_floor_hw1f_model";
      /**
       * Volatility fitted together with this mean reversion.
       */
      volatility: CapFloorHullWhiteVolatility;
    }
  | {
      /**
       * Original pool principal fraction at which losses begin to affect the tranche.
       */
      attachment: number;
      /**
       * Valuation close at calibration.
       */
      base_date: valuations.DateWire;
      /**
       * Fixed asset correlation applied at both active tranche boundaries.
       */
      correlation: number;
      /**
       * Unitless Student-t degrees of freedom inferred from the quote, in `(2, 1e8]`.
       */
      degrees_of_freedom: number;
      /**
       * Original pool principal fraction at which the tranche is exhausted.
       */
      detachment: number;
      /**
       * Discount role used to value premium, protection and settlement.
       */
      discount_curve_id: valuations.Id;
      /**
       * Authored identifier selected by trades using this fitted law.
       */
      id: string;
      /**
       * Market identifier of the index pool.
       */
      index_id: string;
      /**
       * Published version within the index series.
       */
      index_version: number;
      kind: "student_t_fit";
      /**
       * Literal contractual maturity of the quoted tranche.
       */
      maturity: valuations.DateWire;
      /**
       * Identifier of the original tranche quote.
       */
      quote_id: string;
      /**
       * Published index series.
       */
      series: number;
    }
  | {
      /**
       * Base date
       */
      base: valuations.DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Day count convention for discount time basis
       */
      day_count: valuations.DayCount;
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
      kind: "discount_curve";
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
    }
  | {
      /**
       * Base date.
       */
      base: valuations.DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Day-count convention for projection factor time basis.
       */
      day_count: valuations.DayCount;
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
      index_tenor?: valuations.Tenor | null;
      /**
       * Interpolation style.
       */
      interp_style: InterpStyle;
      kind: "forward_curve";
      /**
       * Time/factor pairs stored on the curve (must already contain origin `(0.0, 1.0)`).
       */
      knot_points: [number, number][];
      /**
       * Exact typed calibration replay recipe.
       */
      rate_calibration?: RateCalibrationRecipe | null;
      /**
       * Canonical source interpolation and accumulated continuous transformations.
       */
      transform?: ForwardCurveTransform | null;
    }
  | {
      /**
       * Merged continuous piecewise-linear intensity overlay in source-clock coordinates.
       */
      adjustment?: PiecewiseLinearAdjustment | null;
      /**
       * Base date.
       */
      base: valuations.DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Currency.
       */
      currency?: valuations.Currency | null;
      /**
       * Day count convention.
       */
      day_count: valuations.DayCount;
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
      kind: "hazard_curve";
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
    }
  | {
      /**
       * Anchor date represented by the `t = 0.0` CPI pillar.
       */
      base_date: valuations.DateWire;
      /**
       * Optional registered holiday calendar identifier (`"brbd"`, `"usny+target2"`, etc.).
       */
      calendar_id?: string | null;
      /**
       * Explicit day-count convention.
       */
      day_count: valuations.DayCount;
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
      kind: "inflation_curve";
      /**
       * Strictly increasing `(time_years, cpi_level)` pillars starting at `0.0`.
       */
      knot_points: [number, number][];
      series?: InflationSeries | null;
    }
  | {
      correlations: number[];
      detachment_points: number[];
      id: valuations.Id;
      kind: "base_correlation_curve";
    }
  | {
      /**
       * Accumulated continuous-zero shock adjustment on the source clock.
       */
      adjustment?: PiecewiseLinearAdjustment | null;
      /**
       * Base date.
       */
      base_date: valuations.DateWire;
      /**
       * Registered holiday calendar id for Bus/252.
       */
      calendar_id?: string | null;
      /**
       * Day count convention.
       */
      day_count: valuations.DayCount;
      /**
       * Curve identifier.
       */
      id: string;
      kind: "parametric_curve";
      /**
       * Validated Nelson-Siegel model parameters.
       */
      model: NelsonSiegelModel;
      /**
       * Original anchor date when the curve has been conditioned.
       */
      source_base_date?: valuations.DateWire | null;
    }
  | {
      /**
       * Base date
       */
      base: valuations.DateWire;
      /**
       * Registered holiday calendar for the source clock.
       */
      calendar_id?: string | null;
      /**
       * Day count convention
       */
      day_count: valuations.DayCount;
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
      kind: "price_curve";
      /**
       * Time/value pairs used to construct the curve
       */
      knot_points: [number, number][];
      /**
       * Native level family.
       */
      level_kind: PriceCurveKind;
    }
  | {
      /**
       * Base date
       */
      base: valuations.DateWire;
      /**
       * Registered holiday calendar for the source clock.
       */
      calendar_id?: string | null;
      /**
       * Day count convention
       */
      day_count: valuations.DayCount;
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
      kind: "volatility_index_curve";
      /**
       * Time/value pairs used to construct the curve
       */
      knot_points: [number, number][];
      /**
       * Native level family.
       */
      level_kind: PriceCurveKind;
    }
  | {
      /**
       * Additive displacements in forward/strike units, one per expiry for shifted Black quotes.
       */
      displacements?: number[] | null;
      /**
       * Strictly positive option expiry times in years.
       */
      expiries: number[];
      /**
       * Optional calibration clock mapping calendar dates to source expiry year fractions.
       */
      expiry_clock?: VolatilityClock | null;
      /**
       * Marks a flat surface: its one stored node (expiry 1, secondary
       * coordinate 1) is the volatility at every expiry and every strike or
       * tenor. Written only when true; a surface without it is an observed grid.
       */
      flat?: boolean;
      /**
       * Surface identifier.
       */
      id: string;
      /**
       * Interpolation contract.
       */
      interpolation_mode: VolInterpolationMode;
      kind: "vol_surface";
      /**
       * Quote convention.
       */
      quote_type: VolQuoteType;
      /**
       * Semantic meaning of the secondary axis.
       */
      secondary_axis: VolSurfaceAxis;
      /**
       * Secondary-axis coordinates (absolute strikes or positive underlying tenors).
       */
      secondary_values: number[];
      /**
       * Volatility values in row-major order.
       */
      vols_row_major: number[];
    };
/**
 * Absolute short-rate volatility per square root ACT/365F model year.
 */
export type CapFloorHullWhiteVolatility =
  | {
      scalar: number;
    }
  | {
      piecewise: PiecewiseConstantCurve;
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
        index_id: valuations.Id;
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
        index_id: valuations.Id;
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
        contract: valuations.Id;
        /**
         * Optional pre-computed convexity adjustment.
         */
        convexity_adjustment?: number | null;
        /**
         * Futures expiry date.
         */
        expiry: valuations.DateWire;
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
        index_id: valuations.Id;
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
        index_id: valuations.Id;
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
      tenor: valuations.Tenor;
    }
  | {
      date: valuations.DateWire;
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
        projection_curve_id: valuations.Id;
        [k: string]: unknown;
      };
    }
  | {
      linked_overnight: {
        /**
         * Source of the calibrated factors and original quote recipe.
         */
        discount_curve_id: valuations.Id;
        /**
         * Exact overnight fixing benchmark qualified by the calibration.
         */
        index_id: valuations.Id;
        /**
         * Identifier under which the overnight projection is queried.
         */
        projection_curve_id: valuations.Id;
        [k: string]: unknown;
      };
    }
  | {
      projection: {
        /**
         * Discount curve identifier used by the calibration instruments.
         */
        discount_curve_id: valuations.Id;
        [k: string]: unknown;
      };
    };
/**
 * Level family a [`PriceCurve`] represents.
 *
 * The kind determines level validation and the typed market-context lookup.
 */
export type PriceCurveKind = "price" | "vol_index";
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
 * Exact schema marker accepted by calibration envelopes.
 */
export type CalibrationSchema = "finstack_quant.calibration/1";
/**
 * Domain-specific trace entry types.
 *
 * Each variant captures relevant details for different types of computations:
 * - Calibration: solver steps as generic computation steps
 * - Pricing: cashflow-level PV breakdowns
 * - Waterfall: step-by-step payment allocations
 */
export type TraceEntry =
  | {
      /**
       * Cashflow amount (stored as f64 for JSON simplicity)
       */
      cashflow_amount: number;
      /**
       * Cashflow currency
       */
      cashflow_currency: string;
      /**
       * Discount curve ID used
       */
      curve_id: string;
      /**
       * Cashflow payment date (ISO8601)
       */
      date: valuations.DateWire;
      /**
       * Discount factor applied
       */
      discount_factor: number;
      kind: "cashflow_pv";
      /**
       * Present value of this cashflow
       */
      pv_amount: number;
      /**
       * PV currency
       */
      pv_currency: string;
      /**
       * Conditional survival probability to the payment date, `S(date) / S(as_of)`.
       *
       * Present for credit-risky valuations. Model default recovery is
       * attributed separately from the promised contractual payment.
       */
      survival_probability?: number | null;
    }
  | {
      /**
       * Step description
       */
      description: string;
      kind: "computation_step";
      /**
       * Arbitrary metadata (JSON object)
       */
      metadata?: {
        [k: string]: unknown;
      };
      /**
       * Step name
       */
      name: string;
    };
/**
 * Smile-model parameters fitted to one expiry slice of a volatility surface.
 *
 * The wire form is externally tagged by model: `{"sabr": {...}}` or
 * `{"svi": {...}}`.
 */
export type FittedSliceParameters =
  | {
      sabr: SabrParameters;
    }
  | {
      svi: SviParams;
    };
/**
 * Units of the residuals in [`CalibrationReport::residuals`],
 * [`CalibrationReport::max_residual`] and [`CalibrationReport::rmse`].
 *
 * The wire form is the snake_case variant name (for example
 * `"pv_per_unit_notional"`).
 */
export type ResidualUnits =
  | "pv_per_unit_notional"
  | "quoted_volatility"
  | "discounted_upfront_fraction"
  | "absolute_residual_over_step_tolerance";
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
 * Numerical procedure that produced a [`CalibrationReport`].
 *
 * The wire form is the snake_case variant name (for example
 * `"sequential_bootstrap"`).
 */
export type SolverMethod =
  | "sequential_bootstrap"
  | "global_fit_lm_weighted_lsq"
  | "per_slice_least_squares"
  | "scalar_root_find"
  | "scalar_minimization"
  | "plan_execution";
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
      base: valuations.DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Day count convention for discount time basis
       */
      day_count: valuations.DayCount;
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
      base: valuations.DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Day-count convention for projection factor time basis.
       */
      day_count: valuations.DayCount;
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
      index_tenor?: valuations.Tenor | null;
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
      base: valuations.DateWire;
      /**
       * Registered holiday calendar id of the business-day time axis.
       */
      calendar_id?: string | null;
      /**
       * Currency.
       */
      currency?: valuations.Currency | null;
      /**
       * Day count convention.
       */
      day_count: valuations.DayCount;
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
      base_date: valuations.DateWire;
      /**
       * Optional registered holiday calendar identifier (`"brbd"`, `"usny+target2"`, etc.).
       */
      calendar_id?: string | null;
      /**
       * Explicit day-count convention.
       */
      day_count: valuations.DayCount;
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
      series?: InflationSeries | null;
      type: "inflation";
    }
  | {
      correlations: number[];
      detachment_points: number[];
      id: valuations.Id;
      type: "base_correlation";
    }
  | {
      /**
       * Base date
       */
      base: valuations.DateWire;
      /**
       * Registered holiday calendar for the source clock.
       */
      calendar_id?: string | null;
      /**
       * Day count convention
       */
      day_count: valuations.DayCount;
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
      base_date: valuations.DateWire;
      /**
       * Registered holiday calendar id for Bus/252.
       */
      calendar_id?: string | null;
      /**
       * Day count convention.
       */
      day_count: valuations.DayCount;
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
      source_base_date?: valuations.DateWire | null;
      type: "parametric";
    };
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
 * Numeric schema revision for contracts whose sole supported revision is v1.
 */
export type SchemaVersion = number;
/**
 * Errors surfaced when an envelope is invalid or calibration fails.
 */
export type EnvelopeError =
  | {
      /**
       * Identifiers available at the time the step would run.
       */
      available: string[];
      kind: "missing_dependency";
      /**
       * The missing curve/surface identifier referenced by the step.
       */
      missing_id: string;
      /**
       * Step identifier.
       */
      step_id: string;
      /**
       * Zero-based index of the offending step in `plan.steps`.
       */
      step_index: number;
      /**
       * Step kind (e.g. `"forward"`, `"hazard"`).
       */
      step_kind: string;
      [k: string]: unknown;
    }
  | {
      /**
       * Defined `quote_set` names in the plan.
       */
      available: string[];
      kind: "undefined_quote_set";
      /**
       * The missing `quote_set` name as referenced by the step.
       */
      ref_name: string;
      /**
       * Step identifier.
       */
      step_id: string;
      /**
       * Zero-based index of the offending step.
       */
      step_index: number;
      /**
       * Closest-match suggestion (Levenshtein distance ≤ 3), if any.
       */
      suggestion?: string | null;
      [k: string]: unknown;
    }
  | {
      /**
       * Zero-based index of the conflicting declaration.
       */
      duplicate_index: number;
      /**
       * Zero-based index of the first declaration.
       */
      first_index: number;
      kind: "duplicate_step_id";
      /**
       * Duplicated step identifier.
       */
      step_id: string;
      [k: string]: unknown;
    }
  | {
      /**
       * Iterations performed before termination.
       */
      iterations: number;
      kind: "solver_not_converged";
      /**
       * Largest absolute residual at termination.
       */
      max_residual: number;
      /**
       * Step identifier.
       */
      step_id: string;
      /**
       * Configured solver tolerance.
       */
      tolerance: number;
      /**
       * Identifier of the worst-fitting quote, if known.
       */
      worst_quote_id?: string | null;
      /**
       * Residual of the worst-fitting quote, if known.
       */
      worst_quote_residual?: number | null;
      [k: string]: unknown;
    }
  | {
      kind: "quote_data_invalid";
      /**
       * Quote identifier that failed validation.
       */
      quote_id: string;
      /**
       * Human-readable reason describing the validation failure.
       */
      reason: string;
      /**
       * Step identifier consuming the quote.
       */
      step_id: string;
      [k: string]: unknown;
    }
  | {
      /**
       * Zero-based position of the datum in `market_data`.
       */
      datum_index: number;
      /**
       * Identifier of the invalid FX quote.
       */
      id: string;
      kind: "invalid_fx_spot_datum";
      /**
       * Why the FX quote could not be admitted.
       */
      reason: string;
      [k: string]: unknown;
    }
  | {
      /**
       * `"quote"` (shared namespace for the eight `*_quote` variants) or
       * the specific datum kind name for non-quote variants.
       *
       * Renamed to `datum_kind` in the Rust struct because the enum's serde
       * tag is already named `kind`; the JSON payload uses `datum_kind`.
       */
      datum_kind: string;
      /**
       * The duplicated identifier.
       */
      id: string;
      kind: "duplicate_market_datum_id";
      [k: string]: unknown;
    }
  | {
      /**
       * The unresolved quote identifier.
       */
      id: string;
      kind: "quote_id_not_in_market_data";
      /**
       * The named quote set in `plan.quote_sets`.
       */
      quote_set: string;
      [k: string]: unknown;
    }
  | {
      /**
       * Structured contract diagnostics retained by the bounded loader;
       * empty when the failure carried no per-pointer findings.
       */
      diagnostics?: StrictLoadDiagnostic[];
      kind: "strict_load";
      /**
       * Bounded parser or semantic-validation summary, including each
       * retained diagnostic's pointer and message.
       */
      message: string;
      [k: string]: unknown;
    }
  | {
      kind: "json_serialize";
      /**
       * Serializer-provided error description.
       */
      message: string;
      /**
       * Payload being serialized, e.g. `"CalibrationValidationReport"`.
       */
      target: string;
      [k: string]: unknown;
    };
/**
 * Number of coupon payments per year for the underlying swap in HW1F calibration.
 *
 * USD swaps are semi-annual (2), EUR swaps are annual (1).
 */
export type SwapFrequency = "annual" | "semi_annual" | "quarterly";
/**
 * Single-name CDS par-spread or upfront quote.
 */
export type CdsQuote =
  | {
      /**
       * Convention key (currency + doc clause).
       */
      convention: CdsConventionKey;
      /**
       * Reference entity name.
       */
      entity: string;
      /**
       * Unique identifier for the quote.
       */
      id: QuoteId;
      /**
       * Maturity pillar.
       */
      pillar: Pillar;
      /**
       * Recovery rate assumption (e.g. 0.40).
       */
      recovery_rate: number;
      /**
       * Par spread in basis points (e.g. 100.0).
       */
      spread_bp: number;
      type: "cds_par_spread";
    }
  | {
      /**
       * Convention key.
       */
      convention: CdsConventionKey;
      /**
       * Contractual running coupon in basis points (25.0, 100.0, 500.0 or 1000.0).
       */
      coupon_bp: number;
      /**
       * Reference entity name.
       */
      entity: string;
      /**
       * Unique identifier for the quote.
       */
      id: QuoteId;
      /**
       * Maturity pillar.
       */
      pillar: Pillar;
      /**
       * Recovery rate assumption.
       */
      recovery_rate: number;
      type: "cds_upfront";
      /**
       * Whether the fraction is a clean quote or actual buyer cash at settlement.
       */
      upfront_basis: CdsUpfrontBasis;
      /**
       * Signed upfront fraction of notional (0.01 is 1%).
       */
      upfront_pct: number;
    };
/**
 * Zero-coupon or year-on-year inflation swap quote.
 */
export type InflationQuote =
  | {
      inflation_swap: {
        /**
         * Per-instrument conventions
         */
        convention: InflationSwapConventionId;
        /**
         * Unique identifier for the quote.
         */
        id: QuoteId;
        /**
         * Inflation index identifier
         */
        index: string;
        /**
         * Swap maturity
         */
        maturity: valuations.DateWire;
        /**
         * Fixed rate (decimal)
         */
        rate: number;
      };
    }
  | {
      yoy_inflation_swap: {
        /**
         * Instrument-wide conventions
         */
        convention: InflationSwapConventionId;
        /**
         * Payment frequency
         */
        frequency: valuations.Tenor;
        /**
         * Unique identifier for the quote.
         */
        id: QuoteId;
        /**
         * Inflation index identifier
         */
        index: string;
        /**
         * Swap maturity
         */
        maturity: valuations.DateWire;
        /**
         * Fixed rate (decimal)
         */
        rate: number;
      };
    };
/**
 * Canonical tagged market quote.
 */
export type MarketQuote =
  | (
      | {
          class: "rates";
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Rate index identifier (e.g. "USD-SOFR-3M").
           */
          index: valuations.Id;
          /**
           * Maturity pillar; on the wire `{"tenor": {"count": 3, "unit": "months"}}`
           * or `{"date": "2024-01-01"}`.
           */
          pillar: Pillar;
          /**
           * Rate value (decimal).
           */
          rate: number;
          type: "deposit";
          [k: string]: unknown;
        }
      | {
          class: "rates";
          /**
           * End date pillar.
           */
          end: Pillar;
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Rate index identifier.
           */
          index: valuations.Id;
          /**
           * Rate value (decimal).
           */
          rate: number;
          /**
           * Start date pillar.
           */
          start: Pillar;
          type: "fra";
          [k: string]: unknown;
        }
      | {
          class: "rates";
          /**
           * Future contract identifier (e.g. "CME:SR3").
           */
          contract: IrFutureContractId;
          /**
           * Convexity adjustment as a decimal rate (Hull convention).
           *
           * The implied forward is
           * `forward = (100 - price) / 100 − convexity_adjustment`.
           * A positive adjustment lowers the futures-implied rate toward the true
           * forward. The wire field is required; the host authoring
           * constructor ([`RateQuote::futures`]) fills an omitted value
           * with [`RateQuote::DEFAULT_CONVEXITY_ADJUSTMENT`].
           */
          convexity_adjustment: number;
          /**
           * Last trading date of the future.
           *
           * The convention registry derives the underlying reference period from
           * this date. For in-arrears IMM contracts such as `CME:SR3`, pass the
           * business day before the ending IMM Wednesday, not the named contract
           * month's starting IMM date.
           */
          expiry: valuations.DateWire;
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Price of the future (e.g. 98.50).
           */
          price: number;
          type: "futures";
          [k: string]: unknown;
        }
      | {
          class: "rates";
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Rate index identifier (floating leg).
           */
          index: valuations.Id;
          /**
           * Maturity pillar of the swap.
           */
          pillar: Pillar;
          /**
           * Fixed rate (decimal) making the swap PV=0.
           */
          rate: number;
          /**
           * Optional spread over the index in decimal format (e.g., 0.0010 for 10 basis points).
           *
           * This spread is added to the floating leg rate. The value is in decimal format
           * and will be converted to basis points internally (multiplied by 10,000).
           */
          spread_decimal?: number | null;
          type: "swap";
          [k: string]: unknown;
        }
    )
  | (
      | {
          class: "cds";
          /**
           * Convention key (currency + doc clause).
           */
          convention: CdsConventionKey;
          /**
           * Reference entity name.
           */
          entity: string;
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Maturity pillar.
           */
          pillar: Pillar;
          /**
           * Recovery rate assumption (e.g. 0.40).
           */
          recovery_rate: number;
          /**
           * Par spread in basis points (e.g. 100.0).
           */
          spread_bp: number;
          type: "cds_par_spread";
          [k: string]: unknown;
        }
      | {
          class: "cds";
          /**
           * Convention key.
           */
          convention: CdsConventionKey;
          /**
           * Contractual running coupon in basis points (25.0, 100.0, 500.0 or 1000.0).
           */
          coupon_bp: number;
          /**
           * Reference entity name.
           */
          entity: string;
          /**
           * Unique identifier for the quote.
           */
          id: QuoteId;
          /**
           * Maturity pillar.
           */
          pillar: Pillar;
          /**
           * Recovery rate assumption.
           */
          recovery_rate: number;
          type: "cds_upfront";
          /**
           * Whether the fraction is a clean quote or actual buyer cash at settlement.
           */
          upfront_basis: CdsUpfrontBasis;
          /**
           * Signed upfront fraction of notional (0.01 is 1%).
           */
          upfront_pct: number;
          [k: string]: unknown;
        }
    )
  | {
      /**
       * Attachment point (decimal, e.g. 0.03).
       */
      attachment: number;
      class: "cds_tranche";
      /**
       * Convention key (currency + doc clause).
       */
      convention: CdsConventionKey;
      /**
       * Contractual running coupon of the tranche, in basis points.
       */
      coupon_bp: number;
      /**
       * Recognized credit events as of the quote close, in original pool units.
       */
      credit_events: TrancheCreditEvent[];
      /**
       * Detachment point (decimal, e.g. 0.07).
       */
      detachment: number;
      /**
       * Maximum accepted absolute repricing error as a fraction of original tranche notional.
       */
      fit_tolerance: number;
      /**
       * Unique identifier.
       */
      id: QuoteId;
      /**
       * Index identifier (e.g. CDX.NA.HY).
       */
      index: string;
      /**
       * Published version of this index series, starting at one.
       */
      index_version: number;
      /**
       * Maturity date.
       */
      maturity: valuations.DateWire;
      /**
       * CDS index series number.
       */
      series: number;
      /**
       * Contractual buyer cash settlement date for this quote.
       */
      settlement_date: valuations.DateWire;
      /**
       * Whether the signed upfront is clean or actual buyer settlement cash.
       */
      upfront_basis: CdsUpfrontBasis;
      /**
       * Upfront payment as a decimal fraction of tranche notional (e.g., -0.025 for -2.5%).
       */
      upfront_pct: number;
    }
  | (
      | {
          class: "inflation";
          inflation_swap: {
            /**
             * Per-instrument conventions
             */
            convention: InflationSwapConventionId;
            /**
             * Unique identifier for the quote.
             */
            id: QuoteId;
            /**
             * Inflation index identifier
             */
            index: string;
            /**
             * Swap maturity
             */
            maturity: valuations.DateWire;
            /**
             * Fixed rate (decimal)
             */
            rate: number;
          };
          [k: string]: unknown;
        }
      | {
          class: "inflation";
          yoy_inflation_swap: {
            /**
             * Instrument-wide conventions
             */
            convention: InflationSwapConventionId;
            /**
             * Payment frequency
             */
            frequency: valuations.Tenor;
            /**
             * Unique identifier for the quote.
             */
            id: QuoteId;
            /**
             * Inflation index identifier
             */
            index: string;
            /**
             * Swap maturity
             */
            maturity: valuations.DateWire;
            /**
             * Fixed rate (decimal)
             */
            rate: number;
          };
          [k: string]: unknown;
        }
    )
  | (
      | {
          class: "vol";
          option_vol: {
            /**
             * Option expiry
             */
            expiry: valuations.DateWire;
            /**
             * Unique identifier for the quote.
             */
            id: QuoteId;
            /**
             * Option type (Call or Put).
             */
            option_type: OptionType;
            /**
             * Strike
             */
            strike: number;
            /**
             * Underlying identifier
             */
            underlying: valuations.Id;
            /**
             * Implied volatility in decimal units (for example, `0.20` for 20%).
             */
            vol: number;
          };
          [k: string]: unknown;
        }
      | {
          class: "vol";
          swaption_vol: {
            /**
             * Option exercise conventions
             */
            convention: SwaptionConventionId;
            /**
             * Option expiry
             */
            expiry: valuations.DateWire;
            /**
             * Unique identifier for the quote.
             */
            id: QuoteId;
            /**
             * Underlying swap maturity date
             */
            maturity: valuations.DateWire;
            /**
             * Volatility quoting convention. Shifted Black quotes require a
             * `ShiftedLognormal` calibration plan supplying their displacement;
             * Hull-White calibration rejects them because its quote contract
             * carries no displacement.
             */
            quote_type: VolQuoteType;
            /**
             * Strike rate
             */
            strike: number;
            /**
             * Implied volatility in canonical decimal units: absolute rate
             * volatility for normal quotes and Black volatility for lognormal quotes.
             */
            vol: number;
          };
          [k: string]: unknown;
        }
      | {
          class: "vol";
          cap_floor_vol: {
            /**
             * Cap/floor maturity or caplet expiry.
             */
            expiry: valuations.DateWire;
            /**
             * Unique identifier for the quote.
             */
            id: QuoteId;
            /**
             * `true` for cap, `false` for floor.
             */
            is_cap: boolean;
            /**
             * Volatility quoting convention. Hull-White calibration accepts
             * normal and unshifted Black quotes; it rejects shifted Black
             * because this quote does not carry a displacement.
             */
            quote_type: VolQuoteType;
            /**
             * Strike rate.
             */
            strike: number;
            /**
             * Implied volatility in canonical decimal units: absolute rate
             * volatility for normal quotes and Black volatility for lognormal quotes.
             */
            vol: number;
          };
          [k: string]: unknown;
        }
    )
  | {
      /**
       * Basis spread in basis points on the base-currency leg.
       */
      basis_spread_bp: number;
      class: "xccy";
      /**
       * XCCY pair convention identifier (e.g., `EUR/USD-XCCY`).
       */
      convention: XccyConventionId;
      /**
       * Far-leg maturity pillar; near leg is the convention spot date.
       */
      far_pillar: Pillar;
      /**
       * Unique identifier for the quote.
       */
      id: QuoteId;
      /**
       * Optional spot FX quote (quote currency per 1 unit of base currency).
       */
      spot_fx?: number | null;
    };
/**
 * Deposit, FRA, futures or swap rate quote.
 */
export type RateQuote =
  | {
      /**
       * Unique identifier for the quote.
       */
      id: QuoteId;
      /**
       * Rate index identifier (e.g. "USD-SOFR-3M").
       */
      index: valuations.Id;
      /**
       * Maturity pillar; on the wire `{"tenor": {"count": 3, "unit": "months"}}`
       * or `{"date": "2024-01-01"}`.
       */
      pillar: Pillar;
      /**
       * Rate value (decimal).
       */
      rate: number;
      type: "deposit";
    }
  | {
      /**
       * End date pillar.
       */
      end: Pillar;
      /**
       * Unique identifier for the quote.
       */
      id: QuoteId;
      /**
       * Rate index identifier.
       */
      index: valuations.Id;
      /**
       * Rate value (decimal).
       */
      rate: number;
      /**
       * Start date pillar.
       */
      start: Pillar;
      type: "fra";
    }
  | {
      /**
       * Future contract identifier (e.g. "CME:SR3").
       */
      contract: IrFutureContractId;
      /**
       * Convexity adjustment as a decimal rate (Hull convention).
       *
       * The implied forward is
       * `forward = (100 - price) / 100 − convexity_adjustment`.
       * A positive adjustment lowers the futures-implied rate toward the true
       * forward. The wire field is required; the host authoring
       * constructor ([`RateQuote::futures`]) fills an omitted value
       * with [`RateQuote::DEFAULT_CONVEXITY_ADJUSTMENT`].
       */
      convexity_adjustment: number;
      /**
       * Last trading date of the future.
       *
       * The convention registry derives the underlying reference period from
       * this date. For in-arrears IMM contracts such as `CME:SR3`, pass the
       * business day before the ending IMM Wednesday, not the named contract
       * month's starting IMM date.
       */
      expiry: valuations.DateWire;
      /**
       * Unique identifier for the quote.
       */
      id: QuoteId;
      /**
       * Price of the future (e.g. 98.50).
       */
      price: number;
      type: "futures";
    }
  | {
      /**
       * Unique identifier for the quote.
       */
      id: QuoteId;
      /**
       * Rate index identifier (floating leg).
       */
      index: valuations.Id;
      /**
       * Maturity pillar of the swap.
       */
      pillar: Pillar;
      /**
       * Fixed rate (decimal) making the swap PV=0.
       */
      rate: number;
      /**
       * Optional spread over the index in decimal format (e.g., 0.0010 for 10 basis points).
       *
       * This spread is added to the floating leg rate. The value is in decimal format
       * and will be converted to basis points internally (multiplied by 10,000).
       */
      spread_decimal?: number | null;
      type: "swap";
    };
/**
 * Kind-tagged parameters of one calibration step, flattened into `CalibrationStep`.
 */
export type StepParams =
  | {
      /**
       * Base date for the curve.
       */
      base_date: valuations.DateWire;
      /**
       * Step-level conventions for pricing and curve time axis.
       */
      conventions?: RatesStepConventions;
      /**
       * Currency of the curve.
       */
      currency: valuations.Currency;
      /**
       * Identifier for the discount curve being built.
       */
      curve_id: valuations.Id;
      /**
       * Extrapolation policy for the curve.
       */
      extrapolation?: ExtrapolationPolicy;
      /**
       * Interpolation style for the constructed discount curve.
       *
       * Defaults to log-linear discount factors, preserving positive discount
       * factors and piecewise-constant continuously compounded forwards.
       * `Linear` remains available only when explicitly requested.
       */
      interpolation?: InterpStyle;
      kind: "discount";
      /**
       * Calibration method to use.
       */
      method?: CalibrationMethod;
      /**
       * Optional shared overnight projection role; mutually exclusive with an independent projection curve.
       */
      overnight_projection?: OvernightProjection | null;
      /**
       * Optional forward curve ID for pricing (if needed).
       */
      pricing_forward_id?: valuations.Id | null;
    }
  | {
      /**
       * Base date for the curve.
       */
      base_date: valuations.DateWire;
      /**
       * Step-level conventions for pricing and curve time axis.
       */
      conventions?: RatesStepConventions;
      /**
       * Currency of the curve.
       */
      currency: valuations.Currency;
      /**
       * Identifier for the forward curve being built.
       */
      curve_id: valuations.Id;
      /**
       * Identifier for the discount curve to use.
       */
      discount_curve_id: valuations.Id;
      /**
       * Policy controlling queries beyond the final calibrated pillar time.
       */
      extrapolation?: ExtrapolationPolicy;
      /**
       * Contractual index tenor metadata attached to the calibrated forward curve.
       */
      index_tenor?: valuations.Tenor | null;
      /**
       * Interpolation style for the constructed forward curve's projection factors.
       *
       * Defaults to log-linear factor interpolation (`log_linear`). All five
       * [`InterpStyle`] variants (`linear`, `log_linear`, `cubic_hermite`,
       * `piecewise_quadratic_forward`, `monotone_convex`) are supported on the
       * underlying positive projection-factor evaluator.
       */
      interpolation?: InterpStyle;
      kind: "forward";
      /**
       * Calibration method to use.
       *
       * Forward curves require [`CalibrationMethod::GlobalSolve`], which is the
       * default (finite-difference Jacobian). Sequential bootstrap is rejected
       * because contractual off-grid reset intervals couple adjacent rates
       * through projection discount factors.
       */
      method?: CalibrationMethod;
    }
  | {
      /**
       * Base date for the curve.
       */
      base_date: valuations.DateWire;
      /**
       * Optional CDS valuation convention used by synthetic CDS instruments
       * during hazard calibration and rebootstrap.
       */
      cds_valuation_convention?: CdsValuationConvention | null;
      /**
       * Currency of the curve.
       */
      currency: valuations.Currency;
      /**
       * Identifier for the hazard curve being built.
       */
      curve_id: valuations.Id;
      /**
       * Identifier for the discount curve to use.
       */
      discount_curve_id: valuations.Id;
      /**
       * Optional CDS documentation-clause assertion.
       *
       * Hazard schedule conventions come from the quote `CdsConventionKey`. When
       * this field is set, it must be consistent with those quote-derived
       * conventions (the exact clause, including its restructuring terms).
       */
      doc_clause?: string | null;
      /**
       * Entity name.
       */
      entity: string;
      kind: "hazard";
      /**
       * Calibration method to use.
       */
      method?: CalibrationMethod;
      /**
       * Notional used to price synthetic CDS instruments during calibration.
       *
       * Calibration normalizes residuals by notional, so this is typically left as
       * the unit-notional default unless you have a specific reason to change it.
       */
      notional?: number;
      /**
       * Required recovery-rate assumption as a decimal fraction in `[0, 1]`.
       */
      recovery_rate: number;
      /**
       * Seniority of the debt. Authoring defaults to senior unsecured.
       */
      seniority: Seniority;
    }
  | {
      /**
       * Explicit contractual reference CPI at the start date, after lag and interpolation.
       * This denominator is independent of the projection source's origin CPI.
       */
      base_cpi: number;
      /**
       * Valuation and calibration-instrument start date, independent of the source origin.
       */
      base_date: valuations.DateWire;
      /**
       * Source-clock holiday calendar; required for business-day clocks.
       */
      calendar_id?: string | null;
      /**
       * Currency of the curve.
       */
      currency: valuations.Currency;
      /**
       * Identifier for the inflation curve being built.
       */
      curve_id: valuations.Id;
      /**
       * Complete source-clock convention used for every projected anchor.
       */
      day_count: valuations.DayCount;
      /**
       * Identifier for the discount curve to use.
       */
      discount_curve_id: valuations.Id;
      /**
       * Explicit scalar CPI tail policy, applied without lag or normalization.
       */
      extrapolation: ExtrapolationPolicy;
      /**
       * Reference index (e.g. "USA-CPI-U").
       */
      index: string;
      /**
       * Interpolation style for the curve.
       */
      interpolation: InterpStyle;
      kind: "inflation";
      /**
       * Calibration method to use.
       */
      method?: CalibrationMethod;
      /**
       * Notional used to price synthetic inflation swaps during calibration.
       *
       * Calibration normalizes residuals by notional, so this is typically left as
       * the unit-notional default unless you have a specific reason to change it.
       */
      notional?: number;
      /**
       * Explicit contractual month observation lag (e.g. "3M"); "none" means zero months.
       * Overrides the quote convention's lag without changing the projection source origin.
       */
      observation_lag: string;
      /**
       * Finite positive absolute CPI level at the projection source's origin.
       */
      source_base_cpi: number;
      /**
       * Explicit original date of the absolute CPI projection source.
       */
      source_base_date: valuations.DateWire;
    }
  | {
      /**
       * Base date for the surface.
       */
      base_date: valuations.DateWire;
      /**
       * SABR Beta parameter.
       */
      beta?: number;
      /**
       * Discount curve ID.
       */
      discount_curve_id?: valuations.Id | null;
      /**
       * Optional dividend yield override.
       */
      dividend_yield_override?: number | null;
      /**
       * Required fitted-slice tail policy for materializing expiry nodes beyond the quoted range.
       */
      expiry_extrapolation: FittedExpiryExtrapolation;
      kind: "vol_surface";
      /**
       * Optional spot price override.
       */
      spot_override?: number | null;
      /**
       * Target expiries for calibration.
       */
      target_expiries?: number[];
      /**
       * Target strikes for calibration.
       */
      target_strikes?: number[];
      /**
       * Identifier for the underlying instrument.
       */
      underlying_ticker: string;
      /**
       * Identifier for the volatility surface being built.
       */
      vol_surface_id: string;
    }
  | {
      /**
       * Allow deterministic fallbacks when SABR grid corners are missing during interpolation.
       *
       * If `false` (default), missing corner buckets are treated as an error instead of
       * silently substituting a nearby bucket.
       */
      allow_sabr_missing_bucket_fallback?: boolean;
      /**
       * Base date for the calibration.
       */
      base_date: valuations.DateWire;
      /**
       * Optional calendar identifier for date adjustments.
       */
      calendar_id?: string | null;
      /**
       * Currency for the swaption surface.
       */
      currency: valuations.Currency;
      /**
       * Discount curve identifier for pricing.
       */
      discount_curve_id: valuations.Id;
      /**
       * Optional day count convention for fixed-leg coupon accrual only.
       * Option expiry and variance always use ACT/365F.
       */
      fixed_day_count?: valuations.DayCount | null;
      /**
       * Optional forward curve identifier (if different from discount curve).
       */
      forward_id?: string | null;
      kind: "swaption_vol";
      /**
       * SABR beta parameter (typically 0.0 for normal, 1.0 for lognormal).
       */
      sabr_beta?: number;
      /**
       * Extrapolation policy used when interpolating SABR parameters across the
       * expiry–tenor grid for target points that do not have a directly calibrated bucket.
       */
      sabr_extrapolation?: SurfaceExtrapolationPolicy;
      /**
       * Optional floating index identifier used to resolve market swap conventions.
       *
       * Swaption forward/par rate calculations require swap schedule conventions (fixed frequency,
       * day count, calendar, BDC) that are now indexed off a rate index conventions registry.
       *
       * If omitted, individual swaption quotes must provide `float_leg_conventions.index`.
       */
      swap_index?: valuations.Id | null;
      /**
       * Target option expiry times in ACT/365F years from `base_date`, independent
       * of the fixed-leg coupon day-count convention.
       */
      target_expiries?: number[];
      /**
       * Target tenor times (in years) for the surface grid.
       */
      target_tenors?: number[];
      /**
       * Volatility quoting convention (normal or lognormal).
       */
      vol_convention?: SwaptionVolConvention;
      /**
       * Identifier for the volatility surface.
       */
      vol_surface_id: string;
      /**
       * Maximum absolute error of any fitted volatility quote; defaults to 0.0015.
       *
       * This is distinct from `plan.settings.tolerance` (solver tolerance). For swaption-vol
       * calibration, success should reflect whether the fitted smile residuals are within a
       * market-appropriate tolerance (e.g., 10–20 normal vol bp), not machine epsilon.
       * Normal quotes use decimal rate per square-root year; Black quotes use
       * dimensionless annual volatility. Errors are never scaled by vega.
       */
      vol_tolerance?: number | null;
    }
  | {
      /**
       * Base date for the calibration.
       */
      base_date: valuations.DateWire;
      /**
       * Business day convention for synthetic tranche schedule adjustments.
       */
      business_day_convention?: valuations.BusinessDayConvention | null;
      /**
       * Optional calendar identifier for schedule generation and date adjustments.
       */
      calendar_id?: string | null;
      /**
       * Fixed dependence law used to infer all detachment correlations.
       */
      copula: CopulaSpec;
      /**
       * Currency used for synthetic tranche pricing.
       */
      currency: valuations.Currency;
      /**
       * Explicit output ID, unique to this fitted index series, version and maturity.
       */
      curve_id: valuations.Id;
      /**
       * Contractual date regime of the synthetic tranches (record
       * CALIBRATION-FRAMEWORK-007, O7): `standard` CDS roll dates (20th of
       * Mar/Jun/Sep/Dec) or `bespoke` for a schedule from the convention
       * frequency and stub. Required; there is no default regime.
       */
      date_regime: CdsDateRegime;
      /**
       * Day count convention for synthetic tranche premium accrual.
       */
      day_count?: valuations.DayCount | null;
      /**
       * Expected tranche detachment points as decimals in `(0, 1]` (e.g. `0.03`
       * for 3%), the same unit as `CdsTrancheQuote.detachment`. When non-empty,
       * every quote must match one point and every point must be quoted.
       */
      detachment_points?: number[];
      /**
       * Discount curve identifier for pricing.
       */
      discount_curve_id: valuations.Id;
      /**
       * Payment frequency for synthetic tranches (e.g., quarterly).
       */
      frequency?: valuations.Tenor | null;
      /**
       * Credit index identifier (e.g., CDX, iTraxx).
       */
      index_id: string;
      /**
       * Published version of the series, starting at one.
       */
      index_version: number;
      kind: "base_correlation";
      /**
       * Literal contractual maturity of every calibration tranche.
       */
      maturity: valuations.DateWire;
      /**
       * Notional used to price synthetic tranches during calibration.
       *
       * Calibration can be expressed in upfront % terms, so this is typically left
       * as unit-notional unless you have a specific reason to change it.
       */
      notional?: number;
      /**
       * Series number of the credit index.
       */
      series: number;
    }
  | {
      /**
       * Valuation close used for quote accrual and protection.
       */
      base_date: valuations.DateWire;
      /**
       * Market-implied flat correlation for the tranche.
       */
      correlation: number;
      /**
       * Contractual tranche schedule, matching the terms of the observed quote.
       */
      date_regime: CdsDateRegime;
      /**
       * Feasible domain for `df` as `(lower_bound, upper_bound)`.
       *
       * Both bounds must be in `(2, 1e8]` and the lower bound must be strictly
       * smaller than the upper bound. A typical range is `(2.1, 50.0)`.
       *
       * @minItems 2
       * @maxItems 2
       */
      df_bounds?: [number, number];
      /**
       * Discounting source for settlement, premium and protection cashflows.
       */
      discount_curve_id: valuations.Id;
      /**
       * Authored market ID for the fitted degrees of freedom and companion correlation basis.
       */
      fit_id: string;
      /**
       * Starting guess for degrees of freedom (typically 4-10).
       */
      initial_df?: number;
      kind: "student_t";
      /**
       * Positive original pool notional in the tranche quote currency.
       */
      notional: number;
      /**
       * Identifier for the reference tranche instrument.
       */
      tranche_instrument_id: string;
    }
  | {
      /**
       * Base date for the calibration.
       */
      base_date: valuations.DateWire;
      /**
       * Currency for conventions.
       */
      currency: valuations.Currency;
      /**
       * Discount curve ID (must already exist in market context).
       */
      curve_id: valuations.Id;
      /**
       * Required positive maximum implied-quote error in quoted volatility units.
       * Normal quotes use decimal rate volatility; Black quotes use relative volatility.
       * This acceptance budget is independent of the numerical solver tolerance.
       */
      fit_tolerance: number;
      /**
       * Optional initial guess for mean reversion κ.
       */
      initial_kappa?: number | null;
      /**
       * Optional initial guess for short rate vol σ.
       */
      initial_sigma?: number | null;
      kind: "hull_white";
    }
  | {
      /**
       * Base date for the calibration.
       */
      base_date: valuations.DateWire;
      /**
       * Currency for conventions.
       */
      currency: valuations.Currency;
      /**
       * Discount curve ID (must already exist in market context).
       */
      discount_curve_id: valuations.Id;
      /**
       * Required positive maximum implied-quote error in quoted volatility units.
       * Normal quotes use decimal rate volatility; Black quotes use relative volatility.
       * This acceptance budget is independent of the numerical solver tolerance.
       */
      fit_tolerance: number;
      /**
       * Optional source mean reversion κ. Required for one-quote calibration.
       */
      fixed_kappa?: number | null;
      /**
       * Forward/projection curve ID. If equal to `discount_curve_id`, the
       * discount curve is used as the single-curve projection proxy.
       */
      forward_curve_id: valuations.Id;
      /**
       * Term-rate index defining settlement, reset tenor, accrual day count,
       * calendar, business-day adjustments, and payment lag for caplets.
       * Its currency must match `currency`; overnight indices are unsupported.
       */
      index_id: valuations.Id;
      /**
       * Optional initial guess for mean reversion κ when solving both κ and σ.
       */
      initial_kappa?: number | null;
      /**
       * Optional initial guess for short-rate volatility σ when solving both κ and σ.
       */
      initial_sigma?: number | null;
      kind: "cap_floor_hull_white";
      /**
       * Scalar short-rate volatility or a term structure bootstrapped across the dated strips.
       */
      volatility_mode?: HullWhiteVolatilityMode;
    }
  | {
      /**
       * Base date for the surface.
       */
      base_date: valuations.DateWire;
      /**
       * Discount curve ID (optional).
       */
      discount_curve_id?: valuations.Id | null;
      /**
       * Optional continuous dividend yield in decimal units. Without an override,
       * uses the unitless market scalar `"<underlying_ticker>-DIVYIELD"`. When a
       * discount curve is supplied, a matching cash-dividend schedule may supply
       * carry instead; otherwise an explicit yield is required.
       */
      dividend_yield_override?: number | null;
      /**
       * Required fitted-slice tail policy for materializing expiry nodes beyond the quoted range.
       */
      expiry_extrapolation: FittedExpiryExtrapolation;
      kind: "svi_surface";
      /**
       * Maximum absolute annual Black volatility error on each original fitted-slice quote.
       * Must be finite and nonnegative. Zero requires exact agreement.
       */
      slice_vol_tolerance: number;
      /**
       * Optional spot price override.
       */
      spot_override?: number | null;
      /**
       * Target expiries for calibration.
       */
      target_expiries?: number[];
      /**
       * Target strikes for calibration.
       */
      target_strikes?: number[];
      /**
       * Underlying instrument ticker.
       */
      underlying_ticker: string;
      /**
       * Identifier for the volatility surface being built.
       */
      vol_surface_id: string;
    }
  | {
      /**
       * Base date for the curve.
       */
      base_date: valuations.DateWire;
      /**
       * Step-level conventions for pricing and curve time axis.
       */
      conventions?: RatesStepConventions;
      /**
       * Foreign currency being calibrated.
       */
      currency: valuations.Currency;
      /**
       * Identifier for the foreign discount curve being built.
       */
      curve_id: valuations.Id;
      /**
       * Identifier for the pre-calibrated domestic discount curve.
       */
      domestic_discount_id: valuations.Id;
      /**
       * Extrapolation policy for the foreign curve.
       */
      extrapolation?: ExtrapolationPolicy;
      /**
       * T+0 cash FX rate (domestic per foreign), used when a quote omits `spot_fx`.
       *
       * Covered-interest parity from today needs the cash FX, not the screen
       * "spot". Market spot is T+2 for most G10 pairs and T+1 for USD/CAD;
       * convert to T+0 using ON/TN points before passing the rate here.
       * Mixing T+2 screen spot with T+0 discounting biases long-tenor basis
       * by roughly 1–2 bp.
       */
      fx_spot: number;
      /**
       * Interpolation style for the constructed foreign discount curve.
       *
       * Defaults to log-linear discount factors. `Linear` remains available
       * only when explicitly requested.
       */
      interpolation?: InterpStyle;
      kind: "xccy_basis";
      /**
       * Sequential bootstrap method. `GlobalSolve` is unsupported and rejected.
       */
      method?: CalibrationMethod;
      /**
       * Collateral currency of each supplementary foreign rate quote, keyed by exact quote ID.
       * Each deposit or swap must be collateralized in the domestic currency of the XCCY pair.
       */
      rate_anchor_collateral?: {
        [k: string]: valuations.Currency;
      };
    }
  | {
      /**
       * Base date for the curve.
       */
      base_date: valuations.DateWire;
      /**
       * Currency shared by the source and all calibration instruments.
       */
      currency: valuations.Currency;
      /**
       * Identifier of the analytical discount source being fitted.
       */
      curve_id: valuations.Id;
      /**
       * Independent index projection for swaps. When absent, eligible overnight
       * observations project from the fitted discount factors.
       */
      forward_curve_id?: valuations.Id | null;
      /**
       * Optional initial parameter guesses.
       */
      initial_params?: NelsonSiegelModel | null;
      kind: "parametric";
      /**
       * Nelson-Siegel variant (NS or NSS). Authoring defaults to NS.
       */
      model: NsVariant;
    };
/**
 * Option, swaption or cap/floor volatility quote.
 */
export type VolQuote =
  | {
      option_vol: {
        /**
         * Option expiry
         */
        expiry: valuations.DateWire;
        /**
         * Unique identifier for the quote.
         */
        id: QuoteId;
        /**
         * Option type (Call or Put).
         */
        option_type: OptionType;
        /**
         * Strike
         */
        strike: number;
        /**
         * Underlying identifier
         */
        underlying: valuations.Id;
        /**
         * Implied volatility in decimal units (for example, `0.20` for 20%).
         */
        vol: number;
      };
    }
  | {
      swaption_vol: {
        /**
         * Option exercise conventions
         */
        convention: SwaptionConventionId;
        /**
         * Option expiry
         */
        expiry: valuations.DateWire;
        /**
         * Unique identifier for the quote.
         */
        id: QuoteId;
        /**
         * Underlying swap maturity date
         */
        maturity: valuations.DateWire;
        /**
         * Volatility quoting convention. Shifted Black quotes require a
         * `ShiftedLognormal` calibration plan supplying their displacement;
         * Hull-White calibration rejects them because its quote contract
         * carries no displacement.
         */
        quote_type: VolQuoteType;
        /**
         * Strike rate
         */
        strike: number;
        /**
         * Implied volatility in canonical decimal units: absolute rate
         * volatility for normal quotes and Black volatility for lognormal quotes.
         */
        vol: number;
      };
    }
  | {
      cap_floor_vol: {
        /**
         * Cap/floor maturity or caplet expiry.
         */
        expiry: valuations.DateWire;
        /**
         * Unique identifier for the quote.
         */
        id: QuoteId;
        /**
         * `true` for cap, `false` for floor.
         */
        is_cap: boolean;
        /**
         * Volatility quoting convention. Hull-White calibration accepts
         * normal and unshifted Black quotes; it rejects shifted Black
         * because this quote does not carry a displacement.
         */
        quote_type: VolQuoteType;
        /**
         * Strike rate.
         */
        strike: number;
        /**
         * Implied volatility in canonical decimal units: absolute rate
         * volatility for normal quotes and Black volatility for lognormal quotes.
         */
        vol: number;
      };
    };

/**
 * Global configuration for the calibration subsystem.
 *
 * This struct consolidates all settings for solvers, validation, and market-regime
 * specific bounds.
 * Public callers should treat it as the behavioral contract for calibration
 * execution policy: solver choice, convergence settings, validation thresholds,
 * rate-bound policy, and curve-specific numerical guardrails.
 *
 * # Tolerance Semantics
 *
 * Calibration involves two distinct tolerance concepts:
 *
 * 1. **Solver Tolerance** ([`solver.tolerance()`](SolverConfig::tolerance)):
 *    Controls when the numerical solver (Brent/Newton) terminates. This is an
 *    algorithmic convergence criterion in x-space (parameter space). The solver
 *    stops when successive parameter estimates differ by less than this tolerance.
 *
 * 2. **Validation Tolerance** (e.g., [`discount_curve.validation_tolerance`](DiscountCurveSolveConfig::validation_tolerance)
 *    for PV-per-notional curve residuals, or [`vol_surface.validation_tolerance`](VolSurfaceSolveConfig::validation_tolerance)
 *    for decimal implied-vol residuals):
 *    Controls whether calibration is considered *successful*. After the solver
 *    converges, the final residuals are compared against this tolerance. If any
 *    residual exceeds `validation_tolerance`, the calibration is marked as failed
 *    even if the solver converged.
 *
 * **Why two tolerances?**
 * - Solver tolerance ensures numerical convergence but doesn't guarantee economic fit.
 * - Validation tolerance ensures the calibrated curve actually prices instruments correctly.
 * - For well-behaved problems, solver tolerance of `1e-12` with validation tolerance of
 *   `1e-8` works well: the solver finds a precise root, and we verify it prices accurately.
 *
 * # Configuration Hierarchy
 *
 * Settings can be specified at multiple levels with the following precedence:
 *
 * 1. **Step-level** (`CalibrationStep.params.method`): Per-instrument-type overrides
 * 2. **Plan-level** (`CalibrationPlan.settings`): Plan-wide defaults
 * 3. **Global defaults** (`CalibrationConfig::default()`): fallback values
 *
 * Step-level settings always take precedence over plan-level settings.
 * In other words, this struct provides default policy, but explicit plan steps
 * remain authoritative when both are supplied.
 *
 * # References
 *
 * - Multi-curve construction context: `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`
 * - Curve interpolation context: `docs/REFERENCES.md#hagan-west-monotone-convex`
 */
export interface CalibrationConfig {
  /**
   * Whether to compute detailed calibration diagnostics (condition number,
   * per-quote quality metrics, singular values, R-squared, etc.).
   *
   * When `true`, the solver will perform additional post-solve analysis
   * including Jacobian-based condition number estimation. This adds
   * computational overhead and should typically be disabled in production
   * hot paths but enabled for calibration debugging, auditing, or
   * quality monitoring.
   *
   * Default: `false`.
   */
  compute_diagnostics?: boolean;
  /**
   * Discount-curve specific solver configuration.
   */
  discount_curve?: DiscountCurveSolveConfig;
  /**
   * Explanation options (opt-in step trace on each step report and on the
   * plan report). `{"enabled": true}` records every bootstrap knot and
   * global solve; add `max_entries` to cap the trace. Omitted from the wire
   * form when disabled.
   */
  explain?: ExplainOpts;
  /**
   * When `true`, a calibration step whose solver reports
   * `report.success == false` is propagated as a
   * `finstack_quant_core::Error::Calibration` and its output is **not**
   * installed into the market context.
   *
   * Defaults to `true` — this is the safe production choice because
   * a non-converged solver would otherwise silently poison downstream
   * pricing. Diagnostic workflows that want to inspect the
   * report without aborting can set this to `false`.
   */
  fail_on_bad_fit?: boolean;
  /**
   * Forward-curve specific solver configuration.
   */
  forward_curve?: ForwardCurveSolveConfig;
  /**
   * FX matrix config (explicit routing pivot and cache capacity) for a
   * market built from FX spot quotes. `None` (the key omitted) supplies no
   * FX configuration: building an FX matrix from quotes then errors rather
   * than inferring a pivot (record CORE-CONVENTIONS-013 #5).
   */
  fx?: FxConfig | null;
  /**
   * Hazard-curve specific solver configuration.
   */
  hazard_curve?: HazardCurveSolveConfig;
  /**
   * Optional market-data hierarchy snapshot.
   */
  hierarchy?: MarketDataHierarchy | null;
  /**
   * Inflation-curve specific solver configuration.
   */
  inflation_curve?: InflationCurveSolveConfig;
  /**
   * Snapshot timestamp, maximum age, and selected quote side.
   */
  market_freshness?: MarketFreshnessPolicy;
  /**
   * Rate bounds for forward/zero rate calibration (when policy is `Explicit`).
   */
  rate_bounds?: RateBounds;
  /**
   * Policy for selecting rate bounds (explicit vs currency-derived).
   */
  rate_bounds_policy?: RateBoundsPolicy;
  /**
   * Solver configuration including numerical method (e.g., Brent) and parameters (tolerance, iterations).
   */
  solver?: SolverConfig;
  /**
   * Use parallel processing when available (e.g., for independent curves).
   */
  use_parallel?: boolean;
  /**
   * Validation configuration with thresholds and quality checks.
   */
  validation?: ValidationConfig;
  /**
   * Runtime validation mode (warnings vs errors).
   */
  validation_mode?: ValidationMode;
  /**
   * Volatility-surface specific solver configuration (SABR and SVI).
   */
  vol_surface?: VolSurfaceSolveConfig;
}
/**
 * Discount-curve specific numerical solver configuration.
 *
 * Controls the search space and numerical stability of the discount curve
 * bootstrapping or global solve process.
 *
 * # Invariants
 * - `0 < df_hard_min < df_hard_max`, with finite bounds
 * - `scan_grid_points` > 0
 * - Scan and finite-difference step sizes are finite and strictly positive
 */
export interface DiscountCurveSolveConfig {
  /**
   * Override final-curve monotonicity enforcement (None = policy-driven).
   */
  allow_non_monotonic_final?: boolean | null;
  /**
   * Whether to use a sequential bootstrap to seed a global solve.
   */
  bootstrap_seed_global_solve?: boolean;
  /**
   * Finite upper discount-factor bound, strictly above `df_hard_min`.
   */
  df_hard_max?: number;
  /**
   * Finite, strictly positive lower discount-factor bound, below `df_hard_max`.
   */
  df_hard_min?: number;
  /**
   * Finite, strictly positive relative step for finite-difference Jacobians.
   * The parameter bump is `max(h, abs(parameter) * h)`.
   */
  jacobian_step_size?: number;
  /**
   * Minimum required success points in scan before attempting polish.
   */
  min_scan_grid_points?: number;
  /**
   * Number of points in the initial geometric scan grid.
   */
  scan_grid_points?: number;
  /**
   * Finite, strictly positive initial step size for the geometric scan grid.
   */
  scan_grid_step?: number;
  /**
   * Tolerance for determining calibration *success* (applied to residuals).
   *
   * After the solver converges, the final residuals are compared against this
   * tolerance. If `max_residual > validation_tolerance`, the calibration report
   * will have `success = false` even if the solver converged.
   *
   * This is distinct from `solver.tolerance()` which controls when the numerical
   * solver terminates. See [`CalibrationConfig`] for a full explanation.
   *
   * Default: `1e-8` (suitable for per-unit-notional residuals).
   */
  validation_tolerance?: number;
  /**
   * Weighting scheme for global solve residuals.
   */
  weighting_scheme?: ResidualWeightingScheme;
}
/**
 * Opt-in configuration for generating explanation traces.
 *
 * Controls whether detailed execution traces are captured during computation.
 * When disabled, there is zero runtime overhead.
 */
export interface ExplainOpts {
  /**
   * Whether explanation tracing is enabled
   */
  enabled?: boolean;
  /**
   * Maximum number of trace entries (caps memory usage). `None` records
   * every entry.
   */
  max_entries?: number | null;
}
/**
 * Forward-curve specific numerical solver configuration.
 *
 * Controls residual weighting and post-solve success tolerance for
 * projection-curve global solves. Defaults match the values previously
 * borrowed from [`DiscountCurveSolveConfig`].
 */
export interface ForwardCurveSolveConfig {
  /**
   * Tolerance for determining calibration *success* (applied to residuals).
   *
   * After the solver converges, the final residuals are compared against this
   * tolerance. If `max_residual > validation_tolerance`, the calibration report
   * will have `success = false` even if the solver converged.
   *
   * This is distinct from `solver.tolerance()` which controls when the numerical
   * solver terminates. See [`CalibrationConfig`] for a full explanation.
   *
   * Default: `1e-8` (suitable for per-unit-notional residuals).
   */
  validation_tolerance?: number;
  /**
   * Weighting scheme for global solve residuals.
   */
  weighting_scheme?: ResidualWeightingScheme;
}
/**
 * Configuration for [`FxMatrix`](crate::money::fx::FxMatrix) behaviour
 * (record CORE-CONVENTIONS-013 #5, resolution O9).
 *
 * The routing choice is explicit: there is no default pivot and no default
 * configuration. `cache_capacity` may be omitted on the wire and then takes
 * the operational default.
 */
export interface FxConfig {
  /**
   * Maximum number of provider-observed quotes retained in the LRU cache.
   */
  cache_capacity?: number;
  /**
   * Single pivot for `from -> pivot -> to` cross routing, or `None` for
   * direct quotes only. Required on the wire (`null` disables routing).
   *
   * Only this one pivot is tried: no alternative pivot, multi-hop search or
   * market-order inference. A pair whose market convention routes through
   * another currency needs its direct quote seeded explicitly.
   */
  pivot_currency: valuations.Currency | null;
}
/**
 * Hazard-curve specific numerical solver configuration.
 *
 * Controls the search space and numerical stability of hazard curve
 * bootstrapping or global solve for credit curve calibration.
 *
 * # Invariants
 * - `hazard_hard_min` >= 0 (hazard rates must be non-negative)
 * - `hazard_hard_max` > `hazard_hard_min`
 */
export interface HazardCurveSolveConfig {
  /**
   * Maximum allowed hazard rate.
   *
   * The default of 10.0 corresponds to roughly 99.995% 1Y default probability.
   * For distressed/distressed sovereign scenarios, increase to 50.0 or 100.0.
   */
  hazard_hard_max?: number;
  /**
   * Minimum allowed hazard rate (must be non-negative for survival monotonicity).
   */
  hazard_hard_min?: number;
  /**
   * Tolerance for determining calibration *success* (applied to residuals).
   *
   * After the solver converges, the final residuals are compared against this
   * tolerance. If `max_residual > validation_tolerance`, the calibration report
   * will have `success = false` even if the solver converged.
   *
   * This is distinct from `solver.tolerance()` which controls when the numerical
   * solver terminates. See [`CalibrationConfig`] for a full explanation.
   *
   * Default: `1e-8` (suitable for per-unit-notional residuals).
   */
  validation_tolerance?: number;
  /**
   * Weighting scheme for global solve residuals.
   */
  weighting_scheme?: ResidualWeightingScheme;
}
/**
 * Top-level market-data hierarchy containing ordered root entries.
 *
 * Each root represents a major organizational branch (such as `"Rates"`,
 * `"Credit"`, `"FX"`, `"Equity"`, or `"Volatility"`). Roots and child levels
 * use explicit name/node entry arrays so numeric-looking names retain their
 * authored sequence across Rust, Python, and JavaScript.
 */
export interface MarketDataHierarchy {
  /**
   * Top-level ordered `(name, node)` entries.
   */
  roots: HierarchyNodeEntry[];
}
/**
 * Named child or root entry preserving authored sequence order at a hierarchy level.
 */
export interface HierarchyNodeEntry {
  /**
   * Exact node segment name at this hierarchy level.
   */
  name: string;
  /**
   * Node metadata tags, child entries, and typed market-data associations.
   */
  node: HierarchyNode;
}
/**
 * A single node within [`MarketDataHierarchy`].
 *
 * Nodes can contain tags (key-value pairs for filtering), ordered child entries,
 * and typed [`MarketDataTarget`] associations.
 */
export interface HierarchyNode {
  /**
   * Ordered child entries at this level.
   */
  children?: HierarchyNodeEntry[];
  /**
   * Metadata tags for tag-filter selection.
   */
  tags?: {
    [k: string]: string;
  };
  /**
   * Typed market-data targets stored directly at this node in authored order.
   */
  targets?: MarketDataTarget[];
}
/**
 * Inflation-curve specific numerical solver configuration.
 *
 * Controls the numerical stability and success criteria of inflation curve
 * bootstrapping or global solve for CPI curve calibration.
 */
export interface InflationCurveSolveConfig {
  /**
   * Maximum allowed CPI level during calibration.
   *
   * Default: `10_000.0`. For hyperinflation currencies (TRY, ARS, VES),
   * increase this bound significantly (e.g. `1e9`).
   */
  cpi_hard_max?: number;
  /**
   * Minimum allowed CPI level during calibration.
   *
   * Default: `1.0`. For indices with different base conventions or rebased
   * indices, adjust accordingly.
   */
  cpi_hard_min?: number;
  /**
   * Tolerance for determining calibration *success* (applied to residuals).
   *
   * After the solver converges, the final residuals are compared against this
   * tolerance. If `max_residual > validation_tolerance`, the calibration report
   * will have `success = false` even if the solver converged.
   *
   * This is distinct from `solver.tolerance()` which controls when the numerical
   * solver terminates. See [`CalibrationConfig`] for a full explanation.
   *
   * Default: `1e-8` (suitable for per-unit-notional residuals).
   */
  validation_tolerance?: number;
  /**
   * Weighting scheme for global solve residuals.
   */
  weighting_scheme?: ResidualWeightingScheme;
}
/**
 * Audit metadata and freshness policy for calibration inputs.
 *
 * The snapshot age is `as_of_timestamp - snapshot_timestamp`. Both instants
 * are caller inputs, so validation never reads the wall clock and the same
 * envelope always validates the same way.
 */
export interface MarketFreshnessPolicy {
  /**
   * RFC3339 instant at which freshness is assessed (normally the caller's
   * clock when it submits the envelope). Required with `snapshot_timestamp`
   * and `max_age_seconds`.
   */
  as_of_timestamp?: string | null;
  /**
   * Maximum permitted snapshot age in seconds, measured at `as_of_timestamp`.
   */
  max_age_seconds?: number | null;
  /**
   * Market side represented by quote values in the envelope.
   */
  quote_side?: MarketQuoteSide;
  /**
   * RFC3339 timestamp at which the quote snapshot was captured.
   */
  snapshot_timestamp?: string | null;
}
/**
 * Configurable bounds for forward/zero rates during calibration.
 *
 * Different market regimes require different rate bounds:
 * - Developed markets (USD, EUR, GBP): typically [-2%, 50%]
 * - Negative rate environments (EUR, JPY, CHF): [-5%, 20%]
 * - Emerging markets (TRY, ARS, BRL): [-5%, 200%]
 */
export interface RateBounds {
  /**
   * Maximum allowed rate (decimal, e.g., 0.50 for 50%)
   */
  max_rate: number;
  /**
   * Minimum allowed rate (decimal, e.g., -0.02 for -2%)
   */
  min_rate: number;
}
/**
 * Serializable convergence settings for calibration.
 *
 * Calibration owns its bracket search. This configuration contains only the
 * tolerance and iteration budget consumed by its numerical solvers.
 *
 * Deserialization runs [`SolverConfig::validate`], so a wire document with a
 * non-positive tolerance or a zero iteration budget is rejected at parse time.
 */
export interface SolverConfig {
  /**
   * Positive maximum number of iterations available to each solver invocation.
   */
  max_iterations?: number;
  /**
   * Positive finite numerical convergence tolerance, distinct from economic fit acceptance.
   */
  tolerance?: number;
}
/**
 * Validation configuration for curve and surface sanity checks.
 *
 * This structure defines the limits for various financial metrics
 * (forward rates, hazard rates, inflation growth) and toggles
 * for specific arbitrage and monotonicity checks.
 */
export interface ValidationConfig {
  /**
   * Allow negative rate environments (DF > 1.0 at short end)
   */
  allow_negative_rates?: boolean;
  /**
   * Enable arbitrage checks
   */
  check_arbitrage?: boolean;
  /**
   * Enable forward rate positivity check
   */
  check_forward_positivity?: boolean;
  /**
   * Enable monotonicity checks
   */
  check_monotonicity?: boolean;
  /**
   * Maximum annualized CPI growth from the source origin to each knot (default 50%).
   */
  max_cpi_growth?: number;
  /**
   * Maximum allowed forward rate
   */
  max_forward_rate?: number;
  /**
   * Maximum annualized CPI growth across native intervals and their in-domain one-year windows (default 50%).
   */
  max_fwd_inflation?: number;
  /**
   * Optional annual intensity cap applied to each native segment. Omit for no cap.
   */
  max_hazard_rate?: number | null;
  /**
   * Maximum allowed volatility (default 5.0 = 500%)
   */
  max_volatility?: number;
  /**
   * Minimum annualized CPI growth from the source origin to each knot (default -10%).
   */
  min_cpi_growth?: number;
  /**
   * Minimum allowed forward rate (can be slightly negative)
   */
  min_forward_rate?: number;
  /**
   * Minimum annualized CPI growth across native intervals and their in-domain one-year windows (default -20%).
   */
  min_fwd_inflation?: number;
  /**
   * Minimum LGD denominator used for hazard-rate initial guesses.
   */
  minimum_lgd_for_hazard_guess?: number;
  /**
   * Absolute tolerance for comparing configured and quoted recovery rates.
   */
  recovery_rate_abs_tolerance?: number;
  /**
   * Numerical tolerance for comparisons
   */
  tolerance?: number;
}
/**
 * Volatility-surface specific numerical solver configuration.
 *
 * Controls the success criterion for SABR and SVI surface calibration.
 * Residuals are in **decimal implied-vol units** (for example `0.001` is
 * 0.10 vol points), not PV-per-notional.
 */
export interface VolSurfaceSolveConfig {
  /**
   * Tolerance for determining calibration *success* (applied to vol residuals).
   *
   * After each expiry slice is calibrated, the final `|σ_model − σ_mkt|`
   * residuals are compared against this tolerance. If `max_residual >
   * validation_tolerance`, the calibration report will have `success = false`
   * even if the slice solver converged.
   *
   * This is distinct from `solver.tolerance()` which controls when the
   * numerical solver terminates. See [`CalibrationConfig`] for a full
   * explanation.
   *
   * Default: `1e-3` (0.10 vol points in decimal vol).
   */
  validation_tolerance?: number;
}
/**
 * Calibration diagnostics providing condition number, residual analysis, and fit quality.
 *
 * These diagnostics are only populated when `CalibrationConfig::compute_diagnostics`
 * is set to `true`. They are relatively expensive to compute (requiring Jacobian
 * analysis) and are intended for calibration debugging, auditing, and quality
 * monitoring rather than production hot paths.
 */
export interface CalibrationDiagnostics {
  /**
   * Condition number of the weighted Jacobian's normal equations (J^T * W * J).
   * `W` contains the configured residual weights; unweighted fits use identity.
   *
   * A high condition number (e.g., > 1e10) indicates an ill-conditioned
   * calibration problem where small changes in market data can produce
   * large changes in calibrated parameters.
   */
  condition_number?: number | null;
  /**
   * Finite-difference Jacobian of the residuals at the solution.
   *
   * `jacobian[i][j]` is the derivative of the residual of quote `i` with
   * respect to solved parameter `j`: rows follow [`Self::per_quote`] order,
   * columns follow the solved parameters in knot order (for curve targets,
   * the knot values at increasing knot times). Entries are in the report's
   * residual units per unit of the solved parameter, and are unweighted;
   * [`Self::condition_number`] is computed from this matrix with the
   * residual weights applied. `per_quote[i].sensitivity` equals
   * `max_j |jacobian[i][j]|`.
   *
   * Present only for global (simultaneous) solves in which every parameter
   * bump could be priced. Absent for sequential bootstraps, which solve one
   * knot per quote and build no full Jacobian.
   */
  jacobian?: number[][] | null;
  /**
   * Maximum absolute residual across all quotes.
   */
  max_residual: number;
  /**
   * Per-quote quality metrics for each calibration instrument.
   */
  per_quote: QuoteQuality[];
  /**
   * Root mean square residual across all quotes.
   */
  rms_residual: number;
}
/**
 * Per-quote quality metrics from a calibration run.
 *
 * Captures the market quote, the residual left after calibration and a local
 * sensitivity measure for a single calibration instrument.
 */
export interface QuoteQuality {
  /**
   * Human-readable label identifying this quote (e.g., "USD-1Y-SWAP").
   */
  quote_label: string;
  /**
   * Market quote the calibration instrument was built from, in the quote's
   * native units: decimal rate for deposits, FRAs, swaps and inflation
   * swaps; price for rate futures; basis points for CDS par spreads and
   * cross-currency basis; decimal fractions for CDS and tranche upfronts.
   *
   * Absent when the target's quotes carry no single scalar value or
   * diagnostics were not computed.
   */
  quote_value?: number | null;
  /**
   * Signed calibration error in the report's `residual_units`: typically
   * instrument PV per unit notional or a decimal volatility difference.
   * The calibration target is zero.
   */
  residual: number;
  /**
   * Absolute residual derivative for the solved bootstrap knot, or the
   * largest absolute derivative across global-fit parameters. `NaN` when
   * no sensitivity was recorded.
   */
  sensitivity: number;
}
/**
 * Canonical typed calibration request and result envelope.
 */
export interface CalibrationEnvelope {
  /**
   * Optional `$schema` URL/path for editor-side JSON Schema discovery.
   * Ignored at runtime; serialized when present.
   */
  $schema?: string | null;
  /**
   * Flat, id-addressable market data inputs.
   */
  market_data?: MarketDatum[];
  /**
   * The calibration plan containing steps and quote-set references.
   */
  plan: CalibrationPlan;
  /**
   * Pre-built calibrated objects from a prior run.
   */
  prior_market?: PriorMarketObject[];
  /**
   * Schema marker; current writers emit [`CALIBRATION_SCHEMA`].
   */
  schema: CalibrationSchema;
}
/**
 * Key to look up CDS conventions (Currency + DocClause).
 *
 * CDS conventions are identified by both currency and documentation clause, as different
 * clauses have different market conventions. Used to look up [`CdsConventionSpec`](crate::market::conventions::CdsConventionSpec)
 * from the convention registry.
 */
export interface CdsConventionKey {
  /**
   * The currency of the CDS.
   */
  currency: valuations.Currency;
  /**
   * The documentation clause (e.g. CR14, MM14).
   */
  doc_clause: CdsDocClause;
}
/**
 * Recognized principal loss and recovery at the close of one credit event date.
 */
export interface TrancheCreditEvent {
  /**
   * Recognition date. The change affects opening outstanding the following day.
   */
  date: valuations.DateWire;
  /**
   * Original-roster issuer IDs exiting a named pool on this date. Empty for a homogeneous pool.
   */
  exited_issuers: string[];
  /**
   * Incremental recognized loss as a fraction of original pool principal.
   */
  loss: number;
  /**
   * Incremental recovered principal as a fraction of original pool principal.
   */
  recovered: number;
}
/**
 * One gross cash distribution per entitled share on its schedule's share basis.
 */
export interface DividendEvent {
  amount: valuations.Money;
  event_id: string;
  ex_date: valuations.DateWire;
  pay_date: valuations.DateWire;
}
/**
 * One expected-release schedule assumption for a monthly CPI/RPI reference period.
 */
export interface InflationExpectedRelease {
  /**
   * Scheduled or expected release date on or after `reference_month`.
   */
  expected_release: valuations.DateWire;
  /**
   * Inclusive date on or before the snapshot `knowledge_date` when this release assumption was known.
   */
  known_on: valuations.DateWire;
  /**
   * Canonical first calendar day of the reference inflation month (`day() == 1`).
   */
  reference_month: valuations.DateWire;
}
/**
 * One published monthly CPI/RPI fixing record inside an [`InflationIndex`] snapshot.
 */
export interface InflationObservation {
  /**
   * Inclusive end-of-day availability date for this selected observation version.
   */
  available_on: valuations.DateWire;
  /**
   * Canonical first calendar day of the reference inflation month (`day() == 1`).
   */
  reference_month: valuations.DateWire;
  /**
   * Published finite, strictly positive index level.
   */
  value: number;
}
/**
 * Publication identity and units of an observed or projected inflation level.
 */
export interface InflationSeries {
  /**
   * Published reference period and index scale, for example `1982-84=100`.
   */
  reference_base: string;
  /**
   * True for seasonally adjusted levels and false for unadjusted levels.
   */
  seasonally_adjusted: boolean;
  /**
   * Publisher-qualified identifier of the statistical series.
   */
  series_id: string;
}
/**
 * Exact contractual scope of one fitted base-correlation curve within an index.
 */
export interface TrancheCorrelationBinding {
  /**
   * Canonical digest of the pricing copula, including its fitted-model parameters.
   */
  copula_fingerprint: string;
  /**
   * Exact market ID of the fitted detachment curve.
   */
  curve_id: valuations.Id;
  /**
   * Published series version, starting at one.
   */
  index_version: number;
  /**
   * Literal contractual maturity before payment-date adjustment.
   */
  maturity: valuations.DateWire;
  /**
   * Published index series number.
   */
  series: number;
}
/**
 * Explicit day-count clock translating calendar expiry dates into year fractions
 * relative to a surface or cube reference date.
 *
 * Market data objects such as [`FxDeltaVolSurface`](crate::market_data::surfaces::FxDeltaVolSurface)
 * attach an optional `VolatilityClock` so downstream pricers can validate that
 * the surface anchor matches `as_of` and bridge between instrument day-counts
 * and surface variance time without silently assuming a day-count convention.
 */
export interface VolatilityClock {
  /**
   * Owned, canonicalized day-count context parameters.
   */
  context?: DayCountContextState;
  /**
   * Day-count convention used to measure expiry times from `reference_date`.
   */
  day_count: valuations.DayCount;
  /**
   * Valuation reference date anchored to year fraction `0.0`.
   */
  reference_date: valuations.DateWire;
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
  coupon_period?: [valuations.DateWire, valuations.DateWire] | null;
  /**
   * Whether the later accrual endpoint is the contractual termination
   * date; `None` (omitted or `null` on the wire) means unspecified, which
   * 30E/360 ISDA rejects.
   */
  end_is_termination_date?: boolean | null;
  /**
   * Optional coupon frequency, required for ACT/ACT ISMA.
   */
  frequency?: valuations.Tenor | null;
}
/**
 * An ordered `base/quote` currency pair parsed from host text.
 *
 * [`FromStr`](std::str::FromStr) accepts the slash form `"EUR/USD"` and the
 * six-letter compact form `"EURUSD"`. Each half parses with [`Currency`]'s
 * case-insensitive, non-trimming parser, so a bad half reports the code it
 * rejected. Orientation is kept: a quote on the pair means
 * `1 base = rate quote`.
 */
export interface CurrencyPair {
  /**
   * Base (from) currency: one unit of it is worth `rate` quote units.
   */
  base: valuations.Currency;
  /**
   * Quote (to) currency in which the rate is expressed.
   */
  quote: valuations.Currency;
}
/**
 * Data-only SABR parameters for one volatility-cube node.
 *
 * This type records calibrated market data. SABR evaluation, interpolation,
 * calibration, and convention conversion are owned by
 * `finstack-quant-models`.
 */
export interface SabrParameterData {
  /**
   * Initial volatility level, strictly positive.
   */
  alpha: number;
  /**
   * CEV exponent in the closed interval `[0, 1]`.
   */
  beta: number;
  /**
   * Volatility of volatility, nonnegative; zero is the deterministic-volatility limit.
   */
  nu: number;
  /**
   * Forward-volatility correlation in the open interval `(-1, 1)`.
   */
  rho: number;
  /**
   * Optional finite displacement applied to forward and strike.
   */
  shift?: number | null;
}
/**
 * A calibration plan containing quote sets and execution steps.
 *
 * A plan organizes market data into named sets and defines a sequence of
 * [`CalibrationStep`] to be executed.
 */
export interface CalibrationPlan {
  /**
   * Optional human-readable description of the plan's purpose.
   */
  description?: string | null;
  /**
   * Unique identifier for the calibration plan.
   */
  id: string;
  /**
   * Named ID lists; each ID must resolve to a quote in `market_data`.
   * For equity and swaption smiles, the first listed quote ID at each strike
   * selects its optimizer observation. All listed companions retain native fit checks.
   */
  quote_sets?: {
    [k: string]: QuoteId[];
  };
  /**
   * Global settings for the calibration process.
   */
  settings?: CalibrationConfig;
  /**
   * Sequence of calibration steps to execute.
   */
  steps: CalibrationStep[];
}
/**
 * Step-level conventions for rates calibration (discount and forward curves).
 *
 * This is a Bloomberg/FinCad-style design: curve construction uses a small set of
 * *step-level* conventions (e.g., curve time-axis day count).
 */
export interface RatesStepConventions {
  /**
   * Day count used to map dates to year fractions for curve knot times.
   */
  curve_day_count?: valuations.DayCount | null;
  /**
   * Optional override for the OIS floating-leg compounding mode used by
   * the calibration's bootstrap-internal swaps.
   *
   * When unset, the bootstrap uses the registered per-index default
   * (e.g. SOFR → `CompoundedInArrears { lookback_days: 0 }`, the cleared
   * OIS plain in-arrears convention).
   * Set this to match a vendor convention that differs from the registry
   * default — e.g. Bloomberg SWPM SOFR uses
   * `CompoundedWithRateCutoff { cutoff_days: 1 }` for the daily-compounded
   * float leg, and a curve calibrated against SWPM screen rates needs to
   * price its bootstrap swaps with the same compounding to bit-match
   * Bloomberg's resulting DFs.
   */
  ois_compounding?: FloatingLegCompounding | null;
}
/**
 * A named overnight projection role supplied by the fitted discount evaluator.
 */
export interface OvernightProjection {
  /**
   * Exact overnight fixing benchmark authorized for discount-backed projection.
   */
  index_id: valuations.Id;
  /**
   * Market identifier for the projection role. A distinct ID publishes an exact named view.
   */
  projection_curve_id: valuations.Id;
}
/**
 * Market identities of a calibrated cap/floor volatility strip.
 */
export interface CapFloorHullWhiteKey {
  /**
   * Discount curve used for premium and coupon present values.
   */
  discount_curve_id: valuations.Id;
  /**
   * Projection curve used for the coupon's term forward rate.
   */
  forward_curve_id: valuations.Id;
  /**
   * Contractual rate index defining the quoted caplet schedule.
   */
  index_id: valuations.Id;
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
 * Benchmark conventions and quotes associated with a rate curve.
 */
export interface RateCalibrationRecipe {
  /**
   * Currency of the calibrated curve.
   */
  currency: valuations.Currency;
  /**
   * Day count used for the curve's time axis.
   */
  curve_day_count: valuations.DayCount;
  /**
   * Original execution evidence. A transcribed benchmark list has no qualified replay.
   */
  execution?: RateCalibrationExecution | null;
  /**
   * Numerical calibration method.
   */
  method: RateCalibrationMethod;
  /**
   * Optional OIS floating-leg compounding override.
   */
  ois_compounding?: RateCalibrationOisCompounding | null;
  /**
   * Complete typed quote set required for exact replay.
   */
  quotes: RateCalibrationQuote[];
  /**
   * Discount/projection role and linked curve identifier.
   */
  role: RateCalibrationCurveRole;
}
/**
 * Executed evaluator, resolved instruments and original outcome of a rate calibration.
 */
export interface RateCalibrationExecution {
  /**
   * Whether the original fit passed its recorded acceptance policy.
   */
  accepted: boolean;
  /**
   * Resolved quote identities and maturities, in input order.
   */
  bindings: RateQuoteBinding[];
  /**
   * Solver controls and residual acceptance thresholds used by the evaluator.
   */
  calibration_config: {
    [k: string]: unknown;
  };
  /**
   * Discount or projection evaluator parameters, including pricing dependencies.
   */
  step_params: {
    [k: string]: unknown;
  };
}
/**
 * Identity and resolved maturity of a quote in its original evaluator.
 */
export interface RateQuoteBinding {
  /**
   * Contractual maturity resolved using the instrument conventions.
   */
  pillar_date: valuations.DateWire;
  /**
   * Curve-clock year fraction at the resolved maturity.
   */
  pillar_time: number;
  /**
   * Original stable market quote identifier.
   */
  quote_id: string;
}
/**
 * Source interpolation and a single accumulated transformation, never a chain
 * of nested curves. The adjustment is stored as its piecewise-linear derivative
 * so evaluating beyond a completed triangular shock does not subtract large
 * quadratic polynomials.
 */
export interface DiscountCurveTransform {
  /**
   * Cumulative derivative of the additive log-factor adjustment.
   */
  adjustment: PiecewiseLinearAdjustment;
  /**
   * Original, untransformed curve base date defining the source coordinate system.
   */
  source_base_date: valuations.DateWire;
  /**
   * Original, untransformed interpolation pillars.
   */
  source_points: [number, number][];
}
/**
 * A flat function representation: repeated shocks merge on a breakpoint union
 * rather than forming a recursively nested transformation history.
 */
export interface PiecewiseLinearAdjustment {
  /**
   * Constant value before the first breakpoint.
   */
  initial_value: number;
  /**
   * Sorted, merged linear segments.
   */
  segments: CurveAdjustmentSegment[];
}
export interface CurveAdjustmentSegment {
  /**
   * Function slope on this segment.
   */
  slope: number;
  /**
   * Segment origin in the source curve's time coordinates.
   */
  start: number;
  /**
   * Right-hand function value at the segment origin.
   */
  value: number;
}
/**
 * Source interpolation and a single accumulated transformation, never a chain
 * of nested curves. The adjustment is stored as its piecewise-linear derivative
 * so evaluating beyond a completed triangular shock does not subtract large
 * quadratic polynomials.
 */
export interface ForwardCurveTransform {
  /**
   * Cumulative derivative of the additive log-factor adjustment.
   */
  adjustment: PiecewiseLinearAdjustment;
  /**
   * Original, untransformed curve base date defining the source coordinate system.
   */
  source_base_date: valuations.DateWire;
  /**
   * Original, untransformed interpolation pillars.
   */
  source_points: [number, number][];
}
/**
 * Exact valuation-layer inputs required to replay a hazard-curve calibration.
 *
 * The core market-data crate stores these payloads without interpreting them;
 * the calibration crate deserializes them back into its canonical
 * `HazardCurveParams`, typed CDS quotes, and `CalibrationConfig`. Keeping the
 * complete serde payloads avoids replacing date pillars with rounded tenors or
 * silently substituting current defaults for the original solver policy.
 */
export interface HazardCalibrationRecipe {
  /**
   * Exact serialized `CalibrationConfig`, including solver and validation policy.
   */
  calibration_config: {
    [k: string]: unknown;
  };
  /**
   * Original par-spread or upfront inputs used to calibrate the curve.
   */
  calibration_inputs: HazardCalibrationInput[];
  /**
   * Exact serialized `HazardCurveParams` used for the original solve.
   */
  hazard_params: {
    [k: string]: unknown;
  };
  /**
   * Par-spread-only inputs used for quote-space spread risk.
   */
  spread_risk_inputs: HazardCalibrationInput[];
}
/**
 * One atomic quote binding retained for hazard calibration replay.
 */
export interface HazardCalibrationInput {
  /**
   * Contractual pillar date resolved from the quote and CDS conventions.
   */
  pillar_date: valuations.DateWire;
  /**
   * Frozen year-fraction pillar time used by the original solve.
   */
  pillar_time: number;
  /**
   * Exact serialized typed CDS quote.
   */
  quote: {
    [k: string]: unknown;
  };
}
/**
 * Source coordinate anchor and original piecewise-constant hazard schedule
 * retained across [`HazardCurve::condition`] transformations so dated survival
 * integrates directly on the retained source timeline.
 */
export interface HazardConditionSource {
  /**
   * Original untransformed curve base date.
   */
  base_date: valuations.DateWire;
  /**
   * Original `(time_years, hazard_rate)` pillars from `base_date`.
   */
  knot_points: [number, number][];
}
/**
 * Detailed report of a calibration exercise.
 *
 * Consolidates success status, residuals, convergence diagnostics, and optional
 * tracing information. Used by the calibration engine to return results and
 * by risk systems to audit calibration quality.
 */
export interface CalibrationReport {
  /**
   * Human-readable reason for convergence or failure.
   */
  convergence_reason: string;
  /**
   * Optional calibration diagnostics (condition number, per-quote quality, etc.).
   *
   * Only populated when `CalibrationConfig::compute_diagnostics` is `true`.
   * Provides detailed information about the quality and stability of the
   * calibration for debugging, auditing, and monitoring purposes.
   */
  diagnostics?: CalibrationDiagnostics | null;
  /**
   * Optional detailed trace of the calibration steps (enabled via config).
   */
  explanation?: ExplanationTrace | null;
  /**
   * Smile parameters fitted per quoted expiry, in increasing expiry order.
   *
   * Populated by the equity SABR (`vol_surface`) and SVI (`svi_surface`)
   * surface calibrators, whose gridded output surface does not retain the
   * fitted parameters. Empty for every other calibrator, including the
   * swaption SABR cube, which stores its node parameters on the cube.
   */
  fitted_slices?: FittedSlice[];
  /**
   * Number of solver iterations or function evaluations.
   */
  iterations: number;
  /**
   * Maximum absolute residual across all instruments, in the residual
   * units of the calibrator that produced this report (raw units for a
   * step report; the largest step `max_residual` for a plan report).
   */
  max_residual: number;
  /**
   * Plan-level only: maximum `|residual| / step_tolerance` ratio across
   * every quote of every step. `None` on per-step reports.
   */
  max_residual_ratio?: number | null;
  /**
   * Domain-specific metadata (e.g., "type": "yield_curve").
   */
  metadata: {
    [k: string]: string;
  };
  /**
   * Optional model/methodology version used for this calibration.
   *
   * Used for audit trails and regulatory compliance. Examples:
   * - "ISDA Standard Model v1.8.2" for CDS hazard curve calibration
   * - "Multi-curve OIS discounting" for discount curve calibration
   * - "SABR v1.0" for volatility surface calibration
   */
  model_version?: string | null;
  /**
   * Final objective function value (usually RMSE).
   */
  objective_value: number;
  /**
   * Units of [`Self::residuals`], [`Self::max_residual`] and [`Self::rmse`].
   *
   * Set by every calibrator in this crate. `None` on reports built directly
   * through [`Self::new`] or `Self::for_type_with_tolerance` without a solver.
   * Missing units are unknown; metadata does not supply a fallback.
   */
  residual_units?: ResidualUnits | null;
  /**
   * Final residuals (fitting errors) by instrument identifier.
   */
  residuals: {
    [k: string]: number;
  };
  /**
   * Results metadata (timestamp, software version, etc.).
   */
  results_meta?: ResultsMeta;
  /**
   * Root mean square error of all residuals, in the same units as
   * [`Self::max_residual`].
   */
  rmse: number;
  /**
   * Plan-level only: root mean square of `|residual| / step_tolerance`
   * across every quote of every step. `None` on per-step reports.
   */
  rmse_ratio?: number | null;
  /**
   * Solver configuration used during this calibration run.
   */
  solver_config?: SolverConfig;
  /**
   * Numerical procedure that produced this report.
   *
   * Set by every calibrator in this crate. `None` only on reports built
   * directly through [`Self::new`] or `Self::for_type_with_tolerance`
   * without a solver.
   */
  solver_method?: SolverMethod | null;
  /**
   * User-facing success flag. True only if both fitting and validation passed.
   */
  success: boolean;
  /**
   * Configured tolerance used to determine [`Self::success`] from residuals.
   *
   * Set by `Self::for_type_with_tolerance`; `None` for reports built via [`Self::new`]
   * directly (no tolerance gate applied). This is the typed source of truth for the
   * success-gate tolerance; it is distinct from `solver_config.tolerance()`, which controls
   * when the numerical root-finder stops.
   */
  success_tolerance?: number | null;
  /**
   * Optional details on validation failures.
   */
  validation_error?: string | null;
  /**
   * Whether the calibrated market object passed all validation checks.
   */
  validation_passed?: boolean;
  /**
   * Identifier of the quote with the largest absolute residual.
   *
   * Derived from `residuals`. `None` only when `residuals` is empty. This
   * is the quote a user should look at first when a step fails to
   * converge — the input most likely to fix.
   */
  worst_quote_id?: string | null;
  /**
   * Signed residual of [`Self::worst_quote_id`].
   */
  worst_quote_residual?: number | null;
}
/**
 * Container for detailed execution traces of financial computations.
 *
 * Traces are organized by type (calibration, pricing, waterfall) and contain
 * a sequence of domain-specific entries. Traces can be serialized to JSON for
 * inspection, debugging, or audit purposes.
 *
 * Mutation is intentionally single-threaded through `&mut self`. If multiple
 * workers need to append to one trace, wrap it in external synchronization and
 * keep ordering semantics explicit at the call site.
 */
export interface ExplanationTrace {
  /**
   * Sequence of trace entries
   */
  entries: TraceEntry[];
  /**
   * Whether the trace was truncated due to size limits
   */
  truncated?: boolean | null;
  /**
   * Type of trace (e.g., "calibration", "pricing", "waterfall")
   */
  type: string;
  [k: string]: unknown;
}
/**
 * Parameters a surface calibrator fitted to the quotes of one expiry.
 *
 * The SABR and SVI surface calibrators fit one smile per quoted expiry and
 * then sample those smiles onto the surface's target grid. The gridded
 * surface keeps only the sampled volatilities, so the fitted parameters are
 * recorded here, one entry per quoted expiry in increasing expiry order.
 */
export interface FittedSlice {
  /**
   * Expiry of the quotes this slice was fitted to, as an Act/365F year
   * fraction from the calibration base date. This is a quoted expiry, not
   * necessarily a node of the surface's target expiry grid.
   */
  expiry: number;
  /**
   * Solver iterations spent on this slice (all attempted starts for SABR).
   * The slice iterations sum to [`CalibrationReport::iterations`].
   */
  iterations: number;
  /**
   * Largest `|model − market| / market` volatility error of the fitted
   * smile over this slice's quotes, as a decimal fraction of the quoted
   * volatility (`1e-4` is 0.01%). It measures the smile fit itself; the
   * report's residuals measure the gridded surface instead.
   *
   * Present for SABR slices. Absent for SVI slices, whose fit reports no
   * per-slice error.
   */
  max_relative_quote_error?: number | null;
  /**
   * Fitted model parameters for this expiry.
   */
  parameters: FittedSliceParameters;
}
/**
 * Parameters of a SABR backbone, with an optional signed rate displacement.
 */
export interface SabrParameters {
  /**
   * Initial volatility level, strictly positive.
   */
  alpha: number;
  /**
   * CEV exponent in the closed interval `[0, 1]`.
   */
  beta: number;
  /**
   * Volatility of volatility, nonnegative; zero is the deterministic-volatility limit.
   */
  nu: number;
  /**
   * Forward-volatility correlation in the open interval `(-1, 1)`.
   */
  rho: number;
  /**
   * Optional finite displacement applied to forward and strike.
   */
  shift?: number | null;
}
/**
 * SVI (Stochastic Volatility Inspired) raw parameterization.
 *
 * Represents one slice of the volatility surface at a fixed expiry
 * using five parameters that control the shape of the smile.
 */
export interface SviParams {
  /**
   * Overall variance level.
   */
  a: number;
  /**
   * Slope of the wings.
   */
  b: number;
  /**
   * Translation.
   */
  m: number;
  /**
   * Rotation / asymmetry parameter.
   */
  rho: number;
  /**
   * Smoothing parameter.
   */
  sigma: number;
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
 * Complete calibration result with market snapshot and diagnostics.
 */
export interface CalibrationResult {
  /**
   * Final calibrated market context (all curves, surfaces, scalars, etc.)
   */
  final_market: MarketContextState;
  /**
   * Merged plan-level calibration report.
   */
  report: CalibrationReport;
  /**
   * Results metadata (timestamp, version, rounding context, etc.).
   */
  results_meta: ResultsMeta;
  /**
   * Per-step calibration reports keyed by step id.
   */
  step_reports: {
    [k: string]: CalibrationReport;
  };
}
/**
 * Complete serializable state of a MarketContext.
 *
 * Provides a stable, versioned snapshot of all market data that can be
 * persisted to JSON and reconstructed deterministically.
 */
export interface MarketContextState {
  /**
   * Complete cap/floor calibrations in deterministic market-role order.
   */
  cap_floor_hw1f_models?: CapFloorHullWhiteModel[];
  /**
   * Credit index aggregates (references curves by ID)
   */
  credit_indices: CreditIndexState[];
  /**
   * All curves (discount, forward, hazard, inflation, base correlation)
   */
  curves: CurveState[];
  /**
   * Dividend schedules
   */
  dividends: DividendSchedule[];
  /**
   * FX matrix state (optional)
   */
  fx?: FxMatrixState | null;
  /**
   * FX delta-quoted volatility surfaces
   */
  fx_delta_vol_surfaces: FxDeltaVolSurface[];
  /**
   * Market data hierarchy snapshot, or `null` when no hierarchy is configured.
   *
   * The key is mandatory but its value is nullable: `deserialize_with` makes
   * serde demand the key, and the struct-level `required` extension keeps it
   * mandatory in the schema without stripping the `null` branch.
   */
  hierarchy: MarketDataHierarchy | null;
  /**
   * Inflation indices
   */
  inflation_indices: InflationIndex[];
  /**
   * Overnight roles by authoritative discount source, including conditioned and directly shocked curves.
   */
  overnight_projections?: {
    [k: string]: OvernightProjection;
  };
  /**
   * Market scalars and prices
   */
  prices: {
    [k: string]: MarketScalar;
  };
  /**
   * Exact benchmark IDs whose scheduled publication was available on the recorded date.
   */
  published_fixings?: {
    [k: string]: valuations.DateWire;
  };
  /**
   * Required schema version. Only version `1` is accepted.
   */
  schema_version: SchemaVersion;
  /**
   * Generic time series
   */
  series: ScalarTimeSeries[];
  /**
   * Dated single-tranche Student-t fits in authored ID order.
   */
  student_t_fits?: StudentTFit[];
  /**
   * Volatility surfaces
   */
  surfaces: VolSurface[];
  /**
   * SABR volatility cubes
   */
  vol_cubes: VolCube[];
}
/**
 * Complete fitted model for one cap/floor strip.
 */
export interface CapFloorHullWhiteModel {
  /**
   * Valuation date at which the volatility clock starts.
   */
  base_date: valuations.DateWire;
  /**
   * Mean reversion in inverse model years, finite and positive.
   */
  kappa: number;
  /**
   * Market roles identifying the fitted strip.
   */
  key: CapFloorHullWhiteKey;
  /**
   * Volatility fitted together with this mean reversion.
   */
  volatility: CapFloorHullWhiteVolatility;
}
/**
 * Serializable state for credit index data.
 *
 * Instead of serializing `Arc<Curve>` directly, we store curve IDs that
 * reference curves present in the `MarketContextState`.
 */
export interface CreditIndexState {
  /**
   * ID of the base correlation curve (must exist in context curves)
   */
  base_correlation_curve_id: string;
  /**
   * Exact dated correlation sources for calibrated tranches of this index.
   */
  correlation_bindings?: TrancheCorrelationBinding[];
  /**
   * Unique identifier for this credit index
   */
  id: string;
  /**
   * ID of the index hazard curve (must exist in context curves)
   */
  index_credit_curve_id: string;
  /**
   * Optional map of issuer ID → hazard curve ID
   */
  issuer_credit_curve_ids?: {
    [k: string]: string;
  } | null;
  /**
   * Optional map of issuer ID → recovery rate
   */
  issuer_recovery_rates?: {
    [k: string]: number;
  } | null;
  /**
   * Optional map of issuer ID → weight
   */
  issuer_weights?: {
    [k: string]: number;
  } | null;
  /**
   * Number of constituents
   */
  num_constituents: number;
  /**
   * Recovery rate
   */
  recovery_rate: number;
}
/**
 * Validated distributions for one security, share basis and currency.
 */
export interface DividendSchedule {
  currency: valuations.Currency;
  events: DividendEvent[];
  id: valuations.Id;
  share_basis: string;
  underlying: valuations.Id;
}
/**
 * Serializable state of an FxMatrix.
 * Contains the configuration and cached quotes that can be persisted and restored.
 * Serialization fails with an ordinary serializer error if any captured
 * explicit or provider rate is non-finite or non-positive, including rates
 * that overflow after a mutable underlying provider changes under a shock.
 */
export interface FxMatrixState {
  /**
   * Matrix configuration, including pivot and cache capacity.
   */
  config: FxConfig;
  /**
   * Pinned, date/policy-scoped quotes as `(from, to, on, policy, rate)`.
   *
   * Required: a snapshot that omits it would silently re-derive those
   * dates from the provider instead of restoring the pinned fixings.
   */
  pinned_quotes: [valuations.Currency, valuations.Currency, string, FxConversionPolicy, number][];
  /**
   * Captured date/policy-scoped provider quotes. These override captured
   * pair-global provider quotes for their scope while remaining below
   * explicit matrix quotes in either direction. Required even when empty.
   */
  provider_pinned_quotes: [valuations.Currency, valuations.Currency, string, FxConversionPolicy, number][];
  /**
   * Captured provider quotes, below explicit global and date/policy-pinned
   * quotes in lookup priority. Market-context restoration uses these to
   * rebuild a quote-only provider; arbitrary live provider behavior is not
   * serialized. Required even when the provider has no snapshot quotes.
   */
  provider_quotes: [valuations.Currency, valuations.Currency, number][];
  /**
   * Pair-global quotes as source, target, rate tuples.
   */
  quotes: [valuations.Currency, valuations.Currency, number][];
}
/**
 * Delta-quoted FX volatility surface.
 *
 * Stores market-standard FX vol quotes (ATM DNS, 25-delta risk-reversal,
 * 25-delta arithmetic smile butterfly, optional 10-delta wings) together with
 * explicit currency pair, quote profile conventions, and optional [`VolatilityClock`].
 * Models-layer functions perform delta conversion and volatility evaluation.
 */
export interface FxDeltaVolSurface {
  /**
   * At-the-money strike convention.
   */
  atm_convention: FxAtmConvention;
  /**
   * ATM delta-neutral straddle vols per expiry.
   */
  atm_vols: number[];
  /**
   * Optional 10-delta arithmetic smile butterfly per expiry.
   */
  bf_10d?: number[] | null;
  /**
   * 25-delta arithmetic smile butterfly per expiry.
   */
  bf_25d: number[];
  /**
   * Butterfly quote convention.
   */
  butterfly_convention: FxButterflyConvention;
  /**
   * Delta convention governing wing delta-to-strike conversion.
   */
  delta_convention: FxSurfaceDeltaConvention;
  /**
   * Expiry times in years.
   */
  expiries: number[];
  /**
   * Optional volatility clock translating calendar expiry dates to `expiries`.
   */
  expiry_clock?: VolatilityClock | null;
  /**
   * Surface identifier.
   */
  id: valuations.Id;
  /**
   * Currency pair (`base/quote`) matching quoted FX forward orientation.
   */
  pair: CurrencyPair;
  /**
   * Optional 10-delta risk reversal per expiry.
   */
  rr_10d?: number[] | null;
  /**
   * 25-delta risk reversal per expiry.
   */
  rr_25d: number[];
}
/**
 * Immutable monthly CPI/RPI observation snapshot at an explicit knowledge date `K`.
 *
 * Stores strictly ordered, unique first-of-month [`InflationObservation`] records
 * whose `available_on` satisfies `reference_month <= available_on <= knowledge_date`,
 * together with distinct [`InflationExpectedRelease`] assumptions (`known_on <= knowledge_date`).
 * Empty histories are valid (allowing projection-only markets with release metadata).
 *
 * Lookups ([`get_observation`](Self::get_observation) and
 * [`qualified_monthly_observation`](Self::qualified_monthly_observation)) are exact
 * by canonical first-of-month key and perform no lag, interpolation, carry, or
 * seasonal adjustment.
 */
export interface InflationIndex {
  /**
   * Reporting currency association.
   */
  currency: valuations.Currency;
  /**
   * Distinct strictly ascending monthly expected-release schedule assumptions.
   */
  expected_releases?: InflationExpectedRelease[];
  /**
   * Unique identifier.
   */
  id: string;
  /**
   * Inclusive end-of-day snapshot knowledge cutoff date `K`.
   */
  knowledge_date: valuations.DateWire;
  /**
   * Strictly ascending canonical monthly fixing observations.
   */
  observations: InflationObservation[];
  series?: InflationSeries | null;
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
   * Optional currency
   */
  currency?: valuations.Currency | null;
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
   * Observations as (date, value) pairs
   */
  observations: [valuations.DateWire, number][];
}
/**
 * Single-tranche Student-t fit on a dated index and a fixed asset correlation.
 */
export interface StudentTFit {
  /**
   * Original pool principal fraction at which losses begin to affect the tranche.
   */
  attachment: number;
  /**
   * Valuation close at calibration.
   */
  base_date: valuations.DateWire;
  /**
   * Fixed asset correlation applied at both active tranche boundaries.
   */
  correlation: number;
  /**
   * Unitless Student-t degrees of freedom inferred from the quote, in `(2, 1e8]`.
   */
  degrees_of_freedom: number;
  /**
   * Original pool principal fraction at which the tranche is exhausted.
   */
  detachment: number;
  /**
   * Discount role used to value premium, protection and settlement.
   */
  discount_curve_id: valuations.Id;
  /**
   * Authored identifier selected by trades using this fitted law.
   */
  id: string;
  /**
   * Market identifier of the index pool.
   */
  index_id: string;
  /**
   * Published version within the index series.
   */
  index_version: number;
  /**
   * Literal contractual maturity of the quoted tranche.
   */
  maturity: valuations.DateWire;
  /**
   * Identifier of the original tranche quote.
   */
  quote_id: string;
  /**
   * Published index series.
   */
  series: number;
}
/**
 * Volatility surface defined on an expiry × secondary-coordinate grid.
 *
 * Internally stores annual volatilities in row-major order as a boxed slice.
 */
export interface VolSurface {
  /**
   * Additive displacements in forward/strike units, one per expiry for shifted Black quotes.
   */
  displacements?: number[] | null;
  /**
   * Strictly positive option expiry times in years.
   */
  expiries: number[];
  /**
   * Optional calibration clock mapping calendar dates to source expiry year fractions.
   */
  expiry_clock?: VolatilityClock | null;
  /**
   * Marks a flat surface: its one stored node (expiry 1, secondary
   * coordinate 1) is the volatility at every expiry and every strike or
   * tenor. Written only when true; a surface without it is an observed grid.
   */
  flat?: boolean;
  /**
   * Surface identifier.
   */
  id: string;
  /**
   * Interpolation contract.
   */
  interpolation_mode: VolInterpolationMode;
  /**
   * Quote convention.
   */
  quote_type: VolQuoteType;
  /**
   * Semantic meaning of the secondary axis.
   */
  secondary_axis: VolSurfaceAxis;
  /**
   * Secondary-axis coordinates (absolute strikes or positive underlying tenors).
   */
  secondary_values: number[];
  /**
   * Volatility values in row-major order.
   */
  vols_row_major: number[];
}
/**
 * SABR volatility cube on an expiry x tenor grid.
 *
 * Each grid node stores a [`SabrParameterData`] and a forward rate. The
 * interpolation mode records how a models-layer evaluator should combine
 * nodes; core performs structural validation only.
 */
export interface VolCube {
  /**
   * Option expiries in years, strictly increasing. Indexes the first axis.
   */
  expiries: number[];
  expiry_clock?: VolatilityClock | null;
  /**
   * Row-major: forwards[expiry_idx * n_tenors + tenor_idx]
   */
  forwards: number[];
  /**
   * Identifier the cube is registered and looked up under.
   */
  id: string;
  /**
   * How volatilities are interpolated between the cube's grid points.
   */
  interpolation_mode: VolInterpolationMode;
  /**
   * Row-major: params[expiry_idx * n_tenors + tenor_idx]
   */
  params: SabrParameterData[];
  /**
   * Underlying swap tenors in years, strictly increasing. Indexes the
   * second axis.
   */
  tenors: number[];
}
/**
 * Canonical typed calibration result envelope.
 */
export interface CalibrationResultEnvelope {
  /**
   * The calibration result.
   */
  result: CalibrationResult;
  /**
   * Schema marker; current writers emit [`CALIBRATION_SCHEMA`].
   */
  schema: CalibrationSchema;
}
/**
 * Structural validation findings and the static step dependency graph.
 */
export interface CalibrationValidationReport {
  /**
   * Topological view of the steps' inputs and outputs.
   */
  dependency_graph: DependencyGraph;
  /**
   * All errors found in a single pass; empty if the envelope is valid.
   */
  errors: EnvelopeError[];
  [k: string]: unknown;
}
/**
 * Static dependency graph derived from a [`CalibrationEnvelope`].
 */
export interface DependencyGraph {
  /**
   * Market-object IDs available at the start of execution, contributed
   * by `market_data` and `prior_market`.
   */
  initial_ids: string[];
  /**
   * Per-step inputs and outputs in declared order.
   */
  nodes: DependencyNode[];
  [k: string]: unknown;
}
/**
 * A single step's view of the dependency graph.
 */
export interface DependencyNode {
  /**
   * Step kind (`"discount"`, `"forward"`, ...).
   */
  kind: string;
  /**
   * Market-object IDs the step depends on, including quote-derived curve
   * roles and selected spot/carry inputs. Each must be either in
   * `initial_ids` or produced by an earlier step.
   */
  reads: string[];
  /**
   * Step identifier.
   */
  step_id: string;
  /**
   * Zero-based index in `plan.steps`.
   */
  step_index: number;
  /**
   * Market-object IDs the step produces, including scalar and series outputs.
   */
  writes: string[];
  [k: string]: unknown;
}
/**
 * One structured finding from the bounded strict loader.
 *
 * Mirrors the host-independent fields of
 * [`finstack_quant_core::contract::Diagnostic`] so the Python and WASM
 * bindings can attach the findings as plain records.
 */
export interface StrictLoadDiagnostic {
  /**
   * Version actually found, when the finding is version-related.
   */
  actual_version?: number | null;
  /**
   * Stable machine-readable code (e.g. `parse/invalid-json`,
   * `calibration/undefined-quote-set`).
   */
  code: string;
  /**
   * Contract identifier the finding was evaluated against, when known.
   */
  contract?: string | null;
  /**
   * Expected contract version, when the finding is version-related.
   */
  expected_version?: number | null;
  /**
   * Human-readable description of the finding.
   */
  message: string;
  /**
   * Load phase that produced the finding (`parse`, `version`, `structure`,
   * `semantic`, ...).
   */
  phase: string;
  /**
   * RFC 6901 JSON pointer into the request document, when known.
   */
  pointer?: string | null;
  /**
   * Severity label (`error` or `warning`).
   */
  severity: string;
  [k: string]: unknown;
}
/**
 * Settings of the scalar Hull-White fit to cap/floor quotes.
 */
export interface CapFloorCalibrationConfig {
  /**
   * Required positive maximum implied-normal-volatility error in decimal rate units.
   * Cap/floor quotes use the normal (Bachelier) convention only.
   * This acceptance budget is independent of the numerical solver tolerance.
   */
  fit_tolerance: number;
  /**
   * Optional source mean reversion. Required when calibrating from a
   * single cap/floor quote because one quote cannot identify both κ and σ.
   */
  fixed_kappa?: number | null;
  /**
   * Synthetic caplet frequency used only when contractual schedules are absent.
   */
  frequency?: SwapFrequency;
  /**
   * Optional initial guess when solving both κ and σ.
   */
  initial_guess?: HullWhiteCalibrationParams | null;
}
/**
 * Validated constant-parameter Hull-White one-factor model.
 */
export interface HullWhiteCalibrationParams {
  kappa: number;
  sigma: number;
}
/**
 * Cap or floor volatility quote in year fractions for the direct Hull-White calibrators.
 */
export interface CapFloorQuote {
  /**
   * `true` for a cap, `false` for a floor.
   */
  is_cap: boolean;
  /**
   * `true` for normal (Bachelier) vol. Lognormal cap/floor quotes are rejected.
   */
  is_normal_vol: boolean;
  /**
   * Cap/floor maturity in years from the curve base date; finite and positive.
   */
  maturity: number;
  /**
   * Strike rate as a decimal (for example `0.03` for 3%).
   */
  strike: number;
  /**
   * Market-quoted flat volatility; normal vols use decimal rate units
   * (`0.0088` is 88 bp). Finite and positive.
   */
  volatility: number;
}
/**
 * Index tranche upfront quote.
 */
export interface CdsTrancheQuote {
  /**
   * Attachment point (decimal, e.g. 0.03).
   */
  attachment: number;
  /**
   * Convention key (currency + doc clause).
   */
  convention: CdsConventionKey;
  /**
   * Contractual running coupon of the tranche, in basis points.
   */
  coupon_bp: number;
  /**
   * Recognized credit events as of the quote close, in original pool units.
   */
  credit_events: TrancheCreditEvent[];
  /**
   * Detachment point (decimal, e.g. 0.07).
   */
  detachment: number;
  /**
   * Maximum accepted absolute repricing error as a fraction of original tranche notional.
   */
  fit_tolerance: number;
  /**
   * Unique identifier.
   */
  id: QuoteId;
  /**
   * Index identifier (e.g. CDX.NA.HY).
   */
  index: string;
  /**
   * Published version of this index series, starting at one.
   */
  index_version: number;
  /**
   * Maturity date.
   */
  maturity: valuations.DateWire;
  /**
   * CDS index series number.
   */
  series: number;
  /**
   * Contractual buyer cash settlement date for this quote.
   */
  settlement_date: valuations.DateWire;
  /**
   * Whether the signed upfront is clean or actual buyer settlement cash.
   */
  upfront_basis: CdsUpfrontBasis;
  /**
   * Upfront payment as a decimal fraction of tranche notional (e.g., -0.025 for -2.5%).
   */
  upfront_pct: number;
}
/**
 * Typed authoring inputs for a single-name CDS quote with a standard running coupon and upfront amount.
 */
export interface CdsUpfrontParams {
  /**
   * Contract currency and ISDA documentation clause.
   */
  convention: CdsConventionKey;
  /**
   * Standard running coupon in basis points per annum (25, 100, 500 or 1000).
   */
  coupon_bp: number;
  /**
   * Reference entity name.
   */
  entity: string;
  /**
   * Unique identifier used to label the quote and its calibration residual.
   */
  id: QuoteId;
  /**
   * CDS maturity as a tenor or a calendar date.
   */
  pillar: Pillar;
  /**
   * Assumed recovery as a decimal fraction in `[0, 1)`.
   */
  recovery_rate: number;
  /**
   * Whether the amount is a clean quote or actual cash at settlement.
   */
  upfront_basis: CdsUpfrontBasis;
  /**
   * Signed upfront amount as a fraction of notional. Positive amounts are paid by the protection buyer.
   */
  upfront_pct: number;
}
/**
 * Settings of the piecewise-constant Hull-White sigma bootstrap to cap/floor quotes.
 */
export interface PiecewiseSigmaCalibrationConfig {
  /**
   * Required positive maximum implied-normal-volatility error in decimal rate units.
   * Cap/floor quotes use the normal (Bachelier) convention only.
   * This acceptance budget is independent of the numerical solver tolerance.
   */
  fit_tolerance: number;
  /**
   * Mean reversion held fixed while bootstrapping the volatility schedule.
   */
  fixed_kappa: number;
  /**
   * Synthetic coupon frequency used only when contractual schedules are absent.
   */
  frequency?: SwapFrequency;
  /**
   * Inclusive upper short-rate volatility search bound.
   */
  sigma_max: number;
  /**
   * Inclusive lower short-rate volatility search bound.
   */
  sigma_min: number;
}
/**
 * ATM swaption volatility quote in year fractions for the direct Hull-White calibrator.
 */
export interface SwaptionQuote {
  /**
   * Swaption expiry in years (T₀); finite and positive.
   */
  expiry: number;
  /**
   * `true` for normal (Bachelier) vol, `false` for lognormal (Black-76) vol.
   */
  is_normal_vol: boolean;
  /**
   * Underlying swap tenor in years (e.g. 5.0 for a 5Y swap); finite and positive.
   */
  tenor: number;
  /**
   * Market-quoted volatility as a decimal: absolute rate volatility for
   * normal quotes, Black volatility for lognormal quotes; finite and positive.
   */
  volatility: number;
}
/**
 * Cross-currency basis swap quote.
 */
export interface XccyQuote {
  /**
   * Basis spread in basis points on the base-currency leg.
   */
  basis_spread_bp: number;
  /**
   * XCCY pair convention identifier (e.g., `EUR/USD-XCCY`).
   */
  convention: XccyConventionId;
  /**
   * Far-leg maturity pillar; near leg is the convention spot date.
   */
  far_pillar: Pillar;
  /**
   * Unique identifier for the quote.
   */
  id: QuoteId;
  /**
   * Optional spot FX quote (quote currency per 1 unit of base currency).
   */
  spot_fx?: number | null;
}
