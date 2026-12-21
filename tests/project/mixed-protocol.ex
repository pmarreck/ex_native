defmodule MixedProtocol do
  def run do
    for mode <- [:explicit, :take, :list, :count, :member, :slice, :reduce] do
      IO.inspect({mode, check(mode)})
      IO.inspect(caught(mode))
    end
    :ok
  end

  defp stream do
    Stream.resource(
      fn -> 0 end,
      fn n -> {:invalid, n + 1} end,
      fn n -> IO.inspect({:cleanup, n}) end
    )
  end

  defp fail(mode) do
    case mode do
      :explicit ->
        :erlang.error(%Protocol.UndefinedError{protocol: String.Chars, value: 42, description: "detail"})
      :take -> Enum.take(stream(), 1)
      :list -> Enum.to_list(stream())
      :count -> Enumerable.count(:items)
      :member -> Enumerable.member?(1, :item)
      :slice -> Enumerable.slice("a string")
      _ -> Enumerable.reduce(:other, {:cont, 0}, fn _, n -> {:cont, n + 1} end)
    end
  end

  defp caught(mode) do
    fail(mode)
  catch
    :error, %Protocol.UndefinedError{protocol: p, description: d, value: v} -> {:caught, p, d, v}
    :error, other -> {:unexpected, other}
  end

  defp check(mode) do
    fail(mode)
  rescue
    ErlangError -> :unexpected
    e in Protocol.UndefinedError -> {e.protocol, e.value, e.description, Exception.message(e)}
  end
end
