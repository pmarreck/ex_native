defmodule Logger do
  for level <- [:emergency, :alert, :critical, :error, :warning, :notice, :info, :debug] do
    defmacro unquote(level)(message_or_fun) do
      do_log(unquote(level), message_or_fun, [], __CALLER__)
    end

    defmacro unquote(level)(message_or_fun, metadata) do
      do_log(unquote(level), message_or_fun, metadata, __CALLER__)
    end
  end

  defmacro warn(message_or_fun), do: do_log(:warning, message_or_fun, [], __CALLER__)
  defmacro warn(message_or_fun, metadata), do: do_log(:warning, message_or_fun, metadata, __CALLER__)

  defmacro log(level, message_or_fun), do: do_log(level, message_or_fun, [], __CALLER__)
  defmacro log(level, message_or_fun, metadata), do: do_log(level, message_or_fun, metadata, __CALLER__)

  defmacro bare_log(level, message_or_fun), do: do_log(level, message_or_fun, [], __CALLER__)
  defmacro bare_log(level, message_or_fun, metadata), do: do_log(level, message_or_fun, metadata, __CALLER__)

  defp do_log(level, message_or_fun, metadata, caller) do
    location = location(caller)

    quote do
      level = unquote(level)

      case :logger.allow(level, __MODULE__) do
        true ->
          Logger.__do_log__(
            level,
            unquote(message_or_fun),
            unquote(metadata),
            unquote(location)
          )

        false ->
          :ok
      end
    end
  end

  defp location(%{module: module, function: {name, arity}, file: file, line: line}) do
    quote do
      %{file: unquote(file), line: unquote(line), mfa: {unquote(module), unquote(name), unquote(arity)}}
    end
  end

  defp location(%{file: file, line: line}) do
    quote do
      %{file: unquote(file), line: unquote(line)}
    end
  end
end
