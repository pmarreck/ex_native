defmodule RaisedAgain do
  # A rescue that raises another reason with the stack of the first error,
  # which it does not read otherwise.
  def main do
    caught(fn -> atom("text") end)
    caught(fn -> tuple([1, 2]) end)
    caught(fn -> thrown("text") end)
    caught(fn -> left("text") end)
    caught(fn -> chosen("text") end)
    caught(fn -> number("x") end)
    located("text")
    classifications()
    IO.puts("done")
  end

  # The same as exit reasons.
  def actor do
    main()
    watched(fn -> atom("text") end)
    watched(fn -> tuple([1, 2]) end)
    watched(fn -> thrown("text") end)
    watched(fn -> number("x") end)
    IO.puts("done")
  end

  def atom(value) do
    only(value)
  rescue
    FunctionClauseError -> :erlang.raise(:error, :function_clause, __STACKTRACE__)
  end

  def tuple(value) do
    only(value)
  rescue
    FunctionClauseError -> :erlang.raise(:error, {:refused, value}, __STACKTRACE__)
  end

  def thrown(value) do
    only(value)
  rescue
    FunctionClauseError -> :erlang.raise(:throw, :thrown, __STACKTRACE__)
  end

  def left(value) do
    only(value)
  rescue
    FunctionClauseError -> :erlang.raise(:exit, :left, __STACKTRACE__)
  end

  # One way raises it again, and the other one lets it go.
  def chosen(value) do
    only(value)
  rescue
    FunctionClauseError ->
      if System.argv() == [],
        do: :erlang.raise(:error, :chosen, __STACKTRACE__),
        else: :none
  end

  def number(text) do
    String.to_integer(text)
  rescue
    ArgumentError -> :erlang.raise(:error, :number, __STACKTRACE__)
  end

  def used(value) do
    only(value)
  rescue
    FunctionClauseError ->
      stack = __STACKTRACE__
      IO.puts(length(stack) > 1)
      :erlang.raise(:error, :used, stack)
  end

  # Erlang drops the line of the first frame if the handler only hands on the
  # stack, and keeps it if the handler looks at the stack. Here it always stays.
  def located(value) do
    used(value)
  catch
    :error, reason ->
      [{_, name, arguments, location} | _] = __STACKTRACE__
      IO.inspect({reason, name, arguments, Keyword.get(location, :line)})
  end

  def caught(fun) do
    fun.()
    IO.puts("no error")
  catch
    kind, reason ->
      [{module, name, arguments, _} | _] = __STACKTRACE__
      IO.inspect({kind, reason, module, name, arguments})
  end

  def watched(fun) do
    {pid, reference} = spawn_monitor(fun)

    receive do
      {:DOWN, ^reference, :process, ^pid, {reason, [{module, name, arguments, _} | _]}} ->
        IO.inspect({reason, module, name, arguments})

      {:DOWN, ^reference, :process, ^pid, reason} ->
        IO.inspect(reason)
    end
  end

  def only(value) when is_atom(value), do: value

  # A cleanup handler that forwards an unmodified reason must leave the
  # outer rescue and catch with exactly the original exception.
  def forward(fun) do
    fun.()
  catch
    kind, reason -> :erlang.raise(kind, reason, __STACKTRACE__)
  end

  def uncaught, do: forward(fn -> only(text()) end)
  defp text, do: if(n() == 0, do: "text", else: :ok)

  defp classifications do
    classify(fn -> only(text()) end)
    classify(fn -> :erlang.error(:function_clause) end)
    classify(fn -> List.last(if(n() == 0, do: :a, else: [1])) end)
    classify(fn -> 1 / n() end)
    classify(fn -> String.to_integer(if(n() == 0, do: "x", else: "1")) end)
    classify(fn -> {:ok, _} = pair(n()) end)
    classify(fn -> :erlang.error({:case_clause, pair(n())}) end)
    classify(fn -> Map.fetch!(%{a: 1}, if(n() == 0, do: :b, else: :a)) end)
    classify(fn -> atom("text") end)
    classify(fn -> alias_reason() end)
    classify(fn -> whole_reason() end)
    classify(fn -> case_stack() end)
    classify(fn -> through_case(fn -> {:ok, _} = pair(n()) end) end)
    classify(fn -> through_case(fn -> :erlang.error({:case_clause, pair(n())}) end) end)
    classify(fn -> through_case(fn -> Map.fetch!(%{a: 1}, if(n() == 0, do: :b, else: :a)) end) end)
    reason(fn -> part_only() end)
    reason(fn -> {:ok, _} = pair(n()) end)
    reason(fn -> :erlang.error(:original) end)
    wrapped()
    inspected()
    literal()
  end

  defp fail(0), do: {:ok, _} = pair(n())
  defp fail(1), do: String.to_integer("x")
  defp fail(_), do: only(text())

  defp alias_reason do
    fail(n())
  catch
    :error, r ->
      saved = r
      :erlang.raise(:error, saved, __STACKTRACE__)
  end

  defp whole_reason do
    fail(n())
  catch
    :error, {:badmatch, _} = r -> :erlang.raise(:error, r, __STACKTRACE__)
  end

  defp case_stack do
    fail(n())
  catch
    :error, reason ->
      case __STACKTRACE__ do
        stack when length(stack) > 1 -> :erlang.raise(:error, reason, stack)
        _ -> :unexpected
      end
  end

  defp through_case(fun) do
    fun.()
  catch
    kind, reason ->
      case reason do
        other when is_tuple(other) -> :erlang.raise(kind, other, __STACKTRACE__)
        _ -> :unexpected
      end
  end

  # Extracting a field replaces the reason, even when it has the same name.
  defp part_only do
    :erlang.error({:wrapped, :changed})
  catch
    :error, reason ->
      case reason do
        {:wrapped, reason} -> :erlang.raise(:error, reason, __STACKTRACE__)
        _ -> :unexpected
      end
  end

  defp wrap do
    fail(n())
  catch
    :error, _ -> :erlang.raise(:error, {:wrapped, "text"}, __STACKTRACE__)
  end

  # Replacement reasons have their own types, even when derived from the
  # original. Both calls need a binary as the second field of the tuple.
  defp wrapped do
    wrap()
  catch
    :error, r -> IO.puts(String.length(elem(r, 1)))
  end

  defp inspected do
    try do
      fail(n())
    catch
      :error, r ->
        r = {:wrapped, inspect(r)}
        :erlang.raise(:error, r, __STACKTRACE__)
    end
  catch
    :error, {_, text} -> IO.puts(String.upcase(text))
  end

  defp with_atom(i) do
    fail(i)
  catch
    :error, _ ->
      :erlang.raise(:error, if(i == 1, do: :badarg, else: :function_clause), __STACKTRACE__)
  end

  defp literal do
    try do
      with_atom(1)
    rescue
      e in ArgumentError -> IO.puts(e.message)
    end

    try do
      with_atom(2)
    rescue
      e in FunctionClauseError -> IO.inspect({e.function, e.arity})
    end

    try do
      with_atom(2)
    catch
      :error, r -> IO.puts(Atom.to_string(r))
    end
  end

  defp reason(fun) do
    forward(fun)
  catch
    :error, reason -> IO.inspect(reason)
  end

  defp n, do: length(System.argv())
  defp pair(0), do: {:error, 1}
  defp pair(v), do: {:ok, v}

  defp classify(fun) do
    forward(fun)
    IO.puts("no error")
  rescue
    FunctionClauseError -> IO.puts("clause")
    ArithmeticError -> IO.puts("arithmetic")
    ArgumentError -> IO.puts("argument")
    MatchError -> IO.puts("match")
    CaseClauseError -> IO.puts("case")
    KeyError -> IO.puts("key")
    ErlangError -> IO.puts("erlang")
  end
end
