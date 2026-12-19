defmodule Agent do
  defmacro __using__(opts) do
    base = quote(do: %{id: __MODULE__, start: {__MODULE__, :start_link, [arg]}})
    quote do
      def child_spec(arg), do: unquote(ExNative.Macros.ChildSpec.overrides(opts, base))
      defoverridable child_spec: 1
    end
  end
end

defmodule Task do
  defmacro __using__(opts) do
    base = quote(do: %{id: __MODULE__, start: {__MODULE__, :start_link, [arg]}, restart: :temporary})
    quote do
      def child_spec(arg), do: unquote(ExNative.Macros.ChildSpec.overrides(opts, base))
      defoverridable child_spec: 1
    end
  end
end

defmodule Supervisor do
  defmacro __using__(opts) do
    base = quote(do: %{id: __MODULE__, start: {__MODULE__, :start_link, [arg]}, type: :supervisor})
    quote do
      import Supervisor.Spec
      @behaviour Supervisor
      def child_spec(arg), do: unquote(ExNative.Macros.ChildSpec.overrides(opts, base))
      defoverridable child_spec: 1
    end
  end
end

defmodule DynamicSupervisor do
  defmacro __using__(opts) do
    base = quote(do: %{id: __MODULE__, start: {__MODULE__, :start_link, [arg]}, type: :supervisor})
    quote do
      @behaviour DynamicSupervisor
      def child_spec(arg), do: unquote(ExNative.Macros.ChildSpec.overrides(opts, base))
      defoverridable child_spec: 1
    end
  end
end
