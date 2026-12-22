# A backup setting used as a getter default is evaluated before the read.
# It can be overwritten later or never selected. Check both alias roles
# and exact diagnostic paths, including the map and keyword projections.
(
mkdir config-backup
cp expected-config-error expected-unbounded-directory config-backup/
cd config-backup
prior=../config-absent/mirror
cases=(after helper bind before readback prior overlap dead unseen print chain delete empty field keyword same traverse)
bad=(conditional next visible twice write chain_bad delete_bad empty_bad field_bad keyword_bad same_bad traverse_bad)
for k in "${cases[@]}" "${bad[@]}";do
 mkdir "$k";cp -r "$prior/"{config,lib,mix.exs} "$k/"
 t=$k/lib/main.ex;cfg=$k/config/config.exs
 case "$k" in
  after|helper|bind|before|conditional|readback|next|prior|visible|overlap|twice|dead|write|unseen|print)
    case "$k" in
      helper)sed -i '9i\  def backup, do: Application.fetch_env!(:my_app, :backup)
      11s/Application.fetch_env!(:my_app, :backup)/backup()/' "$t";;
      bind)sed -i '11i\    b = Application.fetch_env!(:my_app, :backup)
      11s/Application.fetch_env!(:my_app, :backup)/b/' "$t";;
      before|conditional|prior)sed -i '3s/MyApp.First/Missing.Old/' "$cfg"
        sed -i '11i\    Application.put_env(:my_app, :backup, MyApp.First)' "$t"
        if [[ $k = conditional ]];then sed -i '11s/Application/if System.get_env("OTHER"), do: :ok, else: Application/' "$t";fi
        if [[ $k = prior ]];then sed -i '11i\    IO.inspect(Application.fetch_env!(:my_app, :backup))' "$t";fi;;
      readback)sed -i '11a\    Application.put_env(:my_app, :backup, mod)' "$t";;
      dead|unseen|print)sed -i '11i\    Application.put_env(:my_app, :h, MyApp.First)' "$t";;
      overlap|twice)sed -i '11a\    Application.put_env(:my_app, :backup, MyApp.Second)\n    IO.inspect(apply(Application.fetch_env!(:my_app, :backup), :run, [:second]))' "$t";;
      visible)sed -i '11i\    Application.put_env(:my_app, :backup, Missing.Live)' "$t";;
      write)sed -i '11i\    Application.put_env(:my_app, :backup, String.to_atom(System.get_env("HANDLER", "Elixir.MyApp.First")))' "$t";;
    esac
    case "$k" in
      after|helper|dead|next)sed -i '/^    mod = /a\    Application.put_env(:my_app, :backup, Missing.Late)' "$t";;
      bind)sed -i '/^    b = /a\    Application.put_env(:my_app, :backup, Missing.Late)' "$t";;
      unseen|print)sed -i '11i\    IO.inspect(apply(Application.fetch_env!(:my_app, :backup), :run, [:first]))
      12i\    Application.put_env(:my_app, :backup, Missing.Ignore)' "$t"
        if [[ $k = print ]];then sed -i '15c\    IO.inspect(mod)' "$t";fi;;
    esac
    if [[ $k = next || $k = twice ]];then sed -i '3s/MyApp.First/Missing.Old/' "$cfg";fi;;
  chain*|delete*|empty*)
   sed -i '11s/Application.fetch_env!(:my_app, :backup)/Application.get_env(:my_app, :backup, MyApp.First)/' "$t"
   case "$k" in
    chain*)sed -i '3d' "$cfg";sed -i '11i\    if System.get_env("OTHER"), do: Application.put_env(:my_app, :backup, MyApp.Second), else: :ok' "$t";;
    delete*)sed -i '3s/MyApp.First/Missing.Ignore/' "$cfg";sed -i '11i\    Application.delete_env(:my_app, :backup)' "$t";;
    empty*)sed -i '3d' "$cfg";;
   esac
   if [[ $k = *_bad ]];then sed -i '/^    mod = /s/MyApp.First/Missing.Deep/' "$t";fi;;
  field*|keyword*)
   case "$k" in
    field*)sed -i '3s/MyApp.First/%{pick: MyApp.First, data: Missing.Noise}/' "$cfg"
     sed -i '11s/Application.fetch_env!(:my_app, :backup)/Map.fetch!(Application.fetch_env!(:my_app, :backup), :pick)/' "$t";;
    keyword*)sed -i '3s/MyApp.First/[pick: MyApp.First, data: Missing.Noise]/' "$cfg"
     sed -i '11s/Application.fetch_env!(:my_app, :backup)/Keyword.fetch!(Application.fetch_env!(:my_app, :backup), :pick)/' "$t";;
   esac
   if [[ $k = *_bad ]];then sed -i 's/MyApp.First/Missing.Deep/' "$cfg";sed -i '11s/MyApp.First/Missing.Deep/' "$t";fi;;
  same*)sed -i '11s/Application.fetch_env!(:my_app, :backup)/Application.get_env(:my_app, :h, MyApp.First)/' "$t"
   if [[ $k = *_bad ]];then sed -i '11s/MyApp.First/Missing.Deep/' "$t";fi;;
  traverse*)sed -i '3s/:backup/:bottom/' "$cfg"
   sed -i '11i\    if System.get_env("OTHER"), do: Application.put_env(:my_app, :backup, MyApp.Second), else: :ok
   11s/Application.fetch_env!(:my_app, :backup)/Application.get_env(:my_app, :backup, Application.fetch_env!(:my_app, :bottom))/
   11a\    Application.put_env(:my_app, :bottom, Missing.Late)' "$t"
   if [[ $k = *_bad ]];then sed -i '3s/MyApp.First/Missing.Deep/' "$cfg";fi;;
  *)exit 1;;
 esac
done
for mode in native actor;do
 for k in "${cases[@]}";do
   pkg="$k-$mode-out"
   exn emit-rust "$k" "--$mode" --entry MyApp.copied/0 --out-dir "$pkg"
   choices=(base next)
   case "$k" in
     after|bind|readback) roles='[["config.exs",3,26,"Elixir.MyApp.First"],["main.ex",10,69,"Elixir.MyApp.Second"]]' ;;
     helper) roles='[["config.exs",3,26,"Elixir.MyApp.First"],["main.ex",11,69,"Elixir.MyApp.Second"]]' ;;
     before) roles='[["main.ex",10,69,"Elixir.MyApp.Second"],["main.ex",11,43,"Elixir.MyApp.First"]]' ;;
     prior) roles='[["main.ex",10,69,"Elixir.MyApp.Second"],["main.ex",12,43,"Elixir.MyApp.First"]]' ;;
     overlap) roles='[["config.exs",3,26,"Elixir.MyApp.First"],["main.ex",10,69,"Elixir.MyApp.Second"],["main.ex",12,43,"Elixir.MyApp.Second"]]' ;;
     dead) roles='[["main.ex",11,38,"Elixir.MyApp.First"]]' ;;
     unseen) roles='[["config.exs",3,26,"Elixir.MyApp.First"],["main.ex",12,38,"Elixir.MyApp.First"]]' ;;
     print) roles='[["config.exs",3,26,"Elixir.MyApp.First"]]' ;;
     chain) choices+=(other);roles='[["main.ex",10,69,"Elixir.MyApp.Second"],["main.ex",11,75,"Elixir.MyApp.Second"],["main.ex",12,82,"Elixir.MyApp.First"]]' ;;
     delete) roles='[["main.ex",10,69,"Elixir.MyApp.Second"],["main.ex",12,82,"Elixir.MyApp.First"]]' ;;
     empty) roles='[["main.ex",10,69,"Elixir.MyApp.Second"],["main.ex",11,82,"Elixir.MyApp.First"]]' ;;
     field) roles='[["config.exs",3,34,"Elixir.MyApp.First"],["main.ex",10,69,"Elixir.MyApp.Second"]]' ;;
     keyword) roles='[["config.exs",3,33,"Elixir.MyApp.First"],["main.ex",10,69,"Elixir.MyApp.Second"]]' ;;
     same) roles='[["main.ex",10,69,"Elixir.MyApp.Second"],["main.ex",11,77,"Elixir.MyApp.First"]]' ;;
     traverse) choices+=(other);roles='[["config.exs",3,26,"Elixir.MyApp.First"],["main.ex",10,69,"Elixir.MyApp.Second"],["main.ex",11,75,"Elixir.MyApp.Second"]]' ;;
     *) exit 1 ;;
   esac
   jq -e --argjson roles "$roles" '
     [.[] | select(.config_receiver or .receiver_argument) |
      [(.file|split("/")[-1]),.line,.column,.atom]] | sort == $roles
   ' "$pkg/source-aliases.json"
   build_independent_program "$pkg"
   for choice in "${choices[@]}";do
     flag=()
     if [[ $choice = next ]];then flag=(NEXT=1);fi
     if [[ $choice = other ]];then flag=(OTHER=1);fi
     {
       case "$k" in
         prior) echo 'Missing.Old' ;;
         overlap) echo '{:ok, {:second, :second}}' ;;
         unseen|print) echo '{:ok, {:first, :first}}' ;;
       esac
       case "$k:$choice" in
         print:*) echo 'MyApp.First' ;;
         dead:*|unseen:*) echo '{:ok, {:first, :atom}}' ;;
         *:next|chain:other|traverse:other) echo '{:ok, {:second, :atom}}' ;;
         *:base) echo '{:ok, {:first, :atom}}' ;;
         *) exit 1 ;;
       esac
     } >expected
     for workers in 1 2 4;do
       env -i PATH=/unavailable "${flag[@]}" EXN_WORKER_THREADS="$workers" "$pkg/target/debug/exnative-application" >actual 2>stderr
       test ! -s stderr
       diff -u expected actual
     done
   done
 done
 for k in "${bad[@]}";do
   if exn check "$k" "--$mode" --entry MyApp.copied/0 --diagnostics json >stdout 2>stderr;then
     echo "accepted an invalid backup callback in $k for $mode" >&2
     exit 1
   fi
   case "$k" in
     conditional|next|twice) sed 's/MyApp.Handler/Missing.Old/g;s/:handler)/:backup)/' expected-config-error ;;
     visible) sed 's/MyApp.Handler/Missing.Live/g;s/:handler)/:backup)/' expected-config-error ;;
     write) sed 's|config/runtime.exs|An application write|;s/:directory)/:backup)/' expected-unbounded-directory ;;
     chain_bad|delete_bad) sed 's/MyApp.Handler/Missing.Deep/g;s/:handler)/:backup)/' expected-config-error ;;
     empty_bad|same_bad) sed 's/MyApp.Handler/Missing.Deep/g;s/:handler)/:h)/' expected-config-error ;;
     field_bad|keyword_bad) sed 's/MyApp.Handler/Missing.Deep/g;s/:handler)/:backup, key path [:pick])/' expected-config-error ;;
     traverse_bad) sed 's/MyApp.Handler/Missing.Deep/g;s/:handler)/:bottom)/' expected-config-error ;;
     *) exit 1 ;;
   esac >expected
   tail -n1 stderr | jq -er '"error[\(.code)]: \(.message)"' >actual
   diff -u expected actual
 done
done
)
