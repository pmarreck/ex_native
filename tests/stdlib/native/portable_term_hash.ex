defmodule NativePortableTermHashContract do
  def main do
    hashes(:nil)
    hashes(:true)
    hashes(:ñ)
    hashes(:"ñα")
    hashes(:"ñ🦀")
    hashes(:abcdefghijklmno)
    hashes(-134217729)
    hashes(-134217728)
    hashes(-1)
    hashes(0)
    hashes(1)
    hashes(42)
    hashes(134217727)
    hashes(134217728)
    hashes(4294967296)
    hashes(9223372036854775807)
    hashes(-9223372036854775808)
    hashes(309485009821345068724782290)
    hashes(-309485009821345068724782290)
    hashes(0.0)
    hashes(-0.0)
    hashes(1.0)
    hashes(-1.0)
    hashes(123.25)
    hashes(1.0e100)
    hashes("")
    hashes("µ")
    hashes("abcdefghijklmno")
    hashes(:binary.copy(<<0, 0x81, 0xFF, 0xAA, 1, 2, 3>>, 1024))
    hashes(<<1::1>>)
    hashes(<<0x12345::20>>)
    hashes([])
    hashes([0])
    hashes([1, 2, 3, 4, 5])
    hashes([1, 256, 2])
    hashes([256, 1, 2])
    hashes([1, 2 | :tail])
    hashes([256 | :tail])
    hashes([1 | <<31, 255>>])
    hashes([[], [1, 256], [<<1::1>>, :atom]])
    hashes({})
    hashes({:a, :b, :c})
    hashes({0.0, 1})
    hashes({:nested, [%{a: 1, b: 2}, %{}, [1, 2]], <<"key">>})
    hashes(%{})
    hashes(%{a: 1, b: 2})
    hashes(%{b: 2, a: 1})
    hashes(%{a: [1], b: {42, "xx"}})
    hashes(%{1 => :a, 2 => :b})
    hashes(nested(512))
    IO.inspect(range_error(0))
    IO.inspect(range_error(-1))
    IO.inspect(range_error(-1208925819614629174706176))
    IO.inspect(range_error(1.0))
    IO.inspect(range_error(:invalid))
    IO.inspect(range_error(4_294_967_297))
    IO.inspect(range_error(1208925819614629174706176))

    for choice <- [:small, :invalid] do
      range =
        case choice do
          :small -> 97
          :invalid -> :invalid
        end

      IO.inspect(range_error(range))
    end
  end

  defp hashes(value) do
    IO.inspect({
      :erlang.phash2(value),
      :erlang.phash2(value, 1),
      :erlang.phash2(value, 1000),
      :erlang.phash2(value, 4_294_967_296)
    })
  end

  defp nested(0), do: [1]
  defp nested(count), do: [nested(count - 1)]

  defp range_error(range) do
    :erlang.phash2(:key, range)
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
