defmodule NativeUnicodeImproperCodepointContract do
  def main do
    for head <- ["", "az", "é", "🧪", <<0xFF>>, <<0xE2, 0x82>>, 97, 0xD800, -1, 0x110000],
        tail <- ["", "z", "éq", "🧪", <<0xFF>>, <<0xAC, ?z>>, <<0xC3>>, <<0x80>>] do
      observe([head | tail])
      observe(["", head | tail])
      observe([head, "b", 123 | tail])
    end

    observe([1_180_591_620_717_411_303_424 | "z"])
    observe([0x10FFFF | "z"])
    observe(List.duplicate("", 4) ++ "πz")
    observe(List.duplicate(0x0301, 4) ++ "πz")
  end

  defp observe(value) do
    IO.inspect(:unicode_util.cp(value), charlists: :as_lists, binaries: :as_binaries)
  rescue
    error in FunctionClauseError -> IO.puts(Exception.message(error))
  end
end
