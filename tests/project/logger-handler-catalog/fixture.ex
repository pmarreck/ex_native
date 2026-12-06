defmodule NativeLoggerHandlerCatalog do
  def main do
    empty()
    :ok = :logger.add_handler(:z, NativeLoggerCatalogHandler, %{config: {:beta, 2}})
    :ok = :logger.add_handler(:a, NativeLoggerCatalogHandler, %{config: {:gamma, 3}})
    :ok = :logger.add_handler(:m, NativeLoggerCatalogHandler, %{config: {:alpha, 1}})
    IO.inspect({:ids, :logger.get_handler_ids()})

    previous = :logger.get_handler_config()
    IO.inspect({:configurations, summary(previous)})
    {:ok, one} = :logger.get_handler_config(:z)
    IO.inspect({:single, public_pair(one)})

    :ok = :logger.remove_handler(:m)
    IO.inspect({:updated, :logger.get_handler_ids(), summary(:logger.get_handler_config())})
    IO.inspect({:retained, summary(previous)})
    IO.inspect({:removed, :logger.get_handler_config(:m) === {:error, {:not_found, :m}}})
    :ok = :logger.remove_handler(:a)
    :ok = :logger.remove_handler(:z)
    empty()
    IO.puts("completed")
  end

  def empty do
    IO.inspect({:empty, :logger.get_handler_ids() === [], :logger.get_handler_config() === []})
  end

  defp summary(configurations) do
    Enum.map(configurations, &public_pair/1)
  end

  defp public_pair(%{id: id, config: value})
       when :erlang.andalso(is_atom(id), is_integer(value)),
       do: {id, value}
end

defmodule NativeLoggerCatalogHandler do
  def log(_message, _config), do: :ok

  def filter_config(%{config: {public_id, value}} = original) do
    %{original | id: public_id, config: value}
  end
end
