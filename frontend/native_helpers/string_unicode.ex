Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.StringUnicode do
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  @moduledoc false

  def normalize(binary, form)
      when is_binary(binary) and
             (form === :nfc or form === :nfd or form === :nfkc or form === :nfkd) do
    case normalized(binary, form) do
      text when is_binary(text) -> text
      {:error, prefix, rest} -> finish(rest, form, [prefix])
    end
  end

  def equivalent?(first, second) when is_binary(first) and is_binary(second) do
    normalize(first, :nfd) == normalize(second, :nfd)
  end

  def count(binary, pattern) do
    case pattern do
      [] ->
        0

      "" ->
        1 + String.length(binary)

      %Regex{} = regex ->
        length(Regex.scan(regex, binary, return: :index))

      needles ->
        length(:binary.matches(binary, needles))
    end
  end

  # A malformed byte separates normalization runs and remains in the final
  # binary. Keep the chunks in reverse order and join them once.
  @spec finish(binary(), atom(), [binary()]) :: binary()
  defp finish(<<byte, rest::binary>>, form, chunks) do
    case normalized(rest, form) do
      text when is_binary(text) ->
        IO.iodata_to_binary(:lists.reverse([text, <<byte>> | chunks]))

      {:error, prefix, remaining} ->
        finish(remaining, form, [prefix, <<byte>> | chunks])
    end
  end

  defp normalized(binary, :nfc), do: :unicode.characters_to_nfc_binary(binary)
  defp normalized(binary, :nfd), do: :unicode.characters_to_nfd_binary(binary)
  defp normalized(binary, :nfkc), do: :unicode.characters_to_nfkc_binary(binary)
  defp normalized(binary, :nfkd), do: :unicode.characters_to_nfkd_binary(binary)
end
