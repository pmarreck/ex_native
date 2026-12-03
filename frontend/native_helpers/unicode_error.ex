Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.UnicodeError do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]
  @moduledoc false

  def exception(options) do
    encoded = fetch!(options, :encoded)
    rest = fetch!(options, :rest)
    kind = fetch!(options, :kind)
    build(encoded, rest, kind)
  end

  defp fetch!(options, key) do
    case :lists.keyfind(key, 1, options) do
      {^key, value} -> value
      false -> :erlang.error(%KeyError{key: key, term: options, message: nil})
    end
  end

  defp build(encoded, rest, kind) when is_atom(kind) do
    message = :erlang.iolist_to_binary([Atom.to_string(kind), " ", detail(rest)])
    %UnicodeConversionError{encoded: encoded, message: message}
  end

  defp detail(rest) when is_binary(rest),
    do: :erlang.iolist_to_binary(["encoding starting at ", inspect(rest)])

  defp detail(rest) when is_integer(rest),
    do: :erlang.iolist_to_binary(["code point ", Integer.to_string(rest)])

  defp detail(rest) when is_list(rest) and rest !== [], do: detail(hd(rest))
end

defmodule ExNative.Std.UnicodeConversionError do
  @moduledoc false

  def message(%UnicodeConversionError{message: message}), do: message
end
