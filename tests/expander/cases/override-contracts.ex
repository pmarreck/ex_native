defmodule OtpContract do
  @server GenServer.behaviour_info(:optional_callbacks)
  @erlang :gen_server.behaviour_info(:optional_callbacks)

  def run do
    IO.inspect(GenServer.behaviour_info(:callbacks))
    IO.inspect(GenServer.behaviour_info(:optional_callbacks))
    IO.inspect(:gen_server.behaviour_info(:callbacks))
    IO.inspect(:gen_server.behaviour_info(:optional_callbacks))
    IO.inspect({@server, @erlang})
    IO.inspect(Application.behaviour_info(:callbacks))
    IO.inspect(Application.behaviour_info(:optional_callbacks))
    IO.inspect(:application.behaviour_info(:callbacks))
    IO.inspect(:application.behaviour_info(:optional_callbacks))
    IO.inspect(Supervisor.behaviour_info(:callbacks))
    IO.inspect(Supervisor.behaviour_info(:optional_callbacks))
    IO.inspect(:supervisor.behaviour_info(:callbacks))
    IO.inspect(:supervisor.behaviour_info(:optional_callbacks))
  end
end
