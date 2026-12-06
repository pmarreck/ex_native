defmodule NativeLoggerPrimaryContract do
  def main do
    initial = :logger.get_primary_config()
    :ok = :logger.set_primary_config(%{})
    defaults = %{level: :notice, metadata: %{}, filter_default: :log, filters: []}
    IO.inspect({:defaults, :logger.get_primary_config() === defaults})

    :ok = :logger.set_primary_config(:level, :warning)
    :ok = :logger.set_primary_config(:metadata, %{retained: 1, replaced: 2})
    :ok = :logger.set_primary_config(:filter_default, :stop)
    :ok = :logger.set_primary_config(:filters, [{:sample, {&ignore/2, 4}}])
    expected = %{level: :warning, metadata: %{retained: 1, replaced: 2}, filter_default: :stop,
      filters: [{:sample, {&ignore/2, 4}}]}
    IO.inspect({:individual, :logger.get_primary_config() === expected, Logger.level() === :warning})

    :ok = :logger.update_primary_config(%{metadata: %{replaced: 3}})
    expected = %{expected | metadata: %{replaced: 3}}
    IO.inspect({:update, :logger.get_primary_config() === expected})

    IO.inspect({:invalid_level,
      :logger.set_primary_config(:level, :verbose) === {:error, {:invalid_level, :verbose}}})
    IO.inspect({:invalid_metadata,
      :logger.set_primary_config(:metadata, [:key]) === {:error, {:invalid_primary_config, {:metadata, [:key]}}}})
    IO.inspect({:invalid_filter_default,
      :logger.set_primary_config(:filter_default, :pass) === {:error, {:invalid_filter_default, :pass}}})
    IO.inspect({:invalid_filters,
      :logger.set_primary_config(:filters, :invalid) === {:error, {:invalid_filters, :invalid}}})
    invalid_filter = {:sample, {:not_a_fun, 0}}
    IO.inspect({:invalid_filter,
      :logger.set_primary_config(:filters, [invalid_filter]) === {:error, {:invalid_filter, invalid_filter}}})
    IO.inspect({:unknown_key,
      :logger.set_primary_config(:unexpected, :value) === {:error, {:invalid_primary_config, {:unexpected, :value}}}})
    IO.inspect({:invalid_configuration,
      :logger.set_primary_config(:invalid) === {:error, {:invalid_config, :invalid}}})
    IO.inspect({:after_invalid, :logger.get_primary_config() === expected})

    snapshot = :logger.get_primary_config()
    :ok = :logger.set_primary_config(%{level: :alert})
    IO.inspect({:replaced, :logger.get_primary_config() === %{defaults | level: :alert}})
    :ok = :logger.set_primary_config(snapshot)
    IO.inspect({:restored, :logger.get_primary_config() === expected})

    entry = {&stop/2, %{tag: :second}}
    IO.inspect({:filter_add, :logger.add_primary_filter(:new_filter, entry) === :ok})
    IO.inspect({:filter_duplicate,
      :logger.add_primary_filter(:new_filter, entry) === {:error, {:already_exist, :new_filter}}})
    ordered = %{expected | filters: [{:new_filter, entry} | expected.filters]}
    IO.inspect({:filter_order, :logger.get_primary_config() === ordered})
    IO.inspect({:filter_remove,
      :logger.remove_primary_filter(:new_filter) === :ok,
      :logger.remove_primary_filter(:new_filter) === {:error, {:not_found, :new_filter}}})
    IO.inspect({:after_remove, :logger.get_primary_config() === expected})
    IO.inspect({:levels, :logger.compare_levels(:warning, :debug), :logger.compare_levels(:all, :none),
      :logger.compare_levels(:notice, :notice), invalid_level()})
    :ok = :logger.set_primary_config(initial)
    IO.puts("completed")
  end

  def concurrent do
    :ok = :logger.set_primary_config(%{})
    parent = self()
    left = spawn(fn ->
      receive do
        :release -> send(parent, {:applied, :logger.set_primary_config(:level, :debug)})
      end
    end)
    right = spawn(fn ->
      receive do
        :release -> send(parent, {:applied, :logger.set_primary_config(:metadata, %{writer: :right})})
      end
    end)
    send(left, :release)
    send(right, :release)
    await_write()
    await_write()
    expected = %{level: :debug, metadata: %{writer: :right}, filter_default: :log, filters: []}
    IO.inspect({:both_writes, :logger.get_primary_config() === expected})
    IO.puts("completed")
  end

  defp await_write do
    receive do
      {:applied, :ok} -> :ok
    end
  end

  defp invalid_level do
    :logger.compare_levels(:invalid, :debug)
  catch
    :error, :badarg -> :badarg
  end

  def ignore(_event, _argument), do: :ignore
  def stop(_event, _argument), do: :stop
end
