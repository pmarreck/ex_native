defmodule EnvHelper do
  def settings, do: {Application.get_env(:env_helper, :mode), Application.fetch_env!(:env_helper, :level)}
end
