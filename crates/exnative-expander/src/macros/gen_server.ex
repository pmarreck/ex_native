defmodule GenServer do
  defmacro __using__(opts) do
    # Look up the current name when a callback runs. A process can be
    # registered or renamed after its initializer returns.
    identity = quote do
      case :erlang.process_info(self(), :registered_name) do
        {:registered_name, registered} -> registered
        _ -> self()
      end
    end

    quote do
      @behaviour GenServer
      @before_compile GenServer
      def child_spec(arg), do: unquote(spec(opts))
      def handle_call(_, _, _) do
        raise "attempted to call GenServer #{inspect(unquote(identity))} but no handle_call/3 clause was provided"
      end
      def handle_cast(_, _) do
        raise "attempted to cast GenServer #{inspect(unquote(identity))} but no handle_cast/2 clause was provided"
      end
      def handle_info(message, state) do
        name = unquote(identity)
        report = %{label: {GenServer, :no_handle_info},
                   report: %{module: __MODULE__, name: name, message: message}}
        :logger.error(report, %{domain: [:otp, :elixir], error_logger: %{tag: :error_msg},
                                 report_cb: &GenServer.format_report/1})
        {:noreply, state}
      end
      def terminate(_, _), do: :ok
      def code_change(_, state, _), do: {:ok, state}
      defoverridable child_spec: 1, handle_call: 3, handle_cast: 2, handle_info: 2, terminate: 2, code_change: 3
    end
  end

  defmacro __before_compile__(env) do
    if Module.defines?(env.module, {:init, 1}, :def) do
      :ok
    else
      quote do
        def init(arg), do: {:ok, arg}
      end
    end
  end

  defp spec(options) do
    base = quote(do: %{id: __MODULE__, start: {__MODULE__, :start_link, [arg]}})
    overrides(options, base)
  end

  # Preserve the order in which values run, even for repeated keys.
  defp overrides([], child), do: child
  defp overrides([{key, value} | rest], child)
       when key in [:id, :start, :restart, :shutdown, :type, :modules, :significant] do
    updated = quote(do: Map.put(unquote(child), unquote(key), unquote(at_definition(value))))
    overrides(rest, updated)
  end

  defp overrides(opts, child) do
    quote(do: Supervisor.child_spec(unquote(child), unquote(at_definition(opts))))
  end

  # A fragment evaluates the option in the using module before storing
  # child_spec/1. A value that happens to look like code remains data.
  defp at_definition(value) do
    {:unquote, [], [quote(do: Macro.escape(unquote(value)))]}
  end
end
