import * as wasm from '../../../pkg/finstack_quant_wasm.js';

/**
 * PD calibration: master scales, PIT/TTC conversion and central tendency.
 * Mirrors Rust `credit::pd`.
 *
 * @example
 * ```typescript
 * import init, { models } from "finstack-quant-wasm";
 * await init();
 * console.log(models.credit.pd.pitToTtc(0.02, 0.15, -1.0));
 * ```
 */
export const pd = {
  masterScaleGrade: wasm.masterScaleGrade,
  MasterScale: wasm.MasterScale,
  pitToTtc: wasm.pitToTtc,
  ttcToPit: wasm.ttcToPit,
  centralTendency: wasm.centralTendency,
};
