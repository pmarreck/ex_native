# A configuration read keeps its original source when its result
# reaches apply/3 through the mailbox. Values that look like modules
# in sibling fields, later writes and other mailboxes stay ordinary data.
mkdir -p config-mailbox/direct/{lib,config}
cp expected-config-error expected-unbounded-directory config-mailbox/
(
mailbox_tests=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
cd config-mailbox
cat >direct/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >direct/config/config.exs <<'EX'
import Config
config :my_app, :map, %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}
config :my_app, :other, %{callback: MyApp.First, retries: 3}
EX
cat >direct/lib/main.ex <<'EX'
defmodule MyApp.First do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:first, label}}
end
defmodule MyApp.Second do
  use GenServer
  @impl true
  def init(label), do: {:ok, {:second, label}}
end
defmodule MyApp do
  def start(mod, label) do
    {:ok, pid} = GenServer.start(mod, label)
    IO.inspect(:sys.get_state(pid))
    GenServer.stop(pid)
  end
  def copied do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.Later))
    Application.put_env(:my_app, :other, opts)
    Application.put_env(:my_app, :other, %{callback: MyApp.Second, retries: 1})
    send(self(), {:saved, opts})
    receive do
      {:saved, value} -> IO.inspect(apply(Map.fetch!(value, :callback), :init, [:copied]))
    end
  end
end
EX
variants=(direct alias reply timer child helper forwarded split down delayed shifted noise sibling local)
for project in "${variants[@]}"; do
  if [[ $project != direct ]]; then cp -R direct "$project"; fi
  t="$project/lib/main.ex"
  case "$project" in
   direct) : ;;
   alias) sed -i 's/send(self(), {:saved, opts})/parent = self()\n    send(parent, {:saved, opts})/' "$t";;
   reply) sed -i 's/send(self(), {:saved, opts})/GenServer.reply({self(), :saved}, opts)/' "$t";;
   timer) sed -i 's/send(self(), {:saved, opts})/Process.send_after(self(), {:saved, opts}, 0)/' "$t";;
   child) sed -i 's/send(self(), {:saved, opts})/parent = self()\n    spawn(fn -> send(parent, {:saved, opts}) end)/' "$t";;
   helper) sed -i '/^  def copied/i\  def deliver(parent, opts), do: send(parent, {:saved, opts})' "$t";sed -i 's/send(self(), {:saved, opts})/deliver(self(), opts)/' "$t";;
   forwarded) sed -i '/^  def copied/i\  def deliver(opts), do: send(self(), {:saved, opts})' "$t";sed -i 's/^    send(self(), {:saved, opts})/    deliver(opts)/' "$t";;
    split) sed -i '/^    send(self(), {:saved, opts})$/a\    later()\n  end\n  def later do' "$t";;
    down) sed -i 's/^    send(self(), {:saved, opts})$/    child = spawn(fn -> later(parent) end)\n    send(child, {:saved, opts})\n    receive do\n      :finished -> :ok\n    end\n  end\n  def later(parent) do/; /^  def copied do/a\    parent = self()' "$t"
     sed -i '/{:saved, value} -> IO.inspect/a\        send(parent, :finished)' "$t";;
    delayed) sed -i '/^    send(self(), {:saved, opts})$/a\    send(self(), {:label, %{callback: Missing.Unrelated}})' "$t";;
    shifted) sed -i 's/^    send(self(), {:saved, opts})$/    :erlang.start_timer(0, self(), opts)/;s/{:saved, value}/{:timeout, _, value}/' "$t";;
    noise|sibling|local)
      # parser corpus: captured config-mailbox
      echo 'config :my_app, :noise, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}' >>"$project/config/config.exs"
      capture_parser_source config-mailbox "$project/config/config.exs"
      sed -i '/^    send(self(), {:saved, opts})/i\    noise = Application.fetch_env!(:my_app, :noise)' "$t"
      case "$project" in
        noise) sed -i '/^    send(self(), {:saved, opts})/i\    send(self(), {:label, noise})' "$t" ;;
        sibling) sed -i '/^    send(self(), {:saved, opts})/i\    pid = spawn(fn -> receive do {:saved, _} -> :ok end end)\n    send(pid, {:saved, noise})' "$t" ;;
        local) sed -i '/^    send(self(), {:saved, opts})/i\    spawn(fn -> send(self(), {:saved, noise}) end)' "$t" ;;
      esac
      ;;
  esac
  cp -R "$project" "$project-missing"
  sed -i '2s/MyApp.First/Missing.Live/' "$project-missing/config/config.exs"
done
# The pid can cross a helper or a second actor before delivery.
for project in call arg source rec msg factory; do
  cp -R down "$project"
  t="$project/lib/main.ex"
  case "$project" in
    call) sed -i '/^  def copied/i\  def deliver(pid, opts), do: send(pid, {:saved, opts})' "$t"
          sed -i 's/send(child, {:saved, opts})/deliver(child, opts)/' "$t" ;;
    arg) sed -i '/^  def copied/i\  def deliver(pid, msg), do: send(pid, msg)' "$t"
         sed -i 's/send(child, {:saved, opts})/deliver(child, {:saved, opts})/' "$t" ;;
    source) sed -i 's/send(child, {:saved, opts})/spawn(fn -> send(child, {:saved, opts}) end)/' "$t" ;;
    rec) sed -i '/^  def copied/i\  def relay(pid, opts, 0), do: send(pid, {:saved, opts})\n  def relay(pid, opts, n), do: relay(pid, opts, n-1)' "$t"
         sed -i 's/send(child, {:saved, opts})/relay(child, opts, 2)/' "$t" ;;
    msg) sed -i 's/send(child, {:saved, opts})/packet = {:saved, opts}\n    send(child, packet)/' "$t" ;;
    factory) sed -i '/^  def copied/i\  def start_child(parent), do: spawn(fn -> later(parent) end)' "$t"
        sed -i 's/child = spawn(fn -> later(parent) end)/child = start_child(parent)/' "$t" ;;
  esac
  variants+=("$project")
  cp -R "$project" "$project-missing"
  sed -i '2s/MyApp.First/Missing.Live/' "$project-missing/config/config.exs"
done
# Fields in a message and pid arguments keep their source through
# container projections, registrations and OTP callbacks.
extra=(key triple via_monitor boxed nested typed via_map via_list register whereis local_helper init_clean handle_clean)
for project in "${extra[@]}"; do
  cp -R down "$project"
  t="$project/lib/main.ex"
  case "$project" in
    key) sed -i 's/Map.fetch!(value, :callback)/Map.fetch!(value, if(System.get_env("NEXT"), do: :next, else: :callback))/' "$t" ;;
    triple) sed -i 's/{:saved, opts}/{:saved, :ref, opts}/;s/{:saved, value}/{:saved, :ref, value}/' "$t" ;;
    via_monitor) sed -i 's/child = spawn(/{child, _ref} = spawn_monitor(/' "$t" ;;
    boxed) sed -i 's/{:saved, opts}/{:saved, {:ok, opts}}/;s/{:saved, value}/{:saved, {:ok, value}}/' "$t" ;;
    nested) sed -i 's/{:saved, opts}/{:saved, %{payload: opts}}/;s/{:saved, value}/{:saved, %{payload: value}}/' "$t" ;;
    typed) sed -i 's/send(child, {:saved, opts})/GenServer.reply({child, :saved}, opts)/' "$t" ;;
    via_map) sed -i 's/send(child, {:saved, opts})/m = %{c: child}\n    send(m.c, {:saved, opts})/' "$t" ;;
    via_list) sed -i 's/send(child, {:saved, opts})/pids = [child]\n    send(hd(pids), {:saved, opts})/' "$t" ;;
    register) sed -i 's/send(child, {:saved, opts})/Process.register(child, :w)\n    send(:w, {:saved, opts})/' "$t" ;;
    whereis) sed -i 's/send(child, {:saved, opts})/Process.register(child, :w)\n    send(Process.whereis(:w), {:saved, opts})/' "$t" ;;
    init_clean) sed -i '/^  def copied do/i\  use GenServer\n  def copied do\n    {:ok, pid} = GenServer.start(__MODULE__, :start)\n    GenServer.stop(pid)\n  end\n  @impl true' "$t"
        sed -i '0,/^  def copied do$/b;s/^  def copied do$/  def init(:start) do/;s/:finished -> :ok/:finished -> {:ok, 0}/' "$t";;
    handle_clean) sed -i '/^  def copied do/i\  use GenServer\n  def copied do\n    {:ok, pid} = GenServer.start(__MODULE__, self())\n    send(pid, :go)\n    receive do :done -> GenServer.stop(pid) end\n  end\n  @impl true\n  def init(pid), do: {:ok, pid}\n  @impl true' "$t"
        sed -i '0,/^  def copied do$/b;s/^  def copied do$/  def handle_info(:go, pid) do/;s/:finished -> :ok/:finished -> send(pid, :done)\n        {:noreply, pid}/' "$t";;
    local_helper)
    cp "local/lib/main.ex" "$t"
    # parser corpus: captured config-mailbox
    echo 'config :my_app, :noise, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}' >>"${project}/config/config.exs"
    capture_parser_source config-mailbox "${project}/config/config.exs"
    sed -i '/^  def copied/i\  def deliver(pid, value), do: send(pid, {:saved, value})' "$t"
    sed -i 's/spawn(fn -> send(self(), {:saved, noise}) end)/spawn(fn -> deliver(self(), noise) end)/' "$t" ;;
  esac
  case "$project" in init_clean|handle_clean) sed -i '/Application.put_env/d' "$t" ;; esac
  cp -R "$project" "$project-missing"
  sed -i '2s/MyApp.First/Missing.Live/' "$project-missing/config/config.exs"
done
# Local names can be bound and used by different functions. A reply
# or timer adds an outer tuple to an already structured message.
routes=(notify bind lookup where bind_lookup wrapped wrapped_timer)
for project in "${routes[@]}"; do
  cp -R register "$project"
  t="$project/lib/main.ex"
  case "$project" in
    notify) sed -i '/^  def copied/i\  def notify(value), do: send(:w, {:saved, value})
s/send(:w, {:saved, opts})/notify(opts)/' "$t";;
    bind) sed -i '/^  def copied/i\  def bind(pid), do: Process.register(pid, :w)
s/Process.register(child, :w)/bind(child)/' "$t";;
    lookup) sed -i '/^  def copied/i\  def notify(value), do: send(Process.whereis(:w), {:saved, value})
s/send(:w, {:saved, opts})/notify(opts)/' "$t";;
    where) sed -i '/^  def copied/i\  def target(), do: Process.whereis(:w)
s/send(:w, {:saved, opts})/send(target(), {:saved, opts})/' "$t";;
    bind_lookup) sed -i '/^  def copied/i\  def bind(pid), do: Process.register(pid, :w)\n  def notify(value), do: send(Process.whereis(:w), {:saved, value})
s/Process.register(child, :w)/bind(child)/;s/send(:w, {:saved, opts})/notify(opts)/' "$t";;
    wrapped) sed -i '/Process.register/d;s/send(:w, {:saved, opts})/GenServer.reply({child, :ref}, {:saved, opts})/;s/{:saved, value} ->/{:ref, {:saved, value}} ->/' "$t";;
    wrapped_timer) sed -i '/Process.register/d;s/send(:w, {:saved, opts})/:erlang.start_timer(0, child, {:saved, opts})/;s/{:saved, value} ->/{:timeout, _, {:saved, value}} ->/' "$t";;
  esac
  cp -R "$project" "$project-missing"
  sed -i '2s/MyApp.First/Missing.Live/' "$project-missing/config/config.exs"
done
extra+=("${routes[@]}")
# A synchronous start waits for init/1, which can save a callback before
# replacing the setting. A worker using the saved map cannot see the
# later assignment. A new read or a competing writer changes the proof.
starts=(saved_init linked_init otp_init returned_init direct_init reentrant_init infinite_init named_init named_otp)
sed -n '/^    Application.put_env/p' down/lib/main.ex >writes.txt
for project in "${starts[@]}"; do
  cp -R init_clean "$project"
  t="$project/lib/main.ex"
  sed -i '/^    opts = Application.fetch_env!/r writes.txt' "$t"
  if [[ $project != reentrant_init ]]; then
    sed -i 's/def init(label), do:/def init(value), do: {:ok, value}\n  def run(label), do:/g;s/:init, \[:copied\]/:run, [:copied]/' "$t"
  fi
  case "$project" in
    infinite_init) sed -i 's/__MODULE__, :start)/__MODULE__, :start, timeout: :infinity)/' "$t" ;;
    named_init) sed -i 's/__MODULE__, :start)/__MODULE__, :start, name: Map.fetch!(Application.fetch_env!(:my_app, :map), :label))/' "$t" ;;
    named_otp) sed -i 's/GenServer.start(__MODULE__, :start)/:gen_server.start({:local, Map.fetch!(Application.fetch_env!(:my_app, :map), :label)}, __MODULE__, :start, [])/' "$t" ;;
    linked_init) sed -i 's/GenServer.start(__MODULE__/GenServer.start_link(__MODULE__/' "$t" ;;
    otp_init) sed -i 's/GenServer.start(__MODULE__, :start)/:gen_server.start(__MODULE__, :start, [])/' "$t" ;;
    returned_init)
      sed -i '/^    Application.put_env(:my_app, :map/d;/^    {:ok, pid} = GenServer.start(__MODULE__/a\    Application.put_env(:my_app, :map, %{callback: Missing.Later, next: MyApp.Second, retries: 3, label: MyApp.First})' "$t" ;;
    direct_init)
      sed -i '/^    child = spawn/,/^    end$/c\    IO.inspect(apply(Map.fetch!(opts, :callback), :run, [:copied]))\n    {:ok, 0}' "$t"
      sed -i '/parent = self()/d' "$t" ;;
  esac
  cp -R "$project" "$project-missing"
  sed -i '2s/MyApp.First/Missing.Live/' "$project-missing/config/config.exs"
done
hazards=(earlier reread after_start competitor matching catchall alias_atom tuple_arg from_closure continued)
for project in "${hazards[@]}"; do
  p="$project-missing"
  case "$project" in
    matching|catchall|alias_atom|tuple_arg|from_closure) cp -R reentrant_init "$p" ;;
    *) cp -R saved_init "$p" ;;
  esac
  t="$p/lib/main.ex"
  case "$project" in
    earlier) sed -i '/^    opts = Application/i\    Application.put_env(:my_app, :map, %{callback: Missing.Live, next: MyApp.Second, retries: 3, label: MyApp.First})' "$t" ;;
    reread) sed -i '/Missing.Later/a\    opts = Application.fetch_env!(:my_app, :map)' "$t" ;;
    after_start) sed -i '/^    {:ok, pid} = GenServer.start(__MODULE__/a\    opts = Application.fetch_env!(:my_app, :map)\n    IO.inspect(apply(Map.fetch!(opts, :callback), :run, [:copied]))' "$t" ;;
    competitor) sed -i '/^    {:ok, pid} = GenServer.start(__MODULE__/i\    spawn(fn -> Application.put_env(:my_app, :map, %{callback: Missing.Live, next: MyApp.Second, retries: 3, label: MyApp.First}) end)' "$t" ;;
    continued) sed -i 's/:finished -> {:ok, 0}/:finished -> {:ok, 0, {:continue, :again}}/;/^  def later/i\  @impl true\n  def handle_continue(:again, n) do\n    value = Application.fetch_env!(:my_app, :map)\n    apply(Map.fetch!(value, :callback), :run, [:copied])\n    {:noreply, n}\n  end' "$t" ;;
    matching|catchall|alias_atom|tuple_arg|from_closure)
      sed -i '2s/MyApp.First/MyApp/' "$p/config/config.exs"
      sed -i '/^  def later/i\  def init(:copied) do\n    value = Application.fetch_env!(:my_app, :map)\n    apply(Map.fetch!(value, :callback), :init, [:copied])\n  end' "$t"
      case "$project" in
        catchall) sed -i 's/def init(:copied)/def init(_)/' "$t" ;;
        alias_atom) sed -i 's/def init(:copied)/def init(MyApp.First)/;s/:init, \[:copied\]/:init, [MyApp.First]/g' "$t" ;;
        tuple_arg) sed -i 's/def init(:copied)/def init({:copied, _})/;s/:init, \[:copied\]/:init, [{:copied, 1}]/g' "$t" ;;
        from_closure) sed -i 's/def init(:copied) do/def init(:copied) do\n    captured = :other\n    f = fn :copied ->/;s/^    apply(Map.fetch!(value, :callback), :init, \[:copied\])/    apply(Map.fetch!(value, :callback), :init, [captured])\n    end\n    f.(:copied)/' "$t" ;;
      esac ;;
  esac
  case "$project" in
    earlier|competitor) ;;
    *) sed -i 's/Missing.Later/Missing.Live/g' "$t" ;;
  esac
done
# Elixir evaluates the name option after the argument. Erlang evaluates
# its registration tuple first. Swapping the helpers exposes the write.
for project in elixir_order erlang_order; do
  cp -R saved_init "$project"
  t="$project/lib/main.ex"
  sed -i '/^  def copied/,$d' "$t"
  cat >>"$t" <<'EX'
  def read(result) do
    opts = Application.fetch_env!(:my_app, :map)
    IO.inspect(apply(Map.fetch!(opts, :callback), :run, [:copied]))
    result
  end
  def write(result) do
    opts = Application.fetch_env!(:my_app, :map)
    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.Live))
    result
  end
  @impl true
  def init(:start), do: {:ok, 0}
  def copied do
EX
  if [[ $project == elixir_order ]]; then
    echo '    {:ok, pid} = GenServer.start(__MODULE__, read(:start), name: write(:paper))' >>"$t"
  else
    echo '    {:ok, pid} = :gen_server.start({:local, read(:paper)}, __MODULE__, write(:start), [])' >>"$t"
  fi
  printf '    GenServer.stop(pid)\n  end\nend\n' >>"$t"
  cp -R "$project" "$project-missing"
  sed -i '2s/MyApp.First/Missing.Live/' "$project-missing/config/config.exs"
  cp -R "$project" "$project-reversed-missing"
  sed -i '/{:ok, pid} = .*start(.*:paper/s/read(/first(/; /:paper/s/write(/read(/; /:paper/s/first(/write(/' "$project-reversed-missing/lib/main.ex"
  starts+=("$project")
  hazards+=("$project-reversed")
done
extra+=("${starts[@]}")
# Track the requested server, callback operation, payload and response.
# Receiving an atom in an unrelated callback does not make it a module.
services=(request cast named_call helper_call request_key self_cast init_state reply_value)
for project in "${services[@]}"; do
 mkdir "$project";cp -R "saved_init/"{config,lib,mix.exs} "$project/"
 t="$project/lib/main.ex";sed -i '/^  def copied/,$d' "$t"
 cat >>"$t" <<'EX'
  def copied do
    opts = Application.fetch_env!(:my_app, :map)
    {:ok, pid} = GenServer.start(__MODULE__, self())
    GenServer.call(pid, {:run, opts})
    receive do :seen -> GenServer.stop(pid) end
  end
  @impl true
  def init(owner), do: {:ok, owner}
  @impl true
  def handle_call({:run, value}, _from, owner) do
    IO.inspect(apply(Map.fetch!(value, :callback), :run, [:copied]))
    send(owner, :seen)
    {:reply, :ok, owner}
  end
EX
 case "$project" in
    cast) sed -i 's/GenServer.call(pid/GenServer.cast(pid/;s/handle_call/handle_cast/;s/}, _from,/},/;s/{:reply, :ok, owner}/{:noreply, owner}/' "$t";;
    named_call) sed -i 's/__MODULE__, self())/__MODULE__, self(), name: :worker)/;s/GenServer.call(pid/GenServer.call(:worker/' "$t";;
    helper_call) sed -i 's/GenServer.call(pid, {:run, opts})/relay(pid, opts)/;/^  def copied/i\  def relay(pid, val), do: :gen_server.call(pid, {:run, val})' "$t";;
    request_key) sed -i 's/Map.fetch!(value, :callback)/Map.fetch!(value, if(System.get_env("NEXT"), do: :next, else: :callback))/' "$t";;
    self_cast)
      sed -i '/^    IO.inspect(apply/i\    GenServer.cast(self(), {:run, value})\n    {:reply, :ok, owner}\n  end\n  @impl true\n  def handle_cast({:run, value}, owner) do' "$t"
      sed -i '/^    send(owner, :seen)/,+1s/{:reply, :ok, owner}/{:noreply, owner}/' "$t";;
    init_state) sed -i 's/__MODULE__, self())/__MODULE__, {self(), opts})/;s/GenServer.call(pid, {:run, opts})/GenServer.call(pid, :run)/;s/handle_call({:run, value}, _from, owner)/handle_call(:run, _from, {owner, value} = state)/;s/{:reply, :ok, owner}/{:reply, :ok, state}/' "$t";;
    reply_value) sed -i '/^    IO.inspect(apply/d;s/^    GenServer.call(pid, {:run, opts})/    value = GenServer.call(pid, {:run, opts})\n    IO.inspect(apply(Map.fetch!(value, :callback), :run, [:copied]))/;s/{:reply, :ok, owner}/{:reply, value, owner}/' "$t";;
 esac
 echo end >>"$t";cp -R "$project" "$project-missing";sed -i '2s/MyApp.First/Missing.Live/' "$project-missing/config/config.exs"
done
responses=(second_server service unrelated deferred saved_request stored_state direct_cast relay_reply)
for project in "${responses[@]}"; do
 mkdir "$project";cp -R "request/"{config,lib,mix.exs} "$project/"
 t="$project/lib/main.ex"
 case "$project" in
   second_server|service|unrelated)
     # parser corpus: captured config-mailbox
     echo 'config :my_app, :noise, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}' >>"$project/config/config.exs"
     capture_parser_source config-mailbox "$project/config/config.exs"
     sed -i '/^    opts =/a\    noise = Application.fetch_env!(:my_app, :noise)' "$t";;
 esac
 case "$project" in
   second_server) sed -i '/^    GenServer.call(pid/i\    {:ok, other} = GenServer.start(MyApp.Sink, 0)\n    GenServer.call(other, {:run, noise})\n    GenServer.stop(other)' "$t";cat >>"$t" <<'EX'

defmodule MyApp.Sink do
  use GenServer
  @impl true
  def init(x), do: {:ok, x}
  @impl true
  def handle_call(_, _from, state), do: {:reply, :ok, state}
end
EX
   ;;
   service) sed -i '/^    GenServer.call(pid/i\    GenServer.cast(pid, {:run, noise})
/^  def init(owner)/a\  @impl true\n  def handle_cast(_, owner), do: {:noreply, owner}' "$t";;
   unrelated) sed -i '/^    GenServer.call(pid/i\    GenServer.call(pid, {:ignore, noise})
/^  def handle_call/i\  def handle_call({:ignore, _}, _, owner), do: {:reply, :ok, owner}' "$t";;
   deferred) cp "reply_value/lib/main.ex" "$t";sed -i 's/}, _from,/}, from,/;s/{:reply, value, owner}/GenServer.reply(from, value)\n    {:noreply, owner}/' "$t";;
   relay_reply) cp "reply_value/lib/main.ex" "$t";sed -i 's/value = GenServer.call(pid, {:run, opts})/value = relay(pid, opts)/;/^  def copied/i\  def relay(pid, val), do: GenServer.call(pid, {:run, val})' "$t";;
   stored_state) sed -i 's/__MODULE__, self())/__MODULE__, {self(), opts})/;s/GenServer.call(pid, {:run, opts})/GenServer.cast(pid, {:save, opts})\n    GenServer.call(pid, :run)/;s/handle_call({:run, value}, _from, owner)/handle_cast({:save, value}, {owner, _}), do: {:noreply, {owner, value}}\n  @impl true\n  def handle_call(:run, _from, {owner, value} = state)/;s/{:reply, :ok, owner}/{:reply, :ok, state}/' "$t";sed -i 's/{self(), opts}/{self(), %{callback: MyApp.First, next: MyApp.Second, retries: 3, label: MyApp.First}}/' "$t";;
   direct_cast) cp "cast/lib/main.ex" "$t";sed -i 's/GenServer.cast(pid, {:run, opts})/:gen_server.cast(pid, opts)/;s/handle_cast({:run, value}/handle_cast(value/' "$t";;
   saved_request) sed -i '/^    opts =/a\    Application.put_env(:my_app, :map, Map.put(opts, :callback, Missing.Later))' "$t";;
 esac
 cp -R "$project" "$project-missing";sed -i '2s/MyApp.First/Missing.Live/' "$project-missing/config/config.exs"
done
# A wrapped reply retains the caller's pid argument even when the
# enclosing helper has fewer parameters and projects the tuple.
for project in boxed_call unwrap_call lookup_call consume_call; do
  cp -R relay_reply "$project"
  t="$project/lib/main.ex"
  case "$project" in
    boxed_call) sed -i 's/def relay(pid, val), do: GenServer.call(pid, {:run, val})/def relay(pid, val), do: {:ok, GenServer.call(pid, {:run, val})}/;s/value = relay/{:ok, value} = relay/' "$t" ;;
    unwrap_call)
      sed -i '/^    opts = /d;s/value = relay(pid, opts)/value = relay(pid)/' "$t"
      sed -i 's/def relay(pid, val), do: GenServer.call(pid, {:run, val})/def box(val, pid), do: {:ok, GenServer.call(pid, {:run, val})}\n  def relay(pid) do\n    opts = Application.fetch_env!(:my_app, :map)\n    {:ok, v} = box(opts, pid)\n    v\n  end/' "$t" ;;
    lookup_call) sed -i 's/def relay(pid, val), do: GenServer.call(pid, {:run, val})/def relay(pid, val), do: Map.fetch!(GenServer.call(pid, {:run, val}), :callback)/;s/apply(Map.fetch!(value, :callback)/apply(value/' "$t" ;;
    consume_call) sed -i 's/def relay(pid, val), do: GenServer.call(pid, {:run, val})/def relay(pid, val) do\n    value = GenServer.call(pid, {:run, val})\n    IO.inspect(apply(Map.fetch!(value, :callback), :run, [:copied]))\n  end/;s/value = relay(pid, opts)/relay(pid, opts)/;/^    relay(pid, opts)/,+1{ /IO.inspect(apply/d; }' "$t" ;;
  esac
  cp -R "$project" "$project-missing"
  sed -i '2s/MyApp.First/Missing.Live/' "$project-missing/config/config.exs"
  responses+=("$project")
done
# A deferred reply can carry its From through state, a continuation or
# an ordinary self-send. The reply is the barrier in the state case.
actions=(raw_cast send_info cont from_state local_from boxed_pid boxed_return raw_call boxed_both init_cont reply_cont info_cont raw_distinct)
for k in "${actions[@]}";do
 case "$k" in
 raw_cast|send_info|info_cont|init_cont|raw_distinct) source=cast;;
 raw_call|reply_cont) source=request;;
 boxed_both) source=boxed_return;;
 cont|from_state|local_from) source=deferred;;
 boxed_pid|boxed_return) source=relay_reply;;
 esac
 mkdir "$k";cp -R "$source/"{config,lib,mix.exs} "$k/"
 t="$k/lib/main.ex"
 case "$k" in
 raw_call) sed -i 's/GenServer.call(pid, {:run, opts})/send(pid, {:"$gen_call", {self(), make_ref()}, {:run, opts}})/' "$t";;
 raw_distinct)
   # parser corpus: captured config-mailbox
   echo 'config :my_app, :noise, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}' >>"$k/config/config.exs"
   capture_parser_source config-mailbox "$k/config/config.exs"
   sed -i 's/GenServer.cast(pid, {:run, opts})/noise = Application.fetch_env!(:my_app, :noise)\n    send(pid, {:"$gen_cast", {:ignore, noise}})\n    send(pid, {:"$gen_cast", {:run, opts}})/;/^  def handle_cast/i\  def handle_cast({:ignore, _}, owner), do: {:noreply, owner}' "$t";;
 init_cont) sed -i 's/__MODULE__, self())/__MODULE__, {self(), opts})/;/^    GenServer.cast/d;s/def init(owner), do: {:ok, owner}/def init({owner, value}), do: {:ok, owner, {:continue, {:run, value}}}/;s/handle_cast/handle_continue/' "$t";;
 reply_cont) sed -i '/^    IO.inspect(apply/i\    {:reply, :ok, owner, {:continue, value}}\n  end\n  @impl true\n  def handle_continue(value, owner) do
s/{:reply, :ok, owner}/{:noreply, owner}/' "$t";;
 info_cont) sed -i 's/GenServer.cast(pid/send(pid/;s/handle_cast/handle_info/;/^    IO.inspect(apply/i\    {:noreply, owner, {:continue, value}}\n  end\n  @impl true\n  def handle_continue(value, owner) do' "$t";;
 raw_cast) sed -i 's/GenServer.cast(pid, {:run, opts})/send(pid, {:"$gen_cast", {:run, opts}})/' "$t";;
 send_info) sed -i 's/GenServer.cast(pid, {:run, opts})/send(pid, {:run, opts})/;s/handle_cast/handle_info/' "$t";;
 cont) sed -i '/^    send(owner, :seen)/i\    {:noreply, owner, {:continue, {from, value}}}\n  end\n  @impl true\n  def handle_continue({from, value}, owner) do' "$t";;
 from_state) sed -i 's/receive do :seen -> GenServer.stop(pid) end/GenServer.stop(pid)/;s/{:noreply, owner}/{:noreply, state}/' "$t";sed -i '/^    send(owner, :seen)/i\    send(self(), :finish)\n    {:noreply, {owner, from, value}}\n  end\n  @impl true\n  def handle_info(:finish, {_owner, from, value} = state) do' "$t";sed -i '/^    send(owner, :seen)/d' "$t";;
 local_from) sed -i '/^    send(owner, :seen)/i\    send(self(), {:finish, from, value})\n    {:noreply, owner}\n  end\n  @impl true\n  def handle_info({:finish, from, value}, owner) do' "$t";;
 boxed_pid|boxed_both) sed -i 's/def relay(pid, val)/def relay({:ok, pid}, val)/;s/value = relay(pid, opts)/value = relay({:ok, pid}, opts)/' "$t";;
 boxed_return) sed -i 's/def relay(pid, val), do: GenServer.call(pid, {:run, val})/def relay(pid, val) do\n    {:ok, v} = GenServer.call(pid, {:run, val})\n    v\n  end/;s/{:reply, value, owner}/{:reply, {:ok, value}, owner}/' "$t";;
 esac
 cp -R "$k" "$k-missing";sed -i '2s/MyApp.First/Missing.Live/' "$k-missing/config/config.exs"
done
# Returning a module by reference differs from delivering an atom-tagged
# message. The unused raw reply in raw_info must stay ordinary data.
returns=(raw_return pid_name nested_reply guarded raw_deferred named_bound raw_info)
for k in "${returns[@]}";do
 case "$k" in
 raw_return|raw_info) source=reply_value;;
 raw_deferred) source=deferred;;
 named_bound|pid_name) source=boxed_pid;;
 nested_reply) source=boxed_return;;
 guarded) source=raw_distinct;;
 esac
 mkdir "$k";cp -R "$source/"{config,lib,mix.exs} "$k/"
 t="$k/lib/main.ex"
 case "$k" in
 named_bound) sed -i 's/__MODULE__, self())/__MODULE__, self(), name: :worker)/;s/value = relay({:ok, pid}, opts)/server = {:ok, :worker}\n    value = relay(server, opts)/' "$t";;
 raw_info)
   # parser corpus: captured config-mailbox
   echo 'config :my_app, :noise, %{callback: Missing.Noise, next: MyApp.Second, retries: 3, label: MyApp.First}' >>"$k/config/config.exs"
   capture_parser_source config-mailbox "$k/config/config.exs"
   sed -i 's/value = GenServer.call(pid, {:run, opts})/noise = Application.fetch_env!(:my_app, :noise)\n    ref = make_ref()\n    send(pid, {:"$gen_call", {self(), ref}, {:run, noise}})\n    receive do {^ref, _} -> :ok end\n    send(self(), {:real, opts})\n    value = receive do {:real, v} -> v end/' "$t";;
 raw_return|raw_deferred) sed -i 's/value = GenServer.call(pid, {:run, opts})/ref = make_ref()\n    send(pid, {:"$gen_call", {self(), ref}, {:run, opts}})\n    value = receive do {^ref, v} -> v end/' "$t";;
 pid_name) sed -i 's/__MODULE__, self())/__MODULE__, self(), name: :worker)/;s/relay({:ok, pid}, opts)/relay({:ok, :worker}, opts)/' "$t";;
 nested_reply) sed -i 's/{:ok, v} =/{:ok, {:val, v}} =/;s/{:reply, {:ok, value}, owner}/{:reply, {:ok, {:val, value}}, owner}/' "$t";;
 guarded) sed -i '/^    send(pid.*:ignore/c\    case Map.fetch!(opts, :next) do\n      MyApp.Second -> send(pid, {:"$gen_cast", {:ignore, noise}})\n      _ -> :ok\n    end' "$t";;
 esac
 cp -R "$k" "$k-missing";sed -i '2s/MyApp.First/Missing.Live/' "$k-missing/config/config.exs"
done
source "$mailbox_tests/independent-server-control.sh"
extra+=("${services[@]}" "${responses[@]}" "${actions[@]}" "${returns[@]}" "${queries[@]}" "${replacements[@]}" "${upgrades[@]}" "${transfers[@]}" "${thrown_results[@]}")
variants+=("${extra[@]}")
for project in child down reply split shifted call arg source rec msg factory "${extra[@]}"; do
  cp -R "$project" "$project-unknown"
  sed -i '/^    opts = Application.fetch_env!/i\    name = String.to_atom(System.get_env("HANDLER", "Elixir.MyApp.First"))\n    Application.put_env(:my_app, :map, %{callback: name, next: MyApp.Second, retries: 3, label: MyApp.First})' "$project-unknown/lib/main.ex"
done

for project in "${variants[@]}"; do
  pkg="$project-out"
  exn emit-rust "$project" --actor --entry MyApp.copied/0 --out-dir "$pkg"
  roles='[["config.exs",2,35,"Elixir.MyApp.First"]]'
  if [[ $project == second_server ]]; then
    roles='[["config.exs",2,35,"Elixir.MyApp.First"],["main.ex",24,36,"Elixir.MyApp.Sink"]]'
  elif [[ $project == key || $project == request_key || $project == chosen_replace || $project == protected_body || $project == protected_else ]]; then
    roles='[["config.exs",2,35,"Elixir.MyApp.First"],["config.exs",2,54,"Elixir.MyApp.Second"]]'
  fi
  jq -e --argjson roles "$roles" '
    [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
  ' "$pkg/source-aliases.json"
  build_independent_program "$pkg"
  for choice in first second; do
    flag=()
    expected_choice=$choice
    if [[ $choice == second ]]; then
      case "$project" in
        key|request_key) flag=(NEXT=1) ;;
        chosen_replace) flag=(KEEP=1) ;;
        protected_body|protected_else) flag=(FALLBACK=1) ;;
        throw_option|throw_timeout|throw_isolated) flag=(PASS=1) ;;
        separated|partial|else_throw) flag=(IGNORE=1);expected_choice=first ;;
        mixed|swapped) flag=(KEEP=1);expected_choice=first ;;
        *) continue ;;
      esac
    fi
    printf '{:ok, {:%s, :copied}}\n' "$expected_choice" >expected
    for workers in 1 2 4; do
      env -i PATH=/unavailable "${flag[@]}" EXN_WORKER_THREADS="$workers" \
        "$pkg/target/debug/exnative-application" >actual 2>stderr
      test ! -s stderr
      diff -u expected actual
    done
  done
done
for project in "${variants[@]/%/-missing}" "${hazards[@]/%/-missing}" {child,down,reply,split,shifted,call,arg,source,rec,msg,factory}-unknown "${extra[@]/%/-unknown}"; do
  if exn check "$project" --actor --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr; then
    echo "accepted an invalid configured receiver in $project" >&2
    exit 1
  fi
  case "$project" in
    *-missing)
      sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:map, key path [:callback])/' expected-config-error >expected ;;
    *-unknown)
      sed 's|config/runtime.exs|An application write|;s/:directory)/:map, key path [:callback])/' expected-unbounded-directory >expected ;;
  esac
  tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
  diff -u expected actual
done
)
