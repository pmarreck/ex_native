defmodule ExNative.Std.BadArityError do
  @moduledoc false

  # Match the diagnostics in tests/m3/check.sh for both direct and
  # applied calls. Each supplied argument has its own inspection context.
  def message(%{function: target, args: supplied}) do
    {:arity, expected} = :erlang.fun_info(target, :arity)

    description =
      case length(supplied) do
        0 -> "no arguments"
        1 -> ["1 argument (", inspect(hd(supplied)), ")"]
        n -> [Integer.to_string(n), " arguments (", Enum.map_join(supplied, ", ", &inspect/1), ")"]
      end

    :erlang.iolist_to_binary([
      inspect(target),
      " with arity ",
      Integer.to_string(expected),
      " called with ",
      description
    ])
  end
end
