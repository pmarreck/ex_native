# Calls for checking ExNative's Process against Elixir's (differential.exs).
# Every call runs in a fresh process registered as :exnative_process_probe,
# with arguments built there, so pids, references, timers and aliases come
# from that process. Observers report the dictionary and any message a call
# must cause; results that change from run to run, such as process lists
# and process_info/1 values, are reduced to what is stable. References and
# pids are normalized.
defmodule StdlibCalls.Process do
  @probe :exnative_process_probe

  def calls do
    Enum.concat([
      dictionary(),
      labels(),
      names(),
      timers(),
      monitors(),
      flags(),
      info(),
      spawning(),
      misc()
    ])
  end

  defp dictionary do
    keys = [:a, :b, :stored_undefined, :missing, {:tuple, 1}]

    for(key <- keys, do: call(:get, [key])) ++
      for(key <- keys, default <- [nil, :default], do: call(:get, [key, default])) ++
      for(key <- keys, value <- [1, :undefined, nil], do: call(:put, [key, value])) ++
      for(key <- keys, do: call(:delete, [key])) ++
      for(value <- [1, :undefined, :missing], do: call(:get_keys, [value])) ++
      [call(:get, []), call(:get_keys, [])]
  end

  defp labels do
    [
      call(:get_label, []),
      call(:set_label, [{:my, :label}]),
      call(:get_label, fn _module -> [self()] end),
      call(:get_label, fn _module -> [labelled()] end),
      call(:get_label, fn _module -> [dead()] end),
      call(:get_label, [:not_a_pid])
    ]
  end

  defp names do
    names = [:other_name, @probe, nil, false, true, :undefined, "name"]
    targets = [:self, :dead, :live, :remote, :not_a_pid]

    for(target <- targets, name <- names, do: call(:register, fn _module -> [target(target), name] end)) ++
      for(name <- [@probe, :nope, "x"], do: call(:unregister, [name])) ++
      for(name <- [@probe, :nope, nil, "x", {:x, node()}], do: call(:whereis, [name])) ++
      [call(:registered, [], normalize: fn {{:ok, names}, observed} -> {{:ok, @probe in names}, observed} end)]
  end

  defp timers do
    sends =
      for time <- [1, -1, :x], dest <- [:self, :nope], options <- [nil, [], [abs: false], [:bogus]] do
        args = fn _module -> [target(dest), :timed, time] ++ if(options, do: [options], else: []) end
        expect = if dest == :self and time == 1 and options in [nil, [], [abs: false]], do: 1, else: 0
        call(:send_after, args, expect: expect)
      end

    cancels =
      for options <- [nil, [], [async: true], [info: false], :bad], ref <- [:fresh, :unknown, :not_a_ref] do
        args = fn _module -> [timer_ref(ref)] ++ if(options, do: [options], else: []) end
        timer_call(:cancel_timer, args)
      end

    reads = for ref <- [:fresh, :unknown, :not_a_ref], do: timer_call(:read_timer, fn _module -> [timer_ref(ref)] end)
    sends ++ cancels ++ reads
  end

  defp monitors do
    monitors =
      for item <- [:dead, :live_name, :nope_name, :remote_name, :not_a_target], options <- [nil, [], [alias: :demonitor], [:bogus]] do
        args = fn _module -> [monitor_target(item)] ++ if(options, do: [options], else: []) end
        expect = if item in [:dead, :nope_name] and options in [nil, [], [alias: :demonitor]], do: :down, else: 0
        call(:monitor, args, expect: expect)
      end

    demonitors =
      for ref <- [:monitor, :unknown, :not_a_ref], options <- [nil, [], [:flush], [:info], :bad] do
        call(:demonitor, fn _module -> [monitor_ref(ref)] ++ if(options, do: [options], else: []) end)
      end

    aliases = for options <- [nil, [], [:explicit_unalias], [:reply], [:bogus], :x], do: call(:alias, if(options, do: [options], else: []))
    unaliases = for alias <- [:alias, :unknown, :not_a_ref], do: call(:unalias, fn _module -> [alias_ref(alias)] end)

    links =
      for target <- [:self, :dead, :live, :not_a_pid], name <- [:link, :unlink] do
        call(name, fn _module -> [target(target)] end)
      end

    exits = [
      call(:exit, fn _module -> [watched(), :stop_now] end, expect: :watched),
      call(:exit, fn _module -> [watched(), :normal] end),
      call(:exit, [:not_a_pid, :r]),
      call(:exit, fn _module -> [self(), :kill] end)
    ]

    monitors ++ demonitors ++ aliases ++ unaliases ++ links ++ exits
  end

  defp flags do
    for({flag, value} <- [trap_exit: true, trap_exit: false, trap_exit: :x, priority: :high, priority: :bogus,
                          save_calls: 3, bogus: 1, message_queue_data: :off_heap], do: call(:flag, [flag, value])) ++
      for({target, flag, value} <- [{:self, :save_calls, 2}, {:self, :trap_exit, true}, {:not_a_pid, :trap_exit, true},
                                    {:live, :save_calls, 1}], do: call(:flag, fn _module -> [target(target), flag, value] end))
  end

  defp info do
    stable = fn
      {{:ok, list}, observed} when is_list(list) -> {{:ok, Enum.map(list, &elem(&1, 0))}, observed}
      other -> other
    end

    [
      call(:info, fn _module -> [self()] end, normalize: stable),
      call(:info, fn _module -> [dead()] end),
      call(:info, [:not_a_pid])
    ] ++
      for spec <- [:registered_name, [:registered_name, :status], :status, :message_queue_len, :bogus, [:bogus], [], :dictionary],
          target <- [:self, :dead, :not_a_pid] do
        call(:info, fn _module -> [target(target), spec] end)
      end
  end

  defp spawning do
    funs =
      for fun <- [:fun, :not_a_fun], options <- [[], [:monitor], [:link], [:bogus], :x] do
        expect = if fun == :fun and options in [[], [:monitor], [:link]], do: :spawned, else: 0
        call(:spawn, fn _module -> [spawn_fun(fun), options] end, expect: expect)
      end

    mfas =
      for {m, f, a} <- [{Kernel, :send, :to_self}, {:erlang, :abs, [-1]}, {"m", :f, []}], options <- [[], [:monitor], [:bogus]] do
        expect = if a == :to_self and options in [[], [:monitor]], do: :spawned, else: 0
        call(:spawn, fn _module -> [m, f, if(a == :to_self, do: [self(), :spawned], else: a), options] end, expect: expect)
      end

    funs ++ mfas
  end

  defp misc do
    sleeps = for timeout <- [0, 1, -1, :x, 1.0], do: call(:sleep, [timeout])

    sends =
      for dest <- [:self, @probe, :nope, {@probe, node()}], options <- [[], [:noconnect], [:nosuspend], [:bogus]] do
        expect = if dest in [:self, @probe, {@probe, node()}] and options != [:bogus], do: 1, else: 0
        call(:send, fn _module -> [target(dest), :sent, options] end, expect: expect)
      end

    leaders =
      for target <- [:self, :not_a_pid], leader <- [:self, :not_a_pid] do
        call(:group_leader, fn _module -> [target(target), target(leader)] end)
      end

    all_pids = fn {{:ok, pids}, observed} -> {{:ok, is_list(pids) and Enum.all?(pids, &is_pid/1)}, observed} end

    others = [
      call(:group_leader, []),
      call(:list, [], normalize: all_pids),
      call(:hibernate, [:a, :b, :c]),
      call(:hibernate, [:a, "b", []]),
      call(:alive?, fn _module -> [self()] end),
      call(:alive?, fn _module -> [dead()] end),
      call(:alive?, [:not_a_pid])
    ]

    sleeps ++ sends ++ leaders ++ others
  end

  # Targets

  defp target(:self), do: self()
  defp target(:dead), do: dead()
  defp target(:live), do: helper(fn -> receive do: (_ -> :ok) end)
  defp target(:remote), do: remote()
  defp target(:not_a_pid), do: :not_a_pid
  defp target(:nope), do: :nope
  defp target(other), do: other

  defp dead do
    {pid, ref} = spawn_monitor(fn -> :ok end)

    receive do
      {:DOWN, ^ref, :process, ^pid, _} -> pid
    end
  end

  # A pid of another node, decoded from the external term format.
  defp remote do
    node = "elsewhere@nowhere"
    :erlang.binary_to_term(<<131, 88, 119, byte_size(node), node::binary, 1::32, 0::32, 1::32>>)
  end

  defp labelled do
    parent = self()

    pid =
      helper(fn ->
        :erlang.put(:"$process_label", :theirs)
        send(parent, :labelled)
        receive do: (_ -> :ok)
      end)

    receive do
      :labelled -> pid
    end
  end

  defp watched do
    pid = helper(fn -> receive do: (_ -> :ok) end)
    Process.put(:watched, {pid, :erlang.monitor(:process, pid)})
    pid
  end

  defp monitor_target(:dead), do: dead()
  defp monitor_target(:live_name), do: @probe
  defp monitor_target(:nope_name), do: :nope_name
  defp monitor_target(:remote_name), do: {:nope, :elsewhere@nowhere}
  defp monitor_target(:not_a_target), do: "x"

  defp monitor_ref(:monitor), do: :erlang.monitor(:process, target(:live))
  defp monitor_ref(:unknown), do: make_ref()
  defp monitor_ref(:not_a_ref), do: :x

  defp timer_ref(:fresh) do
    deadline = :erlang.monotonic_time(:millisecond) + 3_600_000
    reference = :erlang.send_after(deadline, self(), :late, abs: true)
    :erlang.put(:timer_observation, {deadline, :erlang.monotonic_time(:millisecond)})
    reference
  end

  defp timer_ref(:unknown), do: make_ref()
  defp timer_ref(:not_a_ref), do: :x

  defp timer_call(name, args) do
    {name, args, spec} = call(name, args, normalize: &timer_remaining/1)

    observe = fn result ->
      after_call = :erlang.monotonic_time(:millisecond)
      {spec.observe.(result), :erlang.get(:timer_observation), after_call}
    end

    {name, args, %{spec | observe: observe}}
  end

  defp timer_remaining({{:ok, left}, {observed, window, after_call}}) when is_integer(left) do
    # The samples round elapsed time down. The timer rounds remaining time
    # down too, so a fractional millisecond can reduce the lower bound by one.
    case window do
      {deadline, before_call}
      when left >= max(0, deadline - after_call - 1) and left <= max(0, deadline - before_call) ->
        {{:ok, :time_left}, observed}

      observation ->
        {:invalid_observation, {:remaining_time, left, observation, after_call, observed}}
    end
  end

  defp timer_remaining({result, {observed, _, _}}), do: {result, observed}

  defp alias_ref(:alias), do: :erlang.alias()
  defp alias_ref(:unknown), do: make_ref()
  defp alias_ref(:not_a_ref), do: :x

  defp spawn_fun(:fun) do
    parent = self()
    fn -> send(parent, :spawned) end
  end

  defp spawn_fun(:not_a_fun), do: :not_a_fun

  # Harness

  # Helper processes are recorded so that each call's observer can end them
  # before the next call: a name one registered would otherwise stay taken.
  defp helper(body) do
    pid = spawn(body)
    Process.put(:helpers, [pid | Process.get(:helpers, [])])
    pid
  end

  defp end_helpers do
    for pid <- Process.get(:helpers, []) do
      Process.unlink(pid)
      ref = :erlang.monitor(:process, pid)
      :erlang.exit(pid, :kill)

      receive do
        {:DOWN, ^ref, :process, ^pid, _reason} -> :ok
      end
    end
  end

  defp call(name, args, options \\ []) do
    expect = Keyword.get(options, :expect, 0)
    normalize = Keyword.get(options, :normalize, &Function.identity/1)

    {name, args,
     %{
       setup: &setup/0,
       observe: fn result ->
         observed = observe(result, expect)
         end_helpers()
         observed
       end,
       normalize: fn outcome -> outcome |> normalize.() |> anonymize() end
     }}
  end

  defp setup do
    Process.register(self(), @probe)
    :erlang.put(:a, 1)
    :erlang.put(:stored_undefined, :undefined)
  end

  defp observe({:ok, _value}, 1), do: {dictionary(:erlang.get()), [take()]}
  defp observe({:ok, _value}, :spawned), do: {dictionary(:erlang.get()), [take()]}
  defp observe({:ok, _value}, :down), do: {dictionary(:erlang.get()), [take()]}

  defp observe({:ok, _value}, :watched) do
    {pid, ref} = Process.get(:watched)

    message =
      receive do
        {:DOWN, ^ref, :process, ^pid, reason} -> {:down, reason}
      after
        30_000 -> :no_down
      end

    {dictionary(:erlang.get()), [message]}
  end

  defp observe(_result, _expect), do: dictionary(:erlang.get())

  # The harness's own entries are left out.
  defp dictionary(entries) do
    entries
    |> Enum.reject(&match?({key, _} when key in [:watched, :helpers, :timer_observation], &1))
    |> Enum.sort()
  end

  # The guard turns a message that never comes into a reported difference
  # instead of a hung check; one that is due arrives within milliseconds.
  defp take do
    receive do
      message -> message
    after
      30_000 -> :no_message
    end
  end

  defp anonymize(term) when is_binary(term),
    do: term |> String.replace(~r/#PID<[0-9.]+>/, "#PID") |> String.replace(~r/#Reference<[0-9.]+>/, "#Reference")

  defp anonymize(term) when is_reference(term), do: :ref
  defp anonymize(term) when is_pid(term), do: :pid
  defp anonymize(term) when is_tuple(term), do: term |> Tuple.to_list() |> anonymize() |> List.to_tuple()
  defp anonymize(term) when is_list(term), do: Enum.map(term, &anonymize/1)
  defp anonymize(term), do: term
end
