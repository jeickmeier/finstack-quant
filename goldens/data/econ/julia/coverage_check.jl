# Offline release metadata only. No evaluation of declarations or access to data files.
using SHA, TOML
import MacroEconometricModels as M

const REVISION = "6df1a43128650bef96b84d5391a6262bd93b30b9"
const ROOT = normpath(joinpath(@__DIR__, "../../../.."))
const GOLDEN = dirname(@__DIR__)
const FROZEN = joinpath(ROOT, "docs/plans/complete/ECON-2026-12-13-COVERAGE.csv")
const SUMMARY = joinpath(GOLDEN, "2026-12-30-coverage.csv")
const API = pkgdir(M)
const NAME_HEADER = "id\tname\tkind\tlocal_methods\tother_methods\tapi_pages\talias_of"
const METHOD_HEADER = "id\tname\tsignature_sha256\tpositional_slots\tvarargs\tkeyword_slots"
const GROUP_HEADER = "id,lead,bindings,functions,macros,types,modules,values,local_methods,other_methods,multiple_local_methods,sha256"

digest(bytes) = bytes2hex(sha256(bytes))
row_id(prefix, number) = string(prefix, lpad(number, 3, '0'))

function check_pin()
    @assert VERSION == v"1.13.5" && pkgversion(M) == v"2.1.0"
    manifest = TOML.parsefile(joinpath(@__DIR__, "Manifest.toml"))
    pin = only(manifest["deps"]["MacroEconometricModels"])
    @assert pin["repo-rev"] == REVISION
    @assert pin["git-tree-sha1"] == "87987e32c1f73254485e2c895c6fbc3d394ca82a"
    @assert samefile(Base.active_project(), joinpath(@__DIR__, "Project.toml"))
    @assert all(ext -> isnothing(Base.get_extension(M, Symbol(ext))), keys(pin["extensions"]))
    return Set("ext/$ext.jl" for ext in keys(pin["extensions"]))
end

# The frozen digest fixes the unquoted eight-column dialect as well as the content.
function scope()
    @assert digest(read(FROZEN)) == "02ce86d464c772f8c350865b0f1b06fa659c9ab83a0a1407a24639c020cb8c2a"
    lines = readlines(FROZEN)
    @assert popfirst!(lines) == "id,kind,topic,items,lead,also,state,source"
    prefix = "https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/$REVISION/"
    rows = map(lines) do line
        fields = split(line, ',')
        @assert length(fields) == 8
        id, kind, topic, items, lead, also, state, source = fields
        @assert state == "planned" && startswith(source, prefix)
        return (; id, kind, topic, items=parse(Int, items), lead, also=split(also),
                path=chopprefix(source, prefix))
    end
    @assert allunique(r.id for r in rows)
    leads = Set(r.lead for r in rows)
    @assert length(leads) == 52
    @assert all(r -> r.lead ∉ r.also && allunique(r.also) && issubset(r.also, leads), rows)
    for (letter, kind, count) in [('D', "doc", 193), ('E', "export", 124),
                                  ('P', "public", 1), ('X', "extension", 5),
                                  ('A', "dataset", 13), ('M', "resource", 2)]
        @assert Set(r.id for r in rows if r.kind == kind) == Set(row_id.(letter, 1:count))
    end
    @assert length(rows) == 338
    println("Scope: 338 rows, 52 leads, ", count(r -> !isempty(r.also), rows),
            " shared rows, ", sum(length(r.also) for r in rows), " secondary assignments")
    return rows
end

function check_ledger(rows)
    # A citation can move across the boundary as evidence is added. Every ID
    # must be in exactly one column and assigned to its original lead.
    pending = Dict(r.id => r.lead for r in rows)
    leads = Set(values(pending))
    cited = 0
    for line in eachline(joinpath(ROOT, "finstack-quant/econ/tests/reference/INVENTORY.md"))
        startswith(line, "| S") || continue
        columns = strip.(split(line, '|'))
        lead = first(split(columns[2]))
        occursin(r"^S\d+\.\d+$", lead) || continue
        @assert length(columns) == 6 && lead in leads
        delete!(leads, lead)
        assigned = 0
        for i in (4, 5), token in split(columns[i], ", ")
            token == "—" && continue
            hit = match(r"^([DEPXAM])(\d{3})(?:–\1(\d{3}))?$", token)
            @assert !isnothing(hit) token
            lo = parse(Int, hit[2])
            hi = parse(Int, something(hit[3], hit[2]))
            @assert lo <= hi
            for j in lo:hi
                id = row_id(hit[1], j)
                @assert pop!(pending, id, nothing) == lead "Duplicate, unknown or misplaced $id"
                assigned += 1
                cited += i == 4
            end
        end
        @assert assigned == parse(Int, columns[3])
    end
    @assert isempty(leads) && isempty(pending)
    println("Ledger: $cited rows with partial evidence, ", length(rows) - cited,
            " without a cited case, zero overlaps or gaps")
end

function check_paths(rows, extensions)
    for (folder, suffix, kinds) in [("docs/src", ".md", ("doc",)),
                                    ("data", ".toml", ("resource", "dataset")),
                                    ("ext", ".jl", ("extension",))]
        found = Set(replace(relpath(joinpath(dir, file), API), '\\' => '/')
                    for (dir, _, files) in walkdir(joinpath(API, folder))
                    for file in files if endswith(file, suffix))
        scoped = filter(r -> r.kind in kinds, rows)
        @assert all(r -> r.items == 1, scoped)
        @assert length(found) == length(scoped) && found == Set(r.path for r in scoped)
        if folder == "ext"
            @assert extensions == found
        else
            @assert all(r -> r.path == "$folder/$(r.topic)$suffix", scoped)
        end
        println(folder, ": ", length(found), " matching paths")
    end
end

function public_names(mod)
    published = filter(!=(nameof(mod)), names(mod))
    @assert all(n -> isdefined(mod, n) && Base.ispublic(mod, n), published)
    return published
end

function declarations(lines, kind)
    # Parse complete declarations, including comma continuations, without executing them.
    result = Symbol[]
    for expr in Meta.parseall(join(lines, '\n')).args
        expr isa LineNumberNode && continue
        @assert expr.head == Symbol(kind)
        append!(result, expr.args)
    end
    return result
end

function reconcile(rows)
    lines = readlines(joinpath(API, "src/exports.jl"))
    used = Set{Int}()
    groups = Dict{String, Vector{Symbol}}()
    for r in rows
        r.kind in ("export", "public") || continue
        hit = match(r"^src/exports\.jl#L(\d+)(?:-L(\d+))?$", r.path)
        lo = parse(Int, hit[1])
        hi = parse(Int, something(hit[2], hit[1]))
        @assert isdisjoint(used, lo:hi) "Overlapping declaration range $(r.id)"
        union!(used, lo:hi)
        entries = declarations(lines[lo:hi], r.kind)
        @assert length(entries) == r.items "Binding count for $(r.id)"
        @assert all(n -> Base.isexported(M, n) == (r.kind == "export"), entries)
        groups[r.id] = entries
    end
    @assert all(i -> i in used || isempty(strip(first(split(lines[i], '#')))), eachindex(lines))
    entries = vcat(values(groups)...)
    @assert allunique(entries) && Set(entries) == Set(public_names(M))
    @assert Set(groups["P001"]) == Set([:X13, :serial_fields, :serial_construct])
    @assert :Presets in groups["E026"] && isempty(public_names(M.X13))
    println("Declarations: 124 export groups + P001, ", length(entries),
            " root names with zero overlaps or gaps")
    return groups
end

# Compare API navigation and public reference selectors to Julia's documentation
# metadata. Only file paths and public binding identifiers enter this crosswalk.
function api_pages(rows)
    index = only(r for r in rows if r.topic == "api")
    refs = [m[1] for m in eachmatch(r"@ref api_(\w+)", read(joinpath(API, index.path), String))]
    pages = filter(r -> startswith(r.topic, "api/"), rows)
    @assert allunique(refs) && Set(refs) == Set(basename(r.topic) for r in pages)
    selectors = Dict{String, Set{String}}()
    direct = Dict{Symbol, String}()
    for r in pages
        page = read(joinpath(API, r.path), String)
        @assert occursin("Modules = [MacroEconometricModels]", page)
        @assert occursin("Modules = [MacroEconometricModels.Presets]", page) == (r.id == "D183")
        selectors[r.id] = Set(m[1] for m in eachmatch(r"\"(src/[^\"]+\.jl)\"", page))
        @assert !isempty(selectors[r.id])
        for block in eachmatch(r"```@docs\n(.*?)```"s, page)
            for name in split(strip(block[1]), '\n')
                @assert startswith(name, "MacroEconometricModels.")
                binding = Symbol(last(split(name, '.')))
                @assert !haskey(direct, binding)
                direct[binding] = r.id
            end
        end
    end
    @assert Set(keys(direct)) == Set([:Presets, :X13, :serial_fields, :serial_construct])
    return selectors, direct
end

function matching_pages(name, selectors, direct)
    pages = Set{String}()
    haskey(direct, name) && push!(pages, direct[name])
    docs = get(Base.Docs.meta(M), Base.Docs.Binding(M, name), nothing)
    if !isnothing(docs)
        for item in values(docs.docs)
            path = replace(relpath(item.data[:path], API), '\\' => '/')
            for (page, paths) in selectors
                path in paths && push!(pages, page)
            end
        end
    end
    return join(sort!(collect(pages)), " ")
end

function kind_of(name, x)
    startswith(string(name), '@') && return "macro"
    x isa Function && return "function"
    x isa Type && return "type"
    x isa Module && return "module"
    return "value"
end

function inspect_group(mod, id, lead, entries, selectors, direct, seen, details)
    names_out, methods_out = String[], String[]
    counts = Dict(k => 0 for k in ["function", "macro", "type", "module", "value"])
    local_count = other_count = multiple = 0
    for name in sort(entries)
        x = getproperty(mod, name)
        label = mod === M ? string(name) : "Presets.$name"
        kind = kind_of(name, x)
        counts[kind] += 1
        pages = mod === M ? matching_pages(name, selectors, direct) : direct[:Presets]
        isempty(pages) && println("No API page selector match: $id $label")
        alias = ""
        own = other = 0
        if x isa Type || x isa Function
            for method in methods(x)
                if method.module !== mod
                    other += 1
                    continue
                end
                own += 1
                previous = get!(seen, method, label)
                if previous != label
                    alias = previous
                end
                notation = string(method.sig)
                signature = digest(notation)
                details.signatures[signature] = notation
                keywords = join(sort!(string.(Base.kwarg_decl(method))), " ")
                push!(methods_out, join((id, label, signature, method.nargs - 1,
                                         method.isva, keywords), '\t'))
            end
        end
        local_count += own
        other_count += other
        multiple += own > 1
        isempty(alias) || println("Shared dispatch: $label and $alias ($own)")
        push!(names_out, join((id, label, kind, own, other, pages, alias), '\t'))
    end
    sort!(methods_out)
    append!(details.names, names_out)
    append!(details.methods, methods_out)
    fingerprint = digest(join(vcat(names_out, methods_out), '\n') * "\n")
    return join((id, lead, length(entries), counts["function"], counts["macro"],
                 counts["type"], counts["module"], counts["value"], local_count,
                 other_count, multiple, fingerprint), ',')
end

function host_links()
    hosts = Dict{String, String}()
    wasm = read(joinpath(ROOT, "finstack-quant-wasm/tests/facade/econ_workflow.mjs"), String)
    for line in readlines(joinpath(ROOT, "finstack-quant/econ/tests/data/julia_shared_hosts.tsv"))[2:end]
        case, operation, relation, rust, python, js, limits = split(line, '\t')
        @assert !haskey(hosts, case) && !isempty(limits)
        @assert relation in ("control", "related", "difference", "unsupported")
        @assert (operation == "-") == (relation == "unsupported")
        @assert (rust == python == js == "-") == (relation == "unsupported")
        if rust != "-"
            file, name = split(rust, ':')
            path = joinpath(ROOT, "finstack-quant/econ/tests", contains(file, '/') ? file : "shared/$file") * ".rs"
            @assert occursin("fn $name(", read(path, String)) rust
        end
        if python != "-"
            file, name = split(python, ':')
            path = joinpath(ROOT, "finstack-quant-py/tests/$file.py")
            @assert occursin("def $name(", read(path, String)) python
        end
        if js != "-"
            @assert occursin("'$js'(econ)", wasm) js
        end
        hosts[case] = relation
    end
    return hosts
end

# The independently executed shared study verifies these call records. This
# metadata pass reconciles them to the public method inventory. No result on a
# generic function propagates to another positional dispatch or keyword.
function shared_dispatch(out, rows, details)
    hosts = host_links()
    calls = Dict{Tuple{String,String},Vector{NamedTuple}}()
    cases = Set{String}()
    for line in readlines(joinpath(@__DIR__, "shared-cases.tsv"))[2:end]
        case, name, signature, outcome, keywords, count = split(line, '\t')
        @assert haskey(hosts, case) && parse(Int, count) > 0
        push!(cases, case)
        if signature == "-"
            @assert outcome == "MethodError"
            continue # No positional method exists for this input.
        end
        supplied = keywords == "-" ? String[] : split(keywords)
        push!(get!(calls, (name, signature), NamedTuple[]), (; case, outcome, supplied))
    end
    @assert cases == keys(hosts)
    ids = Set(row.id for row in rows if row.lead in ("S13.2", "S13.3", "S13.4", "S13.6", "S13.7", "S13.8"))
    push!(ids, "P001")
    header = "id\tname\tsignature_sha256\tslot\tstatus\treturned\trejected\tomitted\torigin\tsignature"
    ledger = [header]
    for line in details.methods
        id, name, signature, _, _, keywords = split(line, '\t')
        id in ids && name != "refs" || continue
        observations = pop!(calls, (name, signature), NamedTuple[])
        declared = split(keywords)
        slots = Set(declared)
        for call in observations
            union!(slots, call.supplied)
        end
        for slot in vcat(["-"], sort!(collect(slots)))
            origin = slot == "-" ? "method" : slot in declared ? "declared" : "extra"
            returned, rejected, omitted = String[], String[], String[]
            for call in observations
                if slot != "-" && slot ∉ call.supplied
                    if origin == "declared" && !endswith(slot, "...") && call.outcome == "returned"
                        push!(omitted, call.case)
                    end
                elseif call.outcome == "returned"
                    push!(returned, call.case)
                else
                    push!(rejected, "$(call.case):$(call.outcome)")
                end
            end
            status = if id == "E123"
                "platform"
            elseif endswith(slot, "...")
                "forwarding"
            elseif !isempty(returned)
                "observed"
            elseif !isempty(rejected)
                "rejected"
            else
                "unverified"
            end
            cells = map(xs -> isempty(xs) ? "-" : join(unique(xs), " "), (returned, rejected, omitted))
            push!(ledger, join((id, name, signature, slot, status, cells..., origin,
                                details.signatures[signature]), '\t'))
        end
    end
    @assert isempty(calls) "Observed dispatch outside the selected inventory: $(keys(calls))"
    report = join(ledger, '\n') * "\n"
    write(joinpath(out, "shared-dispatch.tsv"), report)
    println("Shared dispatch rows: ", length(ledger)-1, " SHA-256 ", digest(report))
end

function main()
    extensions = check_pin()
    rows = scope()
    check_ledger(rows)
    check_paths(rows, extensions)
    groups = reconcile(rows)
    selectors, direct = api_pages(rows)
    details = (names=String[], methods=String[], signatures=Dict{String,String}())
    seen = IdDict{Method, String}()
    summary = [GROUP_HEADER]
    for r in rows
        haskey(groups, r.id) || continue
        push!(summary, inspect_group(M, r.id, r.lead, groups[r.id], selectors, direct, seen, details))
    end
    println("Root: ", length(details.methods), " binding-method pairs, ", length(seen),
            " distinct local methods")
    presets = public_names(M.Presets)
    @assert length(presets) == 40
    @assert all(n -> Base.isexported(M.Presets, n), presets)
    @assert all(n -> haskey(Base.Docs.meta(M.Presets), Base.Docs.Binding(M.Presets, n)), presets)
    push!(summary, inspect_group(M.Presets, "E026.Presets", "S12.1", presets,
                                 selectors, direct, seen, details))
    println("Including Presets: ", length(details.names), " bindings, ",
            length(seen), " distinct local methods")
    # Detailed files stay in the ignored local depot's parent. The committed
    # summary contains only counts and fingerprints, one line per group.
    out = joinpath(ROOT, "target/econ-julia/coverage")
    mkpath(out)
    for (file, header, lines) in [("bindings", NAME_HEADER, details.names),
                                   ("methods", METHOD_HEADER, details.methods)]
        write(joinpath(out, "$file.tsv"), header * "\n" * join(lines, '\n') * "\n")
    end
    report = join(summary, '\n') * "\n"
    write(joinpath(out, "groups.csv"), report)
    println("Local coverage metadata: $out")
    @assert report == read(SUMMARY, String) "Release metadata differs. Compare groups.csv with $SUMMARY"
    println("Coverage metadata SHA-256 ", digest(report))
    shared_dispatch(out, rows, details)
end

main()
