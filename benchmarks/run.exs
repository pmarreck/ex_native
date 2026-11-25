defmodule ExNative.Benchmark do
  @timeout_ms 60_000

  def main([sequential, mailbox, parallel | arguments]) do
    {options, positional} =
      OptionParser.parse!(arguments,
        strict: [samples: :integer, cores: :integer, json: :string, help: :boolean]
      )

    if options[:help] do
      IO.puts("""
      Usage: ./bm [--samples N] [--cores N] [--json FILE]

      Measure verified math, UTF-8 binary, and concurrent workloads.
      The default uses five fresh samples at one and up to twelve logical CPUs.
      """)
    else
      samples = Keyword.get(options, :samples, 5)
      usable_cpus = available_cpus()
      multicore = Keyword.get(options, :cores, min(12, length(usable_cpus)))

      unless positional == [] and samples > 0 and multicore > 0 do
        raise ArgumentError, "positive --samples and --cores are required"
      end

      cases = [
        %{
          name: "prime counting",
          source: sequential,
          entry: "ExNativeBenchmarkMath.main",
          target: "native",
          args: ["2048", "150000"],
          checksums: ["309", "13848"]
        },
        %{
          name: "UTF-8 split and join",
          source: sequential,
          entry: "ExNativeBenchmarkBinary.main",
          target: "native",
          args: ["50", "2000"],
          checksums: ["83350", "3334000"]
        },
        %{
          name: "binary record decoding",
          source: sequential,
          entry: "ExNativeBenchmarkBinary.decode_records",
          target: "native",
          args: ["10", "450"],
          checksums: ["305920", "13766400"]
        },
        %{
          name: "mailbox round trips",
          source: mailbox,
          entry: "ExNativeBenchmarkMailbox.main",
          target: "actor",
          args: ["100", "30000"],
          checksums: ["10100", "900030000"]
        },
        %{
          name: "actor Mandelbrot",
          source: parallel,
          entry: "ExNativeParallelMandelbrot.benchmark",
          target: "actor",
          args: ["32", "40", "768", "180", "128"],
          checksums: ["13047", "25268393"]
        }
      ]

      if length(usable_cpus) < multicore do
        raise ArgumentError, "requested #{multicore} CPUs, have #{length(usable_cpus)}"
      end

      {directory, 0} =
        System.cmd("mktemp", ["-d", Path.join(System.tmp_dir!(), "exnative-bm.XXXXXXXX")])

      directory = String.trim(directory)

      try do
        cases =
          cases
          |> Enum.with_index()
          |> Enum.map(fn {workload, index} ->
            build(workload, Path.join(directory, "case-#{index}"))
          end)

        measurements =
          for workload <- cases, cores <- Enum.uniq([1, multicore]) do
            cpus = Enum.take(usable_cpus, cores)
            measure(workload, cpus, samples, directory)
          end

        {revision, 0} = System.cmd("exn", ["version"])

        report = %{
          compiler: String.trim(revision),
          elixir: System.version(),
          otp: otp_version(),
          architecture: to_string(:erlang.system_info(:system_architecture)),
          profile: "--fast",
          samples: samples,
          measurements: measurements
        }

        print_report(report)

        if file = options[:json] do
          File.write!(file, [JSON.encode_to_iodata!(report), "\n"], [:exclusive])
        end
      after
        File.rm_rf!(directory)
      end
    end
  end

  defp otp_version do
    release = to_string(:erlang.system_info(:otp_release))

    Path.join([to_string(:code.root_dir()), "releases", release, "OTP_VERSION"])
    |> File.read!()
    |> String.trim()
  end

  defp build(workload, output) do
    args = [
      "build",
      workload.source,
      "--entry",
      workload.entry <> "/0",
      "--#{workload.target}",
      "--fast",
      "--out",
      output
    ]

    {text, status} = System.cmd("exn", args, stderr_to_stdout: true)

    if status != 0 do
      raise "benchmark build failed for #{workload.name}\n#{text}"
    end

    Map.merge(workload, %{executable: output, bytes: File.stat!(output).size})
  end

  defp available_cpus do
    scheduling =
      "/proc/self/status"
      |> File.read!()
      |> String.split("\n")
      |> Enum.find_value(fn
        "Cpus_allowed_list:" <> values -> String.trim(values)
        _ -> nil
      end)

    for span <- String.split(scheduling, ","), cpu <- cpu_range(span), do: cpu
  end

  defp cpu_range(span) do
    case String.split(span, "-") do
      [cpu] -> [String.to_integer(cpu)]
      [first, last] -> String.to_integer(first)..String.to_integer(last)
    end
  end

  defp measure(workload, cpus, samples, directory) do
    cores = length(cpus)
    launcher = System.find_executable("taskset")

    results =
      for sample <- 1..samples, runtime <- sample_order(sample) do
        affinity = Enum.join(cpus, ",")
        [command | args] = command(runtime, workload)

        environment = [
          {~c"ERL_AFLAGS", false},
          {~c"ERL_ZFLAGS", false},
          {~c"ELIXIR_ERL_OPTIONS", false},
          {~c"ERL_FLAGS", to_charlist("+S #{cores}:#{cores}")},
          {~c"EXN_WORKER_THREADS", Integer.to_charlist(cores)}
        ]

        started = System.monotonic_time(:nanosecond)

        port =
          Port.open({:spawn_executable, launcher}, [
            :binary,
            :exit_status,
            :stderr_to_stdout,
            {:line, 4096},
            {:args, ["-c", affinity, command | args]},
            {:cd, directory},
            {:env, environment}
          ])

        try do
          context = "#{workload.name} on #{runtime} with #{cores} CPUs"
          ready_at = receive_line(port, "ready", context)
          [warmup, checksum] = workload.checksums
          warm_at = receive_line(port, warmup, context)
          done_at = receive_line(port, checksum, context)

          receive do
            {^port, {:exit_status, 0}} -> :ok
            {^port, event} -> raise "unexpected completion for #{context}: #{inspect(event)}"
          after
            @timeout_ms -> raise "benchmark did not exit for #{context}"
          end

          %{
            runtime: runtime,
            first_output_ns: ready_at - started,
            warmup_ns: warm_at - ready_at,
            steady_state_ns: done_at - warm_at
          }
        after
          if Port.info(port), do: Port.close(port)
        end
      end

    %{
      workload: workload.name,
      cpus: cpus,
      executable_bytes: workload.bytes,
      program_args: workload.args,
      expected_checksums: workload.checksums,
      results: results
    }
  end

  defp sample_order(sample) when rem(sample, 2) == 0, do: [:elixir, :exnative]
  defp sample_order(_sample), do: [:exnative, :elixir]

  defp command(:exnative, workload), do: [workload.executable | workload.args]

  defp command(:elixir, workload) do
    ["elixir", "-r", workload.source, "-e", workload.entry <> "()", "--" | workload.args]
  end

  defp receive_line(port, expected, context) do
    receive do
      {^port, {:data, {:eol, ^expected}}} ->
        System.monotonic_time(:nanosecond)

      {^port, event} ->
        raise "expected #{inspect(expected)} from #{context}, got #{inspect(event)}"
    after
      @timeout_ms -> raise "timed out waiting for #{inspect(expected)} from #{context}"
    end
  end

  defp median(result, runtime, metric) do
    values = for %{runtime: ^runtime} = sample <- result.results, do: Map.fetch!(sample, metric)
    values = Enum.sort(values)
    n = length(values)
    (Enum.at(values, div(n - 1, 2)) + Enum.at(values, div(n, 2))) / 2
  end

  defp print_report(report) do
    IO.puts("#{report.compiler}, Elixir #{report.elixir}, OTP #{report.otp}, #{report.profile}")

    IO.puts(
      "#{report.samples} launches per runtime. Median milliseconds with matched CPU affinity.\n"
    )

    IO.puts(
      "Workload                 CPUs  First output ExN / Elixir    Warmed ExN / Elixir      Speedup"
    )

    for result <- report.measurements do
      startup_native = median(result, :exnative, :first_output_ns)
      startup_beam = median(result, :elixir, :first_output_ns)
      native = median(result, :exnative, :steady_state_ns)
      beam = median(result, :elixir, :steady_state_ns)

      :io.format(
        "~-25s ~4B   ~8.3f / ~8.3f ms        ~8.3f / ~8.3f ms  ~7.2fx~n",
        [
          result.workload,
          length(result.cpus),
          startup_native / 1.0e6,
          startup_beam / 1.0e6,
          native / 1.0e6,
          beam / 1.0e6,
          beam / native
        ]
      )
    end
  end
end

ExNative.Benchmark.main(System.argv())
