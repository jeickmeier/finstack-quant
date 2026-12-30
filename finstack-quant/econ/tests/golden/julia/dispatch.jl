# Imported in a separate namespace so Julia prints signatures as it does in
# coverage_check.jl, independent of the exports in scope in shared_check.jl.
module SharedDispatch
import MacroEconometricModels as M
using SHA

const CASES = String[]

function record(case, f, args, kwargs, outcome)
    # Keyword forwarding can reject a request even when the positional
    # method exists. Keep that distinction, including method misses.
    method = applicable(f, args...) ? which(f, Base.typesof(args...)) : nothing
    if isnothing(method)
        signature = "-"
    else
        @assert method.module === M
        signature = bytes2hex(sha256(sprint(show, method.sig; context=:module=>@__MODULE__)))
    end
    options = sort!(string.(collect(keys(kwargs))))
    push!(CASES, join((case, nameof(f), signature, outcome,
                       isempty(options) ? "-" : join(options, " ")), '\t'))
end

function observe(case, f, args...; kwargs...)
    result = try
        f(args...; kwargs...)
    catch err
        record(case, f, args, kwargs, nameof(typeof(err)))
        rethrow()
    end
    record(case, f, args, kwargs, :returned)
    return result
end

function verify()
    header = "case\tname\tsignature_sha256\toutcome\tkeywords\tcalls"
    rows = [string(row, '\t', count(==(row), CASES)) for row in sort!(unique(CASES))]
    report = join(vcat(header, rows), '\n') * "\n"
    dir = normpath(joinpath(@__DIR__, "../../../../../target/econ-julia/coverage"))
    mkpath(dir)
    output = joinpath(dir, "shared-cases.tsv")
    write(output, report)
    println("Shared calls: ", length(CASES), " in ", length(rows), " cases at ", output)
    @assert report == read(joinpath(@__DIR__, "shared-cases.tsv"), String) "Review dispatch drift at $output"
end
end
using .SharedDispatch: observe
