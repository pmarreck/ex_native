defmodule ExNative.Std.GenServer do
  @moduledoc false

  def format_report(%{label: {GenServer, :no_handle_info},
                      report: %{module: module, name: name, message: message}}) do
    {~c"~p ~p received unexpected message in handle_info/2: ~p~n", [module, name, message]}
  end
end
