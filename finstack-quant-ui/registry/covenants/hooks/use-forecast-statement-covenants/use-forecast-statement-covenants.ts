"use client";
import {
  useWorkerQuery,
  workerQueryOptions,
} from "@/hooks/shared/use-finstack/query";
import type { FinstackClient } from "@/hooks/shared/use-finstack/client";
import type { StatementCovenantForecastRequest } from "@/workers/finstack-contract";
export type {
  StatementCovenantForecastRequest,
  StatementCovenantForecast,
} from "@/workers/finstack-contract";
/** Snapshot the engine, model, result and config JSON. Null disables the forecast. */
export function forecastStatementCovenantsOptions(
  client: FinstackClient | null,
  session: number,
  request: StatementCovenantForecastRequest | null,
) {
  const snapshot = request === null ? null : { ...request };
  return workerQueryOptions({
    client,
    queryKey: [
      "finstack",
      session,
      "forecastStatementCovenants",
      snapshot,
    ] as const,
    ready: snapshot !== null,
    missing: "Breach forecasting requires an explicit request and ready worker",
    queryFn: (ready) => ready.call("forecastStatementCovenants", snapshot!),
  });
}
/** Qualified forecast coverage and projected breaches. */
export function useForecastStatementCovenants(
  request: StatementCovenantForecastRequest | null,
) {
  return useWorkerQuery((worker) =>
    forecastStatementCovenantsOptions(worker.client, worker.session, request),
  );
}
