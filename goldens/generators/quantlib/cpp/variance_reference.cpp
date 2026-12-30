// QuantLib C++ reference for variance swap goldens.
//
// The Python QuantLib package exposes no variance swap; the C++ library's
// ReplicatingVarianceSwapEngine prices one by the Demeterfi-Derman-Kamal-Zou
// strip of out-of-the-money options. This program prints the strip's fair
// variance as JSON for goldens/generators/quantlib/variance.py, which owns every
// input.
//
// Usage:
//   variance_reference <valuation yyyy-mm-dd> <maturity yyyy-mm-dd> <spot>
//                      <rate> <dividend yield> [dk]  < strikes_and_vols
//
// Standard input holds one "strike vol" pair per line, strictly increasing in
// strike. Rates are flat and continuous on Act/365F. The optional dk argument
// sets the wing-extension step passed to ReplicatingVarianceSwapEngine (5.0
// by default). The volatility surface holds each vol at every expiry, and the
// strip prices puts at the strikes up to K0, the highest strike at or below the
// forward, and calls from K0 up, so the engine reads vols only at the listed
// strikes.

#include <ql/instruments/varianceswap.hpp>
#include <ql/pricingengines/forward/replicatingvarianceswapengine.hpp>
#include <ql/processes/blackscholesprocess.hpp>
#include <ql/quotes/simplequote.hpp>
#include <ql/settings.hpp>
#include <ql/termstructures/volatility/equityfx/blackvariancesurface.hpp>
#include <ql/termstructures/yield/flatforward.hpp>
#include <ql/time/calendars/nullcalendar.hpp>
#include <ql/time/daycounters/actual365fixed.hpp>
#include <ql/version.hpp>

#include <cmath>
#include <cstdio>
#include <iostream>
#include <string>
#include <vector>

using namespace QuantLib;

namespace {

Date parse_date(const std::string& iso) {
    const int year = std::stoi(iso.substr(0, 4));
    const int month = std::stoi(iso.substr(5, 2));
    const int day = std::stoi(iso.substr(8, 2));
    return {static_cast<Day>(day), static_cast<Month>(month), static_cast<Year>(year)};
}

}  // namespace

int main(int argc, char** argv) {
    if (argc != 6 && argc != 7) {
        std::cerr << "usage: variance_reference <valuation> <maturity> <spot> <rate> <dividend yield> [dk]\n";
        return 2;
    }
    const Date valuation = parse_date(argv[1]);
    const Date maturity = parse_date(argv[2]);
    const Real spot = std::stod(argv[3]);
    const Real rate = std::stod(argv[4]);
    const Real dividend = std::stod(argv[5]);
    const Real dk = (argc == 7) ? std::stod(argv[6]) : 5.0;

    std::vector<Real> strikes;
    std::vector<Volatility> vols;
    Real strike = 0.0;
    Volatility vol = 0.0;
    while (std::cin >> strike >> vol) {
        strikes.push_back(strike);
        vols.push_back(vol);
    }

    Settings::instance().evaluationDate() = valuation;
    const DayCounter day_count = Actual365Fixed();
    const Time time = day_count.yearFraction(valuation, maturity);
    const Real forward = spot * std::exp((rate - dividend) * time);

    // The same smile at the maturity and a year later, so the vol at maturity is the node value.
    const std::vector<Date> dates{maturity, maturity + Period(1, Years)};
    Matrix matrix(strikes.size(), dates.size());
    for (Size i = 0; i < strikes.size(); ++i)
        for (Size j = 0; j < dates.size(); ++j)
            matrix[i][j] = vols[i];
    auto surface = ext::make_shared<BlackVarianceSurface>(valuation, NullCalendar(), dates, strikes, matrix,
                                                          day_count);
    auto process = ext::make_shared<BlackScholesMertonProcess>(
        Handle<Quote>(ext::make_shared<SimpleQuote>(spot)),
        Handle<YieldTermStructure>(ext::make_shared<FlatForward>(valuation, dividend, day_count)),
        Handle<YieldTermStructure>(ext::make_shared<FlatForward>(valuation, rate, day_count)),
        Handle<BlackVolTermStructure>(surface));

    // The strip shares its anchor strike K0, the highest strike at or below the forward.
    Real anchor = strikes.front();
    for (Real k : strikes)
        if (k <= forward)
            anchor = k;
    std::vector<Real> puts;
    std::vector<Real> calls;
    for (Real k : strikes) {
        if (k <= anchor)
            puts.push_back(k);
        if (k >= anchor)
            calls.push_back(k);
    }
    VarianceSwap swap(Position::Long, 0.04, 1.0, valuation, maturity);
    swap.setPricingEngine(ext::make_shared<ReplicatingVarianceSwapEngine>(process, dk, calls, puts));

    std::printf("{\"quantlib_version\": \"%s\", \"fair_variance\": %.17g, \"forward\": %.17g}\n", QL_VERSION,
                swap.variance(), forward);
    return 0;
}
