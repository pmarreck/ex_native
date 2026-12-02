defmodule ExNativeJobRunnerOracle do
  import Bitwise
  alias ExNative.JobRunner

  def run(executable) do
    {:ok, supervisor} =
      Supervisor.start_link([{JobRunner, {executable, self()}}], strategy: :one_for_one)

    original = ready()
    :ok = :sys.suspend(original)

    # All calls are in the mailbox before any port reply is produced.
    # By receiving in reverse order we check the reply for each call tag.
    calls =
      for {limit, expected} <- [{0, 0}, {100, 25}, {10_000, 1229}, {100_000, 9592}] do
        ^expected = ExNativePrimeJob.count(limit)
        tag = make_ref()
        send(original, {:"$gen_call", {self(), tag}, {:run, limit}})
        {tag, expected}
      end

    :ok = :sys.resume(original)
    for {tag, expected} <- Enum.reverse(calls) do
      receive do
        {^tag, ^expected} -> :ok
        {^tag, other} -> raise "wrong job result: #{inspect(other)}"
      end
    end

    monitor = Process.monitor(original)

    try do
      JobRunner.run(original, 1 <<< 80)
      raise "out-of-range job returned a result"
    catch
      :exit, {{:native_exit, 1}, _} -> :ok
    end

    receive do
      {:DOWN, ^monitor, :process, ^original, {:native_exit, 1}} -> :ok
    end

    replacement = ready()
    true = replacement != original
    168 = JobRunner.run(replacement, 1000)
    :ok = Supervisor.stop(supervisor)
    IO.puts("Correlated ETF jobs and supervised port replacement matched pinned BEAM")
  end

  defp ready do
    receive do
      {:job_runner_ready, server} -> server
    end
  end
end

Logger.configure(level: :none)
[executable] = System.argv()
ExNativeJobRunnerOracle.run(executable)
