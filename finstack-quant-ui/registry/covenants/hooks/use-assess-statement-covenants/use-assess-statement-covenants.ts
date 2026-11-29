"use client";
import {
  useWorkerQuery,
  workerQueryOptions,
} from "@/hooks/shared/use-finstack/query";
import type { FinstackClient } from "@/hooks/shared/use-finstack/client";
import type { StatementCovenantAssessmentRequest } from "@/workers/finstack-contract";
export type {
  StatementCovenantAssessment,
  StatementCovenantAssessmentRequest,
} from "@/workers/finstack-contract";
/** Snapshot the engine, model and result JSON. Null disables the evaluation. */
export function assessStatementCovenantsOptions(
  client: FinstackClient | null,
  session: number,
  request: StatementCovenantAssessmentRequest | null,
) {
  const snapshot = request === null ? null : { ...request };
  return workerQueryOptions({
    client,
    queryKey: [
      "finstack",
      session,
      "assessStatementCovenants",
      snapshot,
    ] as const,
    ready: snapshot !== null,
    missing:
      "Covenant evaluation requires an explicit request and ready worker",
    queryFn: (ready) => ready.call("assessStatementCovenants", snapshot!),
  });
}
/** Qualified covenant observations, effective terms and test outcomes. */
export function useAssessStatementCovenants(
  request: StatementCovenantAssessmentRequest | null,
) {
  return useWorkerQuery((worker) =>
    assessStatementCovenantsOptions(worker.client, worker.session, request),
  );
}
