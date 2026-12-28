defmodule PeerPolicy do
  @loop {127, 0, 0, 1}
  @timeout 15_000

  def run(binary, version, mode, {cert, identity, trust, expected}, matcher) do
    protocol = if version == "12", do: :"tlsv1.2", else: :"tlsv1.3"
    base = [mode: :binary, active: false, versions: [protocol], log_level: :none]

    name =
      Map.get(
        %{
          "full" => "chained",
          "alternate" => "chained",
          "badchain" => "underbad",
          "longchain" => "deep"
        },
        cert,
        cert
      )

    server =
      [
        certfile: ~c"#{cert}.pem",
        keyfile: ~c"#{name}.key",
        alpn_preferred_protocols: ["h2", "http/1.1"]
      ] ++ base

    for who <- [:otp, :native] do
      IO.inspect({version, mode, cert, identity, trust, matcher, who})
      {:ok, listener} = :gen_tcp.listen(0, [:binary, ip: @loop, active: false])
      {:ok, {@loop, port}} = :inet.sockname(listener)

      client =
        Task.async(fn ->
          case who do
            :otp ->
              reference(port, base, mode, identity, trust, name, matcher)

            :native ->
              args = [
                to_string(port),
                version,
                identity,
                trust <> ".der",
                name <> ".der",
                mode,
                matcher
              ]

              {result, 0} = System.cmd(Path.join(binary, "peer"), args)
              String.trim_trailing(result)
          end
        end)

      {:ok, tcp} = :gen_tcp.accept(listener, @timeout)
      :ok = :gen_tcp.close(listener)

      if mode == "upgrade" do
        {:ok, "?"} = :gen_tcp.recv(tcp, 1, @timeout)
        :ok = :gen_tcp.send(tcp, "Y")
      end

      case :ssl.handshake(tcp, server, @timeout) do
        {:ok, ssl} ->
          "ok" = expected
          {:ok, [protocol: ^protocol]} = :ssl.connection_information(ssl, [:protocol])
          {:ok, "h2"} = :ssl.negotiated_protocol(ssl)
          {:ok, "ping"} = :ssl.recv(ssl, 4, @timeout)
          :ok = :ssl.send(ssl, "pong")
          :ssl.close(ssl)

        {:error, {:tls_alert, {alert, _}}} ->
          # Check known Rustls wire alert differences explicitly.
          case {who, expected} do
            {:native, "invalid_key_usage"} -> :unsupported_certificate = alert
            {:native, "path_len"} -> :certificate_unknown = alert
            {:otp, "invalid_key_usage"} -> :handshake_failure = alert
            {:otp, "path_len"} -> :handshake_failure = alert
            {_, "key_usage_mismatch"} -> :unsupported_certificate = alert
            {:native, "self_issued"} -> :access_denied = alert
            {_, "self_issued"} -> :bad_certificate = alert
            {_, "hostname_check_failed"} -> :bad_certificate = alert
            {_, "unknown_ca"} -> :unknown_ca = alert
            {_, "certificate_expired"} -> :certificate_expired = alert
          end
      end

      result = Task.await(client, @timeout)

      if who == :native and expected in ["invalid_key_usage", "key_usage_mismatch"] do
        "invalid_usage" = result
      else
        ^expected = result
      end
    end

    IO.inspect({version, mode, cert, identity, trust, matcher, :native_server})
    args = [version, mode, cert <> ".pem", name <> ".key", identity, expected]

    with_listener(binary, args, fn port ->
      ^expected = reference(port, base, mode, identity, trust, name, matcher)
    end)
  end

  # The OTP 1.2 server will not present this leaf. Use the native server
  # to verify that the native client also refuses it under TLS 1.2.
  def restricted_leaf(binary, mode) do
    args = ["12", mode, "leafku.pem", "leafku.key", "localhost", "key_usage_mismatch"]

    with_listener(binary, args, fn port ->
      client = [to_string(port), "12", "localhost", "ca.der", "leafku.der", mode, "exact"]
      {"invalid_usage\n", 0} = System.cmd(Path.join(binary, "peer"), client)
    end)
  end

  defp with_listener(binary, args, connect) do
    listener =
      Port.open(
        {:spawn_executable, Path.join(binary, "listener")},
        [:binary, :exit_status, {:line, 32}, args: args]
      )

    port =
      receive do
        {^listener, {:data, {:eol, number}}} -> String.to_integer(number)
        {^listener, {:exit_status, status}} -> raise "listener exited before bind (#{status})"
      after
        @timeout -> raise "listener did not report its port"
      end

    connect.(port)

    receive do
      {^listener, {:exit_status, status}} -> 0 = status
    after
      @timeout -> raise "listener did not finish"
    end
  end

  defp reference(port, base, mode, name, trust, leaf, matcher) do
    sni = if name == "127.0.0.1", do: [], else: [server_name_indication: String.to_charlist(name)]

    check =
      case matcher do
        "exact" ->
          []

        "https" ->
          [
            customize_hostname_check: [
              match_fun: :public_key.pkix_verify_hostname_match_fun(:https)
            ]
          ]
      end

    opts =
      check ++
        sni ++
        [
          verify: :verify_peer,
          cacerts: [File.read!(trust <> ".der")],
          alpn_advertised_protocols: ["http/1.1", "h2"]
        ] ++ base

    result =
      case mode do
        "direct" ->
          :ssl.connect(@loop, port, opts, @timeout)

        "upgrade" ->
          {:ok, tcp} = :gen_tcp.connect(@loop, port, [:binary, active: false], @timeout)
          :ok = :gen_tcp.send(tcp, "?")
          {:ok, "Y"} = :gen_tcp.recv(tcp, 1, @timeout)
          :ssl.connect(tcp, opts, @timeout)
      end

    case result do
      {:ok, ssl} ->
        {:ok, "h2"} = :ssl.negotiated_protocol(ssl)
        {:ok, der} = :ssl.peercert(ssl)
        true = der == File.read!(leaf <> ".der")
        :ok = :ssl.send(ssl, "ping")
        {:ok, "pong"} = :ssl.recv(ssl, 4, @timeout)
        :ssl.close(ssl)
        "ok"

      {:error, {:tls_alert, {:bad_certificate, text}}} ->
        cond do
          to_string(text) =~ "hostname_check_failed" -> "hostname_check_failed"
          to_string(text) =~ "selfsigned_peer" -> "self_issued"
        end

      {:error, {:tls_alert, {:handshake_failure, text}}} ->
        cond do
          to_string(text) =~ "max_path_length_reached" -> "path_len"
          to_string(text) =~ "invalid_key_usage" -> "invalid_key_usage"
        end

      {:error, {:tls_alert, {:unsupported_certificate, text}}} ->
        true = to_string(text) =~ "key_usage_mismatch"
        "key_usage_mismatch"

      {:error, {:tls_alert, {:unknown_ca, _}}} ->
        "unknown_ca"

      {:error, {:tls_alert, {:certificate_expired, _}}} ->
        "certificate_expired"
    end
  end
end

[binary] = System.argv()
{:ok, _} = Application.ensure_all_started(:ssl)

cases = [
  {"future", "localhost", "ca", "certificate_expired"},
  {"underold", "localhost", "oldca", "certificate_expired"},
  {"same", "localhost", "ca", "self_issued"},
  {"badchain", "localhost", "ca", "invalid_key_usage"},
  {"chained", "localhost", "issuer", "unknown_ca"},
  {"longchain", "localhost", "ca", "path_len"},
  {"server", "localhost", "ca", "ok"},
  {"server", "LOCALHOST", "ca", "ok"},
  {"server", "wrong.invalid", "ca", "hostname_check_failed"},
  {"server", "localhost", "other", "unknown_ca"},
  {"self", "localhost", "self", "self_issued"},
  {"localhost", "localhost", "ca", "hostname_check_failed"},
  {"expired", "localhost", "ca", "certificate_expired"},
  {"rsa", "localhost", "ca", "ok"},
  {"ip", "127.0.0.1", "ca", "ok"},
  {"wrongip", "127.0.0.1", "ca", "hostname_check_failed"},
  {"wildcard", "one.example.test", "ca", "hostname_check_failed"},
  {"wildcard", "two.one.example.test", "ca", "hostname_check_failed"},
  {"full", "localhost", "ca", "ok"},
  {"alternate", "localhost", "ca", "ok"},
  {"chained", "localhost", "ca", "unknown_ca"}
]

for version <- ~w(12 13), mode <- ~w(direct upgrade), scenario <- cases do
  PeerPolicy.run(binary, version, mode, scenario, "exact")
end

for version <- ~w(12 13), mode <- ~w(direct upgrade) do
  if version == "13" do
    PeerPolicy.run(
      binary,
      version,
      mode,
      {"leafku", "localhost", "ca", "key_usage_mismatch"},
      "exact"
    )
  else
    PeerPolicy.restricted_leaf(binary, mode)
  end

  PeerPolicy.run(binary, version, mode, {"wildcard", "one.example.test", "ca", "ok"}, "https")

  PeerPolicy.run(
    binary,
    version,
    mode,
    {"wildcard", "two.one.example.test", "ca", "hostname_check_failed"},
    "https"
  )
end
