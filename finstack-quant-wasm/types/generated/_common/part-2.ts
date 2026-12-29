// Generated from the finstack-quant crates' shared JSON schemas by scripts/generate-contract-types.mjs. Do not edit.
import type { Currency, SimmCreditSector, TableColumnData, TableColumnRole } from './part-0.js';
import type { Diagnostic, SimmCurvatureSensitivity } from './part-1.js';

/**
 * JSON-friendly representation of `SimmSensitivities`.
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
 * A single named column in a [`TableEnvelope`].
 */
export interface TableColumn {
  /**
   * Column values.
   */
  data: TableColumnData;
  /**
   * Optional per-column metadata.
   */
  metadata?: {
    [k: string]: unknown;
  };
  /**
   * Column name.
   */
  name: string;
  /**
   * Optional semantic hint for bindings and consumers.
   */
  role?: TableColumnRole | null;
}
/**
 * Column-oriented table with a shared row count and typed column storage.
 */
export interface TableEnvelope {
  /**
   * Ordered set of columns.
   */
  columns: TableColumn[];
  /**
   * Table-level metadata for downstream bindings and documentation.
   */
  metadata?: {
    [k: string]: unknown;
  };
  /**
   * Number of rows in the table.
   */
  row_count: number;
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
