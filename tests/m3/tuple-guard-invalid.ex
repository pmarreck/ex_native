defmodule NativeTupleInvalidGuard do
  def main do
    [mode] = System.argv()

    value =
      case mode do
        "two" -> {"a", "b"}
        "three" -> {"a", "b", "c"}
        _ -> %{a: 1, b: 2}
      end

    case value do
      item when not (tuple_size(item) == 2) -> IO.puts(inspect(item))
      _ -> IO.puts("fallback")
    end

    case value do
      item when tuple_size(item) > 2 or is_map(item) -> IO.puts("first branch")
      item when is_map(item) or tuple_size(item) > 2 -> IO.puts("second branch")
      _ -> IO.puts("no branch")
    end
  end
end
