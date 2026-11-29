import type { attribution } from "finstack-quant-wasm";
import type { AttributionApi } from "../finstack-contract";
import type { ServiceContext } from "./context";
/** attribution facade members this slice reads. */
export type AttributionNative = {
  attribution: Pick<
    typeof attribution,
    "attributePnlManyWithReport" | "defaultWaterfallOrder"
  >;
};

/** AttributionApi over the attribution facade namespace and the shared market cache. */
export function createAttributionService(
  native: AttributionNative,
  context: ServiceContext,
): AttributionApi {
  const api = native.attribution;
  return {
    attributePnlMany(request) {
      return context.result(() =>
        api.attributePnlManyWithReport(
          request.inputs,
          context.market(request.marketT0Json).handle,
          context.market(request.marketT1Json).handle,
          [...request.instrumentJsons],
        ),
      );
    },
    defaultWaterfallOrder() {
      return context.result(() => api.defaultWaterfallOrder());
    },
  };
}
