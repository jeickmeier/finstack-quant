import * as wasm from '../pkg/finstack_quant_wasm.js';
import { schema } from './scenarios/schema.js';

/**
 * Namespaced TypeScript entry points for scenarios calculations and types.
 * @example
 * ```typescript
 * import init, { scenarios } from "finstack-quant-wasm";
 * await init();
 * console.log(scenarios.listBuiltinTemplateMetadata().map((template) => template.id));
 * ```
 */
export const scenarios = {
  parseScenarioSpec: wasm.parseScenarioSpec,
  composeScenarios: wasm.composeScenarios,
  validateScenarioSpecJson: wasm.validateScenarioSpecJson,
  listBuiltinTemplateMetadata: wasm.listBuiltinTemplateMetadata,
  buildFromTemplate: wasm.buildFromTemplate,
  buildTemplateComponent: wasm.buildTemplateComponent,
  applyScenario: wasm.applyScenario,
  applyScenarioJson: wasm.applyScenarioJson,
  parseApplicationResult: wasm.parseApplicationResult,
  applicationResultReplay: wasm.applicationResultReplay,
  scenarioSpecSpecificationIdText: wasm.scenarioSpecSpecificationIdText,
  applyMarketScenario: wasm.applyMarketScenario,
  computeHorizonReturn: wasm.computeHorizonReturn,
  normalizeHorizonReturn: wasm.normalizeHorizonReturn,
  horizonBreakeven: wasm.horizonBreakeven,
  parallelBpMany: wasm.parallelBpMany,
  operationSpecTimeRollForward: wasm.operationSpecTimeRollForward,
  operationSpecValidate: wasm.operationSpecValidate,
  operationSpecRequiresInstruments: wasm.operationSpecRequiresInstruments,
  operationSpecMutatesInstruments: wasm.operationSpecMutatesInstruments,
  rateBindingSpecValidate: wasm.rateBindingSpecValidate,
  scenarioSpecRequiresInstruments: wasm.scenarioSpecRequiresInstruments,
  scenarioSpecMutatesInstruments: wasm.scenarioSpecMutatesInstruments,
  scenarioSpecRetarget: wasm.scenarioSpecRetarget,
  applicationReportEffectiveAsOf: wasm.applicationReportEffectiveAsOf,
  applicationReportWarningCount: wasm.applicationReportWarningCount,
  horizonResultAnnualizedReturn: wasm.horizonResultAnnualizedReturn,
  horizonResultExplainText: wasm.horizonResultExplainText,
  horizonResultFactorContribution: wasm.horizonResultFactorContribution,
  horizonResultTotalReturn: wasm.horizonResultTotalReturn,
  schema,
};
