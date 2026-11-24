# Modules from elixir-snippets at 649ffe8, ID3Parser at e9a7e69, and IsPowerOfTwo at 2f4d321.
# See LICENSE for redistribution terms.

defmodule FizzBuzz do

  def fizzbuzz(n) when is_integer(n), do: fizzbuzz(n, rem(n,15))
  def fizzbuzz(_, 3),  do: :fizz
  def fizzbuzz(_, 6),  do: :fizz
  def fizzbuzz(_, 9),  do: :fizz
  def fizzbuzz(_, 12), do: :fizz
  def fizzbuzz(_, 5),  do: :buzz
  def fizzbuzz(_, 10), do: :buzz
  def fizzbuzz(_, 0),  do: :fizzbuzz
  def fizzbuzz(n, _),  do: n

  # this is more like the ruby style but takes literally like 15x longer (!)
  # def fizzbuzz(n) do
  #   out = "#{if rem(n,3)==0, do: :Fizz}#{if rem(n,5)==0, do: :Buzz}"
  #   if out=="", do: n, else: out
  # end

  def run(i \\ 100), do: (1..i) |> Enum.map(&fizzbuzz/1)

  def test do
    unless run(15) == [1, 2, :fizz, 4, :buzz, :fizz, 7, 8, :fizz, :buzz, 11, :fizz, 13, 14, :fizzbuzz], do: raise "something is wrong in #{__MODULE__}"
  end

end

defmodule FactorialWithTCORecursion do
  def of(n), do: of(1, n)
  def of(fact, 0), do: fact
  def of(fact, n) when n > 0 do
    of(fact * n, n-1)
  end
end

# A refactor of Benjamin Tan's ID3v1 parsing code at http://benjamintan.io/blog/2014/06/10/elixir-bit-syntax-and-id3/

defmodule ID3Parser do

  @id3_tag_size 128

  def parse(file_name, io_input \\ &File.read/1, io_output \\ &IO.puts/1) do
    case io_input.(file_name) do
      {:ok, binary} ->
        {title, artist, album, year, comment} = parse_binary(binary)

        io_output.(title)
        io_output.(artist)
        io_output.(album)
        io_output.(year)
        io_output.(comment)

      _ ->
        io_output.("Couldn't open #{file_name}")
    end
  end

  def parse_binary(binary) when byte_size(binary) > @id3_tag_size do
    mp3_byte_size = (byte_size(binary) - @id3_tag_size)
    << _ :: binary-size(^mp3_byte_size), id3_tag :: binary >> = binary

    << "TAG",
        title   :: binary-size(30),
        artist  :: binary-size(30),
        album   :: binary-size(30),
        year    :: binary-size(4),
        comment :: binary-size(30),
        _rest   :: binary >> = id3_tag

    {title, artist, album, year, comment}
  end

end

defmodule Order do

  def is_ordered?(list) when is_list(list), do: do_is_ordered(true, list)

  defp do_is_ordered(false, _), do: false
  defp do_is_ordered(_, []), do: true
  defp do_is_ordered(accumulated_boolean, [_]), do: accumulated_boolean
  defp do_is_ordered(accumulated_boolean, [x|[y|_xys]=ys]), do: do_is_ordered(accumulated_boolean && (x<=y), ys)

end

defmodule IsPowerOfTwo do
  # import Integer, only: [is_odd: 1]
  # def is_power_of_two(1), do: true
  # def is_power_of_two(num) when is_integer(num) and is_odd(num), do: false
  # def is_power_of_two(num) when is_integer(num), do: is_power_of_two(num >>> 1)
  def is_power_of_two(num) when is_integer(num) do
    Bitwise.band(num, num - 1) == 0
  end
end

defmodule Returning do
  defmacro returning(val, do_block) do
    quote do
      val = unquote(val)
      case val, unquote(do_block)
      val
    end
  end
end

defmodule NativeAdditionalSnippets do
  def fizzbuzz do
    limit = String.to_integer(List.first(System.argv(), "20"))
    FizzBuzz.run(limit) |> Enum.each(&IO.puts/1)
  end

  def factorial do
    number = String.to_integer(List.first(System.argv(), "35"))
    IO.puts(FactorialWithTCORecursion.of(number))
  end

  def id3 do
    audio = List.first(System.argv(), "audio")
    title = String.duplicate("T", 30)
    artist = String.duplicate("A", 30)
    album = String.duplicate("L", 30)
    comment = String.duplicate("C", 30)
    file = <<audio::binary, "TAG", title::binary, artist::binary, album::binary,
             "2026", comment::binary, 0>>
    {title, artist, album, year, comment} = ID3Parser.parse_binary(file)
    Enum.each([title, artist, album, year, comment], &IO.puts/1)
  end

  def ordered do
    IO.puts(Order.is_ordered?([]))
    IO.puts(Order.is_ordered?([1, 2, 2, 3]))
    IO.puts(Order.is_ordered?([1, 3, 2]))
  end

  def power_of_two do
    number = String.to_integer(List.first(System.argv(), "2"))
    IO.puts(IsPowerOfTwo.is_power_of_two(number))
  end

  def returning do
    require Returning

    value = Returning.returning 1 + 2 do
      result -> IO.puts(result)
    end
    IO.puts(value)
  end
end
