defmodule NativeDetail do
  defstruct z: 1, a: 2
end

defmodule NativeCase do
  def main do
    IO.puts(select(subject(), "pin"))
    IO.puts(guarded(0))
    IO.puts(guarded(1))
    IO.puts(guarded(-1))
    IO.puts(tuple_match({:tag, "pin", "value"}, "pin"))
    IO.puts(tuple_match({:tag, "repeat", "repeat"}, "pin"))
    IO.puts(tuple_match({:tag, "left", "right"}, "pin"))
    IO.puts(signed_zero(-0.0))
    IO.puts(signed_zero(0.0))
  end

  def missing do
    IO.puts("before")

    case identity(:miss) do
      :hit -> "unexpected"
    end
  end

  def segment do
    case identity("A") do
      <<byte::8>> -> IO.puts(byte)
    end
  end

  def compound_failure do
    IO.puts("before")

    case identity({:received, ["text", <<0, 255>>, 4096], [97, 98]}) do
      {:wanted, _, _} -> "unexpected"
    end
  end

  def map_failure do
    IO.puts("before")

    value =
      case List.first(System.argv(), "struct") do
        "keys" -> %{1.0 => :one, -20 => :neg, -12.5 => :other, 10 => :ten, "key" => :end}
        "tuples" -> %{{:a, 1.0} => :f, {:a, 1} => :i, {:b} => :s, "z" => :b}
        "empty" -> %{}
        _ -> %{a: %NativeDetail{}, "bad key": 10}
      end

    case identity(value) do
      %{missing: :wanted} -> "unexpected"
    end
  end

  def composite_key do
    key = {List.first(System.argv(), :key), :suffix}
    case %{value: 1} do
      %{^key => value} -> IO.puts(value)
      _ -> IO.puts("absent")
    end

    case %{{:key, :suffix} => 2, {"key", :suffix} => 3} do
      %{^key => value} -> IO.puts(value)
      _ -> IO.puts("absent")
    end
  end

  def unsupported_key do
    key = %{compound: 1}
    case %{value: 1} do
      %{^key => value} -> IO.puts(value)
      _ -> IO.puts("absent")
    end
  end

  defp subject do
    IO.puts("subject")
    List.first(System.argv(), :empty)
  end

  defp select(value, expected) do
    case value do
      "literal" -> "matched binary literal"
      ^expected -> "matched pin"
      :empty -> "empty"
      word when word === "guard" -> "guarded"
      word -> word
    end
  end

  defp guarded(value) do
    case value do
      number when div(1, number) > 0 -> "positive"
      0 -> "zero"
      _ -> "guard fallthrough"
    end
  end

  defp tuple_match(value, expected) do
    case value do
      {:tag, ^expected, tail} -> tail
      {:tag, key, key} -> "repeated variable"
      {:tag, _, _} -> "tuple fallthrough"
    end
  end

  defp signed_zero(value) do
    case value do
      -0.0 -> "negative zero"
      +0.0 -> "positive zero"
      _ -> "nonzero"
    end
  end

  defp identity(value), do: value
end
