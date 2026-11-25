defmodule NativeActorFailures do
  def main do
    parent = self()
    sibling = spawn(fn -> receive do :continue -> send(parent, :sibling_progress) end end)

    {child, raised} = spawn_monitor(__MODULE__, :tail_to_error, ["runtime message"])
    receive do
      {:DOWN, ^raised, :process, ^child, {%RuntimeError{message: message}, [frame]}} ->
        IO.puts(message)
        print_frame(frame, true)
    after
      3_000 -> raise "missing RuntimeError notification"
    end

    Process.flag(:trap_exit, true)
    linked = spawn_link(__MODULE__, :argument_failure, ["argument message"])
    receive do
      {:EXIT, ^linked, {%ArgumentError{message: message}, [frame]}} ->
        IO.puts(message)
        print_frame(frame, false)
    after
      3_000 -> raise "missing ArgumentError signal"
    end

    {child, thrown} = spawn_monitor(__MODULE__, :transfer, [{:data, [17, 32]}])
    receive do
      {:DOWN, ^thrown, :process, ^child, {{:nocatch, {:data, [17, 32]}}, [frame]}} ->
        IO.puts("uncaught throw")
        print_frame(frame, false)
    after
      3_000 -> raise "missing throw notification"
    end

    {child, nested} = spawn_monitor(__MODULE__, :non_tail_to_error, ["nested message"])
    receive do
      {:DOWN, ^nested, :process, ^child, {%RuntimeError{message: message}, [origin, caller]}} ->
        IO.puts(message)
        print_frame(origin, true)
        print_frame(caller, false)
    after
      3_000 -> raise "missing caller frame"
    end

    {child, deep} = spawn_monitor(__MODULE__, :deep_failure, [12])
    receive do
      {:DOWN, ^deep, :process, ^child, {%RuntimeError{message: "deep message"}, stack}} ->
        IO.puts(length(stack))
    after
      3_000 -> raise "missing bounded failure trace"
    end

    {child, varied} = spawn_monitor(__MODULE__, :varied_failure, [12])
    receive do
      {:DOWN, ^varied, :process, ^child, {%RuntimeError{message: "varied message"}, stack}} ->
        IO.puts(length(stack))
    after
      3_000 -> raise "missing varied failure trace"
    end

    send(sibling, :continue)
    receive do :sibling_progress -> IO.puts("sibling progressed") end

    try do
      raise "rescued in the parent"
    rescue
      error in RuntimeError -> IO.puts(error.message)
    after
      IO.puts("parent cleanup")
    end

    try do
      throw(:caught)
    catch
      value -> IO.puts(value)
    end

    {child, raised} = spawn_anonymous("anonymous message")
    receive do
      {:DOWN, ^raised, :process, ^child, {%RuntimeError{message: message}, [frame]}} ->
        IO.puts(message)
        print_frame(frame, true)
    after
      3_000 -> raise "missing anonymous failure notification"
    end
  end

  def arithmetic do
    [operation, text] = System.argv()
    value = String.to_integer(text)

    {operator, {pid, reference}} =
      case operation do
        "div" -> {:div, spawn_monitor(__MODULE__, :divide, [{value, 0}])}
        "rem" -> {:rem, spawn_monitor(__MODULE__, :remainder, [{value, 0}])}
      end

    receive do
      {:DOWN, ^reference, :process, ^pid,
       {:badarith, [{:erlang, ^operator, [^value, 0], [error_info: %{module: :erl_erts_errors}]}, frame]}} ->
        IO.puts(operator)
        print_frame(frame, false)

      {:DOWN, ^reference, :process, ^pid, reason} when is_atom(reason) ->
        IO.puts(reason)
    after
      3_000 -> raise "missing arithmetic failure"
    end
  end

  def divide({left, right}), do: div(left, right)
  def remainder({left, right}), do: rem(left, right)

  def distinct_frames do
    [first, second] = System.argv()
    {left, right} = launch_distinct(first, second)
    observe_failure(left)
    observe_failure(right)
  end

  defp launch_distinct(first, second) do
    left = spawn_monitor(fn -> raise(first) end)

    right = spawn_monitor(fn ->
      raise(second)
    end)

    {left, right}
  end

  def same_line_frames do
    {left, right} = launch_same_line()
    observe_failure(left)
    observe_failure(right)
  end

  defp launch_same_line, do: {spawn_monitor(fn -> raise("same-line first") end), spawn_monitor(fn -> raise("same-line second") end)}

  def captured_same_line_frames do
    [first, second] = System.argv()
    {left, right} = launch_captured_same_line(first, second)
    observe_failure(left)
    observe_failure(right)
  end

  defp launch_captured_same_line(first, second), do: {spawn_monitor(fn -> raise(first) end), spawn_monitor(fn -> raise(second) end)}

  defp observe_failure({pid, reference}) do
    receive do
      {:DOWN, ^reference, :process, ^pid, {%RuntimeError{message: message}, [frame]}} ->
        IO.puts(message)
        print_frame(frame, true)
    after
      3_000 -> raise "missing anonymous failure"
    end
  end

  def matched do
    payload = {:payload, "a typed value"}

    {tag, {pid, reference}} =
      case List.first(System.argv(), "case") do
        "case" -> {:case_clause, spawn_monitor(__MODULE__, :case_failure, [payload])}
        "assignment" -> {:badmatch, spawn_monitor(__MODULE__, :match_failure, [payload])}
        "try" -> {:try_clause, spawn_monitor(__MODULE__, :try_failure, [payload])}
      end

    receive do
      {:DOWN, ^reference, :process, ^pid, {{^tag, ^payload}, [frame]}} ->
        IO.puts(tag)
        print_frame(frame, false)

      {:DOWN, ^reference, :process, ^pid, reason} when is_atom(reason) ->
        IO.puts(reason)
    after
      3_000 -> raise "missing match error reason"
    end
  end

  def case_failure(value) do
    case value do
      {:ok, result} -> result
    end
  end

  def match_failure(value), do: {:ok, _} = value

  def try_failure(value) do
    try do
      value
    else
      {:ok, result} -> result
    after
      :ok
    end
  end

  def with_frames do
    payload = {:payload, "with failure"}

    {pid, reference} =
      case System.argv() do
        ["tail"] -> spawn_monitor(__MODULE__, :with_tail, [payload])
        ["non-tail"] -> spawn_monitor(__MODULE__, :with_non_tail, [payload, :retry])
      end

    receive do
      {:DOWN, ^reference, :process, ^pid, {{:else_clause, ^payload}, [helper | callers]}} ->
        IO.puts("else_clause")
        print_with_frame(helper)
        Enum.each(callers, &print_with_frame/1)

      {:DOWN, ^reference, :process, ^pid, reason} when is_atom(reason) ->
        IO.puts(reason)
    after
      3_000 -> raise "missing with failure"
    end
  end

  def with_tail(value) do
    with {:ok, result} <- value do
      result
    else
      :retry -> :matched
    end
  end

  def with_non_tail(value, retry) do
    result =
      with {:ok, result} <- value do
        result
      else
        ^retry -> :matched
      end

    {:forwarded, result}
  end

  defp print_with_frame({__MODULE__, function, arity, [file: file, line: line]}) do
    IO.puts(function)
    IO.puts(arity)
    IO.puts(charlist(file))
    print_line(line)
  end

  defp spawn_anonymous(message) do
    spawn_monitor(fn -> raise(message) end)
  end

  def tail_to_error(message), do: runtime_failure(message)
  def runtime_failure(message), do: raise(message)
  def argument_failure(message), do: raise(ArgumentError, message: message)
  def transfer(payload), do: throw(payload)

  def non_tail_to_error(message), do: {:result, result_or_failure({:error, message})}
  def result_or_failure({:error, message}), do: raise(message)
  def result_or_failure(value), do: value

  def deep_failure(0), do: raise("deep message")
  def deep_failure(count) do
    deep_failure(count - 1)
    :ok
  end

  def varied_failure(0), do: raise("varied message")
  def varied_failure(count) when rem(count, 2) == 0 do
    varied_failure(count - 1)
    :ok
  end
  def varied_failure(count) do
    varied_failure(count - 1)
    :ok
  end

  defp print_frame({__MODULE__, function, arity, details}, exception_info) when is_integer(arity) do
    {:file, file} = hd(details)
    {:line, line} = hd(tl(details))
    if exception_info do
      [{:error_info, %{module: Exception}}] = tl(tl(details))
    else
      [] = tl(tl(details))
    end
    IO.puts(function)
    IO.puts(charlist(file))
    print_line(line)
  end

  defp charlist(value) when is_list(value), do: List.to_string(value)
  defp print_line(value) when is_integer(value), do: IO.puts(value)
end
