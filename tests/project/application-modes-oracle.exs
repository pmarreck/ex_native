defmodule ExNativeApplicationModeObserver do
  def log(
        %{msg: {:report, %{label: {:application_controller, :exit}, report: [
          application: :exnative_application_modes, exited: reason, type: _type
        ]}}},
        %{config: %{observer: observer}}
      ) do
    send(observer, {:controller_observed_exit, reason})
    :ok
  end

  def log(_event, _config), do: :ok
end

for handler <- :logger.get_handler_ids(), do: :ok = :logger.remove_handler(handler)
:ok = :logger.set_primary_config(:level, :notice)
:ok = :logger.add_handler(:exnative_modes, ExNativeApplicationModeObserver, %{config: %{observer: self()}})

ExNativeApplicationModes.run(fn reason ->
  receive do
    {:controller_observed_exit, ^reason} -> :ok
  end
end)
