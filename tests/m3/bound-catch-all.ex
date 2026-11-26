defmodule NativeBoundCatchAll do
  def main do
    mode = List.first(System.argv(), "ordinary")

    try do
      attempt(mode)
    rescue
      exception ->
        IO.inspect(exception)
        IO.puts(Exception.message(exception))
    catch
      :throw, :notice -> IO.puts("caught notice")
    else
      "ordinary" -> IO.puts("returned")
    after
      IO.puts("cleanup")
    end
  end

  def unknown do
    value = List.first(System.argv(), "bad")

    try do
      IO.inspect(length(value))
    rescue
      exception -> IO.inspect(exception)
    end
  end

  def ordered do
    mode = List.first(System.argv(), "ordinary")

    try do
      attempt(mode)
    rescue
      RuntimeError ->
        IO.puts("preceding rescue")

      exception ->
        render = fn -> Exception.message(exception) end
        IO.puts(render.())
    after
      IO.puts("ordered cleanup")
    end
  end

  def without_error do
    try do
      {:ok, "returned"}
    rescue
      exception -> IO.inspect(exception)
    else
      {:ok, result} -> IO.puts(result)
    end
  end

  defp attempt(mode) do
    case mode do
      "runtime" -> raise "runtime café"
      "argument" -> raise ArgumentError, "argument café"
      "throw" -> throw(:notice)
      _ -> "ordinary"
    end
  end
end
