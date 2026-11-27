# Calls into process services, which native builds report as needing the
# actor target at the outermost call.
defmodule NeedsActors do
  def start_applications, do: Application.ensure_all_started(:logger)

  def start_server, do: Agent.start_link(fn -> 0 end)
end
