defmodule NativeOtpFixture.Worker do
  @behaviour GenServer

  def start_link(observer, name), do: GenServer.start_link(__MODULE__, {observer, name}, name: name)

  def init({observer, name}) do
    limit = Application.fetch_env!(:native_otp_fixture, :limit)
    Process.put(:completed_jobs, 0)
    send(observer, {:worker_ready, name, self()})
    case {name, Application.get_env(:native_otp_fixture, :block_restart, false)} do
      {:job_first, true} -> receive do :release_restart -> :ok end
      _ -> :ok
    end
    {:ok, limit}
  end

  def handle_call(:job, _from, limit) do
    previous = case Process.get(:completed_jobs) do
      nil -> 0
      value -> value
    end
    Process.put(:completed_jobs, previous + 1)
    {:reply, {limit, previous + 1}, limit}
  end

  def handle_cast(:fail, _limit), do: exit(:test_job_failure)
end
