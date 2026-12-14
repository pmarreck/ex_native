defmodule Parallel do
  # Allows mapping over a collection using N parallel processes
  def pmap(collection, func) do
    # Get this process's PID
    me = self()
    collection
    |>
    Enum.map(fn (elem) ->
      # For each element in the collection, spawn a process and
      # tell it to:
      # - Run the given function on that element
      # - Call up the parent process
      # - Send the parent its PID and its result
      # Each call to spawn_link returns the child PID immediately.
      spawn_link fn -> (send me, { self(), func.(elem) }) end
    end) |>
    # Here we have the complete list of child PIDs. We don't yet know
    # which, if any, have completed their work
    Enum.map(fn (pid) ->
      # For each child PID, in order, block until we receive an
      # answer from that PID and return the answer
      # While we're waiting on something from the first pid, we may
      # get results from others, but we won't "get those out of the
      # mailbox" until we finish with the first one.
      receive do { ^pid, result } -> result end
    end)
  end

  # As pmap/2, but each child replies only once the child after it has, so
  # the replies arrive last first on any scheduler and the parent must take
  # each from behind the ones that came before it.
  def pmap_reversed(collection, func) do
    me = self()
    {pids, last} =
      Enum.map_reduce(collection, me, fn elem, previous ->
        pid =
          spawn_link(fn ->
            receive do
              :go ->
                send(me, {self(), func.(elem)})
                send(previous, :go)
            end
          end)

        {pid, pid}
      end)

    send(last, :go)
    Enum.map(pids, fn pid -> receive do {^pid, result} -> result end end)
  end
end


defmodule NativeParallelMap do
  def main do
    case System.argv() do
      [count] ->
        Parallel.pmap(1..String.to_integer(count), fn integer -> integer * integer end)
        |> Enum.each(&IO.puts/1)

      [count, "reversed"] ->
        Parallel.pmap_reversed(1..String.to_integer(count), fn integer -> integer * integer end)
        |> Enum.each(&IO.puts/1)
    end
  end
end
