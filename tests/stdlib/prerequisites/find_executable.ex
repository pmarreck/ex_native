defmodule NativeFindExecutableContract do
  def main do
    for {name, search} <- [
          {chars("tool"), chars("first:second")},
          {chars("tool"), chars("first")},
          {chars("tool"), chars("")},
          {chars("tool"), chars("first:")},
          {chars("tool"), chars(":second")},
          {chars("tool"), chars("::")},
          {chars("tool"), chars("\"quoted path\"")},
          {chars("tool"), chars("quoted path\"")},
          {chars("tool"), chars("\"quoted path")},
          {chars("café"), chars("\"quoted path\"")},
          {chars("sub/program"), chars("./first/.")},
          {chars("link"), chars("first")},
          {chars("folder"), chars("first")},
          {chars("./tool"), chars("second")},
          {chars(""), chars("second")},
          {chars("/"), chars("first")},
          {chars("tool"), [0xD800 | chars(":second")]},
          {chars("tool"), [?", 0xD800, ?" | chars(":second")]},
          {[?t, 0, ?l], chars("second")},
          {[0xD800], chars("second")},
          {[-1], chars("second")},
          {[0x110000], chars("second")},
          {[1_000_000_000_000_000_000_000_000], chars("second")}
        ] do
      IO.inspect(:os.find_executable(name, search))
    end

    for name <- ["tool", "link", "café", "folder", "missing", "tool\0", <<99, 255>>] do
      IO.inspect(system_find(name))
    end

    IO.inspect(:os.find_executable(chars("tool")))
    IO.inspect(:os.find_executable([]))
  end

  defp system_find(program) do
    System.find_executable(program)
  rescue
    UnicodeConversionError -> :invalid_encoding
    error in ArgumentError -> Exception.message(error)
  end
  defp chars(text), do: String.to_charlist(text)
end
