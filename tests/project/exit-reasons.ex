defmodule ExitReasons do
  # What a monitor and a link get from a process that a built-in stops: the
  # reason badarg, the built-in with its arguments, and the callers.
  def run do
    both(fn -> outer("x") end)
    both(fn -> {:ok, String.to_integer("1", 99 + none())} end)
    both(fn -> {:ok, List.to_integer(empty())} end)
    both(fn -> {:ok, Integer.to_string(5, 99 + none())} end)
    both(fn -> {:ok, Integer.to_charlist(5, 99 + none())} end)
    both(fn -> {:ok, hd(empty())} end)
    both(fn -> {:ok, tl(empty())} end)
    both(fn -> {:ok, String.to_existing_atom("no such " <> text())} end)
    both(fn -> {:ok, :binary.copy("a", none() - 1)} end)
    both(fn -> {:ok, elem({1, 2}, 5 + none())} end)
    both(fn -> {:ok, :erlang.list_to_binary([300 + none()])} end)
    both(fn -> {:ok, :ets.lookup(:no_such_table, none())} end)
    # Reasons of other kinds.
    both(fn -> {:ok, :erlang.error(:badarg)} end)
    both(fn -> {:ok, raise(ArgumentError, text())} end)
    both(fn -> exit(:normal) end)
    both(fn -> exit({:shutdown, none()}) end)
    both(fn -> exit(:badarg) end)
  end

  # The same for the errors of library functions, which native code raises
  # itself. Elixir's stack also has the frames of its library, of which a
  # native program has none, and more about a segment, so this compares the
  # frames of this module, by function and line.
  def library do
    own(fn -> {:ok, largest(empty())} end)
    own(fn -> {:ok, Enum.min(empty())} end)
    own(fn -> {:ok, String.trim(text(), "")} end)
    own(fn -> {:ok, Integer.parse("12", 99 + none())} end)
    own(fn -> {:ok, Range.new(1, 5, none())} end)
    own(fn -> {:ok, List.first!(empty())} end)
    own(fn -> {:ok, <<text()::binary-size(5 + none())>>} end)
    own(fn -> {:ok, is_function(&inner/1, none() - 1)} end)
    # As the last call, the library function replaces the frame of its caller.
    own(fn -> last(empty()) end)
    own(fn -> String.trim(text(), "") end)
  end

  # A handler elsewhere that reads its own stack changes none of this.
  def observed do
    IO.inspect(captured(text()))
    library()
    IO.inspect(passed_on(empty()))
  end

  defp captured(text) do
    String.to_integer(text)
  rescue
    ArgumentError -> for {ExitReasons, name, _, _} <- __STACKTRACE__, name == :captured, do: name
  end

  defp passed_on(list) do
    again(list)
  rescue
    error in Enum.EmptyError -> Exception.message(error)
  end

  defp again(list) do
    largest(list)
  rescue
    error in Enum.EmptyError -> reraise(error, __STACKTRACE__)
  end

  def largest(list), do: Enum.max(list) + 1
  def last(list), do: Enum.max(list)

  defp own(fun) do
    Process.flag(:trap_exit, true)
    {pid, reference} = spawn_monitor(fun)

    receive do
      {:DOWN, ^reference, :process, ^pid, reason} -> show(reason)
    end

    linked = spawn_link(fun)

    receive do
      {:EXIT, ^linked, reason} -> show(reason)
    end
  end

  defp show({reason, stack}) do
    IO.inspect(reason)

    for {ExitReasons, function, arity, location} <- stack do
      IO.inspect({function, arity, Keyword.get(location, :line)})
    end
  end

  defp show(reason), do: IO.inspect({:no_stack, reason})

  def outer(text), do: {:ok, inner(text)}

  def inner(text) do
    number = String.to_integer(text)
    number + 1
  end

  defp both(fun) do
    Process.flag(:trap_exit, true)
    {pid, reference} = spawn_monitor(fun)

    receive do
      {:DOWN, ^reference, :process, ^pid, reason} -> IO.inspect(reason)
    end

    linked = spawn_link(fun)

    receive do
      {:EXIT, ^linked, reason} -> IO.inspect(reason)
    end
  end

  defp none, do: map_size(Map.new([]))
  defp empty, do: Map.keys(Map.new([]))
  defp text, do: if(none() == 0, do: "x", else: "1")
end
