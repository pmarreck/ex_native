defmodule NativeScanLiteralEof do
  def callback(state, :eof), do: {:done, state, :eof}
  def callback(state, chunk), do: {:more, :erlang.++(state, chunk)}

  def probe do
    :erlang.apply(__MODULE__, :callback, [{:waiting, [1]}, :eof])
  end

  def with_tail(state, tail) do
    :erlang.apply(__MODULE__, :callback, [state, :eof | tail])
  end

  def forward(state, value), do: callback(state, value)

  defp waiting({:waiting, value}), do: value
  defp waiting(other), do: :erlang.++(other, [])

  def main do
    IO.inspect(probe())
    IO.inspect(with_tail({:waiting, [3]}, []))
    IO.inspect(:erlang.apply(__MODULE__, :forward, [{:waiting, [5]}, :eof]))
    IO.inspect(waiting({:waiting, "saved"}))
    convert([])
    convert([1, <<2>>, [3]])
    convert([1 | <<2>>])
    convert(<<1>>)
    convert(127)
    convert([256])
    convert([<<1::1>>])
    convert([1 | :bad])
  end
  defp convert(value) do
    IO.inspect(:erlang.list_to_binary(value))
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end
end
