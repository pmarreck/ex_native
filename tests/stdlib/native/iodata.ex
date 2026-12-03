defmodule NativeIodataContract do
  def main do
    check([])
    check(<<>>)
    check("µ🦀")
    check(<<0, 255, 129>>)
    check([65, 0, 255, 128])
    check([65, [], ["µ", [255, <<0>>]], 66])
    check([42 | <<255>>])
    check([1, [2 | <<3, 4>>] | <<5, 6>>])
    check(shifted(<<1::1, 0, 255, 33>>))
    check(nested(512))
    check(7)
    check(:bad)
    check([256])
    check([-1])
    check([1208925819614629174706176])
    check([1 | 255])
    check([1, [2] | :invalid])
    check([<<1::1>>])
    check([65, {:invalid}])

    megabyte = :binary.copy(<<255>>, 1_048_576)
    shared = List.duplicate(megabyte, 4097)
    IO.inspect(:erlang.iolist_size(shared) === 4097 * 1_048_576)
    IO.inspect(IO.iodata_length(shared) === 4097 * 1_048_576)

    for choice <- [:bytes, :invalid] do
      tail = case choice do
        :bytes -> <<0, 0xFF>>
        :invalid -> :invalid
      end
      check([65, [255] | tail])
    end
  end

  defp check(value) do
    attempt(fn -> :erlang.iolist_to_binary(value) end)
    attempt(fn -> :erlang.iolist_size(value) end)
    attempt(fn -> IO.iodata_to_binary(value) end)
    attempt(fn -> IO.iodata_length(value) end)
  end

  defp attempt(function) do
    IO.inspect(function.())
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end

  defp shifted(<<_::1, rest::binary>>), do: rest
  defp nested(0), do: [255]
  defp nested(depth), do: [nested(depth - 1)]
end
