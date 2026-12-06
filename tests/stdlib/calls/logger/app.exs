defmodule StdlibCalls.Logger.App do
  def calls do
    for running <- [true, false] do
      {:stop, [], %{setup: setup(running), observe: &observe_and_restore/0, normalize: &verify/1}}
    end
  end

  defp setup(running) do
    fn ->
      Process.put(__MODULE__, {running, running?(), :logger.get_primary_config()})
      set_running(running)
    end
  end

  defp observe_and_restore do
    running_after_call = running?()
    {starting, initial, primary} = Process.delete(__MODULE__)
    set_running(initial)
    :ok = :logger.set_primary_config(primary)
    {starting, running_after_call, initial, running?()}
  end

  defp verify({{:ok, :ok}, {true, false, restored, restored}} = observation), do: observation
  defp verify({{:ok, {:error, {:not_started, :logger}}}, {false, false, restored, restored}} = observation),
    do: observation
  defp verify(observation), do: {:invalid_observation, observation}

  defp running?, do: List.keymember?(Application.started_applications(), :logger, 0)

  defp set_running(running) do
    case {running, running?()} do
      {true, false} -> :ok = Application.start(:logger)
      {false, true} -> :ok = Application.stop(:logger)
      {same, same} -> :ok
    end
  end
end
