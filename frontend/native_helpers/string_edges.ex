Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.String do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @moduledoc false

  def replace_leading(text, match, replacement)
      when is_binary(text) and is_binary(match) and is_binary(replacement) do
    remaining = String.trim_leading(text, match)
    replace_trimmed(text, remaining, match, replacement, :leading)
  end

  def replace_trailing(text, match, replacement)
      when is_binary(text) and is_binary(match) and is_binary(replacement) do
    remaining = String.trim_trailing(text, match)
    replace_trimmed(text, remaining, match, replacement, :trailing)
  end

  def replace_suffix(text, match, replacement)
      when is_binary(text) and is_binary(match) and is_binary(replacement) do
    case String.ends_with?(text, match) do
      true ->
        part = :erlang.binary_part(text, 0, byte_size(text) - byte_size(match))
        <<part::binary, replacement::binary>>

      false ->
        text
    end
  end

  defp replace_trimmed(text, remaining, match, replacement, side) do
    case byte_size(text) - byte_size(remaining) do
      0 ->
        text

      removed ->
        repeated = :binary.copy(replacement, div(removed, byte_size(match)))

        case side do
          :leading -> <<repeated::binary, remaining::binary>>
          :trailing -> <<remaining::binary, repeated::binary>>
        end
    end
  end
end
