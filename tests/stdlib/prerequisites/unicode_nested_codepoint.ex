defmodule NativeNestedCodepointContract do
  def main do
    # No input has an improper tail. Reading the binary can still
    # produce one, even when the other alternative is a proper list.
    for input <- ["abc", [97, 98], <<255>>, []] do
      show(:unicode_util.cp(input))
    end

    samples = [
      "", "ab", "µz", "€z", "🦀z", "àz", "👩🏽‍💻z", "\r\nz",
      <<255, 97>>, <<226, 130, 97>>, <<240, 159, 166>>, <<224, 128, 128>>, <<237, 160, 128>>
    ]

    for bytes <- samples, offset <- %Range{first: 0, last: byte_size(bytes), step: 1} do
      <<first::binary-size(^offset), rest::binary>> = bytes
      show(:unicode_util.cp([[first], [[], [rest]]]))
      show(:unicode_util.cp([[first, rest], [], ["tail", "keep"]]))
      show(:unicode_util.cp([[[first, ""], rest], [97, 98], "tail"]))
    end

    show(:unicode_util.cp([[[65, 66, 67, 68, 69, 70]], [71, 72], "tail"]))
    show(failing([[[-1]], "tail"]))
    show(failing([[[0x110000]]]))
    show(:unicode_util.cp([[[0xD800]], "tail"]))
    show(:unicode_util.cp([[65], ["last"]]))
    show(:unicode_util.cp([[65], [[[66]], [[67]], [[68]], [[69]]]]))
    show(:unicode_util.cp([[65, 66], [[], ["tail"]]]))
    show(:unicode_util.cp([[[65, 66, 67]], [[0x110000]], "tail"]))
    :ok
  end

  defp failing(input) do
    :unicode_util.cp(input)
  rescue
    FunctionClauseError -> :function_clause
  end

  defp show(result), do: IO.puts(inspect(result, charlists: :as_lists, binaries: :as_binaries, limit: :infinity))
end
