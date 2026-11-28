# Calls for checking ExNative's timer against OTP's (differential.exs).
# Conversions and now_diff/2 run directly. Everything that sends, applies
# or exits runs in a fresh process registered as :exnative_timer_probe, with
# arguments built there from the module under test, so a closure can name
# the caller and cancel/1 gets a reference from the same module. Observers
# wait only for the messages a successful call must produce, with no
# timing assumptions: a once timer's message, or a fixed number of an
# interval's before it is cancelled, after which any message already on its
# way is discarded. References and pids are normalized, and tc/1-4 report
# their measured time as :time.
defmodule StdlibCalls.Timer do
  @probe :exnative_timer_probe
  @numbers [0, 1, -1, 2, 7, 1.5, 0.1, 0.25, 1 / 3, -2.5, 2 ** 70, :a]

  def calls do
    conversions =
      for(n <- @numbers, name <- [:hours, :minutes, :seconds], do: {name, [n]}) ++
        for(h <- [0, 1, 1.5, 0.1, :a], m <- [0, 2, 0.2, -1], s <- [0, 3, 0.3, 2 ** 70], do: {:hms, [h, m, s]})

    stamps = [{1, 2, 3}, {0, 1, 2}, {0, 0, 0}, {1_000, 999_999, 999_999}, {1, 2}, {1, 2, 3, 4}, :now, {1.5, 0, 0}]
    diffs = for a <- stamps, b <- stamps, do: {:now_diff, [a, b]}

    plain = conversions ++ diffs
    stateful = sleeps() ++ measures() ++ sends() ++ applies() ++ intervals() ++ exits() ++ cancels()
    plain ++ stateful
  end

  defp sleeps do
    for time <- [0, 1, -1, :a, 1.0, nil], do: call(:sleep, [time], 0)
  end

  defp measures do
    funs = [fn -> 42 end, fn -> raise "inside" end, :not_a_fun]

    for(fun <- funs, do: call(:tc, [fun], 0)) ++
      for(fun <- funs, unit <- [:microsecond, :millisecond, :second, :native, :bad, 1000], do: call(:tc, [fun, unit], 0)) ++
      [
        call(:tc, [fn x -> x * 2 end, [21]], 0),
        call(:tc, [fn x -> x * 2 end, [21], :millisecond], 0),
        call(:tc, [fn x -> x * 2 end, [21], :bad], 0),
        call(:tc, [fn x -> x end, [1, 2]], 0),
        call(:tc, [:erlang, :abs, [-3]], 0),
        call(:tc, [:erlang, :abs, [-3], :second], 0),
        call(:tc, [:erlang, :abs, [-3], :bad], 0),
        call(:tc, [:erlang, :no_such, []], 0)
      ]
  end

  defp sends do
    destinations = [:self, @probe, {@probe, node()}, :missing_name, 3, "name", {@probe, :elsewhere@nowhere}]

    # Only a destination in this process receives the message.
    for time <- [0, 1, 5, -1, 1.0, :a], destination <- destinations do
      expect = if destination in [:self, @probe, {@probe, node()}], do: 1, else: 0
      call(:send_after, fn _module -> [time, destination(destination), {:sent, time}] end, expect)
    end ++
      for time <- [0, 5, -1], do: call(:send_after, [time, {:sent, time}], 1)
  end

  defp applies do
    for time <- [0, 5, -1, :a] do
      [
        call(:apply_after, fn _module -> caller = self(); [time, fn -> send(caller, :applied) end] end, 1),
        call(:apply_after, fn _module -> caller = self(); [time, fn x -> send(caller, x) end, [:argument]] end, 1),
        call(:apply_after, fn _module -> [time, Kernel, :send, [self(), :mfa]] end, 1),
        call(:apply_after, [time, :not_a_fun], 1),
        call(:apply_after, [time, fn -> :ok end, :not_a_list], 1),
        call(:apply_after, [time, "module", :f, []], 1)
      ]
    end
    |> List.flatten()
  end

  defp intervals do
    for time <- [5, -1, :a] do
      [
        interval(:send_interval, fn _module -> [time, :tick] end),
        interval(:send_interval, fn _module -> [time, self(), :tock] end),
        interval(:send_interval, fn _module -> [time, @probe, :named] end),
        interval(:send_interval, fn _module -> [time, 3, :bad] end),
        interval(:apply_interval, fn _module -> caller = self(); [time, fn -> send(caller, :again) end] end),
        interval(:apply_interval, fn _module -> [time, Kernel, :send, [self(), :mfa_again]] end),
        interval(:apply_interval, fn _module -> caller = self(); [time, fn x -> send(caller, x) end, [:args_again]] end),
        interval(:apply_repeatedly, fn _module -> caller = self(); [time, fn -> send(caller, :in_turn) end] end),
        interval(:apply_repeatedly, fn _module -> [time, Kernel, :send, [self(), :mfa_in_turn]] end)
      ]
    end
    |> List.flatten()
  end

  # Exits go to a spawned target the caller monitors, or to the caller,
  # which then dies with the reason.
  defp exits do
    for time <- [0, 5, -1] do
      [
        call(:exit_after, fn _module -> [time, target(), :shutdown_now] end, :down),
        call(:kill_after, fn _module -> [time, target()] end, :down),
        call(:exit_after, [time, :bye], :die),
        call(:kill_after, [time], :die)
      ]
    end
    |> List.flatten()
  end

  defp cancels do
    malformed = [:bad, {:once, :not_a_ref}, {:other, make_ref()}, {:instant, make_ref(), 1}, {}]

    for(tref <- malformed, do: call(:cancel, [tref], 0)) ++
      for(kind <- [:instant, :send_local, :once, :interval], do: call(:cancel, [{kind, make_ref()}], 0)) ++
      [
        call(:cancel, fn module -> {:ok, tref} = module.send_after(60_000, self(), :late); [tref] end, 0),
        call(:cancel, fn module -> {:ok, tref} = module.send_after(60_000, @probe, :late); [tref] end, 0),
        call(:cancel, fn module -> {:ok, tref} = module.send_after(0, self(), :now); [tref] end, 1),
        call(:cancel, fn module -> {:ok, tref} = module.apply_after(60_000, :erlang, :exit, [self(), :late]); [tref] end, 0),
        call(:cancel, fn module -> {:ok, tref} = module.send_after(2 ** 40, @probe, :far); [tref] end, 0),
        call(:cancel, fn module -> {:ok, tref} = module.send_interval(60_000, :late); [tref] end, 0),
        call(:cancel, fn module ->
          {:ok, tref} = module.send_after(60_000, self(), :late)
          module.cancel(tref)
          [tref]
        end, 0)
      ]
  end

  defp destination(:self), do: self()
  defp destination(other), do: other

  defp target do
    pid = spawn(fn -> receive do: (_ -> :ok) end)
    Process.put(:target, {pid, Process.monitor(pid)})
    pid
  end

  defp call(name, args, expect) do
    {name, args, %{setup: &setup/0, observe: &observe(&1, expect), normalize: &normalize/1}}
  end

  # An interval's first three messages are compared. It stops when the
  # process that started it exits.
  defp interval(name, args) do
    {name, args, %{setup: &setup/0, observe: &observe_interval/1, normalize: &normalize/1}}
  end

  defp setup, do: Process.register(self(), @probe)

  # A successful once timer or immediate action produces one message.
  defp observe({:ok, {:ok, _tref}}, 1), do: [take()]
  defp observe({:ok, {:ok, _tref}}, :down), do: [take_down()]
  defp observe({:ok, {:ok, _tref}}, :die), do: [receive(do: (message -> message))]
  defp observe(_result, _expect), do: :none

  defp observe_interval({:ok, {:ok, _tref}}), do: [take(), take(), take()]
  defp observe_interval(_result), do: :none

  # The guard turns a message that never comes into a reported difference
  # instead of a hung check; one that is due arrives within milliseconds.
  defp take do
    receive do
      message -> message
    after
      30_000 -> :no_message
    end
  end

  defp take_down do
    {pid, monitor} = Process.get(:target)

    receive do
      {:DOWN, ^monitor, :process, ^pid, reason} -> {:down, reason}
    after
      30_000 -> :no_down
    end
  end

  defp normalize(term) when is_reference(term), do: :ref
  defp normalize(term) when is_pid(term), do: :pid
  defp normalize({:ok, {time, value}}) when is_integer(time), do: {:ok, {:time, normalize(value)}}
  defp normalize(term) when is_tuple(term), do: term |> Tuple.to_list() |> normalize() |> List.to_tuple()
  defp normalize(term) when is_list(term), do: Enum.map(term, &normalize/1)
  defp normalize(term) when is_function(term), do: :fun
  defp normalize(term), do: term
end
