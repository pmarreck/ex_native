defmodule ExNative.Native.StreamChunks do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def chunk_while(source, initial, step, finish)
      when :erlang.andalso(is_function(step, 2), is_function(finish, 1)) do
    :exnative_bif.stream_delegated(fn command, reducer ->
      fold(source, command, initial, step, finish, reducer)
    end)
  end

  def chunk_by(source, key) when is_function(key, 1) do
    chunk_while(source, {nil, []}, fn item, {previous, reversed} ->
      value = key.(item)
      case reversed do
        [] -> {:cont, {value, [item]}}
        [_ | _] when value === previous -> {:cont, {value, [item | reversed]}}
        [_ | _] -> {:cont, :lists.reverse(reversed), {value, [item]}}
      end
    end, fn
      {_key, []} = state -> {:cont, state}
      {_key, reversed} = state -> {:cont, :lists.reverse(reversed), state}
    end)
  end

  def chunk_every(source, size), do: chunk_every(source, size, size, [])
  def chunk_every(source, size, step), do: chunk_every(source, size, step, [])

  def chunk_every(source, size, step, leftover)
      when :erlang.andalso(is_integer(size), :erlang.andalso(size > 0, :erlang.andalso(is_integer(step), step > 0))) do
    chunk_while(source, {[], 0, 0}, fn item, state ->
      gather(item, state, size, step)
    end, fn state ->
      finish_partial(state, size, leftover)
    end)
  end

  def enum_chunk_while(source, initial, step, finish),
    do: collect(chunk_while(source, initial, step, finish))

  def enum_chunk_by(source, key), do: collect(chunk_by(source, key))
  def enum_chunk_every(source, size), do: collect(chunk_every(source, size))
  def enum_chunk_every(source, size, step), do: collect(chunk_every(source, size, step))
  def enum_chunk_every(source, size, step, leftover),
    do: collect(chunk_every(source, size, step, leftover))

  defp gather(_item, {reversed, count, skip}, _size, _step) when skip > 0,
    do: {:cont, {reversed, count, skip - 1}}

  defp gather(item, {reversed, count, 0}, size, step) do
    reversed = [item | reversed]
    count = count + 1
    case count == size do
      false -> {:cont, {reversed, count, 0}}
      true ->
        next =
          case step < size do
            true ->
              {retained, _rest} = :lists.split(size - step, reversed)
              {retained, size - step, 0}
            false ->
              {[], 0, step - size}
          end
        {:cont, :lists.reverse(reversed), next}
    end
  end

  defp finish_partial({[], _count, _skip} = state, _size, _leftover), do: {:cont, state}
  defp finish_partial(state, _size, leftover) when is_atom(leftover) do
    :discard = leftover
    {:cont, state}
  end
  defp finish_partial({reversed, count, _skip} = state, size, leftover),
    do: {:cont, :lists.reverse(reversed, take_leftover(leftover, size - count)), state}

  defp take_leftover(source, count) do
    {_status, {_remaining, reversed}} =
      Enumerable.reduce(source, {:cont, {count, []}}, fn
        item, {1, reversed} -> {:halt, {0, [item | reversed]}}
        item, {remaining, reversed} -> {:cont, {remaining - 1, [item | reversed]}}
      end)
    :lists.reverse(reversed)
  end

  defp collect(source) do
    {_status, reversed} = Enumerable.reduce(source, {:cont, []}, fn chunk, acc -> {:cont, [chunk | acc]} end)
    :lists.reverse(reversed)
  end

  defp fold(source, {command, acc}, initial, step, finish, reducer) do
    result = Enumerable.reduce(source, {command, {initial, acc, :flush}}, fn item, {state, acc, _phase} ->
      case step.(item, state) do
        {:cont, next} -> {:cont, {next, acc, :flush}}
        {:halt, next} -> {:halt, {next, acc, :flush}}
        {:cont, chunk, next} ->
          case reducer.(chunk, acc) do
            {:halt, acc} -> {:halt, {next, acc, :cancelled}}
            {command, acc} -> {command, {next, acc, :flush}}
          end
      end
    end)

    unwrap(result, finish, reducer)
  end

  defp unwrap({:suspended, {state, acc, phase}, resume}, finish, reducer) do
    {:suspended, acc, fn {command, acc} ->
      unwrap(resume.({command, {state, acc, phase}}), finish, reducer)
    end}
  end

  defp unwrap({status, {_state, acc, :cancelled}}, _finish, _reducer), do: {status, acc}

  defp unwrap({status, {state, acc, :flush}}, finish, reducer) do
    case finish.(state) do
      {:cont, _} -> {status, acc}
      {:cont, chunk, _} -> return_final(status, reducer.(chunk, acc))
    end
  end

  defp return_final(status, {:cont, acc}), do: {status, acc}
  defp return_final(_status, {:halt, acc}), do: {:halted, acc}
  defp return_final(_status, {:suspend, acc}), do: {:suspended, acc, fn {_command, acc} -> {:done, acc} end}
end
