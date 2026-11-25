# Math.Integer and NumbersToWords from elixir-snippets at 5f9a5e3.
# The script entry point loads both original modules and prints one result per argument.

defmodule Math.Integer do
  import Bitwise
  @moduledoc """
  Some integer math operations missing from Erlang, and Elixir.
  Included so far: ipow (integer power)
  """

  @nearly_infinite_int_in_a_finite_Erlang_world :erlang.trunc(1.79e308)
  @max_num_native_base10_length 307

  @doc """
  Integer power function

  ## Examples

    iex> Math.ipow(123, 4)
    228886641

  """

  def ipow(0,0), do: 1

  @spec ipow(pos_integer, non_neg_integer) :: integer
  def ipow(base, exp) when is_integer(base) and is_integer(exp) and base > 0 and exp > -1 do
    # If the estimated number of answer digits is greater than Erlang can handle, use slower implementation
    if ((:math.log(base)/:math.log(10)) * exp + 1) <= @max_num_native_base10_length do
      native_pow(base, exp) # _ipow(1, base, exp)
    else
      algorithmic_pow(base, exp)
    end
  end

  @spec ipow(integer, non_neg_integer) :: integer
  def ipow(base, exp) when is_integer(base) and is_integer(exp) and exp > -1 do
    algorithmic_pow(base, exp)
  end

  @spec algorithmic_pow(integer, non_neg_integer) :: integer
  def algorithmic_pow(base, exp) when is_integer(base) and is_integer(exp) and exp > -1,
    do: _ipow(1, base, exp)

  @spec native_pow(integer, integer) :: integer
  def native_pow(base, exp) do
    :crypto.mod_pow(base,exp,@nearly_infinite_int_in_a_finite_Erlang_world) |> :crypto.bytes_to_integer
  end

  # optimization for base 2
  defp _ipow(result, 2, exp),
    do: result <<< exp

  # base case
  defp _ipow(result, _, 0),
    do: result
  defp _ipow(result, base, 1),
    do: result * base
  defp _ipow(result, base, exp) when rem(exp, 2) == 1,
    do: _ipow(result * base, base * base, exp >>> 1)
  defp _ipow(result, base, exp),
    do: _ipow(result, base * base, exp >>> 1)

  @spec ipow_10(non_neg_integer) :: integer
  def ipow_10(exp) when is_integer(exp) and exp > -1,
    do: ipow(10, exp)

end

defmodule NumbersToWords do
  @moduledoc """
  Converts an integer number like 1234567 to words like
  "one million two hundred thirty four thousand five hundred sixty seven"
  """
  import Math.Integer

  def parse(0), do: "zero"
  def parse(number) when is_integer(number) do
    to_word(number)
    |> List.flatten
    |> Enum.filter(&(&1))
    |> Enum.join(" ")
  end
  def parse(unknown), do: raise(ArgumentError, message: "#{unknown} is not an integer")

  defp to_word(0),  do: [nil]
  defp to_word(1),  do: ["one"]
  defp to_word(2),  do: ["two"]
  defp to_word(3),  do: ["three"]
  defp to_word(4),  do: ["four"]
  defp to_word(5),  do: ["five"]
  defp to_word(6),  do: ["six"]
  defp to_word(7),  do: ["seven"]
  defp to_word(8),  do: ["eight"]
  defp to_word(9),  do: ["nine"]
  defp to_word(10), do: ["ten"]
  defp to_word(11), do: ["eleven"]
  defp to_word(12), do: ["twelve"]
  defp to_word(13), do: ["thirteen"]
  defp to_word(14), do: ["fourteen"]
  defp to_word(15), do: ["fifteen"]
  defp to_word(16), do: ["sixteen"]
  defp to_word(17), do: ["seventeen"]
  defp to_word(18), do: ["eighteen"]
  defp to_word(19), do: ["nineteen"]
  defp to_word(20), do: ["twenty"]
  defp to_word(30), do: ["thirty"]
  defp to_word(40), do: ["forty"]
  defp to_word(50), do: ["fifty"]
  defp to_word(60), do: ["sixty"]
  defp to_word(70), do: ["seventy"]
  defp to_word(80), do: ["eighty"]
  defp to_word(90), do: ["ninety"]
  defp to_word(n) when n < 0, do: ["negative", to_word(-n)]
  defp to_word(n) when n < 100, do: [to_word(div(n,10)*10), to_word(rem(n, 10))]
  defp to_word(n) when n < 1_000, do: [to_word(div(n,100)), "hundred", to_word(rem(n, 100))]
  # dynamically define to_word for thousands and up
  ~w[ thousand million billion trillion quadrillion quintillion sextillion septillion octillion nonillion decillion ]
  |> Enum.zip(2..13)
  |> Enum.each(
    fn {illion, factor} ->
      defp to_word(n) when n < unquote(ipow_10(factor*3)) do
        [to_word(div(n,unquote(ipow_10((factor-1)*3)))), unquote(illion), to_word(rem(n,unquote(ipow_10((factor-1)*3))))]
      end
    end
  )

  defp to_word(_), do: raise(ArgumentError, message: "Dude. That number is too long. I don't know how to say it.")
end

defmodule NativeNumbersToWords do
  def main do
    Enum.each(System.argv(), fn argument ->
      IO.puts(NumbersToWords.parse(String.to_integer(argument)))
    end)
  end

  def recursive_lists do
    [size] = System.argv()
    size = String.to_integer(size)
    tree = nest(size)
    IO.puts(is_list(tree))
    IO.puts(length(tree))
    IO.puts(tree === nest(size))
    IO.puts(List.wrap(tree) === tree)
    IO.puts(tree === [2, [1, [:base]]])
    IO.puts(tree == [2.0, [1.0, [:base]]])
    IO.puts(tree === [2.0, [1.0, [:base]]])

    flattened = List.flatten(tree, [["tail"]])
    IO.puts(length(flattened))
    IO.puts(flattened === [2, 1, :base, ["tail"]])
  end

  defp nest(0), do: [:base]
  defp nest(size) when size > 0, do: [size, nest(size - 1)]
end
