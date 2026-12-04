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

  def finish({:error, encoded, rest}), do: :erlang.error(build(encoded, rest, :invalid))

  def finish({:incomplete, encoded, rest}), do: :erlang.error(build(encoded, rest, :incomplete))

  def finish(result) when is_list(result), do: result
  def finish(result) when is_binary(result), do: result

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

defmodule ExNative.Native.ListUnicode do
  @moduledoc false

  def to_string(list) do
    converted =
      try do
        :unicode.characters_to_binary(list)
      rescue
        ArgumentError -> invalid_list(list, string_message())
      end

    ExNative.Native.UnicodeError.finish(converted)
  end

  def to_charlist(list) do
    converted =
      try do
        :unicode.characters_to_list(list)
      rescue
        ArgumentError -> invalid_list(list, charlist_message())
      end

    ExNative.Native.UnicodeError.finish(converted)
  end

  defp invalid_list(list, message) do
    message = :erlang.iolist_to_binary([message, "\n", inspect(list, charlists: :as_lists), "\n"])
    :erlang.error(%ArgumentError{message: message})
  end

  defp string_message do
    """
    cannot convert the given list to a string.

    To be converted to a string, a list must either be empty or only
    contain the following elements:

      * strings
      * integers representing Unicode code points
      * a list containing one of these three elements

    Please check the given list or call inspect/1 to get the list representation, got:
    """
  end

  defp charlist_message do
    """
    cannot convert the given list to a charlist.

    To be converted to a charlist, a list must contain only:

      * strings
      * integers representing Unicode code points
      * or a list containing one of these three elements

    Please check the given list or call inspect/1 to get the list representation, got:
    """
  end
end

defmodule ExNative.Native.StringCharlist do
  @moduledoc false

  def convert(binary), do: ExNative.Native.UnicodeError.finish(:unicode.characters_to_list(binary))
end
