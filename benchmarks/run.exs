defmodule ExNative.Benchmark do
  @timeout_ms 60_000
  @runtimes [:exnative, :elixir, :elixir_precompiled]

  def main([sequential, mailbox, parallel | arguments]) do
    [sequential, mailbox, parallel] = Enum.map([sequential, mailbox, parallel], &Path.expand/1)
    {options, positional} =
      OptionParser.parse!(arguments,
        strict: [
          samples: :integer,
          cores: :integer,
          json: :string,
          help: :boolean,
          prefer_safe: :boolean,
          prefer_unsafe: :boolean
        ]
      )

    if options[:help] do
      IO.puts("""
      Usage: ./bm [--samples N] [--cores N] [--json FILE] [--prefer-safe | --prefer-unsafe]

      The prefer options build every workload with the safe or the unsafe side of
      each runtime alternative, so both sides can be measured.

      Measure verified math, UTF-8 binary, and concurrent workloads.
      Compare ExNative with Elixir source and precompiled BEAM launches.
      The default uses five fresh samples at one and up to twelve logical CPUs.
      """)
    else
      if options[:prefer_safe] && options[:prefer_unsafe] do
        raise ArgumentError, "--prefer-safe and --prefer-unsafe are mutually exclusive"
      end

      Application.put_env(
        :exnative_bm,
        :prefer,
        cond do
          options[:prefer_safe] -> ["--prefer-safe"]
          options[:prefer_unsafe] -> ["--prefer-unsafe"]
          true -> []
        end
      )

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
          name: "2D distance sums",
          source: sequential,
          entry: "ExNativeBenchmarkGeometry.main",
          target: "native",
          args: ["4096", "2000000"],
          checksums: ["4684600967574002871", "4724861769814633260"]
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
          args: ["1000", "45000"],
          checksums: ["30592000", "1376640000"]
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

      cases = cases ++ for {name, entry, checksums} <- [
        {"binary append and checksum", "append", ["1073774592", "80533094400"]},
        {"binary literal dispatch", "literals", ["1792000", "80640000"]},
        {"unaligned binary decoding", "unaligned", ["30592000", "1376640000"]}
      ] do
        %{name: name, source: sequential, entry: "ExNativeBenchmarkBinaryPatterns." <> entry,
          target: "native", args: if(entry == "append", do: ["2", "150"], else: ["1000", "45000"]), checksums: checksums}
      end

      cases = cases ++ [
        %{
          name: "list pipelines",
          source: sequential,
          entry: "ExNativeBenchmarkLists.main",
          target: "native",
          args: ["50", "500"],
          checksums: ["150790080", "1507924856"]
        },
        %{name: "stable tuple-key sort", source: sequential, entry: "ExNativeBenchmarkListOps.keysort",
          target: "native", args: ["1", "4"], checksums: ["869932887", "479731527"]},
        %{name: "Enumerable callbacks", source: sequential, entry: "ExNativeBenchmarkEnumerable.main",
          target: "native", args: ["500", "20000"], checksums: ["474806726", "940856984"]},
        %{name: "sort 1M random integers", source: sequential, entry: "ExNativeBenchmarkSort.ints",
          target: "native", args: ["1", "3"], checksums: ["500817314741", "1500829460845"]},
        %{name: "sort 1M short binaries", source: sequential, entry: "ExNativeBenchmarkSort.binaries",
          target: "native", args: ["1", "3"], checksums: ["493085588176", "1478612822525"]},
        %{name: "sort 1M already sorted", source: sequential, entry: "ExNativeBenchmarkSort.sorted",
          target: "native", args: ["1", "3"], checksums: ["499897499686", "1499689499058"]},
        %{name: "sort 1M reversed", source: sequential, entry: "ExNativeBenchmarkSort.reversed",
          target: "native", args: ["1", "3"], checksums: ["499897499686", "1499689499058"]},
        %{
          name: "read-only maps",
          source: sequential,
          entry: "ExNativeBenchmarkMapReads.main",
          target: "native",
          args: ["100", "2000"],
          checksums: ["168642250", "7235545000"]
        },
        %{
          name: "nested map updates",
          source: sequential,
          entry: "ExNativeBenchmarkMaps.main",
          target: "native",
          args: ["1000", "100000"],
          checksums: ["6148", "685722"]
        },
        %{
          name: "list sort and sum",
          source: sequential,
          entry: "ExNativeBenchmarkListOps.main",
          target: "native",
          args: ["50", "2000"],
          checksums: ["37960407", "1517010553"]
        },
        %{
          name: "put_in and update_in",
          source: sequential,
          entry: "ExNativeBenchmarkDeepMaps.main",
          target: "native",
          args: ["1000", "100000"],
          checksums: ["507506", "5000750002"]
        },
        %{
          name: "large maps",
          source: sequential,
          entry: "ExNativeBenchmarkBigMaps.main",
          target: "native",
          args: ["20", "500"],
          checksums: ["13213500", "5820337500"]
        },
        %{
          name: "integer loops",
          source: sequential,
          entry: "ExNativeBenchmarkIntegers.main",
          target: "native",
          args: ["2000", "30000"],
          checksums: ["2145462451458", "1289085575566892"]
        },
        %{
          name: "trigonometric sums",
          source: sequential,
          entry: "ExNativeBenchmarkTrig.main",
          target: "native",
          args: ["4096", "1000000"],
          checksums: ["4661230742074029349", "4715317337865812942"]
        }
      ]

      if length(usable_cpus) < multicore do
        raise ArgumentError, "requested #{multicore} CPUs, have #{length(usable_cpus)}"
      end

      {directory, 0} =
        System.cmd("mktemp", ["-d", Path.join(System.tmp_dir!(), "exnative-bm.XXXXXXXX")])

      directory = String.trim(directory)

      try do
        {beam, beam_build_ns} = compile_beam(cases, directory)

        cases =
          cases
          |> Enum.with_index()
          |> Enum.map(fn {workload, index} ->
            build(workload, Path.join(directory, "case-#{index}"))
          end)

        measurements =
          for workload <- cases, cores <- Enum.uniq([1, multicore]) do
            cpus = Enum.take(usable_cpus, cores)
            measure(workload, cpus, samples, directory, beam)
          end

        {revision, 0} = System.cmd(compiler(), ["version"])

        report = %{
          compiler: String.trim(revision),
          elixir: System.version(),
          otp: otp_version(),
          architecture: to_string(:erlang.system_info(:system_architecture)),
          profile: "--fast",
          runtime_preference: Application.get_env(:exnative_bm, :prefer, []),
          samples: samples,
          builds: %{
            cache_condition: "uncontrolled existing toolchain and artifact caches",
            allowed_cpus: usable_cpus,
            rust_profile: %{opt_level: 3, codegen_units: 1, lto: "fat"},
            exnative: Enum.map(cases, &%{workload: &1.name, wall_ns: &1.build_ns}),
            elixir_precompiled: %{wall_ns: beam_build_ns, scope: "all unique workload source files in one elixirc invocation"},
            execution: "workload builds run sequentially; Cargo/Nix may build independent dependencies concurrently; actual internal worker counts are not observed"
          },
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

  defp compile_beam(cases, directory) do
    beam = Path.join(directory, "ebin")
    File.mkdir!(beam)
    sources = Enum.map(cases, & &1.source) |> Enum.uniq()
    started = System.monotonic_time(:nanosecond)

    case System.cmd("elixirc", ["-o", beam | sources], stderr_to_stdout: true) do
      {_output, 0} ->
        {beam, System.monotonic_time(:nanosecond) - started}

      {output, status} ->
        raise "benchmark BEAM compilation failed with status #{status}\n#{output}"
    end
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
    ] ++ Application.get_env(:exnative_bm, :prefer, [])

    started = System.monotonic_time(:nanosecond)
    {text, status} = System.cmd(compiler(), args, stderr_to_stdout: true)
    build_ns = System.monotonic_time(:nanosecond) - started

    if status != 0 do
      raise "benchmark build failed for #{workload.name}\n#{text}"
    end

    Map.merge(workload, %{executable: output, bytes: File.stat!(output).size, build_ns: build_ns})
  end

  defp compiler, do: System.get_env("EXN_BENCH_COMPILER", "exn")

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

  defp measure(workload, cpus, samples, directory, beam) do
    cores = length(cpus)
    launcher = System.find_executable("taskset")

    results =
      for sample <- 1..samples, runtime <- sample_order(sample) do
        affinity = Enum.join(cpus, ",")
        [command | args] = command(runtime, workload, beam)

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

  defp sample_order(sample) do
    count = length(@runtimes)
    {first, last} = Enum.split(@runtimes, rem(sample - 1, count))
    order = last ++ first
    if rem(div(sample - 1, count), 2) == 0, do: order, else: Enum.reverse(order)
  end

  defp command(:exnative, workload, _beam), do: [workload.executable | workload.args]

  defp command(:elixir, workload, _beam) do
    ["elixir", "-r", workload.source, "-e", workload.entry <> "()", "--" | workload.args]
  end

  defp command(:elixir_precompiled, workload, beam) do
    ["elixir", "-pa", beam, "-e", workload.entry <> "()", "--" | workload.args]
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
    IO.puts("Build wall times (cache state uncontrolled; includes frontend/toolchain/cache lookup):")
    for build <- report.builds.exnative do
      :io.format("  ~-30s ~10.3f ms~n", [build.workload, build.wall_ns / 1.0e6])
    end
    :io.format("  BEAM, all sources together     ~10.3f ms~n~n", [report.builds.elixir_precompiled.wall_ns / 1.0e6])

    IO.puts(
      "#{report.samples} launches per runtime. Median milliseconds with matched CPU affinity.\n"
    )

    IO.puts(
      "Workload                 CPUs  Elixir       First output ExN / Elixir    Warmed ExN / Elixir      Speedup"
    )

    for result <- report.measurements,
        {baseline, mode} <- [{:elixir, "source"}, {:elixir_precompiled, "precompiled"}] do
      startup_native = median(result, :exnative, :first_output_ns)
      startup_beam = median(result, baseline, :first_output_ns)
      native = median(result, :exnative, :steady_state_ns)
      beam = median(result, baseline, :steady_state_ns)

      :io.format(
        "~-25s ~4B  ~-11s   ~8.3f / ~8.3f ms        ~8.3f / ~8.3f ms  ~7.2fx~n",
        [
          result.workload,
          length(result.cpus),
          mode,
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
