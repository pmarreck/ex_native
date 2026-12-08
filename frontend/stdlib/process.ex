Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Process do
  @moduledoc false
  import Kernel, except: [if: 2, and: 2]
  import ExNative.Frontend.KernelConditionals, only: [if: 2, and: 2]
  # ExNative's own Process (decision 0010), written from Elixir's documented
  # behavior and observed results, and verified against Elixir's Process on
  # BEAM. The frontend exports it as Process. Most functions are Erlang
  # built-in functions under Elixir's names and argument order, reporting
  # :undefined as nil; the built-in functions report invalid arguments.

  # The label's key is written out where it is used: a module attribute read
  # in a function body would expand Elixir's own macro.

  def alias, do: :erlang.alias()
  def alias(options), do: :erlang.alias(options)

  def alive?(pid), do: :erlang.is_process_alive(pid)

  def cancel_timer(timer_ref), do: :erlang.cancel_timer(timer_ref, [])
  def cancel_timer(timer_ref, options), do: :erlang.cancel_timer(timer_ref, options)

  def delete(key), do: nillify(:erlang.erase(key))

  def demonitor(monitor_ref), do: :erlang.demonitor(monitor_ref, [])
  def demonitor(monitor_ref, options), do: :erlang.demonitor(monitor_ref, options)

  def exit(pid, reason), do: :erlang.exit(pid, reason)

  def flag(flag, value), do: :erlang.process_flag(flag, value)
  def flag(pid, flag, value), do: :erlang.process_flag(pid, flag, value)

  def get, do: :erlang.get()

  # A stored :undefined reads as missing, as Erlang's get/1 reports it.
  def get(key), do: get(key, nil)

  def get(key, default) do
    case :erlang.get(key) do
      :undefined -> default
      value -> value
    end
  end

  def get_keys, do: :erlang.get_keys()
  def get_keys(value), do: :erlang.get_keys(value)

  # Labels live in the labelled process's dictionary. Another process's
  # label is read from its dictionary; a dead process, or anything that is
  # not a process, has none.
  def get_label, do: nillify(:erlang.get(:"$process_label"))

  def get_label(pid) when pid == self(), do: get_label()

  def get_label(pid) do
    case :erlang.process_info(pid, {:dictionary, :"$process_label"}) do
      {{:dictionary, :"$process_label"}, label} -> nillify(label)
      :undefined -> nil
    end
  rescue
    ArgumentError -> nil
  end

  def set_label(label) do
    :erlang.put(:"$process_label", label)
    :ok
  end

  def group_leader, do: :erlang.group_leader()

  # Elixir names the process first; the built-in function takes the leader
  # first.
  def group_leader(pid, leader), do: :erlang.group_leader(leader, pid)

  def hibernate(module, function, arguments), do: :erlang.hibernate(module, function, arguments)

  def info(pid), do: nillify(:erlang.process_info(pid))
  def info(pid, spec), do: nillify(:erlang.process_info(pid, spec))

  def link(pid_or_port), do: :erlang.link(pid_or_port)

  def list, do: :erlang.processes()

  def monitor(item), do: :erlang.monitor(:process, item)
  def monitor(item, options), do: :erlang.monitor(:process, item, options)

  def put(key, value), do: nillify(:erlang.put(key, value))

  def read_timer(timer_ref), do: :erlang.read_timer(timer_ref)


  def register(pid_or_port, name)
      when is_atom(name) and name !== nil and name !== false and name !== true and name !== :undefined do
    :erlang.register(name, pid_or_port)
  rescue
    ArgumentError ->
      if is_pid(pid_or_port) and node(pid_or_port) != node() do
        :erlang.error(ArgumentError.exception(<<"could not register ", inspect(pid_or_port)::binary,
          " because it belongs to another node">>))
      else
        :erlang.error(ArgumentError.exception(<<"could not register ", inspect(pid_or_port)::binary, " with name ",
          inspect(name)::binary, " because it is not alive, the name is already taken, or it has already been ",
          "given another name">>))
      end
  end

  def registered, do: :erlang.registered()

  def send(dest, message, options), do: :erlang.send(dest, message, options)

  def send_after(dest, message, time), do: :erlang.send_after(time, dest, message, [])
  def send_after(dest, message, time, options), do: :erlang.send_after(time, dest, message, options)

  def sleep(timeout) when :erlang.andalso(is_integer(timeout), timeout >= 0) when timeout == :infinity do
    receive do
    after
      timeout -> :ok
    end
  end

  def spawn(fun, options), do: :erlang.spawn_opt(fun, options)
  def spawn(module, function, arguments, options), do: :erlang.spawn_opt(module, function, arguments, options)

  def unalias(alias), do: :erlang.unalias(alias)

  def unlink(pid_or_port), do: :erlang.unlink(pid_or_port)

  def unregister(name), do: :erlang.unregister(name)

  def whereis(name), do: nillify(:erlang.whereis(name))

  defp nillify(:undefined), do: nil
  defp nillify(value), do: value
end
