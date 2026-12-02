defmodule ExNativeJobRunnerBenchmark do
  alias ExNative.JobRunner

  @limit 1_000_000
  @expected 78_498
  @warmups 3
  @samples 11

  def run(executable) do
    {:ok, supervisor} =
      Supervisor.start_link([{JobRunner, {executable, self()}}], strategy: :one_for_one)

    server = receive do
      {:job_runner_ready, server} -> server
    end

    beam = fn -> ExNativePrimeJob.count(@limit) end
    native = fn -> JobRunner.run(server, @limit) end

    for _ <- 1..@warmups do
      @expected = beam.()
      @expected = native.()
    end

    IO.puts("engine\tsample\tlimit\tresult\twall_us")

    for sample <- 1..@samples do
      cases = [{"beam", beam}, {"native_port", native}]
      for {engine, job} <- if(rem(sample, 2) == 1, do: cases, else: Enum.reverse(cases)) do
        {wall_us, @expected} = :timer.tc(job)
        IO.puts(Enum.join([engine, sample, @limit, @expected, wall_us], "\t"))
      end
    end

    :ok = Supervisor.stop(supervisor)
  end
end

[executable] = System.argv()
ExNativeJobRunnerBenchmark.run(executable)
