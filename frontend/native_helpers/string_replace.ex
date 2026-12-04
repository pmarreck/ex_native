Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.StringReplace do
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  @moduledoc false
  def replace(subject, pattern, replacement), do: replace(subject, pattern, replacement, [])

  def replace(subject, pattern, replacement, options)
      when is_binary(subject) and is_list(options) and
             (is_binary(replacement) or is_function(replacement, 1)) do
    replace_with(subject, pattern, replacement, options)
  end

  defp replace_with(subject, %Regex{} = pattern, replacement, options) do
    case Keyword.get(options, :global) do
      false -> Regex.replace(pattern, subject, replacement, global: false)
      _ -> Regex.replace(pattern, subject, replacement)
    end
  end

  defp replace_with(subject, [], _replacement, _options), do: subject
  defp replace_with(subject, "", "", _options), do: subject

  defp replace_with(subject, "", replacement, options) when is_binary(replacement) do
    case Keyword.get(options, :global, true) do
      false -> <<replacement::binary, subject::binary>>
      nil -> <<replacement::binary, subject::binary>>
      _ -> between_graphemes(String.graphemes(subject), replacement, [replacement])
    end
  end

  defp replace_with(subject, "", replacement, options) when is_function(replacement, 1) do
    leading = replacement.("")

    case Keyword.get(options, :global, true) do
      false -> :erlang.iolist_to_binary([leading | subject])
      nil -> :erlang.iolist_to_binary([leading | subject])
      _ -> replace_boundaries(subject, replacement, [leading])
    end
  end

  defp replace_with(subject, pattern, replacement, options) do
    case Keyword.get(options, :insert_replaced) do
      insert when insert === nil or insert === false ->
        hits = match_positions(subject, pattern, Keyword.get(options, :global, true))
        ExNative.Native.ErlangBinary.replace_matches(subject, hits, replacement)

      insert ->
        IO.puts(
          :stderr,
          "warning: String.replace/4 with :insert_replaced option is deprecated. Please use :binary.replace/4 instead or pass an anonymous function as replacement"
        )

        case Keyword.get(options, :global) do
          false -> :binary.replace(subject, pattern, replacement, [{:insert_replaced, insert}])
          _ -> :binary.replace(subject, pattern, replacement, [:global, {:insert_replaced, insert}])
        end
    end
  end

  defp match_positions(subject, pattern, nil), do: match_positions(subject, pattern, false)

  defp match_positions(subject, pattern, false) do
    case :binary.match(subject, pattern) do
      :nomatch -> []
      position -> [position]
    end
  end

  defp match_positions(subject, pattern, _global), do: :binary.matches(subject, pattern)

  defp between_graphemes([], _replacement, reversed),
    do: :erlang.iolist_to_binary(:lists.reverse(reversed))

  defp between_graphemes([grapheme | rest], replacement, reversed),
    do: between_graphemes(rest, replacement, [replacement, grapheme | reversed])

  defp replace_boundaries("", _replacement, pending),
    do: :unicode.characters_to_binary(:lists.reverse(pending))

  defp replace_boundaries(subject, replacement, pending) do
    case :unicode_util.gc(subject) do
      [] -> :unicode.characters_to_binary(:lists.reverse(pending))

      [grapheme | rest] when is_binary(rest) ->
        replace_boundaries(rest, replacement, [replacement.(""), grapheme | pending])

      {:error, <<byte, rest::binary>>} ->
        segment = :unicode.characters_to_binary(:lists.reverse(pending))
        remaining = replace_boundaries(rest, replacement, [replacement.("")])
        <<segment::binary, byte, remaining::binary>>
    end
  end

end
