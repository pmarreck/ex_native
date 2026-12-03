[fixture, first_key, second_key] = System.argv()

# Allocate fresh atoms in the selected order before the fixture loads.
[first, second] = Enum.map([first_key, second_key], &String.to_atom/1)
raw = :proplists.from_map(%{first => 1, second => 2})
[^first, ^second] = Enum.map(raw, &elem(&1, 0))

Code.require_file(fixture)
apply(ErlangProplistsContract, :main, [])
