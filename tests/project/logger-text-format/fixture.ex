defmodule NativeLoggerTextFormat do
  def main do
    :ok = :logger.set_primary_config(%{level: :info})
    :ok = :logger.add_handler(:text_probe, NativeLoggerTextRecorder, %{config: self()})
    :ok = :logger.log(:info, "literal ~p")
    :ok = :logger.log(:warning, String.to_charlist("unicode λ"), %{role: :caller})
    :ok = :logger.log(:notice, [], %{role: :empty})
    :ok = :logger.log(:info, String.to_charlist("id=~p"), [109])
    :ok = :logger.log(:notice, :"name=~tp", [:value], %{role: :format})
    :ok = :logger.log(:debug, "filtered")
    :ok = :logger.macro_log(%{role: :location}, :debug, "text")
    :ok = :logger.macro_log(%{role: :location}, :debug, ~c"n ~p", [1])
    :ok = :logger.macro_log(%{role: :location}, :debug, :ready, [], %{role: :override})
    observe(8)
    :ok = :logger.remove_handler(:text_probe)
    IO.puts("completed")
  end

  @spec observe(integer()) :: atom()
  defp observe(0) do
    receive do
      {:text_event, _, _, _} -> :erlang.error(:unexpected_extra_logger_event)
    after
      0 -> :ok
    end
  end

  defp observe(remaining) do
    receive do
      {:text_event, level, payload, role} ->
        IO.inspect({level, payload, role}, width: 120)
        observe(remaining - 1)
    after
      0 -> :erlang.error(:missing_synchronous_logger_event)
    end
  end
end

defmodule NativeLoggerTextRecorder do
  def log(%{level: level, msg: payload, meta: meta}, %{config: owner}) when is_pid(owner) do
    send(owner, {:text_event, level, payload, Map.get(meta, :role, :none)})
    :ok
  end
end
