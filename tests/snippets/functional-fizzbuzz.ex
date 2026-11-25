# Functional FizzBuzz from elixir-snippets at ca0fe36.
# Transcoded from my Ruby solution here:
# https://github.com/pmarreck/ruby-snippets/blob/master/functional%20fizzbuzz%20without%20conditionals.rb
defmodule FunctionalFizzbuzz do
  # The original solution used currying, adapted from:
  # http://blog.patrikstorm.com/function-currying-in-elixir
  def curry(fun) do
    {:arity, arity} = :erlang.fun_info(fun, :arity)
    curry(fun, arity, [])
  end

  def curry(fun, 0, arguments) do
    apply(fun, Enum.reverse(arguments))
  end

  def curry(fun, arity, arguments) do
    fn arg -> curry(fun, arity - 1, [arg | arguments]) end
  end

  def fizzbuzz(num) do
    classify = curry(&word/2)
    classify.(Integer.mod(num, 15)).(num)
  end

  def fb(num), do: fizzbuzz(num)

  def run(limit) do
    1..limit//1
    |> Enum.map(fn n -> fizzbuzz(n) <> "\n" end)
    |> Enum.join()
  end

  defp word(0, _num), do: "FizzBuzz"
  defp word(3, _num), do: "Fizz"
  defp word(6, _num), do: "Fizz"
  defp word(9, _num), do: "Fizz"
  defp word(12, _num), do: "Fizz"
  defp word(5, _num), do: "Buzz"
  defp word(10, _num), do: "Buzz"
  defp word(_remainder, num), do: Integer.to_string(num)
end

defmodule NativeFunctionalFizzbuzz do
  def main do
    case System.argv() do
      [] -> IO.puts(FunctionalFizzbuzz.run(15))
      [limit] -> IO.puts(FunctionalFizzbuzz.run(String.to_integer(limit)))
    end
  end
end
