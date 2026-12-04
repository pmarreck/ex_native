defmodule ExNative.Native.SystemTime do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def monotonic_time(unit, caller), do: :erlang.monotonic_time(parts(unit, caller))
  def system_time(unit, caller), do: :erlang.system_time(parts(unit, caller))
  def os_time(unit, caller), do: :os.system_time(parts(unit, caller))
  def time_offset(unit, caller), do: :erlang.time_offset(parts(unit, caller))

  def convert_time_unit(time, from, to, caller) do
    :erlang.convert_time_unit(time, parts(from, caller), parts(to, caller))
  end

  defp parts(:second, _caller), do: 1
  defp parts(:millisecond, _caller), do: 1_000
  defp parts(:microsecond, _caller), do: 1_000_000
  defp parts(:nanosecond, _caller), do: 1_000_000_000
  defp parts(:native, _caller), do: :erlang.convert_time_unit(1, :second, :native)

  defp parts(:seconds, caller), do: :exnative_bif.deprecated_time_unit(:seconds, caller)
  defp parts(:milliseconds, caller), do: :exnative_bif.deprecated_time_unit(:milliseconds, caller)
  defp parts(:microseconds, caller), do: :exnative_bif.deprecated_time_unit(:microseconds, caller)
  defp parts(:nanoseconds, caller), do: :exnative_bif.deprecated_time_unit(:nanoseconds, caller)
  defp parts(:milli_seconds, caller), do: :exnative_bif.deprecated_time_unit(:milli_seconds, caller)
  defp parts(:micro_seconds, caller), do: :exnative_bif.deprecated_time_unit(:micro_seconds, caller)
  defp parts(:nano_seconds, caller), do: :exnative_bif.deprecated_time_unit(:nano_seconds, caller)

  defp parts(unit, _caller) when is_integer(unit) do
    case unit > 0 do
      true -> unit
      false -> :erlang.error(invalid_unit(unit))
    end
  end

  defp parts(unit, _caller), do: :erlang.error(invalid_unit(unit))

  defp invalid_unit(unit) do
    message =
      <<"unsupported time unit. Expected :second, :millisecond, ",
        ":microsecond, :nanosecond, or a positive integer, got ", Kernel.inspect(unit)::binary>>

    ArgumentError.exception(message)
  end
end
