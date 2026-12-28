defmodule RegexReasons do
  def key, do: both(fn -> Map.fetch!(%{key: ~r/a/i}, pick()) end)

  def branch do
    both(fn ->
      case value() do
        :ok -> :ok
      end
    end)
  end

  def match, do: both(fn -> :ok = value() end)
  def element, do: both(fn -> elem({value()}, 1 + length(System.argv())) end)
  def thrown, do: both(fn -> throw(value()) end)
  def exited, do: both(fn -> exit(value()) end)
  def pick, do: if(System.argv() == [], do: :other, else: :key)
  def value, do: if(System.argv() == [], do: ~r/a/i, else: :ok)

  def run do
    key()
    branch()
    match()
    element()
    thrown()
    exited()
  end

  defp both(fun) do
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

  defp show({kind, [{module, name, args, _} | _]}) when module == :erlang,
    do: IO.inspect({kind, module, name, args})

  defp show({reason, _stack}), do: IO.inspect(reason)
  defp show(reason), do: IO.inspect(reason)
end
