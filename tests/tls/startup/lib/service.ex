defmodule Service do
  def main do
    false = is_pid(Process.whereis(:ssl_manager))
    nil = Process.whereis(:ssl_manager)
    {:ok, [:crypto, :asn1, :public_key, :ssl, :tools]} = Application.ensure_all_started(:tools)
    :ok = :ssl.start()
    sup = Process.whereis(:ssl_sup)
    manager =
      case Process.whereis(:ssl_manager) do
        pid when is_pid(pid) -> pid
        _ -> raise "SSL manager missing"
      end
    true = is_pid(sup)
    true = is_pid(manager)
    true = sup != manager
    [] = Application.get_all_env(:ssl)
    versions = :ssl.versions()
    [:"tlsv1.3", :"tlsv1.2"] = Keyword.fetch!(versions, :supported)
    [:"tlsv1.3", :"tlsv1.2"] = Application.get_env(:ssl, :protocol_version)
    version = Application.spec(:ssl, :vsn)
    ^version = Keyword.fetch!(versions, :ssl_app)
    replacement = restart(manager, 5)
    ^sup = Process.whereis(:ssl_sup)
    true = Process.alive?(replacement)
    IO.puts("TLS ready")
    :ok = :ssl.stop()
    nil = Process.whereis(:ssl_manager)
    nil = Process.whereis(:ssl_sup)
    {:error, {:not_started, :ssl}} = :ssl.stop()
    :ok = Application.put_env(:ssl, :protocol_version, [:"tlsv1.3"])
    [:"tlsv1.3"] = Keyword.fetch!(:ssl.versions(), :supported)
    [:"tlsv1.3"] = Application.get_env(:ssl, :protocol_version)
    :ok = :ssl.start()
    true = is_pid(Process.whereis(:ssl_manager))
    false = manager == Process.whereis(:ssl_manager)
    [:"tlsv1.3"] = Keyword.fetch!(:ssl.versions(), :supported)
    :ok = Application.put_env(:ssl, :protocol_version, :"tlsv1.2")
    [:"tlsv1.2"] = Keyword.fetch!(:ssl.versions(), :supported)
    :"tlsv1.2" = Application.get_env(:ssl, :protocol_version)
    :ok = Application.put_env(:ssl, :protocol_version, [:"tlsv1.2", :"tlsv1.3"])
    [:"tlsv1.2", :"tlsv1.3"] = Keyword.fetch!(:ssl.versions(), :supported)
    :ok = Application.put_env(:ssl, :protocol_version, [])
    [:"tlsv1.3", :"tlsv1.2"] = Keyword.fetch!(:ssl.versions(), :supported)
    [:"tlsv1.3", :"tlsv1.2"] = Application.get_env(:ssl, :protocol_version)
    IO.puts("TLS restarted")
    :ok = :ssl.stop()
  end

  # OTP allows ten restarts per hour. Five consecutive exits distinguish
  # this from the default Supervisor limit of three in five seconds.
  defp restart(manager, 0), do: manager

  defp restart(manager, remaining) do
    ref = Process.monitor(manager)
    true = Process.exit(manager, :kill)
    receive do
      {:DOWN, ^ref, :process, ^manager, :killed} -> :ok
    end
    restart(replacement(manager), remaining - 1)
  end

  # DOWN and the link signal to the supervisor have separate recipients.
  # Yield while the supervisor handles the exit, even on one worker.
  @spec replacement(pid()) :: pid()
  defp replacement(previous) do
    case Process.whereis(:ssl_manager) do
      new when is_pid(new) and new != previous -> new
      _ ->
        :erlang.yield()
        replacement(previous)
    end
  end

  # The native backend supports only TLS 1.2 and 1.3. Reject a mixed
  # setting as a whole, with no partial registration or silent downgrade.
  def unsupported do
    versions = [:"tlsv1.2", :"tlsv1.1"]
    :ok = Application.put_env(:ssl, :protocol_version, versions)
    {:error,
     {:ssl,
      {{:shutdown, {:failed_to_start_child, :ssl_manager,
         {:unsupported_ssl_option, {:protocol_version, ^versions}}}},
       {:ssl_app, :start, [:normal, []]}}}} = Application.ensure_all_started(:tools)
    nil = Process.whereis(:ssl_manager)
    nil = Process.whereis(:ssl_sup)
    ^versions = Application.get_env(:ssl, :protocol_version)
    IO.puts("unsupported setting rejected")
  end
end
