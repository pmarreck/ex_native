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
