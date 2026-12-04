defmodule NativePinnedMessagePayload do
  def main do
    recipient = self()
    token = make_ref()
    send(recipient, {:ready, :unrelated})
    send(recipient, {token, 42})

    payload =
      receive do
        {^token, value} -> value
      end

    send(recipient, {:ready, {:result, payload}})

    receive do
      {:ready, :unrelated} -> IO.inspect(:preserved)
    end

    receive do
      {:ready, {:result, result}} -> IO.inspect(result)
    end
  end
end
