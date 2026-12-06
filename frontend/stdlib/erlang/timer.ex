Code.require_file("../../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Erlang.Timer do
  @moduledoc false
  import Kernel, except: [if: 2, and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [if: 2, and: 2, or: 2]
  # ExNative's own timer (decision 0010), written from Erlang's documented
  # behavior and observed results, and verified against OTP's timer on BEAM.
  # The frontend exports it as :timer.
  #
  # There is no timer server. A timer with a delay that erlang:send_after/3
  # cannot serve runs in a process of its own, and its reference is an alias
  # of that process, so cancel/1 sends to the alias. A message to an alias
  # that is gone, or to any other reference, is dropped, which is why
  # cancelling an unknown or finished timer answers {ok, cancel}, as OTP's
  # does. Interval timers end when the process that started them exits.

  # The longest timeout a receive accepts is 0xFFFFFFFF milliseconds; it is
  # written out where it is used, as module attributes read in function
  # bodies would expand Elixir's own macro.

  def start, do: :ok

  # Time conversions

  def hms(hours, minutes, seconds), do: hours(hours) + minutes(minutes) + seconds(seconds)
  def hours(hours), do: 3_600_000 * hours
  def minutes(minutes), do: 60_000 * minutes
  def seconds(seconds), do: 1000 * seconds

  def now_diff({mega2, seconds2, micro2}, {mega1, seconds1, micro1}),
    do: ((mega2 - mega1) * 1_000_000 + (seconds2 - seconds1)) * 1_000_000 + (micro2 - micro1)

  # A timeout beyond what one receive accepts waits in several.
  def sleep(time) when is_integer(time) and time > 0xFFFFFFFF do
    receive do
    after
      0xFFFFFFFF -> sleep(time - 0xFFFFFFFF)
    end
  end

  def sleep(time) do
    receive do
    after
      time -> :ok
    end
  end

  # Measuring

  def tc(fun), do: tc(fun, :microsecond)

  def tc(fun, arguments) when is_list(arguments), do: tc(fun, arguments, :microsecond)

  def tc(fun, unit) do
    start = :erlang.monotonic_time()
    value = fun.()
    {elapsed(start, unit), value}
  end

  def tc(fun, arguments, unit) when is_function(fun) and is_list(arguments) do
    start = :erlang.monotonic_time()
    value = apply(fun, arguments)
    {elapsed(start, unit), value}
  end

  def tc(module, function, arguments), do: tc(module, function, arguments, :microsecond)

  def tc(module, function, arguments, unit) do
    start = :erlang.monotonic_time()
    value = apply(module, function, arguments)
    {elapsed(start, unit), value}
  end

  defp elapsed(start, unit), do: :erlang.convert_time_unit(:erlang.monotonic_time() - start, :native, unit)

  # Sending

  def send_after(time, message), do: send_after(time, self(), message)

  def send_after(0, destination, message) do
    if destination?(destination) do
      send(destination, message)
      {:ok, {:instant, make_ref()}}
    else
      {:error, :badarg}
    end
  end

  def send_after(time, destination, message) when is_integer(time) and time > 0 and is_pid(destination) and
                                                     node(destination) == node() and time <= 0xFFFFFFFF,
      do: {:ok, {:send_local, :erlang.send_after(time, destination, message)}}

  def send_after(time, destination, message) do
    if delay?(time) and destination?(destination),
      do: once(time, fn -> deliver(destination, message) end),
      else: {:error, :badarg}
  end

  def send_interval(time, message), do: send_interval(time, self(), message)

  def send_interval(time, destination, message) do
    if delay?(time) and destination?(destination),
      do: interval(time, fn -> deliver(destination, message) end, false),
      else: {:error, :badarg}
  end

  # Applying

  def apply_after(time, fun), do: apply_after(time, fun, [])

  def apply_after(time, fun, arguments) do
    if delay?(time) and is_function(fun) and is_list(arguments),
      do: after_time(time, fn -> spawn(fn -> apply(fun, arguments) end) end),
      else: {:error, :badarg}
  end

  def apply_after(time, module, function, arguments) do
    if delay?(time) and is_atom(module) and is_atom(function) and is_list(arguments),
      do: after_time(time, fn -> spawn(module, function, arguments) end),
      else: {:error, :badarg}
  end

  def apply_interval(time, fun), do: apply_interval(time, fun, [])

  def apply_interval(time, fun, arguments) do
    if delay?(time) and is_function(fun) and is_list(arguments),
      do: interval(time, fn -> spawn(fn -> apply(fun, arguments) end) end, false),
      else: {:error, :badarg}
  end

  def apply_interval(time, module, function, arguments) do
    if delay?(time) and is_atom(module) and is_atom(function) and is_list(arguments),
      do: interval(time, fn -> spawn(module, function, arguments) end, false),
      else: {:error, :badarg}
  end

  # Each application starts only after the previous one has ended.
  def apply_repeatedly(time, fun), do: apply_repeatedly(time, fun, [])

  def apply_repeatedly(time, fun, arguments) do
    if delay?(time) and is_function(fun) and is_list(arguments),
      do: interval(time, fn -> spawn_monitor(fn -> apply(fun, arguments) end) end, true),
      else: {:error, :badarg}
  end

  def apply_repeatedly(time, module, function, arguments) do
    if delay?(time) and is_atom(module) and is_atom(function) and is_list(arguments),
      do: interval(time, fn -> spawn_monitor(module, function, arguments) end, true),
      else: {:error, :badarg}
  end

  # Exiting

  def exit_after(time, reason), do: exit_after(time, self(), reason)
  # OTP applies erlang:exit/2 in a new process; a closure does the same
  # without a runtime-selected module and argument list.
  def exit_after(time, target, reason), do: apply_after(time, fn -> :erlang.exit(target, reason) end)

  def kill_after(time), do: exit_after(time, self(), :kill)
  def kill_after(time, target), do: exit_after(time, target, :kill)

  # Cancelling

  def cancel({:instant, ref}) when is_reference(ref), do: {:ok, :cancel}

  def cancel({:send_local, ref}) when is_reference(ref) do
    :erlang.cancel_timer(ref)
    {:ok, :cancel}
  end

  def cancel({kind, ref}) when (kind === :once or kind === :interval) and is_reference(ref) do
    send(ref, {__MODULE__, :cancel})
    {:ok, :cancel}
  end

  def cancel(_tref), do: {:error, :badarg}

  # Timer processes

  # A delayed message to a name that is no longer registered is dropped.
  defp deliver(destination, message) do
    send(destination, message)
  rescue
    ArgumentError -> :ok
  end

  defp delay?(time), do: is_integer(time) and time >= 0

  defp destination?(destination) when is_pid(destination) or is_atom(destination), do: true
  defp destination?({name, node}) when is_atom(name) and is_atom(node), do: true
  defp destination?(_destination), do: false

  # A delayed action runs at once when the delay is zero.
  defp after_time(0, action) do
    action.()
    {:ok, {:instant, make_ref()}}
  end

  defp after_time(time, action), do: once(time, action)

  defp once(time, action) do
    start_timer(fn alias -> wait_once(alias, time, action) end, :once)
  end

  defp interval(time, action, sequential?) do
    owner = self()
    start_timer(fn alias -> repeat(alias, Process.monitor(owner), time, action, sequential?) end, :interval)
  end

  # The timer process makes the alias and hands it back before it waits.
  defp start_timer(body, kind) do
    caller = self()
    tag = make_ref()

    spawn(fn ->
      alias = :erlang.alias()
      send(caller, {tag, alias})
      body.(alias)
    end)

    receive do
      {^tag, alias} -> {:ok, {kind, alias}}
    end
  end

  defp wait_once(alias, time, action) do
    result = wait(time, nil)
    :erlang.unalias(alias)
    if result == :timeout, do: action.()
  end

  defp repeat(alias, owner, time, action, sequential?) do
    case wait(time, owner) do
      :timeout ->
        run(action, sequential?)
        repeat(alias, owner, time, action, sequential?)

      :stop ->
        :erlang.unalias(alias)
        :ok
    end
  end

  # Waits out the delay, in several receives when it is longer than one
  # accepts, unless the timer is cancelled or its owner exits first.
  defp wait(time, owner) when time > 0xFFFFFFFF do
    case wait(0xFFFFFFFF, owner) do
      :timeout -> wait(time - 0xFFFFFFFF, owner)
      :stop -> :stop
    end
  end

  defp wait(time, owner) do
    receive do
      {__MODULE__, :cancel} -> :stop
      {:DOWN, ^owner, :process, _pid, _reason} -> :stop
    after
      time -> :timeout
    end
  end

  defp run(action, false), do: action.()

  defp run(action, true) do
    {_pid, monitor} = action.()

    receive do
      {:DOWN, ^monitor, :process, _pid, _reason} -> :ok
    end
  end
end
