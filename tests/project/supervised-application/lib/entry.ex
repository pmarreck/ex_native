defmodule NativeOtpFixture do
  def main do
    Application.put_env(:native_otp_fixture, :observer, self())
    {:ok, started} = Application.ensure_all_started(:native_otp_fixture)
    IO.inspect({:ok, started})
    {:ok, []} = Application.ensure_all_started(:native_otp_fixture)
    IO.inspect({:ok, []})
    first = started(:job_first)
    second = started(:job_second)
    IO.inspect(GenServer.call(first, :job))
    IO.inspect(GenServer.call(second, :job))

    :ok = Application.put_env(:native_otp_fixture, :block_restart, true)
    reference = Process.monitor(first)
    :ok = GenServer.cast(first, :fail)
    receive do
      {:DOWN, ^reference, :process, ^first, :test_job_failure} -> IO.puts("first failed")
    end

    replacement = started(:job_first)
    IO.inspect(replacement != first)
    IO.inspect(GenServer.call(second, :job))
    IO.inspect(Process.whereis(:job_second) == second)
    send(replacement, :release_restart)
    IO.inspect(GenServer.call(replacement, :job))
  end

  defp started(name) do
    receive do {:worker_ready, ^name, pid} when is_pid(pid) -> pid end
  end
end
