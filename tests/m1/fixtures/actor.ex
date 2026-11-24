defmodule ActorCase do
  def main, do: worker()
  defp worker, do: spawn(fn -> :ok end)
end
