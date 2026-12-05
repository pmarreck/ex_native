defmodule EnvironmentDeadlineBoundary do
  def main do
    [supplied] = System.argv()
    timeout =
      case supplied do
        "atom" -> :invalid_timeout
        text -> String.to_integer(text)
      end

    observe(:raw, fn -> :application.set_env(:exnative_deadline_boundary, :value, :changed, timeout) end)
    observe(:options, fn -> Application.put_env(:exnative_deadline_boundary, :value, :changed, timeout: timeout) end)
    observe(:batch, fn -> Application.put_all_env([{:exnative_deadline_boundary, [value: :changed]}], timeout: timeout) end)
    IO.puts("complete")
  end

  defp observe(route, update) do
    :ok = Application.put_env(:exnative_deadline_boundary, :value, :old)
    :ok = :sys.suspend(:application_controller)

    outcome =
      try do
        update.()
      catch
        :error, reason -> {:error, reason}
        :exit, {{reason, [_first_frame | _]}, {:gen_server, :call, args}} ->
          {:exit, reason, args}
      after
        :ok = :sys.resume(:application_controller)
      end

    :ok = Application.put_env(:exnative_deadline_boundary, :barrier, :processed)
    late_reply =
      receive do
        {[:alias | reference], reply} when is_reference(reference) ->
          case route do
            :raw ->
              {:late_reply, reply, :erlang.unalias(reference), :erlang.demonitor(reference, [:info])}

            _ ->
              {:late_reply, reply, :erlang.demonitor(reference, [:info]), :erlang.unalias(reference)}
          end
      after
        0 -> :no_late_reply
      end
    IO.inspect({route, outcome, Application.get_env(:exnative_deadline_boundary, :value), late_reply})
  end
end
