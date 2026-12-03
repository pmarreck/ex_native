defmodule NativeProcessAliasContract do
  def main do
    explicit()
    reply()
    selective_reply()
    owner()
    priority()
    IO.inspect(registered_send())
    IO.inspect(invalid_options())
    IO.inspect(invalid_send(self(), [:bogus]))
    IO.inspect(invalid_send(self(), [:priority | :improper]))
    IO.inspect(invalid_send(:native_alias_unregistered, []))
    IO.inspect(invalid_send(3, []))
    IO.inspect(invalid_send(3, [:bogus]))
  end

  defp explicit do
    alias_ref = Process.alias()
    IO.inspect(is_reference(alias_ref))
    IO.inspect(send(alias_ref, {:ordinary, 14}))
    receive do
      {:ordinary, value} -> IO.inspect(value)
    end

    IO.inspect(Process.unalias(alias_ref))
    IO.inspect(Process.unalias(alias_ref))
    IO.inspect(send(alias_ref, :closed_alias))
    IO.inspect(send(make_ref(), :bare_reference))
    send(self(), :barrier)
    receive do
      :closed_alias -> IO.inspect(:leaked_closed_alias)
      :bare_reference -> IO.inspect(:leaked_bare_reference)
      :barrier -> IO.inspect(:closed)
    end
  end

  defp reply do
    alias_ref = Process.alias([:explicit_unalias, :reply])
    send(alias_ref, :first)
    send(alias_ref, :second)
    receive do
      :first -> IO.inspect(:first)
    end

    IO.inspect(Process.unalias(alias_ref))
    send(self(), :barrier)
    receive do
      :second -> IO.inspect(:leaked_second_reply)
      :barrier -> IO.inspect(:reply_consumed)
    end
  end

  defp owner do
    alias_ref = Process.alias([:reply, :explicit_unalias])

    spawn(fn ->
      revoked = Process.unalias(alias_ref)
      send(alias_ref, {:non_owner, revoked})
    end)

    receive do
      {:non_owner, revoked} -> IO.inspect(revoked)
    end
    IO.inspect(Process.unalias(alias_ref))
  end

  defp selective_reply do
    parent = self()
    alias_ref = Process.alias([:reply])

    spawn(fn ->
      send(alias_ref, :kept_reply)
      send(alias_ref, :dropped_reply)
      send(parent, :sender_finished)
    end)

    # The sender's signals arrive in order. The first reply disables the
    # alias even though the selective receive leaves that reply queued.
    receive do
      :sender_finished -> :ok
    end

    IO.inspect(Process.unalias(alias_ref))
    send(self(), :barrier)
    first =
      receive do
        :kept_reply -> :kept_reply
        :dropped_reply -> :leaked_dropped_reply
        :barrier -> :lost_kept_reply
      end

    IO.inspect(first)
    case first do
      :lost_kept_reply -> :ok
      _ ->
        receive do
          :dropped_reply -> IO.inspect(:leaked_dropped_reply)
          :barrier -> IO.inspect(:only_one_reply)
        end
    end
  end

  defp invalid_options do
    _ = Process.alias([:invalid])
    :accepted
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp priority do
    parent = self()
    priority_alias = Process.alias([:priority, :reply])
    ordinary_alias = Process.alias()

    spawn(fn ->
      first = Process.send(parent, :ordinary, [:nosuspend, :noconnect])
      second = Process.send(ordinary_alias, :ordinary_alias, [:priority])
      third = Process.send(priority_alias, :priority, [:priority])
      send(parent, {:sent, first, second, third})
    end)

    receive do
      {:sent, first, second, third} -> IO.inspect({first, second, third})
    end

    IO.inspect(next_message())
    IO.inspect(next_message())
    IO.inspect(next_message())
    IO.inspect({Process.unalias(priority_alias), Process.unalias(ordinary_alias)})
    IO.inspect(Process.send(make_ref(), :inactive, [:priority]))
  end

  defp next_message do
    receive do
      :ordinary -> :ordinary
      :ordinary_alias -> :ordinary_alias
      :priority -> :priority
    end
  end

  defp registered_send do
    true = Process.register(self(), :native_alias_registered)
    result = Process.send(:native_alias_registered, :registered, [])
    receive do
      :registered -> result
    end
  end

  defp invalid_send(recipient, options) do
    _ = Process.send(recipient, :invalid, options)
    :accepted
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
