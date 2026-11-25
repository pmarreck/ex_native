# Source modules from elixir-snippets at d1542782a5742d1e1c31eb0d142abd3e37f23de9.
# See LICENSE for redistribution terms.

# From population_count.exs
defmodule Population do
  # use Bitwise, only_operators: true

  # def count(int) do
  #   count(int, 0)
  # end
  # defp count(0, acc) do
  #   acc
  # end
  # defp count(int, acc) do
  #   # :erlang.band(int, int-1), without Bitwise... implementing the first of many dependencies is the easiest :O
  #   count(int &&& (int-1), acc + 1)
  # end

  # a binary pattern matching implementation, courtesy of the very clever @benwilson512 on Slack's Elixir channel!
  def count(n), do: count(<<n :: integer>>, 0)
  defp count(<<>>, acc), do: acc
  defp count(<<bit :: integer-1, rest :: bitstring>>, sum), do: count(rest, sum + bit)
end


# From string_reverser.exs
defmodule StringReverser do

  # beginning case
  def reverse(str) do
    reverse("", str)
  end

  # end case
  def reverse(reversed, "") do
    reversed
  end

  # interim case
  def reverse(reversed, <<first, rest :: binary>>) do
    reverse(<<first, reversed :: binary>>, rest)
  end

end


# From greeter.exs
defmodule Greeter do
  def hello(names, country \\ "en")

  def hello(names, country) when is_list(names) do
    names
    |> Enum.join(", ")
    |> hello(country)
  end

  def hello(name, country) when is_binary(name) do
    phrase(country) <> name
  end

  defp phrase("en"), do: "Hello, "
  defp phrase("es"), do: "Hola, "
end


# From repeat_macro.exs
defmodule Utils do
  defmacro repeat(times, do: block) do
    quote do
      for _ <- 1..unquote(times) do
        unquote(block)
      end
    end
  end
end


# From fibonacci.exs
defmodule Fib do

  def run_recursive(num) do
    run_recursive(num, 0, 1)
  end
  # FYI: tail call optimized
  def run_recursive(0, res, _), do: res
  def run_recursive(n, res, nxt) when n > 0 do
    run_recursive(n-1, nxt, res+nxt)
  end

  def run_enumerative(0), do: 0
  def run_enumerative(num) when num > 0 and is_integer(num) do
    {_, total} = Enum.reduce((1..num), {1,0}, fn(_, {a,b}) -> {a+b,a} end)
    total
  end

  def run_streaming(0), do: 0
  def run_streaming(num) when num > 0 and is_integer(num) do
    {:ok, {total, _}} = Stream.iterate({0, 1}, fn {a, b} -> {b, a+b} end) |> Enum.fetch(num)
    total
  end

end


defmodule NativeSnippetWorkloads do
  import Utils, only: [repeat: 2]

  def population do
    for number <- 0..255, do: IO.puts(Population.count(number))
    for number <- System.argv(), do: IO.puts(Population.count(String.to_integer(number)))
  end

  def reverse do
    for input <- [<<0, 255, 128, 65>> | System.argv()] do
      reversed = StringReverser.reverse(input)
      IO.puts(byte_size(reversed))
      for <<byte <- reversed>>, do: IO.puts(byte)
    end
  end

  def greet do
    args = System.argv()
    country = List.first(args, "en")
    names = case args do
      [] -> ~w[Sean Steve]
      [_country] -> []
      [_country | names] -> names
    end
    IO.puts(Greeter.hello(names, country))
    IO.puts(Greeter.hello("Ada"))
  end

  def repeat_values do
    case System.argv() do
      [] -> repeat_times(3)
      args -> for argument <- args, do: repeat_times(String.to_integer(argument))
    end
  end

  defp repeat_times(times) do
    values = repeat times do
      IO.puts("repeat")
      :ok
    end
    IO.puts(length(values))
  end

  def fibonacci do
    for argument <- System.argv() do
      count = String.to_integer(argument)
      IO.puts(Fib.run_recursive(count))
      IO.puts(Fib.run_enumerative(count))
    end
  end

  def population_benchmark do
    rounds = System.argv() |> List.first("0") |> String.to_integer()
    IO.puts(population_total(rounds, 0))
  end

  def population_warmed do
    [warmup, rounds] = System.argv()
    IO.puts(population_total(String.to_integer(warmup), 0))
    IO.puts(population_total(String.to_integer(rounds), 0))
  end

  defp population_total(rounds, total) when rounds <= 0, do: total
  defp population_total(rounds, total) do
    population_total(rounds - 1, total + Population.count(rounds))
  end
end
