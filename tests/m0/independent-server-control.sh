# :sys.get_state reads the selected server without invoking handle_call.
queries=(query named_query helper_query tuple_query cast_query unrelated_query)
for k in "${queries[@]}";do
 mkdir "$k";cp -R "request/"{config,lib,mix.exs} "$k/"
 t="$k/lib/main.ex"
 sed -i '/^    {:ok, pid} = GenServer.start(__MODULE__/,$d' "$t"
 cat >>"$t" <<'EX'
    {:ok, pid} = GenServer.start(__MODULE__, opts)
    value = :sys.get_state(pid)
    IO.inspect(apply(Map.fetch!(value, :callback), :run, [:copied]))
    GenServer.stop(pid)
  end
  @impl true
  def init(value), do: {:ok, value}
end
EX
 case "$k" in
 named_query) sed -i 's/__MODULE__, opts)/__MODULE__, opts, name: :worker)/;s/value = :sys.get_state(pid)/value = :sys.get_state(:worker, :infinity)/' "$t";;
 helper_query) sed -i 's/value = :sys.get_state(pid)/value = state(pid)/;/^  def copied/i\  def state(p), do: :sys.get_state(p)' "$t";;
 tuple_query) sed -i 's/__MODULE__, opts)/__MODULE__, {:saved, opts})/;s/value = :sys.get_state(pid)/value = state({:ok, pid})/;/^  def copied/i\  def state({:ok, p}) do\n    {:saved, value} = :sys.get_state(p)\n    value\n  end' "$t";;
 cast_query) sed -i 's/__MODULE__, opts)/__MODULE__, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First})\n    GenServer.cast(pid, opts)/;/^  def copied do$/,$ { /^  def init(value), do: {:ok, value}$/a\  @impl true\n  def handle_cast(value, _), do: {:noreply, value}
}' "$t";;
 unrelated_query)
   # parser corpus: captured server-control
   echo 'config :my_app, :noise, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}' >>"$k/config/config.exs"
   capture_parser_source server-control "$k/config/config.exs"
   sed -i '/^    value = :sys/i\    {:ok, other} = GenServer.start(__MODULE__, Application.fetch_env!(:my_app, :noise))\n    GenServer.stop(other)' "$t";;
 esac
 cp -R "$k" "$k-missing";sed -i '2s/MyApp.First/Missing.Live/' "$k-missing/config/config.exs"
done
# Replacement functions can return the prior state, use captures or
# fail. Only successful replacements supply a new state.
replacements=(identity_replace captured_replace saved_replace saved_query forwarded_replace tuple_replace callback_replace named_replace ignored_capture chosen_replace failed_replace via_helper)
for k in "${replacements[@]}";do
 mkdir "$k";cp -R query/{config,lib,mix.exs} "$k/"
 t="$k/lib/main.ex"
 case "$k" in
 ignored_capture|chosen_replace|failed_replace|via_helper)
 # parser corpus: captured server-control
 echo 'config :my_app, :noise, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}' >>"$k/config/config.exs"
 capture_parser_source server-control "$k/config/config.exs"
 sed -i '/^    opts =/a\    noise = Application.fetch_env!(:my_app, :noise)' "$t"
   ;;
 esac
 case "$k" in
 ignored_capture) sed -i 's/value = :sys.get_state(pid)/value = :sys.replace_state(pid, fn prior ->\n      3 = Map.fetch!(noise, :retries)\n      prior\n    end)/' "$t";;
 chosen_replace) sed -i 's/value = :sys.get_state(pid)/fun = if System.get_env("KEEP") do\n      fn prior -> Map.put(prior, :callback, Map.fetch!(prior, :next)) end\n    else\n      fn _ ->\n        3 = Map.fetch!(noise, :retries)\n        opts\n      end\n    end\n    value = :sys.replace_state(pid, fun)/' "$t";;
 failed_replace) sed -i '/^    value = :sys/i\    try do\n      :sys.replace_state(pid, fn _ -> throw(noise) end)\n    catch\n      :error, {:callback_failed, _, {:throw, _}} -> :ok\n    end' "$t";;
 via_helper) sed -i '/^  def copied/i\  def update(p, fun), do: :sys.replace_state(p, fun)
s/__MODULE__, opts)/__MODULE__, noise)/;s/value = :sys.get_state(pid)/value = update(pid, fn _ -> opts end)/' "$t";;
 identity_replace) sed -i 's/:sys.get_state(pid)/:sys.replace_state(pid, fn prior -> prior end)/' "$t";;
 callback_replace) sed -i '/^    value = :sys/,+1c\    :sys.replace_state(pid, fn prior ->\n      IO.inspect(apply(Map.fetch!(prior, :callback), :run, [:copied]))\n      prior\n    end)' "$t";;
 *)
   sed -i 's/__MODULE__, opts)/__MODULE__, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First})/;s/value = :sys.get_state(pid)/value = :sys.replace_state(pid, fn _ -> opts end)/' "$t";;
 esac
 case "$k" in
 saved_replace) sed -i 's/value = :sys.replace_state(pid, fn _ -> opts end)/fun = fn _ -> opts end\n    value = :sys.replace_state(pid, fun, :infinity)/' "$t";;
 saved_query) sed -i 's/value = :sys.replace_state(pid, fn _ -> opts end)/:sys.replace_state(pid, fn _ -> opts end)\n    value = :sys.get_state(pid)/' "$t";;
 forwarded_replace) sed -i '/^  def copied/i\  def replace(p, v), do: :sys.replace_state(p, fn _ -> v end)
s/value = :sys.replace_state(pid, fn _ -> opts end)/value = replace(pid, opts)/' "$t";;
 tuple_replace) sed -i 's/value = :sys.replace_state(pid, fn _ -> opts end)/{:saved, value} = :sys.replace_state(pid, fn _ -> {:saved, opts} end)/' "$t";;
 named_replace) sed -i '/^    {:ok, pid} = GenServer.start(__MODULE__/s/})/}, name: :worker)/;s/replace_state(pid,/replace_state(:worker,/' "$t";;
 esac
 cp -R "$k" "$k-missing";sed -i '2s/MyApp.First/Missing.Live/' "$k-missing/config/config.exs"
done
# A function's captures stay with its own branch even if the same
# capture slot has the same layout in another branch.
for k in mixed swapped two_sites chained after_failure;do
 case "$k" in
   mixed|swapped) cp -R chosen_replace "$k";;
   two_sites) cp -R via_helper "$k";;
   chained) cp -R saved_query "$k";;
   after_failure) cp -R failed_replace "$k";;
 esac
 t="$k/lib/main.ex"
 case "$k" in
   mixed) sed -i 's/fn prior -> Map.put(prior, :callback, Map.fetch!(prior, :next)) end/fn prior ->\n        3 = Map.fetch!(noise, :retries)\n        prior\n      end/;/fn _ ->/,+1{ /Map.fetch!(noise/d; }' "$t";;
   swapped) sed -i 's/fn prior -> Map.put(prior, :callback, Map.fetch!(prior, :next)) end/fn _ -> opts end/;s/fn _ ->$/fn prior ->/;s/^        opts$/        prior/' "$t";;
   two_sites) sed -i '/^    value = update/i\    {:ok, other} = GenServer.start(__MODULE__, noise)\n    update(other, fn _ -> noise end)\n    GenServer.stop(other)' "$t";;
   chained) sed -i 's/value = :sys.get_state(pid)/value = :sys.replace_state(pid, fn old -> old end)/' "$t";;
   after_failure) sed -i 's/value = :sys.get_state(pid)/value = GenServer.call(pid, :read)/;/^  def copied do$/,$ { /^  def init(value), do: {:ok, value}$/a\  @impl true\n  def handle_call(:read, _, state), do: {:reply, state, state}
}' "$t";;
 esac
 cp -R "$k" "$k-missing";sed -i '2s/MyApp.First/Missing.Live/' "$k-missing/config/config.exs"
 replacements+=("$k")
done
# A suspended server selects its own code_change/3 implementation.
# The command supplies the old version and extra data.
upgrades=(extra_change old_change state_change read_changed forwarded_change ignored_change arg_change failed_change returned_change)
for k in extra_change old_change state_change read_changed forwarded_change ignored_change;do
 mkdir "$k";cp -R "query/"{config,lib,mix.exs} "$k/"
 t="$k/lib/main.ex"
 sed -i '/^    {:ok, pid} = GenServer.start(__MODULE__/,$d' "$t"
 cat >>"$t" <<'EX'
    {:ok, pid} = GenServer.start(__MODULE__, :ready)
    :ok = :sys.suspend(pid)
    :ok = :sys.change_code(pid, __MODULE__, :old, opts)
    :ok = :sys.resume(pid)
    GenServer.stop(pid)
  end
  @impl true
  def init(value), do: {:ok, value}
  @impl true
  def code_change(:old, state, value) do
    IO.inspect(apply(Map.fetch!(value, :callback), :run, [:copied]))
    {:ok, state}
  end
end
EX
 case "$k" in
 old_change) sed -i 's/:old, opts/opts, :extra/;s/code_change(:old, state, value)/code_change(value, state, :extra)/' "$t";;
 state_change) sed -i 's/__MODULE__, :ready/__MODULE__, opts/;s/:old, opts/:old, :extra/;s/code_change(:old, state, value)/code_change(:old, value, :extra)/;s/{:ok, state}/{:ok, value}/' "$t";;
 read_changed) sed -i 's/__MODULE__, :ready/__MODULE__, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}/;/^    IO.inspect(apply/d;/^    :ok = :sys.resume/a\    value = :sys.get_state(pid)\n    IO.inspect(apply(Map.fetch!(value, :callback), :run, [:copied]))
s/code_change(:old, state, value)/code_change(:old, _state, value)/;s/{:ok, state}/{:ok, value}/' "$t";;
 forwarded_change) sed -i 's/:sys.change_code(pid, __MODULE__, :old, opts)/upgrade(pid, opts)/;/^  def copied/i\  def upgrade(p, v), do: :sys.change_code(p, __MODULE__, :old, v, :infinity)' "$t";;
 ignored_change)
   # parser corpus: captured server-control
   echo 'config :my_app, :noise, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}' >>"$k/config/config.exs"
   capture_parser_source server-control "$k/config/config.exs"
   sed -i 's/:old, opts/Application.fetch_env!(:my_app, :noise), opts/;s/code_change(:old, state, value)/code_change(_old, state, value)/' "$t";;
 esac
 cp -R "$k" "$k-missing";sed -i '2s/MyApp.First/Missing.Live/' "$k-missing/config/config.exs"
done
for k in arg_change failed_change returned_change;do
 case "$k" in
   arg_change) cp -R "ignored_change" "$k";;
   failed_change|returned_change) cp -R "extra_change" "$k";;
 esac
 t="$k/lib/main.ex"
 case "$k" in
   arg_change) sed -i 's/__MODULE__, Application.fetch_env!(:my_app, :noise), opts/Application.fetch_env!(:my_app, :noise).callback, :old, opts/' "$t";;
   failed_change) sed -i 's/__MODULE__, :ready/__MODULE__, opts/;s/:ok = :sys.change_code(pid, __MODULE__, :old, opts)/{:error, _} = :sys.change_code(pid, __MODULE__, :old, :failed)/;/^    :ok = :sys.resume/a\    value = :sys.get_state(pid)\n    IO.inspect(apply(Map.fetch!(value, :callback), :run, [:copied]))
/^  def code_change/,+3c\  def code_change(:old, _, :failed), do: {:error, :refused}' "$t";;
   returned_change) sed -i 's/:ok = :sys.change_code(pid, __MODULE__, :old, opts)/{:error, {:error, value}} = :sys.change_code(pid, __MODULE__, :old, opts)/;/^    :ok = :sys.resume/a\    IO.inspect(apply(Map.fetch!(value, :callback), :run, [:copied]))
/^  def code_change/,+3c\  def code_change(:old, _, value), do: {:error, value}' "$t";;
 esac
 cp -R "$k" "$k-missing";sed -i '2s/MyApp.First/Missing.Live/' "$k-missing/config/config.exs"
done

# The protected body supplies TryValue on success. A handler can
# instead choose a different configured module. Neither path calls
# the discarded tuple field.
for k in protected_body protected_else;do
 mkdir "$k";cp -R query/{config,lib,mix.exs} "$k/"
 t="$k/lib/main.ex"
 cat >"$t" <<'EX'
defmodule MyApp.First do
  def run(label), do: {:ok, {:first, label}}
end
defmodule MyApp.Second do
  def run(label), do: {:ok, {:second, label}}
end
defmodule MyApp do
  def copied do
    opts = Application.fetch_env!(:my_app, :map)
    value = try do
      if System.get_env("FALLBACK"), do: throw(:fallback), else: opts
    catch
      :throw, :fallback -> Map.put(opts, :callback, Map.fetch!(opts, :next))
    end
    IO.inspect(apply(Map.fetch!(value, :callback), :run, [:copied]))
  end
end
EX
 if [[ $k = protected_else ]];then
   # parser corpus: captured server-control
   echo 'config :my_app, :noise, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}' >>"$k/config/config.exs"
   capture_parser_source server-control "$k/config/config.exs"
   sed -i 's/else: opts$/else: {Application.fetch_env!(:my_app, :noise), opts}/;
/^    end$/i\    else\n      {_, selected} -> selected' "$t"
 fi
 cp -R "$k" "$k-missing";sed -i '2s/MyApp.First/Missing.Live/' "$k-missing/config/config.exs"
 upgrades+=("$k")
done

# Keep throw and exit reasons separate, including across helper calls.
# A partial catch can propagate a reason to the outer handler, while
# an exhaustive inner catch consumes it. Missing.Noise is data only.
transfers=(thrown exited relay_throw rebound nested_throw thrown_change exited_change separated handled partial else_throw)
for k in "${transfers[@]}";do
 mkdir "$k"
 case "$k" in
   *_change) cp -R returned_change/{config,lib,mix.exs} "$k/";;
   *) cp -R protected_body/{config,lib,mix.exs} "$k/";;
 esac
 t="$k/lib/main.ex"
 case "$k" in
   thrown_change) sed -i 's/do: {:error, value}/do: throw({:error, value})/' "$t";;
   exited_change) sed -i 's/{:error, {:error, value}}/{:error, {:EXIT, value}}/;s/do: {:error, value}/do: exit(value)/' "$t";;
   *)
     sed -i '/^      if System.get_env/c\      throw(opts)
 /^      :throw/c\      :throw, received -> received' "$t"
     case "$k" in
       thrown) ;;
       exited) sed -i 's/throw/exit/g' "$t";;
       relay_throw) sed -i 's/throw(opts)/relay_throw(opts)/;/^  def copied/i\  defp relay_throw(value), do: throw(value)' "$t";;
       rebound) sed -i 's/throw(opts)/throw({:ok, opts})/;s/:throw, received/:throw, {:ok, received}/' "$t";;
       nested_throw) sed -i '/^      throw(opts)/c\      try do\n        exit(opts)\n      catch\n        :exit, first -> throw(first)\n      end' "$t";;
       separated|handled)
         # parser corpus: captured server-control
         echo 'config :my_app, :noise, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}' >>"$k/config/config.exs"
         capture_parser_source server-control "$k/config/config.exs"
         if [[ $k = separated ]];then
           sed -i '/^      throw(opts)/c\      if System.get_env("IGNORE"), do: exit(Application.fetch_env!(:my_app, :noise)), else: throw(opts)
 /^      :throw/a\      :exit, _ -> %{callback: MyApp.First}' "$t"
         else
           sed -i '/^      throw(opts)/i\      try do\n        throw(Application.fetch_env!(:my_app, :noise))\n      catch\n        :throw, _ -> :ok\n      end' "$t"
         fi;;
       partial)
         sed -i '/^      throw(opts)/c\      try do\n        if System.get_env("IGNORE"), do: throw(:skip), else: throw(opts)\n      catch\n        :throw, :skip -> %{callback: MyApp.First}\n      end' "$t";;
       else_throw)
         sed -i '/^      throw(opts)/c\      try do\n        if System.get_env("IGNORE"), do: exit(:skip), else: opts\n      catch\n        :exit, :skip -> %{callback: MyApp.First}\n      else\n        packet -> throw(packet)\n      end' "$t";;
     esac;;
 esac
 cp -R "$k" "$k-missing";sed -i '2s/MyApp.First/Missing.Live/' "$k-missing/config/config.exs"
done

# OTP treats a thrown result as the return of that callback.
# Startup options execute in the caller, where a catch can see their
# throws. It cannot see the new server's thrown init result.
thrown_results=(throw_call throw_init throw_cast throw_info throw_continue throw_option throw_timeout throw_isolated)
for k in "${thrown_results[@]}";do
 case "$k" in throw_call)from=reply_value;;*)from=query;;esac
 mkdir "$k";cp -R "$from/"{config,lib,mix.exs} "$k/";t="$k/lib/main.ex"
 case "$k" in
 throw_call)sed -i 's/^    {:reply, value, owner}/    throw({:reply, value, owner})/' "$t";;
 throw_init)sed -i '/^defmodule MyApp do/,$s/^  def init(value), do: {:ok, value}$/  def init(value), do: throw({:ok, value})/' "$t";;
 throw_info|throw_cast|throw_continue)
   sed -i 's/__MODULE__, opts)/__MODULE__, %{callback: MyApp.Second})/
 /^    value = :sys/i\    GenServer.cast(pid, opts)
 $i\  @impl true\n  def handle_cast(opts, _state), do: throw({:noreply, opts})' "$t"
   case "$k" in
     throw_info)sed -i 's/GenServer.cast(pid, opts)/send(pid, opts)/;s/handle_cast/handle_info/' "$t";;
     throw_continue)sed -i 's/throw({:noreply, opts})/{:noreply, %{callback: MyApp.Second}, {:continue, opts}}/;$i\  @impl true\n  def handle_continue(opts, _state), do: throw({:noreply, opts})' "$t";;
   esac;;
 throw_option|throw_timeout|throw_isolated)
 sed -i '/^    {:ok, pid} = GenServer.start(__MODULE__/,/^    GenServer.stop(pid)/c\    value = try do\n      {:ok, pid} = GenServer.start(__MODULE__, :ready, name: option(opts))\n      GenServer.stop(pid)\n      %{callback: MyApp.Second}\n    catch\n      :throw, packet -> packet\n    end\n    IO.inspect(apply(Map.fetch!(value, :callback), :run, [:copied]))
 $i\  defp option(opts), do: if(System.get_env("PASS"), do: :config_actor, else: throw(opts))' "$t"
 if [[ $k = throw_timeout ]];then sed -i 's/name: option/timeout: option/;s/:config_actor/5000/' "$t";fi
 if [[ $k = throw_isolated ]];then
   # parser corpus: captured server-control
   echo 'config :my_app, :noise, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}' >>"$k/config/config.exs"
   capture_parser_source server-control "$k/config/config.exs"
   sed -i 's/__MODULE__, :ready, name:/__MODULE__, Application.fetch_env!(:my_app, :noise), name:/;s/:throw, packet -> packet/:throw, {:ok, packet} -> packet/;s/else: throw(opts)/else: throw({:ok, opts})/;/^defmodule MyApp do/,$s/^  def init(value), do: {:ok, value}$/  def init(value), do: throw({:ok, value})/' "$t"
 fi;;

 esac
 cp -R "$k" "$k-missing";sed -i '2s/MyApp.First/Missing.Live/' "$k-missing/config/config.exs"
done
