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
    # Built-in functions without adapters run their Erlang definitions.
    IO.inspect(Keyword.put([a: 1, b: 2], :a, 3))
    IO.inspect(:lists.keyfind(:b, 1, [a: 1, b: 2]))
    IO.inspect(:lists.member(2, [1, 2]))
    IO.inspect(:lists.reverse([1, 2, 3]))
    # Keyword.merge's accumulator returns `rest ++ :lists.reverse(acc)`.
    IO.inspect(Keyword.merge([a: 1, b: 2], [b: 3, c: 4]))
    IO.inspect(Keyword.merge([a: 1, b: 2], [b: 3, c: 4], fn _key, left, right -> left + right end))
  end

  def bad_key, do: :lists.keymember(:a, 0, :not_a_list)

  # The check sets EXN_TEST_TEXT to UTF-8 text and EXN_TEST_BYTES to bytes
  # that are not UTF-8, and leaves EXN_TEST_MISSING unset.
  def env do
    IO.inspect(System.get_env("EXN_TEST_TEXT"))
    IO.inspect(System.get_env("EXN_TEST_MISSING"))
    IO.inspect(System.get_env("EXN_TEST_MISSING", "fallback"))
    IO.inspect(System.fetch_env("EXN_TEST_TEXT"))
    IO.inspect(:os.getenv(~c"EXN_TEST_BYTES"))
  end

  def bad_env, do: :os.getenv(~c"EXN=TEST")

  def dictionary do
    IO.inspect(Process.get(:counter))
    IO.inspect(Process.put(:counter, 1))
    IO.inspect(Process.put(:counter, 2))
    IO.inspect(Process.get(:counter))
    IO.inspect(Process.get({__MODULE__, :name}, "unset"))
    Process.put({__MODULE__, :name}, "ada")
    IO.inspect(Process.get({__MODULE__, :name}, "unset"))
    IO.inspect(Process.delete(:counter))
    IO.inspect(Process.delete(:counter))
    IO.inspect(Process.get(:counter, :gone))
    IO.inspect(:erl_helper.remember(5))
    IO.inspect(:erl_helper.remember(7))
    # One key can hold values of different types.
    Process.put(:mixed, 1)
    Process.put(:mixed, "two")
    IO.inspect(Process.get(:mixed))
  end

  def mismatch, do: :erl_helper.strict(:nope)
  def no_branch, do: :erl_helper.sign(0)
  def no_clause, do: :erl_helper.classify(:atom)
end
