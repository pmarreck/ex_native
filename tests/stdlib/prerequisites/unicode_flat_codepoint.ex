defmodule NativeUnicodeFlatCodepointContract do
  def main do
    IO.inspect(:unicode_util.cp([]))
    IO.inspect(:unicode_util.cp([97, 98, 99]))
    IO.inspect(:unicode_util.cp([1, -1, 0x110000]))
    IO.inspect(:unicode_util.cp([0xD800]))
    IO.inspect(:unicode_util.cp(["a"]))
    IO.inspect(:unicode_util.cp(["", "", "éa"]))
    IO.inspect(:unicode_util.cp(["", "a", ""]))
    IO.inspect(:unicode_util.cp(["a", "b"]))
    IO.inspect(:unicode_util.cp([65, "", "b", 100]))
    IO.inspect(:unicode_util.cp(["", 65, "b", 100]))
    IO.inspect(:unicode_util.cp(["a", -1]))
    IO.inspect(:unicode_util.cp([<<255>>]))
    IO.inspect(:unicode_util.cp(["", <<255>>, 97]))
    IO.inspect(:unicode_util.cp([<<195>>, <<169>>]))
    IO.inspect(:unicode_util.cp(["", ""]))
    IO.inspect(:unicode_util.cp(System.argv()))
    print_error(fn -> :unicode_util.cp([-1]) end)
    print_error(fn -> :unicode_util.cp([-1, 97]) end)
    print_error(fn -> :unicode_util.cp(["", -1]) end)
    print_error(fn -> :unicode_util.cp([0x110000]) end)
    print_error(fn -> :unicode_util.cp([123456789012345678901234567890]) end)
    :ok
  end

  def bare do
    :unicode_util.cp([-1])
  end

  defp print_error(function) do
    IO.inspect(function.())
  rescue
    error in FunctionClauseError -> IO.puts(Exception.message(error))
  end
end
