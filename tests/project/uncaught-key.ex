defmodule UncaughtKey.Token do
  defstruct name: "x", secret: "hidden-marker"

  defimpl Inspect do
    def inspect(token, _opts), do: "#Token<" <> token.name <> ">"
  end
end

defmodule UncaughtKey do
  # Each entry other than run/0 ends with an uncaught error. The report
  # names the built-in with its arguments, and then the callers.
  def run, do: IO.inspect(outer(data(), :id))

  def fetch do
    value = outer(data(), :c)
    {:done, value}
  end

  def own do
    tokens = %{"k" => %UncaughtKey.Token{}, "l" => %UncaughtKey.Token{name: "l"}}
    value = outer(tokens, "missing")
    {:done, value}
  end

  def field do
    value = dotted(data())
    {:done, value}
  end

  # Values that take several lines. The text of an inspector is one piece,
  # whatever characters it has.
  def matched do
    {:ok, value} = wide()
    value
  end

  def clause do
    with {:ok, value} <- wide() do
      value
    else
      :error -> :none
    end
  end

  defp wide do
    token = %UncaughtKey.Token{name: String.duplicate("a, {b", 12)}
    {:error, token, Enum.to_list(1..20)}
  end

  # No clause of `only_one/1` matches.
  def function do
    value = only_one(data().id + 1)
    {:done, value}
  end

  def only_one(1), do: :one

  # The report shows an argument through its own inspector.
  def hidden do
    token = %UncaughtKey.Token{name: "shown", secret: "hidden"}
    value = only_first(data().id + 1, token)
    {:done, value}
  end

  # No clause of the handler fits, so the report is that of the call.
  def unhandled do
    value =
      try do
        only_first(data().id + 1, ["kept", "for", "the", "report"])
      catch
        :error, :badarg -> :none
      end

    {:done, value}
  end

  def only_first(1, _value), do: :one

  # The same call is first rescued and then not. The compiler must not take
  # the report from the second one.
  def rescued_before do
    first =
      try do
        through(data().id + 1, [1, 2])
      rescue
        FunctionClauseError -> :rescued
      end

    IO.inspect(first)
    value = through(data().id + 1, [3, 4])
    {:done, value}
  end

  # The other order: the call without a rescue comes first, by another way.
  def rescued_after do
    value = around(data().id + 1, :plain)

    last =
      try do
        through(data().id + 1, :rescued)
      rescue
        FunctionClauseError -> :rescued
      end

    {value, last}
  end

  def around(n, value), do: {:around, through(n, value)}
  # A guard asks for the process, which has ended when the report is written.
  def own_process do
    first = data().id
    {:done, only_here(first + 1, first)}
  end

  # The same in a program that reads a stack, whose errors keep the arguments.
  def own_process_kept do
    first = data().id

    try do
      only_here(first + 2, first)
    rescue
      FunctionClauseError -> IO.inspect(__STACKTRACE__ != [])
    end

    {:done, only_here(first + 1, first)}
  end

  def only_here(n, first) when n == first and self() != first, do: :first
  def only_here(n, first) when n > first and self() == first, do: :second

  # The guard compares the process with one in a field that no report shows.
  # The marks tell whether it was the same.
  def same_process, do: {:done, held(data().name, self())}
  def another_process, do: {:done, held(data().name, spawned())}
  def same_process_kept, do: held_twice(self())
  def another_process_kept, do: held_twice(spawned())

  def held_twice(pid) do
    try do
      held(data().name + 2, pid)
    rescue
      FunctionClauseError -> IO.inspect(__STACKTRACE__ != [])
    end

    {:done, held(data().name, pid)}
  end

  defp spawned, do: spawn(fn -> :ok end)

  def held(n, pid) do
    compared(n, %UncaughtKey.Token{name: "held", secret: pid})
  end

  def compared(1, token) when self() == token.secret, do: {:own, token.name}
  def compared(3, token) when self() != token.secret, do: {:other, token.name}

  def through(n, value), do: {:through, only_first(n, value)}

  # The handler fails in the same way.
  def in_handler do
    try do
      only_first(data().id + 1, {1, "a"})
    rescue
      FunctionClauseError -> only_first(data().name + 1, {2, "b"})
    end
  end

  # The rescue takes another class.
  def other_class do
    value =
      try do
        only_first(data().id + 1, 1.5)
      rescue
        ArithmeticError -> :none
      end

    {:done, value}
  end

  # A process reports its error. Then the main one fails.
  def child do
    crash()
    value = outer(data(), :root)
    {:done, value}
  end

  # A program that watches a process keeps the place of `raise` too.
  def raised do
    crash()
    raise ArgumentError, "after the process"
  end

  # A built-in fails here, and in no process that somebody watches.
  def converted do
    crash()
    value = String.to_integer(word(data().id))
    {:done, value + 1}
  end

  defp word(1), do: "x"
  defp word(_), do: "1"

  # The same report as `hidden`, in a program that watches a process.
  def watched do
    crash()
    token = %UncaughtKey.Token{name: "shown", secret: "hidden"}
    value = only_first(data().id + 1, token)
    {:done, value}
  end

  # An argument that can have one of several types.
  def chosen do
    crash()
    value = only_pair(choose(data().id), data().name)
    {:done, value}
  end

  def choose(1), do: {:ok, 5}
  def choose(2), do: "text"
  def choose(_), do: :none

  def only_pair({:ok, 1}, _value), do: :one
  def only_pair(_choice, 3), do: :three

  defp crash do
    {pid, reference} = spawn_monitor(fn -> read(data(), :child) end)

    receive do
      {:DOWN, ^reference, :process, ^pid, {reason, _stack}} -> IO.inspect(reason)
    end
  end

  # The compiler knows that this map lacks the key.
  def known do
    value = dotted(%{id: 1})
    {:done, value}
  end

  # The order of these two atoms is fixed in Erlang's VM.
  def update do
    value = changed(data())
    {:done, value}
  end

  defp data, do: Map.new([{:id, 1}, {:name, 2}])

  def outer(map, key) do
    value = read(map, key)
    {:outer, value}
  end

  def read(map, key) do
    value = Map.fetch!(map, key)
    {:ok, value}
  end

  def changed(map) do
    value = %{map | missing: 1}
    {:ok, value}
  end

  def dotted(map) do
    first = map.id
    second = map.missing
    {first, second}
  end
end
