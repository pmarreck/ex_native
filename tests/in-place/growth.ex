# Loops that add to a value a piece at a time. BEAM adds in place, so the work
# grows with the size of the result. `main` runs one of them, or all, at a given
# size, for a count of the bytes that they allocate (tests/in-place/check.sh).
# `aliases` has values that are still in use when something adds to them. Those
# must not change.
defmodule NativeInPlaceGrowth do
  defstruct buffer: "", count: 0

  @shapes [
    "plain",
    "case",
    "size",
    "guard",
    "with",
    "cond",
    "rebind",
    "helper",
    "nested",
    "bits",
    "interpolate",
    "receive",
    "after",
    "returned",
    "returned_pair",
    "reduce",
    "reduce_pair",
    "measured",
    "tuple",
    "guarded_tuple",
    "map",
    "state",
    "state_field",
    "state_bound",
    "state_matched",
    "state_put",
    "state_branch",
    "state_reduce",
    "struct",
    "struct_matched",
    "struct_fields",
    "put_elem",
    "inner_map",
    "list_nothing"
  ]

  def main do
    [shape, count] = System.argv()
    n = String.to_integer(count)
    for name <- @shapes, shape in ["all", name], do: IO.puts("#{name} #{run(name, n)}")
  end

  def aliases do
    data = :binary.copy("a", 100)
    longer = data <> "b"
    other = data <> "c"
    IO.inspect({data, longer, other})
    IO.inspect(kept(3, data, []))
    IO.inspect(both(true, data))
    IO.inspect(both(false, data))
    IO.inspect(pair({data, 1}))
    IO.inspect(guarded_pair({data, 1}))
    IO.inspect(matched(data))
    IO.inspect(sent(data))
    IO.inspect(rescued(data))
    IO.inspect(fallen_back(data))
    state = %{buffer: data, count: 0, seen: %{}}
    # Fields one by one, as OTP orders atom keys by when each atom was made.
    for one <- [state(1, state), state_field(1, state), state_matched(1, state), state] do
      IO.inspect({one.buffer, one.count})
    end

    for one <- [state_bound(1, state), state_put(1, state), state_branch(1, state), state] do
      IO.inspect({one.buffer, one.count})
    end

    IO.inspect(both_states(state))
    IO.inspect({inner_map(1, state).seen, state.seen})
    struct = %__MODULE__{buffer: data}

    for one <- [struct_matched(1, struct), struct_fields(1, struct), struct] do
      IO.inspect({one.buffer, one.count})
    end

    pair = {data, 0}
    IO.inspect({put_pair(1, pair), pair})
    IO.inspect(failed_update(state))
    IO.inspect(failed_step(state))
    map = %{one: 1}
    IO.inspect({put_twice(map), map})

    IO.inspect(
      Enum.reduce(["x", "y"], {"", []}, fn item, {text, all} -> {text <> item, [text | all]} end)
    )

    IO.inspect(Enum.map(["x", "y"], fn item -> data <> item end))
    IO.inspect(nothing_added([%{a: 1}, %{a: 2}]))
    for left <- [[], [1], ["x", nil]], right <- [[], [:more]], do: IO.inspect(left ++ right)
  end

  # The same list, which then gets another start and another end.
  defp nothing_added(list) do
    same = list ++ missing(1)
    {[0 | same], list, same ++ missing(0), same}
  end

  # Every step keeps what there was before it.
  defp kept(0, data, all), do: [data | all]
  defp kept(n, data, all), do: kept(n - 1, data <> "k", [data | all])

  # Only one branch reads the value again.
  defp both(again, data) do
    longer = if again, do: data <> "1", else: "none"
    if again, do: {longer, data}, else: {longer, data <> "2"}
  end

  defp pair({data, count} = all), do: {data <> "p", count, all}

  defp guarded_pair({data, count} = all) when byte_size(data) > count, do: {data <> "g", all}
  defp guarded_pair(all), do: {"", all}

  defp matched(data) do
    case {data, byte_size(data)} do
      {same, size} when size > 5 -> {same <> "m", data}
      _ -> {"short", data}
    end
  end

  defp sent(data) do
    send(self(), {:data, data})
    receive(do: ({:data, more} -> {more <> "s", data}))
  end

  # A failure in the middle of a step leaves the value alone.
  defp rescued(data) do
    try do
      data <> failing(byte_size(data))
    rescue
      _ in ArgumentError -> data <> "r"
    end
  end

  # The old state is still in use after the new one exists.
  defp both_states(state) do
    next = %{state | buffer: state.buffer <> "n"}
    {next.buffer, state.buffer, %{next | buffer: next.buffer <> state.buffer}.buffer}
  end

  # The update fails after the value that it would store exists.
  defp failed_update(state) do
    try do
      without_key(Map.delete(state, :count))
    rescue
      error in KeyError -> {error.key, state.buffer}
    end
  end

  defp without_key(state), do: %{state | buffer: state.buffer <> "u", count: 1}

  # A later part of the step fails.
  defp failed_step(state) do
    try do
      %{state | buffer: state.buffer <> failing(byte_size(state.buffer))}
    rescue
      _ in ArgumentError -> state.buffer
    end
  end

  # The clause that fails has already added to the value that the next one needs.
  defp fallen_back(data) do
    case {:ok, data <> "f"} do
      {:ok, longer} when byte_size(longer) < 5 -> longer
      _ -> data
    end
  end

  defp failing(size) when size > 5, do: raise(ArgumentError, "too long")
  defp failing(_size), do: ""

  defp put_twice(map) do
    first = Map.put(map, :two, 2)
    second = Map.put(map, :three, 3)
    {first, second}
  end

  defp run("plain", n), do: byte_size(plain(n, ""))
  defp run("case", n), do: byte_size(in_case(n, ""))
  defp run("size", n), do: byte_size(sized(n, "", 1_000_000_000))
  defp run("guard", n), do: byte_size(guarded(n, "", 1_000_000_000))
  defp run("with", n), do: byte_size(in_with(n, ""))
  defp run("cond", n), do: byte_size(in_cond(n, ""))
  defp run("rebind", n), do: byte_size(rebound(n, ""))
  defp run("helper", n), do: byte_size(helped(n, ""))
  defp run("nested", n), do: byte_size(nested(n, ""))
  defp run("bits", n), do: byte_size(bits(n, ""))
  defp run("interpolate", n), do: byte_size(interpolated(n, ""))

  defp run("receive", n) do
    fill(self(), n)
    byte_size(received(""))
  end

  defp run("after", n) do
    fill(self(), n)
    byte_size(received_or_waited(""))
  end

  defp run("returned", n), do: byte_size(returned(n, ""))
  defp run("returned_pair", n), do: byte_size(returned_pair(n, "", 0))

  defp run("reduce_pair", n) do
    {data, _count} =
      Enum.reduce(1..n, {"", 0}, fn number, {data, count} ->
        {data <> piece(number), count + 1}
      end)

    byte_size(data)
  end

  defp run("measured", n), do: byte_size(measured(n, "", 0))
  defp run("guarded_tuple", n), do: byte_size(elem(guarded_tuple(n, {"", 0}), 0))
  defp run("tuple", n), do: byte_size(elem(tuple(n, {"", 0}), 0))
  defp run("map", n), do: map_size(put(n, %{}))
  defp run("state", n), do: byte_size(state(n, new_state()).buffer)
  defp run("state_field", n), do: byte_size(state_field(n, new_state()).buffer)
  defp run("state_bound", n), do: byte_size(state_bound(n, new_state()).buffer)
  defp run("state_matched", n), do: byte_size(state_matched(n, new_state()).buffer)
  defp run("state_put", n), do: byte_size(state_put(n, new_state()).buffer)
  defp run("state_branch", n), do: byte_size(state_branch(n, new_state()).buffer)

  defp run("state_reduce", n) do
    state =
      Enum.reduce(1..n, new_state(), fn number, state ->
        %{state | buffer: state.buffer <> piece(number)}
      end)

    byte_size(state.buffer)
  end

  defp run("struct", n), do: byte_size(struct_state(n, %__MODULE__{}).buffer)
  defp run("struct_matched", n), do: byte_size(struct_matched(n, %__MODULE__{}).buffer)
  defp run("struct_fields", n), do: byte_size(struct_fields(n, %__MODULE__{}).buffer)
  defp run("put_elem", n), do: byte_size(elem(put_pair(n, {"", 0}), 0))
  defp run("inner_map", n), do: map_size(inner_map(n, new_state()).seen)
  defp run("list_nothing", n), do: length(list_nothing(n, Enum.to_list(1..n)))

  defp run("reduce", n) do
    Enum.reduce(1..n, "", fn number, data ->
      case fetch(number) do
        {:ok, more} -> data <> more
        _ -> data
      end
    end)
    |> byte_size()
  end

  defp plain(0, data), do: data
  defp plain(n, data), do: plain(n - 1, data <> piece(n))

  defp in_case(n, data) do
    case fetch(n) do
      {:ok, more} -> in_case(n - 1, data <> more)
      _ -> data
    end
  end

  defp sized(n, data, limit) do
    if n > 0 and byte_size(data) < limit, do: sized(n - 1, data <> piece(n), limit), else: data
  end

  defp guarded(n, data, limit) when n > 0 and byte_size(data) < limit do
    guarded(n - 1, data <> piece(n), limit)
  end

  defp guarded(_n, data, _limit), do: data

  defp in_with(n, data) do
    with {:ok, more} <- fetch(n) do
      in_with(n - 1, data <> more)
    else
      _ -> data
    end
  end

  defp in_cond(n, data) do
    cond do
      n == 0 -> data
      rem(n, 2) == 0 -> in_cond(n - 1, data <> piece(n))
      true -> in_cond(n - 1, data <> "x")
    end
  end

  defp rebound(n, data) do
    case fetch(n) do
      {:ok, more} ->
        data = data <> more
        rebound(n - 1, data)

      _ ->
        data
    end
  end

  defp helped(n, data) do
    case fetch(n) do
      {:ok, more} -> helped(n - 1, add(data, more))
      _ -> data
    end
  end

  defp add(data, more), do: data <> more

  defp nested(n, data) do
    case fetch(n) do
      {:ok, more} ->
        if rem(n, 2) == 0, do: nested(n - 1, data <> more), else: nested(n - 1, data <> "y")

      _ ->
        data
    end
  end

  defp bits(n, data) do
    case fetch(n) do
      {:ok, more} -> bits(n - 1, <<data::binary, more::binary>>)
      _ -> data
    end
  end

  defp interpolated(n, data) do
    case fetch(n) do
      {:ok, more} -> interpolated(n - 1, "#{data}#{more}")
      _ -> data
    end
  end

  defp fill(pid, 0), do: send(pid, :done)

  defp fill(pid, n) do
    send(pid, {:data, piece(n)})
    fill(pid, n - 1)
  end

  defp received(data) do
    receive do
      {:data, more} -> received(data <> more)
      :done -> data
    end
  end

  defp received_or_waited(data) do
    receive do
      {:data, more} when byte_size(more) > 0 -> received_or_waited(data <> more)
      :done -> data
    after
      5_000 -> data
    end
  end

  defp returned(0, data), do: data

  defp returned(n, data) do
    {:ok, data} = step(n, data)
    returned(n - 1, data)
  end

  defp step(n, data), do: {:ok, data <> piece(n)}

  defp returned_pair(0, data, _count), do: data

  defp returned_pair(n, data, count) do
    case counted_step(n, data, count) do
      {data, count} when count > 0 -> returned_pair(n - 1, data, count)
      _ -> ""
    end
  end

  defp counted_step(n, data, count), do: {data <> piece(n), count + 1}

  # It reads the value before it adds to it.
  defp measured(0, data, _total), do: data

  defp measured(n, data, total) do
    size = byte_size(data)
    if total >= 0, do: measured(n - 1, data <> piece(n), total + size), else: data
  end

  defp guarded_tuple(n, {data, count}) when n > 0,
    do: guarded_tuple(n - 1, {data <> piece(n), count + 1})

  defp guarded_tuple(_n, pair), do: pair

  defp tuple(0, pair), do: pair
  defp tuple(n, {data, count}), do: tuple(n - 1, {data <> piece(n), count + 1})

  defp put(n, map) do
    case fetch(n) do
      {:ok, _more} -> put(n - 1, Map.put(map, n, n))
      _ -> map
    end
  end

  # The buffer of a process that reads from a connection is usually part of a
  # larger state.
  defp new_state, do: %{buffer: "", count: 0, seen: %{}}

  defp state(0, state), do: state

  defp state(n, state) do
    state(n - 1, %{state | buffer: state.buffer <> piece(n), count: state.count + 1})
  end

  defp state_field(0, state), do: state
  defp state_field(n, state), do: state_field(n - 1, %{state | buffer: state.buffer <> piece(n)})

  defp state_bound(0, state), do: state

  defp state_bound(n, state) do
    buffer = state.buffer <> piece(n)
    state_bound(n - 1, %{state | buffer: buffer})
  end

  defp state_matched(0, state), do: state

  defp state_matched(n, %{buffer: buffer} = state) do
    state_matched(n - 1, %{state | buffer: buffer <> piece(n)})
  end

  defp state_put(0, state), do: state

  defp state_put(n, state),
    do: state_put(n - 1, Map.put(state, :buffer, state.buffer <> piece(n)))

  defp state_branch(n, state) do
    case fetch(n) do
      {:ok, more} -> state_branch(n - 1, %{state | buffer: state.buffer <> more})
      _ -> state
    end
  end

  defp struct_state(0, state), do: state

  defp struct_state(n, state),
    do: struct_state(n - 1, %{state | buffer: state.buffer <> piece(n)})

  defp struct_matched(0, state), do: state

  defp struct_matched(n, %__MODULE__{buffer: buffer} = state) do
    struct_matched(n - 1, %{state | buffer: buffer <> piece(n)})
  end

  defp struct_fields(0, state), do: state

  defp struct_fields(n, state) do
    struct_fields(n - 1, %{state | buffer: state.buffer <> piece(n), count: state.count + 1})
  end

  defp put_pair(0, pair), do: pair
  defp put_pair(n, pair), do: put_pair(n - 1, put_elem(pair, 0, elem(pair, 0) <> piece(n)))

  # A list with nothing added to it is the same list, not a copy.
  defp list_nothing(0, list), do: list
  defp list_nothing(n, list), do: list_nothing(n - 1, list ++ missing(n))

  defp missing(n) when n > 0, do: []
  defp missing(n), do: [n]

  defp inner_map(0, state), do: state
  defp inner_map(n, state), do: inner_map(n - 1, %{state | seen: Map.put(state.seen, n, true)})

  defp fetch(0), do: {:error, :closed}
  defp fetch(n), do: {:ok, piece(n)}
  defp piece(n), do: :binary.copy(<<rem(n, 256)>>, 100)
end
