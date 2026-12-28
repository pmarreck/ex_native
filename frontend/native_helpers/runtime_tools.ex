defmodule ExNative.Std.Erlang.RuntimeTools do
  @moduledoc false

  # Native programs have no BEAM tracer. Accept an ordinary boot, but
  # leave any saved trace untouched and report unsupported requests.
  def start(:normal, []) do
    case Application.get_env(:runtime_tools, :ttb_autostart_module, :ttb_autostart) do
      :ttb_autostart ->
        if File.exists?("ttb_autostart.bin") do
          {:error, :unsupported_trace_resume}
        else
          :ok = Application.put_env(:runtime_tools, :ttb_autostart_module, :ttb_autostart)
          start_supervisor()
        end

      _ ->
        {:error, :unsupported_trace_module}
    end
  end

  defp start_supervisor do
    Supervisor.start_link(
      [
        %{
          id: :ttb_autostart,
          start: {:ttb_autostart, :start_link, []},
          restart: :temporary,
          shutdown: 3000,
          type: :worker
        }
      ],
      strategy: :one_for_one,
      name: :runtime_tools_sup,
      max_restarts: 0,
      max_seconds: 3600
    )
  end

  def stop(_state), do: :ok
end

defmodule ExNative.Std.Erlang.TtbAutostart do
  @moduledoc false

  # The private helper name has already expanded by the time the
  # compiler links these functions under their public OTP module.
  def start_link, do: GenServer.start_link(:ttb_autostart, :idle, [])

  def init(:idle), do: {:ok, :idle, 10_000}
  def handle_info(:timeout, state), do: {:stop, :normal, state}
end
