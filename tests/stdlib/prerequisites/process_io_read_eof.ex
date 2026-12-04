defmodule NativeProcessIOReadEofContract do
  def main do
    IO.inspect(read(["one\n", "two", :eof], :prompted), charlists: :as_lists)
    IO.inspect(read([[111, [110, 101], 10], [116, 119, 111], :eof], :plain), charlists: :as_lists)
    IO.inspect(read(["one\n", [116, 119, 111], :eof], :plain), charlists: :as_lists)
    IO.inspect(read([[111, 110, 101, 10], "two", :eof], :plain), charlists: :as_lists)
    IO.inspect(read([:eof], :plain))
    IO.inspect(read(["discarded", {:error, :estale}], :plain))
  end

  defp read(replies, mode) do
    owner = self()
    device = spawn(fn -> serve(owner, replies) end)

    result =
      case mode do
        :prompted -> IO.getn(device, "once?", :eof)
        :plain -> IO.read(device, :eof)
      end

    {result, prompts(replies)}
  end

  defp prompts([]), do: []

  defp prompts([_ | rest]) do
    receive do
      {:observed_prompt, prompt} -> [prompt | prompts(rest)]
    end
  end

  defp serve(_owner, []), do: :ok

  defp serve(owner, [reply | rest]) do
    receive do
      {:io_request, caller, reference, {:get_line, :unicode, prompt}} when is_pid(caller) ->
        send(owner, {:observed_prompt, prompt})
        send(caller, {:io_reply, reference, reply})
        serve(owner, rest)
    end
  end
end
