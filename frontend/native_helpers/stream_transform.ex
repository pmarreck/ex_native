Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.StreamTransform do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def transform(source, initial, step) when is_function(step, 2),
    do: transform(source, fn -> initial end, step, &nothing_left/1, &ignore/1)

  def transform(source, start, step, finish)
      when is_function(start, 0) and is_function(step, 2) and is_function(finish, 1),
      do: transform(source, start, step, &nothing_left/1, finish)

  def transform(source, start, step, last, finish)
      when is_function(start, 0) and is_function(step, 2) and is_function(last, 1) and is_function(finish, 1) do
    fn command, reducer ->
      state = start.()
      outer(pull(source), command, state, {step, last, finish, reducer})
    end
  end

  def flat_map(source, mapper) when is_function(mapper, 1),
    do: transform(source, nil, fn item, state -> {mapper.(item), state} end)

  def concat(sources), do: flat_map(sources, fn source -> source end)
  def concat(left, right), do: concat([left, right])

  def intersperse(source, separator) do
    transform(source, true, fn
      item, true -> {[item], false}
      item, false -> {[separator, item], false}
    end)
  end

  defp nothing_left(state), do: {[], state}
  defp ignore(_state), do: :ok

  defp pull(source), do: fn command -> Enumerable.reduce(source, command, &one_item/2) end
  defp one_item(item, _acc), do: {:suspend, {:item, item}}
  defp no_source(command), do: Enumerable.reduce([], command, &one_item/2)

  defp outer(parent, {:suspend, acc}, state, callbacks),
    do: {:suspended, acc, fn command -> outer(parent, command, state, callbacks) end}

  defp outer(parent, {:halt, acc}, state, {_step, _last, finish, _reducer}),
    do: end_sources(parent, state, finish, acc)

  defp outer(parent, {:cont, acc}, state, {step, last, finish, reducer} = callbacks) do
    result = :exnative_bif.on_error(fn -> parent.({:cont, nil}) end, fn -> finish.(state) end)
    case result do
      {:suspended, {:item, item}, next_parent} ->
        result = :exnative_bif.on_error(fn -> step.(item, state) end, fn -> end_sources(next_parent, state, finish, acc) end)
        case result do
          {:halt, updated} -> end_sources(next_parent, updated, finish, acc)
          {source, updated} -> inner(pull(source), next_parent, {:cont, acc}, updated, callbacks)
        end

      {_status, _unused} ->
        result = :exnative_bif.on_error(fn -> last.(state) end, fn -> finish.(state) end)
        case result do
          {:halt, updated} -> finish.(updated); {:halted, acc}
          {source, updated} -> inner(pull(source), &no_source/1, {:cont, acc}, updated, {step, &nothing_left/1, finish, reducer}, :final)
        end
    end
  end

  defp inner(child, parent, command, state, callbacks), do: inner(child, parent, command, state, callbacks, :more)

  defp inner(child, parent, {:suspend, acc}, state, callbacks, phase),
    do: {:suspended, acc, fn command -> inner(child, parent, command, state, callbacks, phase) end}

  defp inner(child, parent, {:halt, acc}, state, {_step, _last, finish, _reducer}, _phase),
    do: end_children(child, parent, state, finish, acc)

  defp inner(child, parent, {:cont, acc}, state, {_step, _last, finish, reducer} = callbacks, phase) do
    result = :exnative_bif.on_error(fn -> child.({:cont, nil}) end, fn -> end_sources(parent, state, finish, acc) end)
    case result do
      {:suspended, {:item, item}, next_child} ->
        command = :exnative_bif.on_error(fn -> reducer.(item, acc) end, fn -> end_children(next_child, parent, state, finish, acc) end)
        inner(next_child, parent, command, state, callbacks, phase)

      {_status, _unused} ->
        case phase do
          :final -> finish.(state); {:halted, acc}
          :more -> outer(parent, {:cont, acc}, state, callbacks)
        end
    end
  end

  defp end_children(child, parent, state, finish, acc) do
    :exnative_bif.on_error(fn -> child.({:halt, nil}) end, fn -> end_sources(parent, state, finish, acc) end)
    end_sources(parent, state, finish, acc)
  end

  defp end_sources(parent, state, finish, acc) do
    :exnative_bif.on_error(fn -> parent.({:halt, nil}) end, fn -> finish.(state) end)
    finish.(state)
    {:halted, acc}
  end
end
