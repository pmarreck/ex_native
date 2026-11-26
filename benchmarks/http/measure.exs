defmodule ExNative.HttpBenchmark do
  @request "GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
  @eval ~S|{:ok, _} = Application.ensure_all_started(:exnative_phoenix_benchmark); "stop\n" = IO.gets("")|
  @process_timeout_ms 10_000
  @request_timeout_ns 2_000_000_000

  def main([native, phoenix | args]) do
    {options, positional} =
      OptionParser.parse!(args,
        strict: [
          samples: :integer,
          requests: :integer,
          warmup: :integer,
          cores: :integer,
          json: :string,
          help: :boolean
        ]
      )

    if options[:help] do
      IO.puts("""
      Usage: ./bm http [--samples N] [--requests N] [--warmup N] [--cores N] [--json FILE]

      Compare the ExNative loopback endpoint and a pinned Phoenix release.
      Both serve one HTTP/1.1 connection at a time. The client gets a separate CPU.
      """)
    else
      benchmark(native, phoenix, options, positional)
    end
  end

  defp benchmark(native, phoenix, options, positional) do
    samples = Keyword.get(options, :samples, 5)
    requests = Keyword.get(options, :requests, 1500)
    warmup = Keyword.get(options, :warmup, 150)
    pool = cpu_pool()
    cores = Keyword.get(options, :cores, min(12, length(pool) - 1))

    unless positional == [] and samples > 0 and requests > 0 and warmup >= 0 do
      raise ArgumentError,
            "expected positive sample and request counts, and a nonnegative warmup count"
    end

    unless cores > 0 and length(pool) > cores do
      raise ArgumentError, "need #{max(cores, 1) + 1} available CPUs including the HTTP client"
    end

    client_cpu = List.last(pool)
    pin_client(client_cpu)
    servers = [{:exnative, native}, {:phoenix, phoenix}]
    core_counts = Enum.uniq([1, cores])

    runs =
      for count <- core_counts,
          trial <- 1..samples,
          {kind, executable} <- trial_order(servers, trial) do
        measure(kind, executable, Enum.take(pool, count), warmup, requests)
        |> Map.put(:trial, trial)
      end

    report = %{
      protocol: "HTTP/1.1",
      request: "GET /",
      connection_slots: 1,
      client_cpu: client_cpu,
      warmup_requests: warmup,
      requests_per_run: requests,
      samples: samples,
      affinity: "Linux taskset",
      clock: "monotonic nanoseconds",
      architecture: to_string(:erlang.system_info(:system_architecture)),
      elixir: System.version(),
      otp: otp_version(),
      phoenix: "1.8.17",
      bandit: "1.15.0",
      exnative_build: Path.basename(native),
      runs: runs
    }

    print_report(report, core_counts, servers)

    if file = options[:json] do
      File.write!(file, [JSON.encode_to_iodata!(report), "\n"], [:exclusive])
    end
  end

  defp trial_order(servers, trial) when rem(trial, 2) == 0, do: Enum.reverse(servers)
  defp trial_order(servers, _trial), do: servers

  defp otp_version do
    Path.join([
      to_string(:code.root_dir()),
      "releases",
      to_string(:erlang.system_info(:otp_release)),
      "OTP_VERSION"
    ])
    |> File.read!()
    |> String.trim()
  end

  defp cpu_pool do
    available = allowed_cpus(System.pid())

    case System.get_env("PERFORMANCE_CPUS") do
      mask when mask in [nil, ""] ->
        available

      mask ->
        requested = parse_cpu_list(mask, Enum.max(available))

        if Enum.uniq(requested) != requested or requested -- available != [] do
          raise ArgumentError, "PERFORMANCE_CPUS must contain distinct available CPU identifiers"
        end

        requested
    end
  end

  defp allowed_cpus(pid) do
    [_, list] =
      Regex.run(~r/^Cpus_allowed_list:[\t ]*([^\n]+)$/m, File.read!("/proc/#{pid}/status"))

    parse_cpu_list(list)
  end

  defp parse_cpu_list(list, limit \\ nil) do
    unless Regex.match?(~r/^\d+(?:-\d+)?(?:,\d+(?:-\d+)?)*$/, list) do
      raise ArgumentError, "expected a Linux CPU list, got #{inspect(list)}"
    end

    Enum.flat_map(String.split(list, ","), fn span ->
      bounds = Enum.map(String.split(span, "-"), &String.to_integer/1)
      first = hd(bounds)
      last = List.last(bounds)

      if first > last or (not is_nil(limit) and last > limit) do
        raise ArgumentError, "unavailable CPU span #{span}"
      end

      Enum.to_list(first..last)
    end)
  end

  defp pin_client(cpu) do
    pid = System.pid()

    {output, status} =
      System.cmd("taskset", ["--all-tasks", "--pid", "--cpu-list", to_string(cpu), pid])

    if status != 0, do: raise("could not pin the HTTP client: #{output}")

    verify_process_affinity(pid, [cpu])
  end

  defp verify_process_affinity(pid, wanted) do
    for tid <- File.ls!("/proc/#{pid}/task"), do: verify_affinity(tid, wanted)
  end

  defp verify_affinity(pid, wanted) do
    actual = allowed_cpus(pid)

    if actual != Enum.sort(wanted),
      do: raise("expected CPU mask #{inspect(wanted)}, got #{inspect(actual)}")
  end

  defp measure(kind, executable, cpus, warmup, requests) do
    {args, env} = launch_options(kind, length(cpus), warmup + requests)
    taskset = System.find_executable("taskset")
    mask = Enum.join(cpus, ",")
    args = ["-c", mask, executable | args]

    started = now()

    server =
      Port.open({:spawn_executable, taskset}, [
        :binary,
        :exit_status,
        {:line, 512},
        {:args, args},
        {:env, Enum.map(env, fn {key, value} -> {to_charlist(key), to_charlist(value)} end)}
      ])

    try do
      {port, ready} = receive_ready(server, kind)
      {:os_pid, server_pid} = Port.info(server, :os_pid)
      verify_process_affinity(server_pid, cpus)
      for _ <- 1..warmup//1, do: request(port)

      measured_start = now()
      latencies = for _ <- 1..requests, do: request(port)
      elapsed = now() - measured_start

      if kind == :phoenix, do: true = Port.command(server, "stop\n", [:nosuspend])
      receive_exit(server, kind)

      if elapsed <= 0, do: raise("HTTP benchmark clock did not advance")
      sorted = Enum.sort(latencies)

      %{
        server: kind,
        cores: length(cpus),
        server_cpus: cpus,
        startup_ns: ready - started,
        elapsed_ns: elapsed,
        latencies_ns: latencies,
        requests_per_second: requests * 1_000_000_000 / elapsed,
        p50_ns: percentile(sorted, 0.50),
        p99_ns: percentile(sorted, 0.99),
        failed_responses: 0
      }
    after
      close_port(server)
    end
  end

  defp launch_options(:exnative, count, connections) do
    {["0", to_string(connections)], [{"EXN_WORKER_THREADS", to_string(count)}]}
  end

  defp launch_options(:phoenix, count, _connections) do
    {["eval", @eval],
     [
       {"RELEASE_DISTRIBUTION", "none"},
       {"RELEASE_COOKIE", "exnative_http_benchmark_local"},
       {"ERL_FLAGS", "+S #{count}:#{count}"}
     ]}
  end

  defp receive_ready(server, kind) do
    receive do
      {^server, {:data, {:eol, line}}} ->
        received = now()

        case Integer.parse(line) do
          {port, ""} when port in 1..65_535 -> {port, received}
          _ -> raise "#{kind} wrote an invalid ready port: #{inspect(line)}"
        end

      {^server, {:data, message}} ->
        raise "#{kind} wrote an invalid ready line: #{inspect(message)}"

      {^server, {:exit_status, status}} ->
        raise "#{kind} exited before readiness with status #{status}"
    after
      @process_timeout_ms -> raise "#{kind} did not report readiness"
    end
  end

  defp receive_exit(server, kind) do
    receive do
      {^server, {:exit_status, 0}} -> :ok
      {^server, {:exit_status, status}} -> raise "#{kind} exited with status #{status}"
      {^server, {:data, message}} -> raise "unexpected #{kind} output: #{inspect(message)}"
    after
      @process_timeout_ms -> raise "#{kind} did not shut down"
    end
  end

  defp close_port(server) do
    if Port.info(server), do: Port.close(server)
  rescue
    ArgumentError -> :ok
  end

  defp request(port) do
    started = now()
    deadline = started + @request_timeout_ns
    options = [:binary, active: false, send_timeout: 2000, send_timeout_close: true]
    {:ok, socket} = :gen_tcp.connect({127, 0, 0, 1}, port, options, remaining_ms(deadline))

    try do
      :ok = :gen_tcp.send(socket, @request)
      {response, finished} = receive_response(socket, [], 0, deadline)
      elapsed = finished - started
      verify_response(response)
      elapsed
    after
      :gen_tcp.close(socket)
    end
  end

  defp receive_response(socket, chunks, size, deadline) when size <= 4096 do
    case :gen_tcp.recv(socket, 0, remaining_ms(deadline)) do
      {:ok, bytes} ->
        receive_response(socket, [bytes | chunks], size + byte_size(bytes), deadline)

      {:error, :closed} ->
        finished = now()
        {IO.iodata_to_binary(Enum.reverse(chunks)), finished}

      error ->
        raise "HTTP receive failed before TCP EOF: #{inspect(error)}"
    end
  end

  defp receive_response(_, _, _, _), do: raise("HTTP response exceeded 4096 bytes")

  defp verify_response(response) do
    [head, "ok\n"] = :binary.split(response, "\r\n\r\n")
    ["http/1.1 200 ok" | headers] = :binary.split(String.downcase(head), "\r\n", [:global])
    true = "content-type: text/plain" in headers
    true = "content-length: 3" in headers
    true = "connection: close" in headers
  end

  defp remaining_ms(deadline) do
    left = deadline - now()
    if left <= 0, do: raise("HTTP request deadline exceeded")
    div(left + 999_999, 1_000_000)
  end

  defp percentile(sorted, quantile), do: Enum.at(sorted, ceil(length(sorted) * quantile) - 1)

  defp median(values) do
    sorted = Enum.sort(values)
    count = length(sorted)
    middle = div(count, 2)

    if rem(count, 2) == 0 do
      (Enum.at(sorted, middle - 1) + Enum.at(sorted, middle)) / 2
    else
      Enum.at(sorted, middle)
    end
  end

  defp print_report(report, counts, servers) do
    IO.puts(
      "HTTP/1.1 GET /, one connection slot on both servers, client CPU #{report.client_cpu}"
    )

    IO.puts(
      "#{report.warmup_requests} warmup and #{report.requests_per_run} timed requests per fresh server"
    )

    IO.puts(
      "server\tcores\tserver_cpus\ttrial\tstartup_ms\trequests_per_s\tp50_ms\tp99_ms\tfailed_responses"
    )

    for run <- report.runs do
      print_row(
        run.server,
        run.cores,
        run.server_cpus,
        run.trial,
        [run.startup_ns, run.requests_per_second, run.p50_ns, run.p99_ns]
      )
    end

    for count <- counts, {kind, _} <- servers do
      runs = Enum.filter(report.runs, &(&1.cores == count and &1.server == kind))

      metrics =
        for metric <- [:startup_ns, :requests_per_second, :p50_ns, :p99_ns] do
          runs |> Enum.map(&Map.fetch!(&1, metric)) |> median()
        end

      print_row(kind, count, hd(runs).server_cpus, "median", metrics)
    end
  end

  defp print_row(kind, count, cpus, trial, [startup, requests_per_second, p50, p99]) do
    IO.puts(
      Enum.join(
        [
          kind,
          count,
          Enum.join(cpus, ","),
          trial,
          decimal(startup / 1_000_000),
          decimal(requests_per_second),
          decimal(p50 / 1_000_000),
          decimal(p99 / 1_000_000),
          0
        ],
        "\t"
      )
    )
  end

  defp decimal(value), do: :erlang.float_to_binary(value * 1.0, decimals: 3)
  defp now, do: System.monotonic_time(:nanosecond)
end

ExNative.HttpBenchmark.main(System.argv())
