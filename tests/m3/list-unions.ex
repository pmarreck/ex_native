defmodule NativeListUnions do
  def main do
    argv = System.argv()
    value = case List.first(argv, :none) do
      :none -> [3, 4]
      "bytes" -> ["tag", "rest"]
      "argv" -> argv
      "empty" -> []
      "repeat" -> [7, 7]
      _ -> :not_a_list
    end

    case value do
      [item, item] ->
        IO.puts("repeated pair")
      [head | tail] ->
        IO.puts(head)
        IO.puts(length(tail))

        case tail do
          [] -> IO.puts("empty remainder")
          [item] -> IO.puts(item)
          _ -> IO.puts("long remainder")
        end
      [] -> IO.puts("empty")
      _ -> IO.puts("not a list")
    end
  end
end
