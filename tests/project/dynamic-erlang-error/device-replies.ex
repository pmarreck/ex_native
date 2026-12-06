defmodule IoBinwriteErrorControl do
  def main do
    run(:success)
    run(:atom)
    run(:normalizing_tuple)
    run(:ordinary_tuple)
  end

  defp run(mode) do
    device = spawn(fn ->
      receive do
        {:io_request, caller, reference, {:put_chars, :latin1, _data}} ->
          send(caller, {:io_reply, reference, reply(mode)})
      end
    end)

    try do
      IO.inspect(IO.binwrite(device, "data"))
    rescue
      error in ArgumentError -> IO.inspect({:argument, Exception.message(error)})
      error in MatchError -> IO.inspect({:match, error.term})
    catch
      :error, reason -> IO.inspect({:erlang, reason})
    end
  end

  defp reply(:success), do: :ok
  defp reply(:atom), do: {:error, :badarg}
  defp reply(:normalizing_tuple), do: {:error, {:badmatch, "value"}}
  defp reply(:ordinary_tuple), do: {:error, {:no_translation, :unicode, :latin1}}
end
