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

# Non-tail factorial, Combinator, and DamerauLevenshtein from elixir-snippets at 8aeaad6.
defmodule FactorialWithoutTCORecursion do
  def of(0), do: 1
  def of(n) when n > 0 do
    n * of(n - 1)
  end
end

defmodule Combinator do
  def fix(f) do
    (fn x ->
      f.(fn y -> (x.(x)).(y) end)
    end).(fn x ->
      f.(fn y -> (x.(x)).(y) end)
    end)
  end
end

defmodule DamerauLevenshtein do
  def equivalent?(candidate, target, k), do: distance(candidate, target, k) <= k
  def distance(a, b), do: distance(a, b, 10)
  def distance(a, b, max), do: distance(a, b, max, 0)

  def distance(_, _, max_cost, current_cost) when current_cost > max_cost, do: max_cost + 1
  def distance("", "", _max_cost, current_cost), do: current_cost
  def distance("", b, _max_cost, current_cost), do: current_cost + String.length(b)
  def distance(a, "", _max_cost, current_cost), do: current_cost + String.length(a)
  def distance(same, same, _max_cost, current_cost), do: current_cost

  def distance(<<equal_char::utf8, candidate_tail::binary>>, <<equal_char::utf8, target_tail::binary>>, max_cost, current_cost) do
    distance(candidate_tail, target_tail, max_cost, current_cost)
  end

  def distance(<<first_char::utf8, second_char::utf8, candidate_tail::binary>>, <<second_char::utf8, first_char::utf8, target_tail::binary>>, max_cost, current_cost) do
    distance(candidate_tail, target_tail, max_cost, current_cost + 1)
  end

  def distance(whole_candidate = <<_candidate_head::utf8, candidate_tail::binary>>, whole_target = <<_target_head::utf8, target_tail::binary>>, max_cost, current_cost) do
    Enum.min([
      distance(candidate_tail, target_tail, max_cost, current_cost + 1),
      distance(candidate_tail, whole_target, max_cost, current_cost + 1),
      distance(whole_candidate, target_tail, max_cost, current_cost + 1)
    ])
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

# CaesarCipher and UUIDValidate from elixir-snippets at 10cad0f.
defmodule CaesarCipher do
  def rotate(text, shift) do
    shift = rem(shift, 26)
    for <<byte <- text>>, into: <<>> do
      if byte >= ?a and byte <= ?z do
        <<?a + rem(byte - ?a - shift + 26, 26)>>
      else
        <<byte>>
      end
    end
  end
end

defmodule UUIDValidate do
  @uuid_format "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"

  def validate(uuid) when is_binary(uuid), do: valid?(uuid, @uuid_format)
  def validate(_), do: false

  defp valid?("", ""), do: true

  defp valid?(<<digit, uuid::binary>>, <<?x, format::binary>>)
       when digit in ?0..?9 or digit in ?A..?F or digit in ?a..?f,
       do: valid?(uuid, format)

  defp valid?(<<"-", uuid::binary>>, <<"-", format::binary>>), do: valid?(uuid, format)
  defp valid?(_, _), do: false
end

# The algorithmic power path from math_integer_power.exs at 2bcae0b.
defmodule Math.Integer do
  import Bitwise, only: [<<<: 2, >>>: 2]

  @spec algorithmic_pow(integer, non_neg_integer) :: integer
  def algorithmic_pow(base, exp) when is_integer(base) and is_integer(exp) and exp > -1,
    do: _ipow(1, base, exp)

  defp _ipow(result, 2, exp), do: result <<< exp
  defp _ipow(result, _, 0), do: result
  defp _ipow(result, base, 1), do: result * base

  defp _ipow(result, base, exp) when rem(exp, 2) == 1,
    do: _ipow(result * base, base * base, exp >>> 1)

  defp _ipow(result, base, exp), do: _ipow(result, base * base, exp >>> 1)
end

# QuickSort with Enum.split_with/2 from elixir-snippets at 10cad0f.
defmodule QuickSort do
  def qsort([]), do: []

  def qsort([pivot | rest]) do
    {left, right} = Enum.split_with(rest, &(&1 < pivot))
    qsort(left) ++ [pivot] ++ qsort(right)
  end
end

# Collection.divide/2 from elixir-snippets at 732b255.
defmodule Collection do
  def divide(items, n), do: do_divide(items, List.duplicate([], n), [])
  defp do_divide([], o1, o2), do: o1 ++ o2
  defp do_divide([l | ls], [o | o1], o2), do: do_divide(ls, o1, [[l | o] | o2])
  defp do_divide(ls, [], o2), do: do_divide(ls, o2, [])
end

defmodule NativeAdditionalSnippets do
  def quicksort do
    System.argv()
    |> Enum.map(&String.to_integer/1)
    |> QuickSort.qsort()
    |> Enum.each(&IO.puts/1)
  end

  def collection_division do
    [count | values] = System.argv()

    values
    |> Enum.map(&String.to_integer/1)
    |> Collection.divide(String.to_integer(count))
    |> Enum.each(fn bucket ->
      IO.puts("bucket")
      Enum.each(bucket, &IO.puts/1)
    end)
  end

  def integer_power do
    [base, exponent] = System.argv()
    IO.puts(Math.Integer.algorithmic_pow(String.to_integer(base), String.to_integer(exponent)))
  end

  def caesar do
    [shift, text] = System.argv()
    IO.puts(CaesarCipher.rotate(text, String.to_integer(shift)))
  end

  def uuid do
    for value <- System.argv(), do: IO.puts(UUIDValidate.validate(value))
  end

  def fizzbuzz do
    limit = String.to_integer(List.first(System.argv(), "20"))
    FizzBuzz.run(limit) |> Enum.each(&IO.puts/1)
  end

  def factorial do
    number = String.to_integer(List.first(System.argv(), "35"))
    IO.puts(FactorialWithTCORecursion.of(number))
  end

  def plain_factorial do
    number = String.to_integer(List.first(System.argv(), "35"))
    IO.puts(FactorialWithoutTCORecursion.of(number))
  end

  def fixed_factorial do
    number = String.to_integer(List.first(System.argv(), "35"))
    factorial = Combinator.fix(fn recur ->
      fn
        0 -> 1
        n -> n * recur.(n - 1)
      end
    end)
    IO.puts(factorial.(number))
  end

  def damerau do
    [candidate, target] = System.argv()
    IO.puts(DamerauLevenshtein.distance(candidate, target))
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
