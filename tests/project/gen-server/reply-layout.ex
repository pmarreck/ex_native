defmodule GenServerReplyLayout do
  def init(text), do: {:ok, text}

  def handle_call(:snapshot, _caller, text), do: {:reply, {text, text}, text}
  def handle_call(:text, _caller, text), do: {:reply, text, text}
  def handle_call(:close, _caller, text), do: {:stop, :normal, {:closed, text}, text}

  def main do
    {:ok, server} = GenServer.start(__MODULE__, "ready")
    IO.inspect(GenServer.call(server, :snapshot))
    IO.inspect(GenServer.call(server, :text))
    IO.inspect(GenServer.call(server, :close))
  end
end
