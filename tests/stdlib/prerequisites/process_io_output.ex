defmodule NativeProcessIOOutputContract do
  def main do
    owner = self()
    default_leader = :erlang.group_leader()
    device = spawn(fn -> serve(owner) end)
    Process.register(device, :native_output_device)

    show({:io.put_chars(device, "direct"), observed()})
    show({:io.put_chars(:native_output_device, ["λ", [233], 120]), observed()})
    show({:io.put_chars(device, [0x110000]), observed()})
    show({:io.put_chars(device, 42), observed()})
    show({failed_write(device, "reject"), observed()})
    show({IO.write(device, :public), observed()})
    show({IO.write(:native_output_device, [97, "λ"]), observed()})
    show({IO.puts(device, :line), observed()})
    show({IO.puts(:native_output_device, ["λ", [233]]), observed()})

    :erlang.group_leader(device, owner)
    group_result = :io.put_chars("leader")
    group_request = observed()
    public_result = IO.write(42)
    public_request = observed()
    line_result = IO.puts(42)
    line_request = observed()
    :erlang.group_leader(default_leader, owner)
    show({group_result, group_request})
    show({public_result, public_request})
    show({line_result, line_request})

    show(failed_write(owner, "self"))
    show(failed_write(:native_missing_output_device, "missing"))
    show(invalid_device())

    ending = spawn(fn ->
      receive do
        {:io_request, _, _, _} -> :ok
      end
    end)
    show(failed_write(ending, "ended"))

    :io.put_chars("host output\n")
    :io.put_chars(:standard_error, "actor stderr")
    IO.write(:stdio, "public host output\n")
    IO.write(:stderr, "public stderr")
    IO.puts(:standard_error, " line")
    Process.unregister(:native_output_device)
    send(device, :stop)
    IO.puts("completed")
  end

  defp failed_write(device, text) do
    :io.put_chars(device, text)
  catch
    :error, reason -> reason
  end

  defp invalid_device do
    :io.put_chars(17, "invalid")
  rescue
    FunctionClauseError -> :function_clause
  end

  defp show(value), do: IO.inspect(value, charlists: :as_lists, binaries: :as_binaries)

  defp observed do
    receive do
      {:observed_output, caller, reference, data} ->
        {caller === self(), is_reference(reference), data}
    end
  end

  defp serve(owner) do
    receive do
      {:io_request, caller, reference, {:put_chars, :unicode, data}} when is_pid(caller) ->
        reply =
          case data do
            "reject" -> {:error, {:no_translation, :unicode, :latin1}}
            _ -> :ok
          end

        send(owner, {:observed_output, caller, reference, data})
        send(caller, {:io_reply, reference, reply})
        serve(owner)

      :stop ->
        :ok
    end
  end
end
