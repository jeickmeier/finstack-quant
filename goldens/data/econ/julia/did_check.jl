# Independent comparison with the Finstack Quant synthetic adoption studies.
using MacroEconometricModels
using DataFrames
println("Julia ", VERSION, ", MacroEconometricModels ", pkgversion(MacroEconometricModels),
        ", DataFrames ", pkgversion(DataFrames))

function panel(sizes; noise=false)
    units = sum(sizes)
    entity = repeat(0:units-1, inner=4)
    period = repeat(1:4, outer=units)
    cohort = [i < sizes[1] ? 2 : (i < sizes[1] + sizes[2] ? 3 : 0) for i in entity]
    shifts = [3.0, 1.0, 5.0, 8.0]
    paths = Dict(2 => [0., 2., 4., 6.], 3 => [0., 0., 10., 12.], 0 => zeros(4))
    y = [3.0i + shifts[t] + paths[g][t] + (noise ? mod((i + 3) * (t + 6), 13) / 4 : 0.)
         for (i, t, g) in zip(entity, period, cohort)]
    exposure = Float64.((cohort .> 0) .& (period .>= cohort))
    return xtset(DataFrame(; entity, period, cohort, exposure, y), :entity, :period)
end

function adoption(pd; leads=2, horizon=2)
    return estimate_did(pd, :y, :cohort;
        method=:callaway_santanna, control_group=:never_treated, base_period=:universal,
        cluster=:unit, conf_level=0.95, leads=leads, horizon=horizon)
end
# Source studies: finstack-quant/econ/tests/causal/did.rs and goldens/data/econ/did.json.
# The latter was computed in base R and checked against did 2.5.1.
# All data below are independent synthetic inputs. No upstream datasets.
maxerr(a,b) = maximum(abs.(a .- b))
function cohort_average(d, sizes)
    # One observation per exposed unit and date; three dates at g=2, two at g=3.
    x = d.group_time_att
    (sizes[1] * sum(x[1,2:4]) + sizes[2] * sum(x[2,3:4])) / (3*sizes[1] + 2*sizes[2])
end

tiny = DataFrame(entity=repeat(0:3, inner=2), period=repeat([5,6], outer=4),
                 cohort=[6,6,6,6,0,0,0,0], y=[3.,9.,2.,4.,1.,4.,3.,4.])
pair = adoption(xtset(tiny, :entity, :period); leads=1, horizon=0)
@show pair.event_times pair.att pair.se pair.overall_att pair.overall_se
equal = panel((1,1,1))
static = estimate_panel_reg(equal, :y, [:exposure]; model=:fe, twoway=true, cov_type=:ols)
@show static.beta
@assert pair.event_times == [-1,0] && pair.att == [0.,2.]
@assert maxerr(pair.se, [0.,sqrt(2.5)]) < 1e-12
@assert abs(only(static.beta) - 7.4) < 1e-10

for (sizes, dynamic, simple) in (((1,1,1), [0.,0.,6.,8.,6.], 6.8),
                                  ((2,1,1), [0.,0.,14/3,20/3,6.], 5.75))
    d = adoption(panel(sizes))
    @assert d.cohorts == [2,3] && d.event_times == collect(-2:2)
    @assert d.group_time_att == [0. 2. 4. 6.; 0. 0. 10. 12.]
    @assert maxerr(d.att, dynamic) < 1e-12
    @assert abs(cohort_average(d, sizes) - simple) < 1e-12
    println("Noiseless ", sizes, ": event effects ", d.att, ", Julia SE ", d.se,
            ", Julia overall ", d.overall_att, ", Econ simple from Julia cells ", simple)
end

sizes = (7,11,13)
fit = adoption(panel(sizes; noise=true))
@assert fit.cohorts == [2,3] && fit.event_times == collect(-2:2)
reference_cells = [
    0 2.107142857142822 3.7499999999999547 5.8571428571428115;
    0.09090909090909956 0 10.204545454545462 12.113636363636378
]
reference_events = [0.09090909090909954,0,7.0555555555555465,8.861111111111102,5.8571428571428115]
reference_simple = 7.616279069767426
reference_event_covariance = [
    0.18837773797462729 0 0.05257999591435352 0.08339072557879439 -0.009615384635714791;
    0 0 0 0 0;
    0.05257999591435352 0 1.0142516089779166 0.9829340110971794 0.020310047115776414;
    0.08339072557879439 0 0.9829340110971794 1.0807481267993186 0.039529914543603606;
    -0.009615384635714791 0 0.020310047115776414 0.039529914543603606 0.1613310159298481
]
cell_error = maxerr(fit.group_time_att, reference_cells)
event_error = maxerr(fit.att, reference_events)
simple = cohort_average(fit, sizes)
@assert max(cell_error, event_error, abs(simple-reference_simple)) < 1e-10
println("Noisy reference max errors: cohort cells ", cell_error, ", dynamic ", event_error)
println("Noisy Julia events ", fit.att, ", SE ", fit.se)
println("Noisy Julia overall ", fit.overall_att, " (SE ", fit.overall_se,
        "), arithmetic post-event mean ", sum(fit.att[3:5])/3, ", Econ simple from Julia cells ", simple)
@assert abs(fit.overall_att - sum(fit.att[3:5])/3) < 1e-12
@assert abs(fit.overall_se - sqrt(sum(fit.att_vcov[3:5,3:5]))/3) < 1e-12

# On this balanced panel only e=0,1 combine two nonzero cohort effects.
# The estimated share w=n1/(n1+n2) has variance w(1-w)/(n1+n2).
# Its score is orthogonal to within-group centered outcome scores.
# Adding the resulting rank-one component tests a convention difference
# using observed outputs, without assuming how the external library works.
x = fit.group_time_att
diff = [0.,0.,x[1,2]-x[2,3],x[1,3]-x[2,4],0.]
share_variance = sizes[1]*sizes[2]/(sizes[1]+sizes[2])^3
combined = fit.att_vcov + share_variance * diff * transpose(diff)
raw_error = maxerr(fit.att_vcov, reference_event_covariance)
adjusted_error = maxerr(combined, reference_event_covariance)
println("Noisy event covariance errors: unadjusted ", raw_error,
        ", adding cohort-share uncertainty ", adjusted_error)
println("Noisy event SE with share uncertainty ", [sqrt(combined[i,i]) for i in 1:5])
@assert adjusted_error < 5e-9
