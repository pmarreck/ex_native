defmodule NativeProtocolSequence do
  defstruct [:source]
end

defmodule NativeProtocolBridge do
  def forward(source, state, reducer) do
    IO.puts("forward")
    finish(source, state, reducer)
  end

  defp finish(source, state, reducer) do
    try do
      Enumerable.reduce(source, state, reducer)
    after
      IO.puts("cleanup")
    end
  end
end

defimpl Enumerable, for: NativeProtocolSequence do
  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}

  def reduce(%NativeProtocolSequence{source: source}, state, reducer) do
    IO.puts("protocol")
    NativeProtocolBridge.forward(source, state, reducer)
  end
end

defmodule NativeProtocolDelegate do
  def main do
    [mode] = System.argv()

    source =
      case mode do
        "range" -> 3..1//-1
        "empty" -> []
        _ -> [2, 4]
      end

    try do
      result =
        Enum.reduce(%NativeProtocolSequence{source: source}, 0, fn item, total ->
          IO.puts(item)
          if mode == "error", do: raise("reducer failed")
          total + item
        end)

      IO.inspect(result)
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end
  end

  def unsupported do
    IO.inspect(Enum.map(%NativeProtocolSequence{source: :invalid}, & &1))
  end
end
