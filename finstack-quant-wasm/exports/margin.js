import * as wasm from '../pkg/finstack_quant_wasm.js';
import { schema } from './margin/schema.js';

// Rust `compute_mva` takes an optional own-survival curve. wasm-bindgen cannot
// borrow an optional handle, so the two raw exports are one Rust call each and
// the published function picks between them.
/**
 * Integrate dated posted-margin funding costs through the horizon.
 * @param imProfile - Complete dated expected posted margin.
 * @param fundingSpread - Flat or dated basis-point spread covering the IM horizon.
 * @param discountCurve - Risk-free curve normalized at the valuation cut.
 * @param ownSurvival - Own hazard curve, or null to omit survival weighting.
 * @returns The MVA cost, average IM and complete contribution intervals.
 * @throws Error if profile, funding spread, the chosen survival or a curve sample is invalid.
 * @facadeType (imProfile: ImProfile | string, fundingSpread: MarginFundingSpread | string, discountCurve: DiscountCurve, ownSurvival: HazardCurve | null) => MvaResult
 */
const computeMva = (imProfile, fundingSpread, discountCurve, ownSurvival) => {
  if (ownSurvival === undefined)
    throw new TypeError('Choose a hazard curve or null for own survival');
  return ownSurvival === null
    ? wasm.computeMvaWithoutSurvival(imProfile, fundingSpread, discountCurve)
    : wasm.computeMvaWithSurvival(imProfile, fundingSpread, discountCurve, ownSurvival);
};

// Rust `CsaSpec::regulatory` takes an optional `FinstackConfig`. wasm-bindgen
// cannot borrow an optional handle, so the two raw exports are one Rust call
// each and the published function picks between them.
/**
 * Regulatory CSA specification for any supported base currency.
 * @param currency - ISO-4217 base currency of the agreement; every CSA amount is in it.
 * @param id - Identifier stamped on the specification; must be non-empty.
 * @param collateralCurveId - Curve id used to discount and accrue interest on collateral, for example `"USD-OIS"`.
 * @param config - Optional `FinstackConfig` handle whose `"margin.registry.v1"` extension overlays the embedded margin registry.
 * @returns The `CsaSpec` as a plain object.
 * @throws Error if `currency` is unknown, `id` or `collateralCurveId` is empty, or the registry/overlay fails validation.
 * @facadeType (currency: string, id: string, collateralCurveId: string, config?: FinstackConfig | null) => CsaSpec
 */
const csaSpecRegulatory = (currency, id, collateralCurveId, config) =>
  config == null
    ? wasm.csaSpecRegulatory(currency, id, collateralCurveId)
    : wasm.csaSpecRegulatoryWithConfig(currency, id, collateralCurveId, config);

/**
 * Namespaced TypeScript entry points for margin calculations and types.
 * @example
 * ```typescript
 * import init, { margin } from "finstack-quant-wasm";
 * await init();
 * const csa = margin.csaSpecUsdRegulatory('USD-OIS');
 * const vm = new margin.VmCalculator(csa).calculate( 1_000_000, 0, "USD", "2026-01-02");
 * // Zero threshold and collateral leave the full USD exposure to collect.
 * if (!margin.vmResultRequiresCall(vm) || vm.collect_amount.amount !== "1000000" ||
 *     vm.post_amount.amount !== "0") throw new Error("Unexpected VM call");
 * ```
 */
export const margin = {
  drcPosition: wasm.drcPosition,
  otcMarginSpecBaseCurrency: wasm.otcMarginSpecBaseCurrency,
  otcMarginSpecBilateralSimm: wasm.otcMarginSpecBilateralSimm,
  otcMarginSpecBilateralSchedule: wasm.otcMarginSpecBilateralSchedule,
  otcMarginSpecCcp: wasm.otcMarginSpecCcp,
  otcMarginSpecCleared: wasm.otcMarginSpecCleared,
  otcMarginSpecGetImMethodology: wasm.otcMarginSpecGetImMethodology,
  otcMarginSpecIsBilateral: wasm.otcMarginSpecIsBilateral,
  otcMarginSpecIsCleared: wasm.otcMarginSpecIsCleared,
  otcMarginSpecUsdBilateral: wasm.otcMarginSpecUsdBilateral,
  otcMarginSpecValidate: wasm.otcMarginSpecValidate,
  otcMarginSpecValidateForCredit: wasm.otcMarginSpecValidateForCredit,
  computeBilateralXva: wasm.computeBilateralXva,
  computeCva: wasm.computeCva,
  computeDva: wasm.computeDva,
  computeFva: wasm.computeFva,
  FrtbSbaEngine: wasm.FrtbSbaEngine,
  FrtbSensitivities: wasm.FrtbSensitivities,
  HaircutImCalculator: wasm.HaircutImCalculator,
  SaCcrEngine: wasm.SaCcrEngine,
  ScheduleImCalculator: wasm.ScheduleImCalculator,
  SimmCalculator: wasm.SimmCalculator,
  SimmSensitivities: wasm.SimmSensitivities,
  VmCalculator: wasm.VmCalculator,
  constants: wasm.marginConstants,
  computeMva,
  collateralAssetClassFxAddon: wasm.collateralAssetClassFxAddon,
  collateralAssetClassStandardHaircut: wasm.collateralAssetClassStandardHaircut,
  CsaSpecBuilder: wasm.CsaSpecBuilder,
  csaSpecBuilder: wasm.csaSpecBuilder,
  csaSpecToBuilder: wasm.csaSpecToBuilder,
  csaSpecApplyImTerms: wasm.csaSpecApplyImTerms,
  csaSpecEurRegulatory: wasm.csaSpecEurRegulatory,
  csaSpecRegulatory,
  csaSpecRequiresIm: wasm.csaSpecRequiresIm,
  csaSpecUsdRegulatory: wasm.csaSpecUsdRegulatory,
  csaSpecValidate: wasm.csaSpecValidate,
  eligibleCollateralScheduleBcbsStandard: wasm.eligibleCollateralScheduleBcbsStandard,
  eligibleCollateralScheduleCashOnly: wasm.eligibleCollateralScheduleCashOnly,
  eligibleCollateralScheduleCheckConcentrationLimits:
    wasm.eligibleCollateralScheduleCheckConcentrationLimits,
  eligibleCollateralScheduleFromFinstackConfig: wasm.eligibleCollateralScheduleFromFinstackConfig,
  eligibleCollateralScheduleHaircutFor: wasm.eligibleCollateralScheduleHaircutFor,
  eligibleCollateralScheduleHaircutForMaturity: wasm.eligibleCollateralScheduleHaircutForMaturity,
  eligibleCollateralScheduleIsEligible: wasm.eligibleCollateralScheduleIsEligible,
  eligibleCollateralScheduleUsTreasuries: wasm.eligibleCollateralScheduleUsTreasuries,
  excessCollateral: wasm.excessCollateral,
  excessCollateralExcessFraction: wasm.excessCollateralExcessFraction,
  excessCollateralHasExcess: wasm.excessCollateralHasExcess,
  excessCollateralHasShortfall: wasm.excessCollateralHasShortfall,
  exposureDiagnostics: wasm.exposureDiagnostics,
  exposureProfile: wasm.exposureProfile,
  exposureProfileValidate: wasm.exposureProfileValidate,
  fundingConfig: wasm.fundingConfig,
  fundingConfigEffectiveBenefitBp: wasm.fundingConfigEffectiveBenefitBp,
  haircut01: wasm.haircut01,
  haircut01HaircutBp: wasm.haircut01HaircutBp,
  imDecayProfileFactor: wasm.imDecayProfileFactor,
  imDecayProfileLinearToMaturity: wasm.imDecayProfileLinearToMaturity,
  imDecayProfileSqrtTime: wasm.imDecayProfileSqrtTime,
  imProfile: wasm.imProfile,
  imProfileFromSimm: wasm.imProfileFromSimm,
  imProfileTimes: wasm.imProfileTimes,
  imProfileValidate: wasm.imProfileValidate,
  imProjectionSpec: wasm.imProjectionSpec,
  imProjectionSpecValidate: wasm.imProjectionSpecValidate,
  imResultBreakdownAmount: wasm.imResultBreakdownAmount,
  imResultBreakdownKeys: wasm.imResultBreakdownKeys,
  marginFundingCost: wasm.marginFundingCost,
  marginFundingCostCostForPeriod: wasm.marginFundingCostCostForPeriod,
  marginFundingCostSpreadBp: wasm.marginFundingCostSpreadBp,
  marginFundingCostSpreadRate: wasm.marginFundingCostSpreadRate,
  marginFundingSpreadDated: wasm.marginFundingSpreadDated,
  marginFundingSpreadFlat: wasm.marginFundingSpreadFlat,
  marginFundingSpreadValidate: wasm.marginFundingSpreadValidate,
  marginUtilization: wasm.marginUtilization,
  marginUtilizationIsAdequate: wasm.marginUtilizationIsAdequate,
  marginUtilizationRatio: wasm.marginUtilizationRatio,
  marginUtilizationShortfall: wasm.marginUtilizationShortfall,
  nettingSetIdClearedPartitioned: wasm.nettingSetIdClearedPartitioned,
  nettingSetIdCounterpartyId: wasm.nettingSetIdCounterpartyId,
  clearingStatusClearedPartitioned: wasm.clearingStatusClearedPartitioned,
  saCcrNettingSetConfigMargined: wasm.saCcrNettingSetConfigMargined,
  saCcrNettingSetConfigUnmargined: wasm.saCcrNettingSetConfigUnmargined,
  saCcrNettingSetConfigValidate: wasm.saCcrNettingSetConfigValidate,
  saCcrTrade: wasm.saCcrTrade,
  simmCurvatureSensitivity: wasm.simmCurvatureSensitivity,
  vmResultNetMargin: wasm.vmResultNetMargin,
  vmResultRequiresCall: wasm.vmResultRequiresCall,
  schema,
};
