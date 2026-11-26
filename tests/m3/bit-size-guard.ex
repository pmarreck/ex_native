defmodule NativeBitSizeGuard do
  def main do
    [mode] = System.argv()

    value =
      case mode do
        "partial" -> <<5::3>>
        "binary" -> "abc"
        _ -> %{a: 1, b: 2}
      end

    case value do
      item when not (bit_size(item) == 24) -> IO.puts(inspect(item))
      _ -> IO.puts("fallback")
    end

    case value do
      item when 1 == byte_size(item) -> IO.puts(inspect(item))
      _ -> IO.puts("fallback")
    end

    case value do
      item when byte_size(item) > 1 or is_map(item) -> IO.puts("first branch")
      item when is_map(item) or 1 < byte_size(item) -> IO.puts("second branch")
      _ -> IO.puts("no branch")
    end
  end
end
