defmodule ProcessReports do
  # Each function without arguments is a program of its own, whose processes
  # fail unwatched: a monitor or a handler would make the compiler keep the
  # places of errors for its own reasons.
  use GenServer

  defmodule Account do
    @derive {Inspect, except: [:secret]}
    defstruct id: 1, secret: "hidden-marker"
  end

  # Intentional exits have no report.
  def run do
    ended(spawn(fn -> exit(:normal) end))
    ended(spawn(fn -> exit(:stopped) end))
    ended(spawn(fn -> exit({:shutdown, :stopped}) end))
    IO.inspect(message(fn -> inner(:conversion) end))
    IO.inspect(message(fn -> inner(:radix) end))
    IO.inspect(message(fn -> inner(:head) end))
  end

  # A report adds an empty line to some of these, which a rescue must not see.
  defp message(fun) do
    fun.()
    :none
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  # The main process of a program that has another one.
  def root_raise, do: root(:raise)
  def root_division, do: root(:division)
  def root_conversion, do: root(:conversion)
  def root_head, do: root(:head)
  def root_negated, do: root(:negated)

  def spawned_raise, do: ended(spawn(fn -> outer(:raise) end))
  def spawned_key, do: ended(spawn(fn -> outer(:key) end))
  def spawned_division, do: ended(spawn(fn -> outer(:division) end))
  def spawned_conversion, do: ended(spawn(fn -> outer(:conversion) end))
  def spawned_radix, do: ended(spawn(fn -> outer(:radix) end))
  # A library frame survives even if a tail call replaces its caller.
  def spawned_library, do: ended(spawn(fn -> outer(:library) end))
  def spawned_reduced, do: ended(spawn(fn -> outer(:reduced) end))
  def spawned_trimmed, do: ended(spawn(fn -> {:ok, trimmed("x", "")} end))
  def spawned_segment, do: ended(spawn(fn -> {:ok, segment("x", 5)} end))
  def spawned_arity, do: ended(spawn(fn -> outer(:arity) end))
  def root_library, do: root(:library)
  # A conversion that is the last call replaces the frame of its caller.
  def spawned_last, do: ended(spawn(fn -> {:ok, last_conversion("x")} end))
  def root_last, do: {:ok, last_conversion("x")}
  def spawned_head, do: ended(spawn(fn -> outer(:head) end))
  def spawned_negated, do: ended(spawn(fn -> outer(:negated) end))
  def spawned_opposite, do: ended(spawn(fn -> {:ok, opposite(flag(zero([])))} end))
  def spawned_clause, do: ended(spawn(fn -> {:ok, zero(Map.keys(Map.new([{:id, 1}])))} end))

  def spawned_match,
    do: ended(spawn(fn -> {:ok, matched(map_size(Map.new([{:id, 1}, {:name, 2}])))} end))

  def spawned_linked, do: linked(fn -> outer(:raise) end)

  # The callers of a last call are not in the report.
  def spawned_tail, do: ended(spawn(fn -> first_tail(:raise) end))

  # One report shows an error in each of two processes.
  def spawned_twice do
    ended(spawn(fn -> outer(:key) end))
    ended(spawn(fn -> outer(:raise) end))
  end

  def spawned_hidden do
    ended(spawn(fn -> {:ok, account(%Account{}, Enum.to_list(1..60))} end))
  end

  def task do
    Process.flag(:trap_exit, true)
    task = Task.async(fn -> outer(:raise) end)
    ended(task.pid)
  end

  def server, do: start_worker(:fail)
  def server_library, do: start_worker(:library)

  defp start_worker(message) do
    Process.flag(:trap_exit, true)
    {:ok, pid} = GenServer.start_link(__MODULE__, 1)
    GenServer.cast(pid, message)
    ended(pid)
  end

  def init(state), do: {:ok, state}
  def handle_cast(:fail, state), do: {:noreply, {outer(:raise), state}}
  def handle_cast(:library, state), do: {:noreply, {outer(:library), state}}

  def outer(kind), do: {:ok, inner(kind)}
  def inner(:raise), do: raise("boom")
  def inner(:key), do: Map.new([{:id, 1}, {:name, 2}]).missing
  def inner(:division), do: div(1, zero([]))
  def inner(:head), do: hd(empty(zero([])))

  def inner(:negated) do
    negated = not flag(zero([]))
    {:negated, negated}
  end

  def inner(:conversion) do
    number = String.to_integer(text(zero([])))
    number + 1
  end

  def inner(:radix) do
    number = String.to_integer("1", 99 + zero([]))
    number + 1
  end

  def inner(:library) do
    largest = Enum.max(empty(zero([])))
    {:largest, largest}
  end

  def inner(:reduced) do
    sum = Enum.reduce(empty(zero([])), fn a, b -> a + b end)
    {:sum, sum}
  end

  def inner(:arity) do
    known = is_function(&zero/1, zero([]) - 1)
    {:known, known}
  end

  def first_tail(kind), do: second_tail(kind)
  def second_tail(kind), do: inner(kind)
  def account(%Account{id: 2}, _), do: :two
  def last_conversion(text), do: String.to_integer(text)
  def trimmed(text, pattern), do: String.trim(text, pattern)
  def segment(text, size), do: <<text::binary-size(size)>>
  def zero([]), do: 0
  def text(0), do: "x"
  def text(_), do: "1"
  def opposite(value), do: not value
  def flag(0), do: nil
  def flag(_), do: true
  def empty(0), do: []
  def empty(number), do: [number]

  def matched(number) do
    1 = number
    :one
  end

  defp root(kind) do
    ended(spawn(fn -> :ok end))
    value = outer(kind)
    {:done, value}
  end

  defp linked(fun) do
    Process.flag(:trap_exit, true)
    ended(spawn_link(fun))
  end

  # A process writes its report before it ends.
  defp ended(pid) do
    if Process.alive?(pid) do
      receive do
        :never -> :ok
      after
        1 -> ended(pid)
      end
    else
      :ok
    end
  end
end
