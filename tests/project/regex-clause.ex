defmodule RegexClause do
  use GenServer

  # Include a process that exits without an observer and one with a monitor.
  def run do
    gone(spawn(fn -> only(~r/a/, pick()) end))
    gone(spawn(fn -> only({:held, [%{key: ~r/b/i}]}, pick()) end))
    watched(fn -> only("text", pick()) end)
    watched(fn -> rescued() end)
    rescued()
    limited()
    replaced()
    IO.puts("done")
  end

  # The guards of String.replace/3 always hold for these arguments, so that
  # these calls cannot fail that way.
  def replaced do
    text = List.first(System.argv(), "banana")
    watched(fn -> IO.puts(String.replace(text, ~r/a/, "o")) end)
    watched(fn -> IO.puts(String.replace(text, ~r/a/, fn a -> a <> "o" end)) end)
    watched(fn -> IO.puts(String.replace(text, ~r/a/, "o", global: false)) end)
  end

  def rescued do
    only(~r/a/, pick())
  rescue
    error in FunctionClauseError -> IO.inspect({error.module, error.function, error.arity})
  end

  def limited do
    IO.inspect(String.replace(long(), ~r/(*LIMIT_MATCH=1)(a+)+$/, "") == "")
  rescue
    error in [SystemLimitError, Regex.CompileError] ->
      [{module, name, arity, _} | _] = __STACKTRACE__
      IO.inspect({error.__struct__, module, name, arity})
  end

  # Compare the exception and arguments visible outside the failing process.
  def observed_monitor, do: watched(fn -> only(~r/a/, pick()) end)
  def observed_nested, do: watched(fn -> only({:held, [%{key: ~r/a/}]}, pick()) end)

  def observed_branch do
    {_, reference} = spawn_monitor(fn -> only(~r/a/, pick()) end)

    receive do
      {:DOWN, ^reference, _, _, reason} ->
        if is_tuple(reason), do: IO.puts("tuple"), else: IO.puts("other")
    end
  end

  def observed_later do
    pid = spawn(fn -> wait() end)
    reference = Process.monitor(pid)
    send(pid, :go)

    receive do
      {:DOWN, ^reference, _, _, reason} -> reason_head(reason)
    end
  end

  def observed_link do
    Process.flag(:trap_exit, true)
    pid = spawn_link(fn -> only(~r/a/, pick()) end)

    receive do
      {:EXIT, ^pid, reason} -> reason_head(reason)
    end
  end

  def observed_server do
    {:ok, pid} = GenServer.start(__MODULE__, "a")
    IO.inspect(GenServer.call(pid, :go))
  catch
    :exit, {reason, _} -> reason_head(reason)
  end

  # A handler that ends the error lets it go no further, unless it raises it
  # again, or reads the stack, where the arguments would be missing.
  def observed_raise do
    watched(fn ->
      try do
        only(~r/a/, pick())
      catch
        :error, reason -> :erlang.raise(:error, reason, __STACKTRACE__)
      end
    end)
  end

  def observed_literal do
    watched(fn ->
      try do
        only(~r/a/, pick())
      rescue
        FunctionClauseError -> :erlang.raise(:error, :function_clause, __STACKTRACE__)
      end
    end)
  end

  def observed_class do
    watched(fn ->
      try do
        only(~r/a/, pick())
      rescue
        ArgumentError -> :argument
      end
    end)
  end

  def observed_again do
    watched(fn ->
      try do
        only(~r/a/, pick())
      rescue
        FunctionClauseError -> only(~r/b/, pick())
      end
    end)
  end

  def observed_stack do
    parent = self()
    spawn(fn -> send(parent, {:stack, stack()}) end)

    receive do
      {:stack, [{_, name, arguments, _} | _]} -> IO.inspect({name, is_list(arguments)})
    end
  end

  def stack do
    only(~r/a/, pick())
    []
  rescue
    FunctionClauseError -> __STACKTRACE__
  end

  def init(text), do: {:ok, text}
  def handle_call(:go, _from, text), do: {:reply, only({~r/a/, text}, pick()) == text, text}

  defp wait do
    receive do
      :go -> only(~r/a/, pick())
    end
  end

  # Waits for the end of a process without its reason.
  @spec gone(pid()) :: atom()
  def gone(pid) do
    if not Process.alive?(pid) do
      IO.puts("gone")
    else
      Process.sleep(1)
      gone(pid)
    end
  end

  def watched(fun) do
    {pid, reference} = spawn_monitor(fun)

    receive do
      {:DOWN, ^reference, :process, ^pid, {reason, [{module, name, args, _} | _]}} ->
        IO.inspect({reason, module, name, args})

      {:DOWN, ^reference, :process, ^pid, reason} ->
        IO.inspect(reason)
    end
  end

  def only(value, :ok), do: value
  def pick, do: if(System.argv() == [], do: :other, else: :ok)
  def long, do: "b " <> String.duplicate("a", 60) <> "c"

  defp reason_head({kind, [{module, name, args, _} | _]}) do
    IO.inspect({kind, module, name, args})
  end

  def observed do
    observed_monitor()
    observed_nested()
    observed_branch()
    observed_later()
    observed_link()
    observed_server()
    observed_raise()
    observed_literal()
    observed_class()
    observed_again()
    observed_stack()
  end
end
