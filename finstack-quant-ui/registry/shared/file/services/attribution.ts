import type { attribution } from "finstack-quant-wasm";
import type { attribution as attributionWire } from "finstack-quant-wasm/types";
import { LosslessNumber, parse } from "lossless-json";
import type { AttributionApi } from "../finstack-contract";
import type { ServiceContext } from "./context";
/** attribution facade members this slice reads. */
export type AttributionNative = {
  attribution: Pick<
    typeof attribution,
    | "attributePnlMany"
    | "defaultWaterfallOrder"
    | "pnlAttributionExplainText"
    | "pnlAttributionPctOfTotalByBucket"
    | "pnlAttributionResidualWithinTolerance"
  >;
};

/** Decode a market already canonicalized by Rust, preserving wide integers. */
function marketState(json: string): attributionWire.MarketContextState {
  return parse(json, null, (token) =>
    new LosslessNumber(token).valueOf(),
  ) as attributionWire.MarketContextState;
}

/** AttributionApi over the attribution facade namespace and the shared market cache. */
export function createAttributionService(
  native: AttributionNative,
  context: ServiceContext,
): AttributionApi {
  const api = native.attribution;
  return {
    attributePnlMany(request) {
      return context.result(() => {
        const inputs: attributionWire.AttributionInputs = {
          ...request.inputs,
          market_t0: marketState(context.market(request.marketT0Json).json),
          market_t1: marketState(context.market(request.marketT1Json).json),
        };
        // finstack-compose: Rust's own text, check and shares per returned attribution
        return api
          .attributePnlMany(inputs, [...request.instrumentJsons])
          .map((attribution) => ({
            attribution,
            explain: api.pnlAttributionExplainText(attribution),
            residualWithinTolerance:
              api.pnlAttributionResidualWithinTolerance(attribution),
            buckets: api.pnlAttributionPctOfTotalByBucket(attribution),
          }));
      });
    },
    defaultWaterfallOrder() {
      return context.result(() => api.defaultWaterfallOrder());
    },
  };
}
