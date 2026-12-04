defmodule NativeStringRangeSliceContract do
  def main do
    for text <- ["", "abcdef", "a\u0300é👩‍🔬🇧🇪z", <<97, 255, 98, 254, 99>>, <<225, 158, 128, 225, 158, 185, 225>>] do
      for {first, last, step} <- [
        {0, -1, 1}, {1, 2, 1}, {2, 1, 1}, {1, -2, 1}, {-3, 1, 1},
        {-2, -1, 1}, {-100, 2, 1}, {1, -100, 1}, {-100, -100, 1},
        {0, -1, 2}, {0, -2, 2}, {1, -1, 2}, {1, -2, 2}, {-3, -1, 2},
        {1, 5, 3}, {4, 1, -1}, {2, -1, -1}, {0, 2, -1}, {3, 0, -2},
        {0, 4, 0}, {1, 100, 1}, {-1267650600228229401496703205376, 2, 1},
        {0, 6, 1267650600228229401496703205376}
      ] do
        output(text, %Range{first: first, last: last, step: step})
      end
    end
  end

  def legacy do
    output("abcdef", %{__struct__: Range, first: 0, last: 1})
    output("abcdef", %{__struct__: Range, first: 1, last: -2})
  end

  defp output(text, range) do
    IO.inspect(String.slice(text, range))
  rescue
    error in ArgumentError -> IO.inspect({:argument_error, Exception.message(error)})
  end
end
