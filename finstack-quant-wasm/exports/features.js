import * as wasm from '../pkg/finstack_quant_wasm.js';

/**
 * Vectorized panel feature transforms.
 *
 * `values` accepts finite numbers or `null`; non-finite values are treated as
 * missing by the Rust crate. Time-series transforms are grouped by `entity` and
 * sorted by `order`; cross-sectional transforms partition by `timeKey`.
 * @example
 * ```typescript
 * import init, { features } from "finstack-quant-wasm";
 * await init();
 * const changes = features.transformTimeseries(
 *   [1, 3, 6],
 *   ["ACME", "ACME", "ACME"],
 *   ["2026-01-01", "2026-01-02", "2026-01-03"],
 *   "diff"
 * );
 * if (changes.length !== 3 || changes[0] !== null || changes[1] !== 2 || changes[2] !== 3) throw new Error("unexpected differences");
 * const keys = ["d", "d", "d", "d"];
 * const grouped = features.transformCrossSectional([3, 1, 2, 5], keys, "rank", undefined, ["a", "b", "a", "b"]);
 * if (grouped[0] !== 1 || grouped[2] !== 0) throw new Error("unexpected group ranks");
 * const panel = features.transformPanel({
 *   values: [1, 3], time_key: ["d", "d"],
 *   operations: [
 *     { family: "cross_sectional", name: "r", op: "rank" },
 *     { family: "cross_sectional", name: "w", op: "long_short_weights", input: "r" }
 *   ]
 * });
 * if (features.panelTransformResultGetColumn(panel, "w")[0] !== -0.5) throw new Error("unexpected weights");
 * const combined = features.combineColumns([[1, -0.5], [0.5, null]], { weights: [1, -1], min_count: 1 });
 * if (combined[0] !== 0.25 || combined[1] !== -0.5) throw new Error("unexpected average");
 * const scores = features.neutralize([3, 5, 7], ["d", "d", "d"], [[1, 2, 3]], { output: "zscore" });
 * if (scores.some(value => value !== 0)) throw new Error("expected an exact fit");
 * ```
 */
export const features = {
  combineColumns: wasm.combineColumns,
  neutralize: wasm.neutralize,
  riskScaledWeights: wasm.riskScaledWeights,
  rollingRegressionResidual: wasm.rollingRegressionResidual,
  transformTimeseries: wasm.transformTimeseries,
  transformTimeseriesPairwise: wasm.transformTimeseriesPairwise,
  transformCrossSectional: wasm.transformCrossSectional,
  transformPanelJson: wasm.transformPanelJson,
  transformPanel: wasm.transformPanel,
  panelTransformResultGetColumn: wasm.panelTransformResultGetColumn,
  timeSeriesOpValues: wasm.timeSeriesOpValues,
  timeSeriesOpParamKeys: wasm.timeSeriesOpParamKeys,
  crossSectionalOpValues: wasm.crossSectionalOpValues,
  crossSectionalOpParamKeys: wasm.crossSectionalOpParamKeys,
  pairwiseOpValues: wasm.pairwiseOpValues,
  pairwiseOpParamKeys: wasm.pairwiseOpParamKeys,
};
