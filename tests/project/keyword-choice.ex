defmodule PickFirst do
  def validate(value), do: {:first, value}
end

defmodule PickLast do
  def validate(value), do: {:last, value}
end

defmodule KeywordChoice do
  def main do
    first = Keyword.get([key: PickFirst, key: later()], :key, default())
    IO.inspect(first.validate(:selected))
    last = Keyword.get([other: PickFirst, key: PickLast, key: PickFirst], :key)
    IO.inspect(last.validate(:selected))
    IO.inspect(Keyword.get([key: :yes], :missing, :fallback))
  end

  defp default do
    IO.puts("default")
    true
  end

  defp later do
    IO.puts("later")
    false
  end
end
