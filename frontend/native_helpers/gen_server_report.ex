defmodule ExNative.Std.GenServer do
  @moduledoc false

  # Returning a PID is independent of liveness. Resolve only local names.
  def whereis(pid) when is_pid(pid), do: pid
  def whereis(name) when is_atom(name), do: Process.whereis(name)
  def whereis({name, host}) when is_atom(name) and name != :global and is_atom(host) do
    if host == node(), do: Process.whereis(name), else: {name, host}
  end

  def format_report(%{label: {GenServer, :no_handle_info},
                      report: %{module: module, name: name, message: message}}) do
    {~c"~p ~p received unexpected message in handle_info/2: ~p~n", [module, name, message]}
  end
end

defmodule ExNative.Native.ServerDirectory do
  @moduledoc false

  def resolve(directory, key) do
    case directory.whereis_name(key) do
      :undefined -> nil
      pid when is_pid(pid) -> pid
    end
  end
end
