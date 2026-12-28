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

  defmacro log(level, message_or_fun), do: log_at(level, message_or_fun, [], __CALLER__)
  defmacro log(level, message_or_fun, metadata), do: log_at(level, message_or_fun, metadata, __CALLER__)

  defp log_at(level, message_or_fun, metadata, caller) do
    location = location(caller)
    metadata = with_application(caller, metadata)

    quote do
      case Logger.__should_log__(unquote(level), __MODULE__) do
        nil -> :ok
        enabled ->
          Logger.__do_log__(enabled, unquote(message_or_fun), unquote(metadata), unquote(location))
      end
    end
  end

  defp do_log(level, message_or_fun, metadata, caller) do
    location = location(caller)
    metadata = with_application(caller, metadata)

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

  defp with_application(%{logger_app: nil}, metadata), do: metadata
  defp with_application(%{logger_app: app}, metadata) do
    quote do
      Map.merge(%{application: unquote(app)}, Map.new(unquote(metadata)))
    end
  end

  defp location(%{module: module, function: {name, arity}, logger_file: file, line: line}) do
    quote do
      %{file: unquote(file), line: unquote(line), mfa: {unquote(module), unquote(name), unquote(arity)}}
    end
  end

  defp location(_), do: quote(do: %{})
end
