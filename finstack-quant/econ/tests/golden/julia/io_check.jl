# Run in the pinned Julia 1.13.5 project. Only the external package's public API is used.
# Independent references from econ/tests/macro_econ/input_output.rs,
# tests/macro_econ/balance.rs, tests/golden/io.R and io.json.
# All data below are synthetic. The study prints observed public outputs and absolute errors.
import MacroEconometricModels as Econ
using LinearAlgebra
println("Julia ", VERSION, " MacroEconometricModels ", pkgversion(Econ))
@assert pkgversion(Econ) == v"2.1.0"

const observations = Dict{String,Float64}()
function compare(label, actual, target)
    @assert size(actual) == size(target)
    gap = maximum(abs.(actual .- target))
    observations[label] = gap
    println(gap <= 1e-12 ? "MATCH " : "DIFFERENCE ", label, " maxAbs=", gap, " observed=", actual)
end

function two_sector()
    io = Econ.IOData([20.0 5.0;20.0 0.0], reshape([75.0,30.0],2,1), [60.0 45.0]; sectors=["A","B"])
    compare("hand.output", Econ.leontief(io).x,[100.,50.])
    compare("hand.technical", Econ.technical_coefficients(io), [0.2 0.1; 0.2 0.0])
    compare("hand.allocation", Econ.allocation_coefficients(io), [0.2 0.05; 0.4 0.0])
    compare("hand.demand", Econ.io_impact(io,[7.8,0.]).by_sector,[10.,2.])
    compare("hand.value_added", Econ.io_impact(io,[7.8,0.]; kind=:va).by_sector,[6.,1.8])
    compare("hand.cost_push", Econ.io_price_model(io;dva=[0.078,0.],mode=:leontief).dp,[0.10,0.01])
    compare("hand.ghosh", Econ.io_price_model(io;dva=[0.078,0.],mode=:ghosh).dp,[0.10,0.04])
    links = Econ.io_linkages(io;forward=:ghosh)
    compare("hand.rasmussen_backward",links.Ui,[8/7,6/7])
    compare("hand.rasmussen_forward",links.Uj,[14/15,16/15])
    println("LABELS hand.rasmussen ",links.classification)
    stats = Econ.io_network_stats(io)
    @assert abs(stats.herfindahl - sum(abs2,[100.,50.] ./ 105.)) < 1e-12
    println("CONVENTION hand.concentration Julia=",stats.herfindahl,
            " Quant gross-output shares=",5/9," Domar squared sum=",12500/105^2)
end

function reference_flows()
    names = ["food", "utilities", "services"]
    first = Econ.IOData([7.0 10 4;5 3 9;2 7 6], [17.0 8;9 16;31 7],
                        [15.0 13 18;17 9 16]; sectors=names, fd_cats=["households","other"],
                        va_cats=["labor","other"])
    impulse = [1.5,-3.0,5.0]
    direct = [0.06,-0.03,0.01]
    taxes = [-0.01,0.015,0.02]
    compare("R.output", Econ.leontief(first).x,[46.,42.,53.])
    compare("R.demand", Econ.io_impact(first, impulse).by_sector,
            [1.6652434593023244,-2.0606377180232514,5.3326595809108497])
    compare("R.cost_push", Econ.io_price_model(first;dva=direct,dtax=taxes,mode=:leontief).dp,
            [0.06194404069767441,0.006987645348837207,0.04043968023255813])
    compare("R.ghosh", Econ.io_price_model(first;dva=direct,dtax=taxes,mode=:ghosh).dp,
            [0.06280886627906976,0.00033369670542635592,0.03655220445736434])
    compare("R.multipliers",Econ.io_multipliers(first;kind=:output).values,
            [1.4842992974806202,1.7424751695736433,1.5876483769379843])
    # Identify differing definitions separately from shared numerical targets.
    # Independently solve a four-sector system for each consumption rule.
    coefficients = [7.0 10 4;5 3 9;2 7 6] ./ [46.0 42 53]
    labor = [15.0 13 18] ./ [46.0 42 53]
    total_primary = [32.0 22 34] ./ [46.0 42 53]
    function closed_output(consumption)
        augmented = [coefficients consumption; labor 0.]
        return vec(sum(inv(I-augmented)[1:3,1:3]; dims=1))
    end
    income = Econ.io_multipliers(first;kind=:income).values
    labor_only = [0.48257328003875966,0.5521590358527131,0.5297813711240309]
    @assert maximum(abs.(income - vec(total_primary / (I-coefficients)))) < 1e-12
    @assert maximum(abs.(labor_only - vec(labor / (I-coefficients)))) < 1e-12
    println("CONVENTION three-sector income Julia=", income," Quant labor only=",labor_only)
    closed = Econ.io_multipliers(first;closed=true).values
    by_household = [2.538874008252781,2.9491166883246223,2.7453876454294557]
    @assert maximum(abs.(closed - closed_output([25.,25.,38.] / 88.))) < 1e-12
    @assert maximum(abs.(by_household - closed_output([13.,8.,16.] / 46.))) < 1e-12
    println("CONVENTION three-sector closed output Julia=",closed,
            " Quant explicit household purchases=", by_household)
    # Match the economic order explicitly. The Rust study also permutes period-two labels.
    second = Econ.IOData([5.0 12 5;8 2 6;4 9 8],[14.0 10;19 17;28 12],
                         [46.,52.,61.]; sectors=names, fd_cats=["households","other"])
    d = Econ.sda(first,second;on=:output,method=:additive,
                 factors=[:fd_destination,:technology,:fd_mix,:fd_level])
    compare("R.sda_change",d.total,[0.,10.,8.])
    compare("R.sda_technology",d.effects[:technology],
            [-2.742494095049126,-2.747821325140661,3.050876055955502])
    compare("R.sda_level",d.effects[:fd_level],
            [5.8963636363636365,5.983636363636363,7.273636363636364])
    compare("R.sda_mix",d.effects[:fd_mix],
            [-3.2795614582167985,5.976514306084404,-1.562128767827582])
    compare("R.sda_destination",d.effects[:fd_destination],
            [0.1256919169023001,0.7876706554199037,-0.7623836517642702])
end

function balancing()
    prior = [8.0 -2 0;2 5 -1;-3 1 8]
    rows = [8.,3.,6.]
    cols = [4.,7.,6.]
    r = Econ.ras(abs.(prior),rows,cols;tol=1e-14,max_iter=1000)
    g = Econ.gras(prior,rows,cols;tol=1e-14,max_iter=1000)
    println("RAS converged=",r.converged," iterations=",r.iterations)
    println("GRAS converged=",g.converged," iterations=",g.iterations)
    compare("R.ras",r.X,[3.5713628619321494 4.428637138067851 0.;
                         0.17331861033251078 2.149222199229584 0.6774591904379097;
                         0.25531852773534153 0.42214066270257067 5.322540809562092])
    compare("R.gras",g.X,[8.457163210582122 -0.45716321058212334 0.;
                          0.47761968543787153 4.941356908815801 -2.418976594253674;
                          -4.934782896019995 2.5158063017663217 8.418976594253673])
    @assert r.converged && g.converged
end

function polar()
    base = Econ.IOData(fill(20.,1,1),fill(80.,1,1),[100.];sectors=["A"])
    current = Econ.IOData(fill(100.,1,1),fill(100.,1,1),[200.];sectors=["A"])
    for (method,expected) in ((:additive,[67.5,32.5]),(:multiplicative,[1.6,1.25]))
        d = Econ.sda(base,current;method=method,factors=[:technology,:final_demand])
        compare("hand.sda_$(method)",[only(d.effects[:technology]),only(d.effects[:final_demand])],expected)
    end
end

two_sector()
reference_flows()
balancing()
polar()
println("SUMMARY under_1e-12=",count(<=(1e-12),values(observations)),
        "/",length(observations)," worst=",maximum(values(observations)))
@assert maximum(values(observations)) <= 1e-12
