import type { StatementResult } from "finstack-quant-wasm";
import type {
  DatedCovenantReports,
  StatementCovenantAssessment,
} from "@/workers/finstack-contract";

export function readCovenantFixture(name: string): string;
export const modelJson: string;
export const specJson: string;
export const forecastSpecJson: string;
export const cutoff: string;
export const deterministicConfigJson: string;
export function evaluatedObservations(
  source?: string,
  asOf?: string,
  observedThrough?: string,
): StatementResult;
export function reportSeries(
  assessment: StatementCovenantAssessment,
): DatedCovenantReports[];
