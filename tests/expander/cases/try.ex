# try: rescue in each of the forms Elixir normalizes, catch with and
# without a kind and guard, else, after, __STACKTRACE__, variables that do
# not outlive do and after, and function bodies that rescue.
defmodule ExpanderCase.Try do
  def rescues(fun) do
    try do
      fun.()
    rescue
      ArgumentError -> :argument
      e in [KeyError, MatchError] -> {:key_or_match, e}
      e in RuntimeError -> {:runtime, e, __STACKTRACE__}
      e in _ -> {:other, e}
      [ArithmeticError] -> :arith
      e -> e
    end
  end

  def catches(fun) do
    try do
      fun.()
    catch
      :exit, reason when is_atom(reason) -> {:exit, reason}
      value when is_integer(value) -> {:thrown, value}
      kind, value -> {kind, value, __STACKTRACE__}
      value -> value
    end
  end

  # x, defined again in do and in after, is the argument in else, in
  # after and after the try.
  def scoped(x) do
    result =
      try do
        x = x + 1
        x * 2
      else
        z when z > 10 -> {:big, z, x}
        z -> {:small, z, x}
      after
        w = x
        x = w
        send(self(), x)
      end

    {result, x}
  end

  def body(x) do
    x + 1
  rescue
    ArithmeticError -> :error
  after
    send(self(), :done)
  end

  defp guarded(x) when is_integer(x) do
    throw(x)
  catch
    value -> value
  else
    other -> other
  end

  def caller(x), do: guarded(x)
end
