defmodule BooleanRescue do
  def run do
    for flag <- [true, false] do
      IO.inspect(boolean(flag))
      IO.inspect(condition(flag))
      IO.inspect(raw_boolean(flag))
      IO.inspect(raw_condition(flag))
    end
    for op <- [nil, :"a\"b", :or] do
      IO.inspect(explicit(op))
    end
    :ok
  end

  defp boolean(flag) do
    fail_boolean(flag)
  rescue
    e in BadBooleanError -> {e.operator, e.term, Exception.message(e)}
  end

  defp condition(flag) do
    fail_condition(flag)
  rescue
    e in CondClauseError -> {e.__struct__, Exception.message(e)}
  end

  defp raw_boolean(flag) do
    fail_boolean(flag)
  catch
    :error, %BadBooleanError{operator: op, term: value} -> {:struct, op, value}
    :error, {:badbool, op, value} -> {:raw, op, value}
  end

  defp raw_condition(flag) do
    fail_condition(flag)
  catch
    :error, %CondClauseError{} -> :struct
    :error, :cond_clause -> :raw
  end

  defp fail_boolean(flag) do
    if flag do
      :erlang.error(%BadBooleanError{operator: :and, term: :structured})
    else
      :erlang.error({:badbool, :or, {:payload, 42}})
    end
  end

  defp fail_condition(flag) do
    if flag, do: :erlang.error(%CondClauseError{}), else: :erlang.error(:cond_clause)
  end

  defp explicit(op) do
    :erlang.error(%BadBooleanError{operator: op, term: 7})
  rescue
    e in BadBooleanError -> Exception.message(e)
  end
end
