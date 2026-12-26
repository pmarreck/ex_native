defmodule MessageLayout.User do
  @derive {Inspect, except: [:password]}
  defstruct name: "visible", password: "secret", roles: []
end

defmodule MessageLayout do
  # Values wider than 80 columns, and where the limit falls. Erlang orders
  # the atom keys of a map by when each atom was created. The keys of the maps
  # with several are atoms of the VM itself (id, list, name, type, value),
  # whose order is fixed.
  def run do
    wide = Enum.to_list(1001..1030)
    show(wide)
    show(Enum.to_list(1001..1210))
    show({Enum.to_list(1..120), Enum.to_list(1..120), :last})
    show([Enum.to_list(1..120), Enum.to_list(1..120), Enum.to_list(1..120)])
    show(for(i <- 1..210, do: {:k, i}))
    show(%{list: wide, name: "x, y { [", value: %{id: {1, 2}, list: [c: 1, d: "a \"b, {"]}})
    show(%{"s" => :"odd, atom", 1 => wide, {} => [], [] => %{}})
    show([{:{}, :%{}, :<<>>}, {:<<<, :>>>, :|}, {:.., :"..//", :%, :&, :"=>"}, {String.duplicate("z", 60), 1}])
    show([{:{}, 1}, {:%{}, 2}, {:<<>>, 3}, {:|, 4}, {:<<<, 5}, {:"a b", String.duplicate("z", 60)}])
    show([%{a: 1}, %{b: String.duplicate("z", 75)}])
    show([{}, [], %{}, "", {[]}, {{}}, [[], []], String.duplicate("z", 75)])
    show([1, 2 | String.duplicate("z", 80)])
    show([wide, 7 | :tail])
    show({:binary.copy(<<255>>, 30), "x"})
    show({:binary.copy(<<255>>, 150), :binary.copy(<<254>>, 100), 7})
    show([<<1::size(3)>>, <<5, 1::size(7)>>, String.duplicate("z", 75)])
    show({:ok, %{id: 1, list: [%{id: 1, value: ["a", "b"]}, %{id: 2, value: []}], type: [1..2, 3..9//2]}})
    show({1.5, -2.0e-10, nil, true, ~c"abc", String.duplicate("é", 40)})
    show([a: 1, b: [c: 2, d: String.duplicate("z", 60)]])
    show([%MessageLayout.User{}, %MessageLayout.User{name: "b", roles: [admin: wide]}])
    show(%{user: %MessageLayout.User{name: String.duplicate("z", 60), roles: [:a, :b]}})
    show([%MessageLayout.User{name: String.duplicate("z", 80)}])
    key(wide)
    fetch(%{wide => 1, name: "x", value: wide})
  end

  defp show(value) do
    :none = value
    IO.puts("matched")
  rescue
    e in MatchError -> IO.puts(Exception.message(e))
  end

  defp key(value) do
    Map.fetch!(%{[1] => 2}, value)
    IO.puts("found")
  rescue
    e in KeyError -> IO.puts(Exception.message(e))
  end

  defp fetch(map) do
    Map.fetch!(map, :missing)
    IO.puts("found")
  rescue
    e in KeyError -> IO.puts(Exception.message(e))
  end
end
