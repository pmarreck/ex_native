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

    # Pinned Elixir 1.20.5 uses the provider location for these callbacks.
    # Keep the definition and raise sites distinct from the user's use line.
    call_error = quote file: "/build/source/lib/elixir/lib/gen_server.ex", line: 936 do
      raise "attempted to call GenServer #{inspect(unquote(identity))} but no handle_call/3 clause was provided"
    end
    call = quote file: "/build/source/lib/elixir/lib/gen_server.ex", line: 926 do
      def handle_call(_, _, _), do: unquote(call_error)
    end
    cast_error = quote file: "/build/source/lib/elixir/lib/gen_server.ex", line: 981 do
      raise "attempted to cast GenServer #{inspect(unquote(identity))} but no handle_cast/2 clause was provided"
    end
    cast = quote file: "/build/source/lib/elixir/lib/gen_server.ex", line: 971 do
      def handle_cast(_, _), do: unquote(cast_error)
    end

    child = quote file: "/build/source/lib/elixir/lib/gen_server.ex", line: 911 do
      def child_spec(arg), do: unquote(spec(opts))
    end
    info = quote file: "/build/source/lib/elixir/lib/gen_server.ex", line: 944 do
      def handle_info(message, state) do
        name = unquote(identity)
        report = %{label: {GenServer, :no_handle_info},
                   report: %{module: __MODULE__, name: name, message: message}}
        :logger.error(report, %{domain: [:otp, :elixir], error_logger: %{tag: :error_msg},
                                 report_cb: &GenServer.format_report/1})
        {:noreply, state}
      end
    end
    terminate = quote file: "/build/source/lib/elixir/lib/gen_server.ex", line: 989 do
      def terminate(_, _), do: :ok
    end
    change = quote file: "/build/source/lib/elixir/lib/gen_server.ex", line: 994 do
      def code_change(_, state, _), do: {:ok, state}
    end

    quote do
      @behaviour GenServer
      @before_compile GenServer
      unquote(child)
      unquote(call)
      unquote(cast)
      unquote(info)
      unquote(terminate)
      unquote(change)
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
    ExNative.Macros.ChildSpec.overrides(options, base)
  end
end
