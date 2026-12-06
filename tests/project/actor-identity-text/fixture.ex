defmodule NativeActorIdentityText do
  def main do
    parent = self()
    child = spawn(fn ->
      send(parent, {:ready, self()})
      receive do :stop -> :ok end
    end)
    receive do {:ready, ^child} -> :ok end
    monitor = Process.monitor(child)
    reference = make_ref()

    parent_text = pid_text(parent)
    child_text = pid_text(child)
    IO.inspect({is_list(parent_text), pid_matches(parent_text, parent)})
    IO.inspect({is_list(child_text), pid_matches(child_text, child)})
    IO.inspect({:distinct_pids, parent_text !== child_text})

    monitor_text = reference_text(monitor)
    reference_text = reference_text(reference)
    IO.inspect({reference_matches(monitor_text, monitor), reference_matches(reference_text, reference)})
    IO.inspect({:distinct_references, monitor_text !== reference_text})
    IO.inspect({pid_error(nil), reference_error(:invalid)})

    send(child, :stop)
    receive do {:DOWN, ^monitor, :process, ^child, :normal} -> IO.puts("completed") end
  end

  defp pid_text(pid), do: :erlang.pid_to_list(pid)
  defp reference_text(reference), do: :erlang.ref_to_list(reference)

  defp pid_matches(characters, pid) do
    text = List.to_string(characters)
    :erlang.andalso(String.starts_with?(text, "<"),
      :erlang.andalso(String.ends_with?(text, ">"), <<"#PID", text::binary>> === inspect(pid)))
  end

  defp reference_matches(characters, reference) do
    text = List.to_string(characters)
    :erlang.andalso(String.starts_with?(text, "#Ref<"),
      String.replace_prefix(text, "#Ref", "#Reference") === inspect(reference))
  end

  defp pid_error(value) do
    :erlang.pid_to_list(value)
  catch
    :error, reason -> reason
  end

  defp reference_error(value) do
    :erlang.ref_to_list(value)
  catch
    :error, reason -> reason
  end
end
