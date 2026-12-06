defmodule ApplicationRegistryObservation do
  def await_retirement(controller, leader) do
    receive do
      {:trace, ^controller, :call, {:ets, :match_delete, arguments}} ->
        # Calls and returns from the controller are ordered. Consume each
        # pair so a return for another application's leader cannot release us.
        receive do
          {:trace, ^controller, :return_from, {:ets, :match_delete, 2}, true} ->
            case arguments do
              [:ac_tab, {{:application_master, :_}, ^leader}] -> :ok
              _ -> await_retirement(controller, leader)
            end
        end
    end
  end
end

Logger.configure(level: :none)
controller = Process.whereis(:application_controller)
trace = {:ets, :match_delete, 2}
pattern = [{[:ac_tab, {{:application_master, :_}, :_}], [], [{:return_trace}]}]
1 = :erlang.trace_pattern(trace, pattern, [])
1 = :erlang.trace(controller, true, [:call])

try do
  NativeStopContract.observe(&ApplicationRegistryObservation.await_retirement(controller, &1))
after
  :erlang.trace(controller, false, [:call])
  :erlang.trace_pattern(trace, false, [])
end
