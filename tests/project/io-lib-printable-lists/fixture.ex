defmodule NativePrintableLists do
  def main do
    scan(-1, {false, false})
    IO.inspect(check([]))
    IO.inspect(check([?a, 0x1F600, ?z]))
    IO.inspect(check([?a, ?\e, ?\t, ?\n, 255]))
    IO.inspect(check([?a, 8.0, ?z]))
    IO.inspect(check([?a, :not_a_codepoint, ?z]))
    IO.inspect(check([?a, [98], ?z]))
    IO.inspect(check([?a | "tail"]))
    IO.inspect(check([?a | :improper]))
    IO.inspect(check([68, 0x200000000000000000]))
    IO.inspect(check("abc"))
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

  defp check(value), do: {:io_lib.printable_unicode_list(value), :io_lib.printable_latin1_list(value)}
end
