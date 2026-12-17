defmodule Independent.Handlers do
  def main do
    [mode] = System.argv()

    try do
      attempt(mode)
    rescue
      ArithmeticError -> IO.puts("rescued")
    catch
      :throw, message when is_binary(message) -> IO.puts(message)
      :exit, :stop -> IO.puts("stopped")
    else
      5 -> IO.puts("returned")
    after
      IO.puts("cleanup")
    end
  end

  defp attempt("throw"), do: throw("thrown")
  defp attempt("exit"), do: exit(:stop)
  defp attempt(mode), do: div(10, if(mode == "error", do: 0, else: 2))
end
