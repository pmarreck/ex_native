defmodule NativeErlangBinaryToListContract do
  def main do
    all_bytes = for byte <- :lists.seq(0, 255), into: <<>>, do: <<byte>>
    <<_::3, unaligned::binary-size(2), _::5>> = <<1, 2, 3>>

    show(bytes(all_bytes))
    show(bytes(unaligned))
    show(bytes(<<>>))
    show(bytes(<<3::3>>))
    show(bytes(:not_binary))
    show(range(all_bytes, 1, 256))
    show(range(unaligned, 1, 2))

    bounds = [-1, 0, 1, 2, 3, 4, 340282366920938463463374607431768211456, 1.0, :invalid]

    for binary <- [<<>>, <<0, 255>>, <<97, 98, 99, 100>>, <<3::3>>, :not_binary],
        first <- bounds,
        last <- bounds do
      show(range(binary, first, last))
    end

    :ok
  end

  defp bytes(binary) do
    :erlang.binary_to_list(binary)
  catch
    :error, :badarg -> :badarg
  end

  defp range(binary, first, last) do
    :erlang.binary_to_list(binary, first, last)
  catch
    :error, :badarg -> :badarg
  end

  defp show(value), do: IO.inspect(value, charlists: :as_lists, limit: :infinity, width: :infinity)
end
