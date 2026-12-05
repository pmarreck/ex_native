defmodule NativePathChardataContract do
  def main do
    check(:binary, "/leaf")
    check(:empty, [])
    check(:charlist_root, [47])
    check(:nested_root, [[47]])
    check(:root_then_empty_list, [47, []])
    check(:empty_lists_first, [[], [[47]], [97]])
    check(:binary_cell, ["/leaf"])
    check(:empty_binary_first, ["", [47], "leaf"])
    check(:slash_then_binary, [47, "leaf"])
    check(:backslash, [92, "leaf"])
    check(:mixed_slashes, [[47], [92], "leaf"])
    check(:charlist_drive, [67, [58], [47, 97]])
    check(:binary_colon, [67, ":", [47, 97]])
    check(:binary_letter, ["é", 58, [47, 97]])
    check(:nonascii_drive, [233, [58], [47, 97]])
    check(:digit_drive, [55, 58, 47, 97])
    check(:unicode, ["café/", [26085, 26412]])
    check(:split_utf8, [47, <<195>>, <<169>>])
    check(:improper, [47 | "leaf"])
    check(:improper_after_empty, [[] | "/leaf"])
    check(:improper_empty, [47 | ""])
    check(:improper_slashes, [47, 47 | ""])
    check(:improper_invalid_tail, [47 | <<255>>])
    check(:improper_inside, [[47 | "/"]])
    check(:improper_after_letter, [97, [47 | "/"]])
    check(:invalid_binary, [47, <<255>>])
    check(:invalid_codepoint, [47, 1_114_112])
    check(:invalid_large_codepoint, [47, 10_000_000_000_000_000_000])
    check(:invalid_element, [47, :bad])

    selected = case System.argv() do
      [] -> [[47], "leaf"]
      _ -> "/leaf"
    end

    check(:runtime_union, selected)
    IO.inspect({:one_path, Path.join([["base", [47], "leaf/"]])})
    IO.inspect({:left_list, capture(fn -> Path.join([["base"], [47]], "leaf") end)})
    IO.inspect({:left_improper, capture(fn -> Path.join([98 | "ase/"], [[47], "leaf"]) end)})
    IO.inspect({:empty_left, capture(fn -> Path.join([], ["/leaf"]) end)})
    IO.inspect({:root_left, capture(fn -> Path.join("/", [47, "leaf"]) end)})
    IO.puts("complete")
  end

  def bare do
    :relative = Path.type(["/leaf"])
    :ok
  end

  defp check(label, path) do
    IO.inspect({label, :type, capture(fn -> Path.type(path) end)})
    IO.inspect({label, :relative, capture(fn -> Path.relative(path) end)})
    IO.inspect({label, :join, capture(fn -> Path.join("base/", path) end)})
    IO.inspect({label, :join_many, capture(fn -> Path.join(["base/", path, "tail"]) end)})
  end

  defp capture(fun) do
    {:ok, fun.()}
  rescue
    ArgumentError -> {:error, :argument}
    UnicodeConversionError -> {:error, :unicode}
    FunctionClauseError -> {:error, :function_clause}
  end
end
