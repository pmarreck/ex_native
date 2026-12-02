defmodule ExNative.Native.CollectionInto do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def enum_into(source, target), do: enum_into(source, target, &identity/1)

  def enum_into(source, target, transform), do: gather(source, target, transform, &Enum.reduce/3)

  def enum_into_protocol(source, target), do: enum_into_protocol(source, target, &identity/1)

  def enum_into_protocol(source, target, transform), do: gather(source, target, transform, &fold_protocol/3)

  defp fold_protocol(source, initial, step) do
    {_result, acc} = Enumerable.reduce(source, {:cont, initial}, fn item, acc ->
      {:cont, step.(item, acc)}
    end)
    acc
  end

  defp gather(source, target, transform, fold) when is_function(transform, 1) do
    {initial, append, done, abort} = :exnative_bif.collectable_open(target)

    acc = :exnative_bif.on_error(
      fn ->
        fold.(source, initial, fn item, acc ->
          append.(acc, transform.(item))
        end)
      end,
      fn -> abort.(initial) end
    )

    done.(acc)
  end

  def into(source, target), do: into(source, target, &identity/1)

  def into(source, target, transform) when is_function(transform, 1) do
    fn command, reducer ->
      {initial, append, done, abort} = :exnative_bif.collectable_open(target)
      pull = fn command ->
        Enumerable.reduce(source, command, fn item, {acc, state} ->
          state = append.(state, transform.(item))
          {command, acc} = reducer.(item, acc)
          {command, {acc, state}}
        end)
      end
      resume(pull, initial, done, abort, command)
    end
  end

  defp resume(pull, state, done, abort, {command, acc}) do
    result = :exnative_bif.on_error(
      fn -> pull.({command, {acc, state}}) end,
      fn -> abort.(state) end
    )

    case result do
      {:suspended, {acc, next_state}, next_pull} ->
        {:suspended, acc, fn command -> resume(next_pull, next_state, done, abort, command) end}

      {outcome, {acc, final_state}} ->
        done.(final_state)
        {outcome, acc}
    end
  end

  defp identity(item), do: item
end

defmodule ExNative.Native.CollectableTargets do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def open_list(seed) do
    {[], &prepend/2, fn reversed -> seed ++ Enum.reverse(reversed) end, &ignore/1}
  end

  def open_map(seed) do
    {[], &append_pair/2, fn reversed -> merge_entries(seed, reversed) end, &ignore/1}
  end

  def open_set(%MapSet{map: seed}) do
    {[], fn reversed, item -> prepend(reversed, {item, []}) end,
      fn reversed -> %MapSet{map: merge_entries(seed, reversed)} end, &ignore/1}
  end

  def open_custom({seed, callback}) do
    {seed, fn state, item -> callback.(state, {:cont, item}) end,
      fn state -> callback.(state, :done) end, fn state -> callback.(state, :halt) end}
  end

  defp prepend(reversed, item), do: :exnative_bif.collectable_prepend(item, reversed)
  defp append_pair(reversed, {_, _} = entry), do: prepend(reversed, entry)
  defp append_pair(_reversed, other), do: invalid("collecting into a map requires {key, value} tuples, got: ", other)
  defp ignore(_state), do: :ok
  defp identity(state), do: state

  defp merge_entries(seed, reversed) do
    incoming = :maps.from_list(Enum.reverse(reversed))
    Map.merge(seed, incoming)
  end

  def open_bits(seed) do
    label = case is_binary(seed) do
      true -> "collecting into a binary requires a bitstring, got: "
      false -> "collecting into a bitstring requires a bitstring, got: "
    end

    append = fn
      bits, item when is_bitstring(item) -> <<bits::bitstring, item::bitstring>>
      _, other -> invalid(label, other)
    end
    {seed, append, &identity/1, &ignore/1}
  end

  defp invalid(label, term), do: :erlang.error(ArgumentError.exception(label <> inspect(term)))
end
