defmodule Independent.Raise do
  def main do
    [mode] = System.argv()

    try do
      fail(mode)
    rescue
      error in RuntimeError -> IO.puts(Exception.message(error))
    end
  end

  defp fail("default"), do: raise(RuntimeError)
  defp fail("named"), do: raise(RuntimeError, message: "named message")
  defp fail("literal"), do: raise("literal message")
  defp fail(message), do: raise(message)
end
