# The frozen CSV groups multiple names into each of its E rows.
# Inspect public symbols only, with no optional extensions requested.
using SHA, TOML
import MacroEconometricModels as M

@assert VERSION == v"1.13.5"
@assert pkgversion(M) == v"2.1.0"
manifest = TOML.parsefile(joinpath(dirname(Base.active_project()), "Manifest.toml"))
pin = only(manifest["deps"]["MacroEconometricModels"])
@assert pin["repo-rev"] == "6df1a43128650bef96b84d5391a6262bd93b30b9"
@assert pin["git-tree-sha1"] == "87987e32c1f73254485e2c895c6fbc3d394ca82a"

published = filter(n -> n != nameof(M), names(M))
@assert all(n -> isdefined(M, n) && Base.ispublic(M, n), published)
exported = filter(n -> Base.isexported(M, n), published)
hooks = setdiff(published, exported)
@assert length(exported) == 1577
@assert Set(hooks) == Set([:X13, :serial_construct, :serial_fields])

# Keep a fingerprint instead of distributing an upstream name list.
function fingerprint(symbols)
    bytes2hex(sha256(join(sort(string.(symbols)), "\n") * "\n"))
end
println(length(published), " public names, SHA-256 ", fingerprint(published))
println(length(exported), " exported names, SHA-256 ", fingerprint(exported))
println("Additional public names ", sort(hooks))
