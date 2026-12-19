defmodule OtpQueries do
  def read(key) do
    callback = &:gen_server.behaviour_info/1
    IO.inspect(callback.(key))
    IO.inspect(GenServer.behaviour_info(key))
    IO.inspect(:supervisor.behaviour_info(key))
    IO.inspect(Application.behaviour_info(key))
  end

  def run do
    read(:callbacks)
    read(:optional_callbacks)
  end
end
