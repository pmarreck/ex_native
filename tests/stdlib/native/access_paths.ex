# Paths that mix dots and brackets in put_in/2, update_in/2, and
# get_and_update_in/2, which Elixir expands to Access.get_and_update/3 for
# each bracket, and key lists built at run time for get_in/2, put_in/3,
# update_in/3, and get_and_update_in/3, built natively and compared with
# BEAM's output (flake check stdlibNative). Native inspection of runtime maps is limited, so the results
# are read back through the same paths.
defmodule NativeAccessPaths do
  def main do
    data = %{user: %{"profile" => %{name: "a", email: "x"}}, tags: [role: :admin]}
    put = put_in(data.user["profile"].name, "b")
    IO.inspect({put.user["profile"].name, put.user["profile"].email, map_size(put.user)})
    updated = update_in(data.user["profile"].name, fn name -> name <> "!" end)
    IO.inspect(updated.user["profile"].name)
    {old, got} = get_and_update_in(data.user["profile"].name, fn name -> {name, "c"} end)
    IO.inspect({old, got.user["profile"].name})
    added = put_in(data.user["profile"][:phone], "p")
    IO.inspect({map_size(added.user["profile"]), added.user["profile"][:phone]})
    keyword = put_in(data.tags[:role], :user)
    IO.inspect(tags(keyword))
    appended = put_in(data.tags[:team], :core)
    IO.inspect(tags(appended))
    popped = elem(get_and_update_in(data.user["profile"][:email], fn _ -> :pop end), 1)
    IO.inspect({map_size(popped.user["profile"]), popped.user["profile"][:email]})
    IO.inspect(missing_map(data))
    IO.inspect(index_error([1, 2]))
    IO.inspect(string_key_error(data))
    key_lists()
  end

  # The key lists are reversed at run time, so no path is known at build time.
  def key_lists do
    users = %{"john" => %{age: 27}, "meg" => %{age: 23}}
    age = Enum.reverse([:age, "john"])
    IO.inspect({get_in(users, age), get_in(users, Enum.reverse([:age, "jane"]))})
    put = put_in(users, age, 28)
    IO.inspect({put["john"][:age], put["meg"][:age], map_size(put)})
    # Arithmetic waits on the PLAN question about values that may be nil.
    updated = update_in(users, age, fn years -> {:was, years} end)
    IO.inspect(updated["john"][:age])
    {old, got} = get_and_update_in(users, age, fn years -> {years, :replaced} end)
    IO.inspect({old, got["john"][:age]})
    added = put_in(users, Enum.reverse([:email, "meg"]), 1)
    IO.inspect({map_size(added["meg"]), added["meg"][:email]})
    IO.inspect(nil_path(users))
  end

  defp nil_path(users) do
    try do
      map_size(put_in(users, Enum.reverse([:age, "jane"]), 1))
    rescue
      error in [ArgumentError] -> {:raised, Exception.message(error)}
    end
  end

  # The values of data are a map and a keyword list, so the list is narrowed
  # before it is printed.
  defp tags(%{tags: tags}) when is_list(tags), do: tags

  defp missing_map(data) do
    try do
      map_size(put_in(data.user["absent"].name, "z"))
    rescue
      error in [BadMapError] -> {:raised, Exception.message(error)}
    end
  end

  defp index_error(list) do
    try do
      Access.get_and_update(list, 0, fn value -> {value, 9} end)
      :updated
    rescue
      error in [ArgumentError] -> {:raised, Exception.message(error)}
    end
  end

  defp string_key_error(data) do
    try do
      Access.get_and_update(tags(data), "role", fn value -> {value, :x} end)
      :updated
    rescue
      error in [ArgumentError] -> {:raised, Exception.message(error)}
    end
  end
end
