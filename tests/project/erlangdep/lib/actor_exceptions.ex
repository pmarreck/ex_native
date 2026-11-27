# Exception structs in actor builds: raised in monitored processes, whose
# exit reasons carry them, and rescued inside a process.
defmodule ActorOverdrawn do
  defexception [:amount, message: "overdrawn"]
end

defmodule ActorExceptions do
  def run do
    {pid, ref} = spawn_monitor(fn -> Keyword.fetch!([a: 1], :b) end)

    receive do
      {:DOWN, ^ref, :process, ^pid, {%KeyError{key: key, term: term}, [_ | _]}} ->
        IO.inspect({:key_error, key, term})
    end

    {pid, ref} = spawn_monitor(fn -> raise ActorOverdrawn, amount: 7 end)

    receive do
      {:DOWN, ^ref, :process, ^pid, {%ActorOverdrawn{amount: amount}, [_ | _]}} ->
        IO.inspect({:overdrawn, amount})
    end

    spawn(__MODULE__, :rescuer, [self()])

    receive do
      {amount, message} when is_integer(amount) -> IO.inspect({amount, message})
    end
  end

  def rescuer(parent) do
    result =
      try do
        raise ActorOverdrawn, amount: 3
      rescue
        error in ActorOverdrawn -> {error.amount, Exception.message(error)}
      end

    send(parent, result)
  end
end
