defmodule DynamicErlangError do
  def main do
    for mode <- [:atom, :argument, :match, :boolean, :key, :arity, :ordinary] do
      normalized(mode)
      raw(mode)
    end

    IO.puts("complete")
  end

  defp identity(value), do: value

  defp fail(mode) do
    reason =
      case mode do
        :atom -> :badarg
        :argument -> {:badarg, "value"}
        :match -> {:badmatch, "value"}
        :boolean -> {:badbool, :or, "value"}
        :key -> {:badkey, :missing, %{present: 3}}
        :arity -> {:badarity, {&identity/1, [1, 2]}}
        :ordinary -> {:no_translation, :unicode, :latin1}
        _ -> raise "unknown error fixture mode"
      end

    :erlang.error(reason)
  end

  defp normalized(mode) do
    fail(mode)
  rescue
    error in ArgumentError -> IO.inspect({mode, :argument, Exception.message(error)})
    error in MatchError -> IO.inspect({mode, :match, error.term})
    error in BadBooleanError -> IO.inspect({mode, :boolean, error.operator, error.term})
    error in KeyError -> IO.inspect({mode, :key, error.key, error.term})
    error in BadArityError -> IO.inspect({mode, :arity, is_function(error.function, 1), error.args})
  catch
    :error, {:no_translation, from, to} -> IO.inspect({mode, :ordinary, {:no_translation, from, to}})
    :error, _ -> IO.inspect({mode, :unexpected_reason})
  end

  defp raw(mode) do
    fail(mode)
  catch
    :error, {:badarity, {function, args}} -> IO.inspect({mode, :raw_arity, is_function(function, 1), args})
    :error, :badarg -> IO.inspect({mode, :raw, :badarg})
    :error, {:badarg, "value"} -> IO.inspect({mode, :raw, {:badarg, "value"}})
    :error, {:badmatch, "value"} -> IO.inspect({mode, :raw, {:badmatch, "value"}})
    :error, {:badbool, :or, "value"} -> IO.inspect({mode, :raw, {:badbool, :or, "value"}})
    :error, {:badkey, :missing, %{present: 3} = term} when map_size(term) == 1 ->
      IO.inspect({mode, :raw, {:badkey, :missing, %{present: 3}}})
    :error, {:no_translation, :unicode, :latin1} ->
      IO.inspect({mode, :raw, {:no_translation, :unicode, :latin1}})
    :error, _ -> IO.inspect({mode, :unexpected_reason})
  end
end
