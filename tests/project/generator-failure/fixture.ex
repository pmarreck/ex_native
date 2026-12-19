defmodule GeneratorFailure do
  defp fail(n) do
    IO.inspect(n)
    raise ArgumentError, "generator failed"
  end

  def run do
    try do
      for n <- [3], item <- fail(n), reduce: 0 do
        acc -> item + acc
      end
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    try do
      for n <- fail(:collection), into: IO.inspect([]), do: n
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    try do
      for n <- fail(:source), reduce: IO.inspect(0) do
        acc -> n + acc
      end
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    try do
      IO.inspect(for n <- [1, 2], item <- fail(n), do: item)
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
  end
end
