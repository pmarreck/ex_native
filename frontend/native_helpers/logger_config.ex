defmodule ExNative.Native.LoggerFilters do
  @moduledoc false

  def filter_event(_event, [], :stop), do: :stop
  def filter_event(event, [], :log), do: {:log, event}

  def filter_event(event, [{_id, {callback, argument}} | rest], default) do
    case callback.(event, argument) do
      :stop -> :stop
      :ignore -> filter_event(event, rest, default)
      %{level: level, msg: _message, meta: metadata} = filtered
          when :erlang.andalso(is_atom(level), is_map(metadata)) ->
        filter_event(filtered, rest, :log)
    end
  end

  def filter_event(_event, _filters, _default), do: :erlang.error(:badarg)
end

defmodule ExNative.Native.LoggerConfig do
  @moduledoc false

  def replace_entry({_, metadata, filter_default, filters}, :level, value),
    do: {value, metadata, filter_default, filters}

  def replace_entry({level, _, filter_default, filters}, :metadata, value),
    do: {level, value, filter_default, filters}

  def replace_entry({level, metadata, filter_default, _}, :filters, value),
    do: {level, metadata, filter_default, value}

  def replace_entry({level, metadata, _, filters}, :filter_default, value),
    do: {level, metadata, value, filters}

  def validate_entries([]), do: :ok

  def validate_entries([{key, value} | rest]) do
    case validate_entry(key, value) do
      :ok -> validate_entries(rest)
      error -> error
    end
  end

  def validate_entry(:level, level) do
    case rank(level) do
      :invalid -> {:error, {:invalid_level, level}}
      _ -> :ok
    end
  end

  def validate_entry(:metadata, metadata) when is_map(metadata), do: :ok
  def validate_entry(:filter_default, :log), do: :ok
  def validate_entry(:filter_default, :stop), do: :ok
  def validate_entry(:filter_default, value), do: {:error, {:invalid_filter_default, value}}
  def validate_entry(:filters, filters), do: validate_filters(filters)
  def validate_entry(key, value), do: {:error, {:invalid_primary_config, {key, value}}}

  def validate_filters([]), do: :ok

  def validate_filters([{id, {callback, _arg}} | rest])
       when :erlang.andalso(is_atom(id), is_function(callback, 2)),
       do: validate_filters(rest)

  def validate_filters([entry | _rest]), do: {:error, {:invalid_filter, entry}}
  def validate_filters(value), do: {:error, {:invalid_filters, value}}

  def rank(:all), do: 0
  def rank(:debug), do: 1
  def rank(:info), do: 2
  def rank(:notice), do: 3
  def rank(:warning), do: 4
  def rank(:error), do: 5
  def rank(:critical), do: 6
  def rank(:alert), do: 7
  def rank(:emergency), do: 8
  def rank(:none), do: 9
  def rank(_), do: :invalid
end
