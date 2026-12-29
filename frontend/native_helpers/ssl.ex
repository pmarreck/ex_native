defmodule ExNative.Std.Erlang.SslApp do
  @moduledoc false

  def start(:normal, []) do
    Supervisor.start_link(
      [
        %{
          id: :ssl_manager,
          start: {:ssl_manager, :start_link, []},
          restart: :permanent,
          shutdown: 5000,
          type: :worker
        }
      ],
      strategy: :one_for_one,
      max_restarts: 10,
      max_seconds: 3600,
      name: :ssl_sup
    )
  end

  def stop(_state), do: :ok
end

defmodule ExNative.Std.Erlang.SslManager do
  @moduledoc false

  def start_link, do: GenServer.start_link(:ssl_manager, [], name: :ssl_manager)

  def init([]) do
    case :exnative_bif.tls_provider_ready() do
      true -> configure(:application.get_all_env(:ssl))
      false -> {:stop, :tls_provider_unavailable}
    end
  end

  # Fail closed for application defaults the native transport cannot honor.
  defp configure([]), do: {:ok, :ready}
  defp configure([{:protocol_version, setting} | rest]) do
    case ExNative.Native.TlsOptions.versions(setting) do
      {:error, reason} -> {:stop, reason}
      _ -> configure(rest)
    end
  end

  defp configure([{:dtls_protocol_version, []} | rest]), do: configure(rest)
  defp configure([{name, _} | _]), do: {:stop, {:unsupported_ssl_option, name}}
end

defmodule ExNative.Native.TlsOptions do
  @moduledoc false

  def versions([]), do: [:"tlsv1.3", :"tlsv1.2"]
  def versions(:"tlsv1.3"), do: [:"tlsv1.3"]
  def versions(:"tlsv1.2"), do: [:"tlsv1.2"]
  def versions([:"tlsv1.3"]), do: [:"tlsv1.3"]
  def versions([:"tlsv1.2"]), do: [:"tlsv1.2"]
  def versions([:"tlsv1.3", :"tlsv1.2"]), do: [:"tlsv1.3", :"tlsv1.2"]
  def versions([:"tlsv1.2", :"tlsv1.3"]), do: [:"tlsv1.2", :"tlsv1.3"]
  def versions(other), do: {:error, {:unsupported_ssl_option, {:protocol_version, other}}}

  # Never cache a protocol restriction. It may change while the service
  # is up, and the query also works before the manager has started.
  def supported do
    case Application.get_env(:ssl, :protocol_version, []) do
      [] ->
        defaults = versions([])
        :ok = Application.put_env(:ssl, :protocol_version, defaults)
        defaults

      setting ->
        case versions(setting) do
          {:error, reason} -> :erlang.error(reason)
          valid -> valid
        end
    end
  end
end

defmodule ExNative.Std.Erlang.Ssl do
  @moduledoc false

  def start, do: start(:temporary)

  def start(:temporary), do: started(Application.ensure_all_started(:ssl, :temporary))
  def start(:permanent), do: started(Application.ensure_all_started(:ssl, :permanent))
  def start(:transient), do: started(Application.ensure_all_started(:ssl, :transient))

  defp started(result) do
    case result do
      {:ok, _} -> :ok
      {:error, reason} -> {:error, reason}
    end
  end

  def stop, do: Application.stop(:ssl)

  def versions do
    case Application.get_env(:ssl, :dtls_protocol_version, []) do
      [] -> :ok = Application.put_env(:ssl, :dtls_protocol_version, [])
      _ -> :erlang.error({:unsupported_ssl_option, :dtls_protocol_version})
    end
    versions = ExNative.Native.TlsOptions.supported()
    available = [:"tlsv1.3", :"tlsv1.2"]
    [
      ssl_app: ~c"11.6.0.7",
      supported: versions,
      supported_dtls: [],
      available: available,
      available_dtls: [],
      implemented: available,
      implemented_dtls: []
    ]
  end
end
