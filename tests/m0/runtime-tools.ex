defmodule Tools do
  defstruct [:connection]

  def logger_start do
    {:ok, _} = Application.ensure_all_started(:tools)
    :error = Logger.level()
  end

  def logger_with_tools do
    logger()
    true = is_pid(Process.whereis(:runtime_tools_sup))
  end

  def logger do
    :error = logger_start()
    :ok = :logger.log(:info, "filtered", %{})
    {:ok, pid} = GenServer.start_link(Tools.Server, :ready)
    send(pid, :unexpected)
    :ok = GenServer.call(pid, :barrier)
    :ok = Logger.flush()
    :ok = GenServer.stop(pid)
    metadata()
  end

  def metadata do
    fields = [
      error_logger: %{tag: :error_msg},
      conn: %__MODULE__{connection: 5},
      day: ~D[2026-01-01],
      time_of_day: ~T[12:34:56.123],
      local: ~N[2026-02-03 04:05:06],
      utc: ~U[2026-03-04 05:06:07Z]
    ]
    text = Logger.Formatter.format([:metadata, :message], :info, "done",
      {{2026, 1, 1}, {0, 0, 0, 0}}, fields)
    rendered = IO.chardata_to_string(text)
    ^rendered = "day=#{~D[2026-01-01]} time_of_day=#{~T[12:34:56.123]} local=#{~N[2026-02-03 04:05:06]} utc=#{~U[2026-03-04 05:06:07Z]} done"
    IO.puts(rendered)
  end

  def main do
    nil = Application.spec(:xmerl, :vsn)
    {:error, {:already_loaded, :runtime_tools}} = Application.load(:runtime_tools)
    ~c"2.3.1" = Application.spec(:runtime_tools, :vsn)
    [:runtime_tools_sup] = Application.spec(:runtime_tools, :registered)
    [:kernel, :stdlib] = Application.spec(:runtime_tools, :applications)
    {:runtime_tools, []} = Application.spec(:runtime_tools, :mod)
    :runtime_tools = Application.get_application(:ttb_autostart)
    nil = Application.get_env(:runtime_tools, :ttb_autostart_module)
    start()
  end

  def resources do
    settings = Application.get_env(:resources, :opts, [])
    "f" = settings[:format]
    [:request_id] = settings[:metadata]
    [:kernel, :stdlib, :elixir, :public_key, :eex, :xmerl, :unused_optional, :support] =
      Application.spec(:resources, :applications)
    [:xmerl, :unused_optional] = Application.spec(:resources, :optional_applications)
    [:asn1, :crypto, :kernel, :stdlib] = Application.spec(:public_key, :applications)
    [:asn1_ns, :asn1db] = Application.spec(:asn1, :registered)
    [:crypto, :crypto_ec_curves] = Application.spec(:crypto, :modules)
    [] = Application.spec(:eex, :registered)
    [] = Application.spec(:public_key, :mod)
    ~c"XML parser" = Application.spec(:xmerl, :description)
    :public_key = Application.get_application(:public_key)
    :eex = Application.get_application(EEx)
    false = Application.fetch_env!(:crypto, :fips_mode)
    896 = Application.fetch_env!(:crypto, :rand_cache_size)
    {:ok, apps} = Application.ensure_all_started(:resources)
    IO.inspect(apps)
    {:ok, []} = Application.ensure_all_started(:resources)
  end

  def custom do
    :custom_provider = Application.get_env(:runtime_tools, :ttb_autostart_module)
    start()
  end

  def runtime do
    5 = Application.get_env(:kernel, :mine)
    6 = Application.get_env(:stdlib, :mine)
    ~c"2.3.1" = Application.spec(:runtime_tools, :vsn)
    77 = Application.get_env(:logger, :truncate)
    5 = Application.get_env(:logger, :mine)
    :runtime_provider = Application.get_env(:runtime_tools, :ttb_autostart_module)
    {:error, {:runtime_tools, reason}} = Application.ensure_all_started(:runtime_tools)
    IO.inspect(reason)
    nil = Process.whereis(:runtime_tools_sup)
  end

  defp start do
    case Application.ensure_all_started(:tools) do
      {:ok, started} ->
        IO.inspect(started)
        {:ok, []} = Application.ensure_all_started(:runtime_tools)
        :ttb_autostart = Application.get_env(:runtime_tools, :ttb_autostart_module)
        true = is_pid(Process.whereis(:runtime_tools_sup))
        :ok = Application.stop(:tools)
        :ok = Application.stop(:runtime_tools)
        nil = Process.whereis(:runtime_tools_sup)
        IO.puts("stopped")

      {:error, {:runtime_tools, reason}} ->
        IO.inspect(reason)
        nil = Process.whereis(:runtime_tools_sup)

      _ ->
        raise "unexpected startup result"
    end
  end
end
