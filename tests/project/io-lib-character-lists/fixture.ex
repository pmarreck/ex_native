defmodule NativeErlangCharacterLists do
  def main do
    scan(-1, {false, false, false, false, false})
    IO.inspect(check([]))
    IO.inspect(check([?a, 255, ?z]))
    IO.inspect(check([?a, 0x1FFFE, ?z]))
    IO.inspect(check([[], [?a, [255]], []]))
    IO.inspect(check([[], [?a, [0x10FFFF]], []]))
    IO.inspect(check([?a, [0xD800]]))
    IO.inspect(check([?a, [[?b | :improper]]]))
    IO.inspect(check([?a | "tail"]))
    IO.inspect(check([?a, "binary"]))
    IO.inspect(check([?a, 1.0]))
    IO.inspect(check([?a, 0x200000000000000000]))
    IO.inspect(check(:not_a_list))
    IO.puts("completed")
  end

  defp scan(0x110002, _previous), do: :ok

  defp scan(point, previous) do
    current = check([point])
    case current === previous do
      true -> :ok
      false -> IO.inspect({point, current})
    end
    scan(point + 1, current)
  end

  defp check(value) do
    {
      :io_lib.char_list(value),
      :io_lib.latin1_char_list(value),
      :io_lib.deep_char_list(value),
      :io_lib.deep_latin1_char_list(value),
      :io_lib.deep_unicode_char_list(value)
    }
  end
end
