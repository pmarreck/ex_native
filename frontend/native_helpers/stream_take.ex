Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.StreamTake do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def build(enumerable, amount) when is_integer(amount) and amount < 0 do
    fn command, reducer ->
      {_status, items} =
        Enumerable.reduce(enumerable, {:cont, []}, fn item, items -> {:cont, [item | items]} end)

      Enumerable.reduce(last_items(items, -amount, []), command, reducer)
    end
  end

  def build(enumerable, amount) when is_integer(amount),
    do: :exnative_bif.stream_take_forward(enumerable, amount)

  defp last_items(_input, 0, output), do: output
  defp last_items([], _remaining, output), do: output

  defp last_items([item | rest], remaining, output),
    do: last_items(rest, remaining - 1, [item | output])
end
