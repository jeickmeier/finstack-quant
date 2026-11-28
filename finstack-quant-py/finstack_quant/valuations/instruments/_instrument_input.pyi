"""Input shared by bindings that use the native instrument extractor."""

from typing import TypeAlias
from finstack_quant._wire.valuations import InstrumentEnvelope
from finstack_quant.valuations.composite import CompositeInstrument
from finstack_quant.valuations.instruments import (
    AgencyCmo,
    AgencyMbsPassthrough,
    AgencyTba,
    AsianOption,
    AssetBackedFacility,
    Autocallable,
    BarrierOption,
    BasisSwap,
    Basket,
    BermudanSwaption,
    Bond,
    BondFuture,
    CallableRangeAccrual,
    CapFloor,
    CdsIndex,
    CdsOption,
    CdsTranche,
    CliquetOption,
    CmsOption,
    CmsSpreadOption,
    CmsSwap,
    CommodityAsianOption,
    CommodityForward,
    CommodityFuture,
    CommodityFutureOption,
    CommoditySpotOption,
    CommoditySpreadOption,
    CommoditySwap,
    CommoditySwaption,
    ConvertibleBond,
    CreditDefaultSwap,
    Deposit,
    DollarRoll,
    Equity,
    EquityFuture,
    EquityFutureOption,
    EquityOption,
    EquityTotalReturnFuture,
    EquityTotalReturnSwap,
    FiIndexTotalReturnSwap,
    ForwardRateAgreement,
    FxBarrierOption,
    FxDigitalOption,
    FxForward,
    FxFuture,
    FxFutureOption,
    FxOption,
    FxSpot,
    FxSwap,
    FxTouchOption,
    FxVarianceSwap,
    InflationCapFloor,
    InflationLinkedBond,
    InflationSwap,
    InterestRateFuture,
    InterestRateFutureOption,
    InterestRateSwap,
    LeveredRealEstateEquity,
    LookbackOption,
    Ndf,
    PrivateMarketsFund,
    QuantoOption,
    RangeAccrual,
    RealEstateAsset,
    Repo,
    RevolvingCredit,
    Snowball,
    StructuredCredit,
    StructuredCreditTranche,
    Swaption,
    Tarn,
    TermLoan,
    VarianceSwap,
    VolatilityIndexFuture,
    VolatilityIndexFutureOption,
    XccySwap,
    YoYInflationSwap,
)

_InstrumentInput: TypeAlias = (
    InstrumentEnvelope
    | AgencyCmo
    | AgencyMbsPassthrough
    | AgencyTba
    | AsianOption
    | AssetBackedFacility
    | Autocallable
    | BarrierOption
    | BasisSwap
    | Basket
    | BermudanSwaption
    | Bond
    | BondFuture
    | CallableRangeAccrual
    | CapFloor
    | CdsIndex
    | CdsOption
    | CdsTranche
    | CliquetOption
    | CmsOption
    | CmsSpreadOption
    | CmsSwap
    | CommodityAsianOption
    | CommodityForward
    | CommodityFuture
    | CommodityFutureOption
    | CommoditySpotOption
    | CommoditySpreadOption
    | CommoditySwap
    | CommoditySwaption
    | CompositeInstrument
    | ConvertibleBond
    | CreditDefaultSwap
    | Deposit
    | DollarRoll
    | Equity
    | EquityFuture
    | EquityFutureOption
    | EquityOption
    | EquityTotalReturnFuture
    | EquityTotalReturnSwap
    | FiIndexTotalReturnSwap
    | ForwardRateAgreement
    | FxBarrierOption
    | FxDigitalOption
    | FxForward
    | FxFuture
    | FxFutureOption
    | FxOption
    | FxSpot
    | FxSwap
    | FxTouchOption
    | FxVarianceSwap
    | InflationCapFloor
    | InflationLinkedBond
    | InflationSwap
    | InterestRateFuture
    | InterestRateFutureOption
    | InterestRateSwap
    | LeveredRealEstateEquity
    | LookbackOption
    | Ndf
    | PrivateMarketsFund
    | QuantoOption
    | RangeAccrual
    | RealEstateAsset
    | Repo
    | RevolvingCredit
    | Snowball
    | StructuredCredit
    | StructuredCreditTranche
    | Swaption
    | Tarn
    | TermLoan
    | VarianceSwap
    | VolatilityIndexFuture
    | VolatilityIndexFutureOption
    | XccySwap
    | YoYInflationSwap
)
