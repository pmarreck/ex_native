defmodule NativeCollectionOptions do
  def unique do
    values = for value <- [1, 1, 1.0, 0.0, -0.0, 0.0], uniq: true, do: observe(value)
    IO.puts(values === [1, 1.0, 0.0, -0.0])

    tuples = for item <- [2, 2, 3, 2], uniq: true, into: [], do: {:item, item}
    IO.puts(tuples === [{:item, 2}, {:item, 3}])

    nested = for left <- [4, 4, 9], uniq: true do
      for right <- [left, left], uniq: true, do: right
    end
    IO.puts(nested === [[4], [9]])

    <<1::1, slice::bitstring-size(3)>> = <<1::1, 5::3>>
    bits = for value <- [slice, <<5::3>>, <<6::3>>, <<5::4>>], uniq: true, do: value
    IO.puts(bits === [<<5::3>>, <<6::3>>, <<5::4>>])

    args = for _ <- [1, 2], uniq: true, do: System.argv()
    IO.puts(length(args))

    no_input = for _ <- [], uniq: true, do: observe(0)
    IO.puts(no_input === [])
    duplicates = for value <- [3, 3], uniq: false, do: value
    IO.puts(duplicates === [3, 3])
  end

  defp observe(value) do
    IO.puts("yielded")
    value
  end
end
