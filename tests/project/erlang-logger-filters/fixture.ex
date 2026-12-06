defmodule NativeErlangLoggerFilters do
  def main do
    event = %{meta: %{domain: [:otp, :sasl]}, level: :warning,
              msg: {:report, %{label: {:supervisor, :progress}}}}
    missing = %{meta: %{}, level: :debug, msg: {:string, "message"}}

    show(domain(event, {:log, :sub, [:otp]}) === event)
    show(domain(event, {:stop, :super, [:otp, :sasl, :more]}))
    show(domain(event, {:stop, :equal, [:otp, :sasl]}))
    show(domain(event, {:stop, :equal, [:otp]}))
    show(domain(event, {:stop, :not_equal, [:otp]}))
    show(domain(event, {:stop, :undefined, []}))
    show(domain(missing, {:log, :undefined, []}) === missing)
    show(domain(missing, {:stop, :not_equal, [:otp]}))
    show(domain(%{meta: %{domain: :invalid}}, {:stop, :sub, []}))
    show(domain(%{meta: :invalid}, {:stop, :undefined, []}))
    show(domain(%{}, {:stop, :sub, []}))
    show(domain(event, {:stop, :unknown, []}))
    show(domain(event, {:stop, :sub, :invalid}))

    show(level(event, {:log, :eq, :warning}) === event)
    show(level(event, {:stop, :neq, :warning}))
    show(level(event, {:stop, :lt, :error}))
    show(level(event, {:stop, :gt, :info}))
    show(level(event, {:stop, :lteq, :warning}))
    show(level(event, {:stop, :gteq, :warning}))
    show(level(event, {:stop, :gt, :warning}))
    show(level(event, {:stop, :eq, :all}))
    show(level(event, {:stop, :bad_op, :info}))

    show(progress(event, :log) === event)
    show(progress(event, :stop))
    show(progress(missing, :stop))
    show(progress(event, :reject))

    show(remote(%{meta: %{gl: self()}}, :stop))
    show(remote(%{meta: %{gl: :invalid}}, :log))
    show(remote(missing, :stop))
    show(remote(missing, :reject))
    IO.puts("completed")
  end

  defp show(result) when is_atom(result), do: IO.inspect(result)
  defp show({:badmap, value}) when is_atom(value), do: IO.inspect({:badmap, value})

  defp domain(event, arguments) do
    :logger_filters.domain(event, arguments)
  catch
    :error, reason -> reason
  end

  defp level(event, arguments) do
    :logger_filters.level(event, arguments)
  catch
    :error, reason -> reason
  end

  defp progress(event, action) do
    :logger_filters.progress(event, action)
  catch
    :error, reason -> reason
  end

  defp remote(event, action) do
    :logger_filters.remote_gl(event, action)
  catch
    :error, reason -> reason
  end
end
