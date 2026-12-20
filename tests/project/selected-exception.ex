defmodule SelectedException do
  def run do
    for mode <- [:match, :tuple, :bool, :atom, :other] do
      IO.inspect({mode, rescued(mode), caught(mode)})
    end
    :ok
  end

  defp reason(mode) do
    IO.inspect({:selected, mode})
    case mode do
      :match -> %MatchError{term: :structured}
      :tuple -> {:badmatch, 17}
      :bool -> %BadBooleanError{operator: :or, term: 19}
      :atom -> :badarg
      _ -> 23
    end
  end

  defp fail(mode), do: :erlang.error(reason(mode))

  defp rescued(mode) do
    fail(mode)
  rescue
    e in MatchError -> {:match, e.term}
    e in BadBooleanError -> {:bool, e.operator, e.term}
    e in ArgumentError -> {:argument, Exception.message(e)}
    ErlangError -> :raw
  end

  defp caught(mode) do
    fail(mode)
  catch
    :error, %MatchError{term: term} -> {:struct, term}
    :error, %BadBooleanError{term: term} -> {:struct, term}
    :error, value -> {:raw, value}
  end
end
