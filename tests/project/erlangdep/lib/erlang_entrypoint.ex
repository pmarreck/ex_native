defmodule ErlangEntrypoint do
  def main do
    IO.inspect(:erl_helper.classify(5))
    IO.inspect(:erl_helper.classify(-2))
    IO.inspect(:erl_helper.sum([1, 2, 3, 4]))
    IO.inspect(:erl_helper.tally([1, 5, 9, 2], 4))
    IO.inspect(:erl_helper.tally([7], 4))
    IO.inspect(:erl_helper.safe_div(7, 2))
    IO.inspect(:erl_helper.safe_div(7, 0))
    IO.inspect(:erl_helper.squares([1, 2, 3, 4]))
    IO.inspect(:erl_helper.decode(<<3, "abcde">>))
    IO.inspect(:erl_helper.guarded(:throw))
    IO.inspect(:erl_helper.guarded(41))
    IO.inspect(:erl_helper.guarded(:other))
    IO.inspect(:erl_helper.sign(3))
    IO.inspect(:erl_helper.strict({:ok, :done}))
    IO.inspect(:erl_helper.describe(%{name: "ada", age: 36}))
  end

  # Standard library and OTP functions without native adapters compile
  # from their own definitions.
  def library do
    IO.inspect(Integer.digits(9071))
    IO.inspect(Integer.undigits([1, 2, 3]))
    IO.inspect(:lists.seq(1, 5))
    IO.inspect(:lists.foldl(fn x, acc -> x + acc end, 0, [1, 2, 3]))
  end

  def mismatch, do: :erl_helper.strict(:nope)
  def no_branch, do: :erl_helper.sign(0)
  def no_clause, do: :erl_helper.classify(:atom)
end
