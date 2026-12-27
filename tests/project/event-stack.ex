defmodule EventStack do
  use GenServer

  # A handler puts the stack of an error into the metadata of an event, which
  # goes to callbacks. A failing callback keeps its arguments in its own stack,
  # so that stacks can hold stacks.
  def run do
    {:ok, server} = GenServer.start_link(__MODULE__, [])
    :ok = GenServer.call(server, {:attach, :first, &EventStack.event/2, :ok})
    IO.inspect(GenServer.call(server, :count))
    execute(server, %{kind: :start, stacktrace: []})
    :ok = GenServer.call(server, {:attach, :second, &EventStack.event/2, :other})
    execute(server, %{kind: :next, stacktrace: []})
    IO.inspect(GenServer.call(server, :count))
  end

  def init(_) do
    table = :ets.new(:handlers, [:ordered_set, :protected, :named_table])
    # The literal atoms of these arguments widen when a stack goes through a call.
    true = :ets.insert(table, [{:third, &EventStack.event/2, :other}])
    {:ok, table}
  end

  def handle_call({:attach, id, callback, config}, _from, table) do
    true = :ets.insert(table, {id, callback, config})
    {:reply, :ok, table}
  end

  def handle_call({:detach, id}, _from, table) do
    true = :ets.delete(table, id)
    {:reply, :ok, table}
  end

  def handle_call(:count, _from, table), do: {:reply, :ets.info(table, :size), table}

  def execute(server, metadata) do
    for id <- [:first, :second], {^id, callback, config} <- :ets.lookup(:handlers, id) do
      try do
        IO.inspect({id, callback.(metadata, config)})
      catch
        kind, reason ->
          failure = %{kind: kind, reason: reason, stacktrace: __STACKTRACE__}
          IO.inspect({id, kind, reason})
          :ok = GenServer.call(server, {:detach, id})
          execute(server, failure)
      end
    end

    :ok
  end

  def event(metadata, :ok), do: {metadata.kind, length(metadata.stacktrace) > 0}
end
