defmodule GlobalSend do
  def run do
    :yes = :global.register_name({:service, 7}, self())
    IO.inspect(:global.send({:service, 7}, :test) == self())
    receive do
      :test -> IO.puts("received")
    end
    try do
      :global.send(:missing, :other)
    catch
      :exit, reason -> IO.inspect(reason)
    end
  end
end
