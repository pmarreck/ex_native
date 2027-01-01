defmodule RaisingBranches do
  # Erlang's compiler removes the code after a call that never returns, in
  # every branch, so the call takes the place of its caller in the stack.
  def main do
    caught("after", fn -> in_after(yes()) end)
    caught("after without a branch", fn -> only_after() end)
    caught("after an error", fn -> after_error() end)
    caught("if", fn -> in_if(yes()) end)
    caught("if in a clause", fn -> in_clause(yes()) end)
    caught("bound if", fn -> bound(yes()) end)
    caught("cond", fn -> in_cond(yes()) end)
    caught("and", fn -> in_and(yes()) end)
    caught("argument", fn -> in_argument(yes()) end)
    caught("tuple", fn -> in_tuple(yes()) end)
    caught("rescue", fn -> in_rescue(yes()) end)
    caught("one branch of two", fn -> mixed(yes()) end)
    # These need the frame of the function.
    caught("try", fn -> in_try(yes()) end)
    caught("try with after", fn -> in_try_after(yes()) end)
    comprehension(yes())
    caught("error with information", fn -> unknown(yes()) end)
    caught("may return", fn -> may_return(yes()) end)
    caught("other module", fn -> other(yes()) end)
    IO.inspect({in_after(no()), in_if(no()), in_clause(no()), bound(no()), in_cond(no())})
    IO.inspect({in_and(no()), in_argument(no()), in_tuple(no()), in_rescue(no()), mixed(no())})
    IO.inspect({in_try(no()), in_try_after(no()), unknown(no()), may_return(no()), other(no())})
    IO.inspect(in_comprehension(no()))
  end

  def in_after(stop) do
    result =
      try do
        shown("body")
      after
        if stop, do: fail("after"), else: shown("cleanup")
      end

    {:after, result}
  end

  def only_after do
    result =
      try do
        shown("body")
      after
        fail("only after")
      end

    {:only_after, result}
  end

  def after_error do
    result =
      try do
        raise "the first error"
      after
        fail("the second error")
      end

    {:after_error, result}
  end

  def in_if(stop) do
    if stop, do: fail("if"), else: :ok
    shown("rest")
  end

  def in_clause(stop) do
    result =
      case shown("subject") do
        "subject" ->
          if stop, do: fail("clause"), else: :ok
          5

        _ ->
          6
      end

    {:clause, result}
  end

  def bound(stop) do
    value = if stop, do: fail("bound"), else: 7
    {:bound, value}
  end

  def in_cond(stop) do
    value =
      cond do
        stop -> fail("cond")
        true -> 8
      end

    {:cond, value}
  end

  def in_and(stop) do
    value = stop && fail("and")
    {:and, value}
  end

  def in_argument(stop), do: wrapped(if(stop, do: fail("argument"), else: 9))
  def in_tuple(stop), do: {shown("first"), if(stop, do: fail("tuple"), else: 10)}

  def in_rescue(stop) do
    result =
      try do
        raise ArgumentError, "rescued"
      rescue
        error in ArgumentError -> if stop, do: fail("rescue"), else: error.message
      end

    {:rescue, result}
  end

  def mixed(stop) do
    if stop, do: fail("mixed"), else: shown("else")
    if stop, do: raise("never here"), else: shown("else")
  end

  def in_try(stop) do
    try do
      if stop, do: fail("try"), else: 11
    rescue
      error in KeyError -> error.key
    end
  end

  def in_try_after(stop) do
    try do
      if stop, do: fail("try after"), else: 12
    after
      shown("cleanup")
    end
  end

  def in_comprehension(stop) do
    values = for number <- [1, 2], do: if(stop, do: fail("comprehension"), else: number)
    {:comprehension, values}
  end

  def unknown(stop) do
    if stop, do: raised("unknown"), else: :ok
    shown("rest")
  end

  def may_return(stop) do
    if stop, do: checked(stop), else: :ok
    shown("rest")
  end

  def other(stop) do
    if stop, do: RaisingBranches.Other.fail("other"), else: :ok
    shown("rest")
  end

  def fail(text), do: raise(ArgumentError, text)
  def raised(text), do: raise(text)

  def checked(true), do: raise(ArgumentError, "checked")
  def checked(value), do: value

  def yes, do: System.argv() == []
  def no, do: System.argv() != []
  def wrapped(value), do: {:wrapped, value}

  def shown(text) do
    IO.puts(text)
    text
  end

  def caught(name, fun) do
    IO.puts("#{name}:")

    try do
      fun.()
      IO.puts("returned")
    rescue
      error in ArgumentError -> IO.inspect({error.message, frames(__STACKTRACE__)})
      error in RuntimeError -> IO.inspect({error.message, frames(__STACKTRACE__)})
    end
  end

  # Elixir also shows the function that it makes for the body.
  def comprehension(stop) do
    try do
      in_comprehension(stop)
      IO.puts("returned")
    rescue
      error in ArgumentError ->
        IO.inspect({error.message, Keyword.has_key?(frames(__STACKTRACE__), :in_comprehension)})
    end
  end

  defp frames([{RaisingBranches, :caught, _, _} | _]), do: []
  defp frames([{RaisingBranches, :comprehension, _, _} | _]), do: []

  defp frames([{_, name, _, location} | rest]),
    do: [{name, Keyword.get(location, :line, 0)} | frames(rest)]

  defp frames([]), do: []
end

defmodule RaisingBranches.Other do
  def fail(text), do: raise(ArgumentError, text)
end
