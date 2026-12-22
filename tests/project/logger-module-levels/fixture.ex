defmodule NativeLoggerModuleLevels do
  def main do
    :ok = :logger.unset_module_level()
    :ok = :logger.set_primary_config(%{level: :notice})
    IO.inspect({:initial, :logger.get_module_level(), :logger.allow(:debug, :alpha)})

    :ok = :logger.set_module_level(:alpha, :debug)
    :ok = :logger.set_module_level([:omega, :beta], :none)
    IO.inspect({:ordered, :logger.get_module_level()})
    IO.inspect({:selected, :logger.get_module_level([:omega, :alpha, :omega, :unknown])})
    IO.inspect({:single, :logger.get_module_level(:beta)})
    IO.inspect({:thresholds, :logger.allow(:debug, :alpha), :logger.allow(:emergency, :beta),
      :logger.allow(:notice, :unknown)})
    IO.inspect({:invalid_modules, :logger.set_module_level([:alpha, 5], :warning)})
    IO.inspect({:invalid_level, :logger.set_module_level(:alpha, :unknown)})
    IO.inspect({:still_debug, :logger.get_module_level(:alpha)})

    :ok = :logger.add_handler(:threshold_probe, NativeLoggerModuleLevelRecorder, %{config: self()})
    :ok = :logger.log(:debug, %{label: :override}, %{mfa: {:alpha, :run, 0}})
    :ok = :logger.log(:emergency, %{label: :filtered}, %{mfa: {:beta, :run, 0}})
    :ok = :logger.log(:debug, %{label: :below_primary})
    :ok = :logger.log(:notice, %{label: :primary})
    observe(:override)
    observe(:primary)
    :ok = :logger.set_primary_config(:metadata, %{source: :primary, line: 12})
    :ok = :logger.set_process_metadata(%{line: 14})
    location = %{mfa: {:beta, :call, 2}, file: ~c"origin.erl", line: 10, source: :location}
    # allow/2 already ran at the macro site. Calling macro_log directly
    # must not filter a second time, even for a module set to :none.
    :ok = :logger.macro_log(location, :debug, %{label: :macro}, %{file: ~c"caller.erl"})
    receive do
      {:macro_report, valid} -> IO.inspect({:macro_report, valid})
    after
      0 -> :erlang.error(:missing_macro_report)
    end
    :ok = :logger.unset_process_metadata()
    :ok = :logger.set_primary_config(:metadata, %{})
    :ok = :logger.remove_handler(:threshold_probe)
    receive do
      {:logged, _} -> :erlang.error(:unexpected_log_delivery)
    after
      0 -> :ok
    end

    :ok = :logger.unset_module_level([:beta, :omega])
    IO.inspect({:after_unset, :logger.get_module_level()})
    :ok = :logger.unset_module_level(:alpha)
    :ok = :logger.set_primary_config(:level, :warning)
    IO.inspect({:after_primary, :logger.allow(:notice, :alpha), :logger.allow(:warning, :alpha)})

    owner = self()
    spawn(fn -> :ok = :logger.set_module_level(:parallel_a, :debug); send(owner, :a_done) end)
    spawn(fn -> :ok = :logger.set_module_level(:parallel_b, :error); send(owner, :b_done) end)
    receive do :a_done -> :ok end
    receive do :b_done -> :ok end
    IO.inspect({:published, :logger.get_module_level()})
    :ok = :logger.unset_module_level()
    IO.inspect({:cleared, :logger.get_module_level()})
    IO.puts("completed")
  end

  defp observe(label) do
    receive do
      {:logged, ^label} -> IO.inspect({:delivered, label})
    after
      0 -> :erlang.error(:missing_delivery)
    end
  end
end

defmodule NativeLoggerModuleLevelRecorder do
  def log(%{level: :debug, msg: {:report, %{label: :macro}}, meta: meta}, %{config: owner}) do
    valid = {meta.mfa, meta.line, meta.file, meta.source} ===
      {{:beta, :call, 2}, 14, ~c"caller.erl", :primary}
    send(owner, {:macro_report, valid})
    :ok
  end

  def log(%{msg: {:report, %{label: label}}}, %{config: owner}) when is_pid(owner) do
    send(owner, {:logged, label})
    :ok
  end
end
