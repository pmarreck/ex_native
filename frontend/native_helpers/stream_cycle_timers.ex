defmodule ExNative.Native.StreamCycleTimers do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def interval(milliseconds)
      when :erlang.andalso(is_integer(milliseconds), milliseconds >= 0)
      when milliseconds === :infinity do
    Stream.unfold(0, fn tick ->
      Process.sleep(milliseconds)
      {tick, tick + 1}
    end)
  end

  def timer(milliseconds),
    do: :exnative_bif.stream_take_forward(interval(milliseconds), 1)

  def cycle_list([]), do: :erlang.error(ArgumentError.exception("cannot cycle over an empty enumerable"))

  def cycle_list([_ | _] = source) do
    Stream.unfold(source, fn
      [item | rest] -> {item, rest}
      [] -> [item | rest] = source; {item, rest}
    end)
  end

  def cycle(source) do
    fn command, reducer ->
      advance(pull(source), source, command, :first, reducer)
    end
  end

  defp pull(source), do: fn command -> Enumerable.reduce(source, command, &one_item/2) end
  defp one_item(item, _), do: {:suspend, {:item, item}}

  defp advance(cursor, source, {:suspend, acc}, state, reducer) do
    {:suspended, acc, fn command -> advance(cursor, source, command, state, reducer) end}
  end

  defp advance(cursor, _source, {:halt, acc}, _state, _reducer) do
    cursor.({:halt, nil})
    {:halted, acc}
  end

  defp advance(cursor, source, {:cont, acc}, state, reducer) do
    case cursor.({:cont, nil}) do
      {:suspended, {:item, item}, next} ->
        advance(next, source, reducer.(item, acc), :active, reducer)

      {_status, {:item, item}} ->
        advance(pull(source), source, reducer.(item, acc), :later, reducer)

      {_status, nil} ->
        empty(state, source, acc, reducer)
    end
  end

  defp empty(:first, _source, _acc, _reducer),
    do: :erlang.error(ArgumentError.exception("cannot cycle over an empty enumerable"))

  defp empty(:later, _source, _acc, _reducer),
    do: :erlang.error(RuntimeError.exception("cycled enumerable became empty after a previous iteration produced elements"))

  defp empty(:active, source, acc, reducer),
    do: advance(pull(source), source, {:cont, acc}, :later, reducer)
end
