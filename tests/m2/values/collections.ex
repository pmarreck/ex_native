defmodule TypedCollections do
  def main do
    IO.puts(tuple_size({}))
    IO.puts(tuple_size({"only"}))
    IO.puts(elem({:ok, "payload", 25}, 1))
    IO.puts(elem(List.first([{:ok, 42}, {:error, "bad"}], {:fallback, "none"}), 1))
    IO.puts(elem(List.first([], {:fallback, "none"}), 1))
    IO.puts(List.first([], :missing))
    IO.puts(List.first(["first", 9], mark_default()))
    IO.puts(List.first([]))
    IO.puts(List.first(System.argv(), "no arguments"))
    IO.puts(length(["first", 9, :other]))
    IO.puts(length([]))
    IO.puts(length(System.argv()))
  end

  defp mark_default do
    IO.puts("evaluate default")
    :fallback
  end
end
