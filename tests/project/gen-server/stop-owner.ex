defmodule StopOwner do
  def run do
    Process.register(self(), :owner)
    :yes = :global.register_name(:owner, self())
    for address <- [{:global, :owner}, {:owner, node()}] do
      try do
        :gen_server.stop(address)
      catch
        :exit, {:calling_self, {:sys, :terminate, [pid, :normal, :infinity]}} ->
          IO.inspect(pid == self())
      end
    end
  end
end
