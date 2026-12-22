# Each target loop describes one immutable project. Run the queued
# requests before the next edit. The two exceptional checks for emitted
# source and a control-flow join still invoke the individual commands.
requests=()
selected() {
  requests+=(explain-reachability "MyApp.$1/0")
  printf 'explain-reachability\tMyApp.%s/0\t%s\t%s\n' "$1" "$2" "${3:-[]}" >>expected-positions
}
rejected() {
  requests+=(check "MyApp.$1/0")
  printf 'check\tMyApp.%s/0\t%s\t%s\n' "$1" "$2" "$3" >>expected-positions
}

check_positions() {
  exn analyze-entries positions "--$target" "${requests[@]}" |
    jq -ne --rawfile cases expected-positions '
      def selected($config; $written):
        .status == 0 and
        ([.report.source_aliases[] | select(.receiver_argument or .config_receiver)] as $sites |
          all($sites[]; .atom == "Elixir.MyApp.Handler") and
          ([$sites[] | select(.config_receiver) | [.line,.column]] | sort) == $config and
          ([$sites[] | select(.receiver_argument) | [.line,.column]] | sort) == $written);
      def rejected($module; $key):
        .status == 1 and .report == null and
        (.diagnostics[-1] |
          .code == "EXN-CONFIG-MODULE" and .severity == "error" and
          (.message | startswith((if $module == "unknown" then "An application write computes a module for"
            elif $module == "runtime" then "config/runtime.exs computes a module for"
            else "configuration names module " + $module end) + "\n(config :my_app, :" + $key + ")")));
      # Stream the large reports. Check order, identity and count so a
      # missing response cannot pass by leaving earlier assertions true.
      ($cases | split("\n") | map(select(length > 0) | split("\t"))) as $expected |
      foreach ((inputs | [.]), []) as $row (0; .+1;
        if $row == [] then
          if . == ($expected|length) + 1 then empty else error("missing position reports") end
        else
          $expected[.-1] as [$action, $entry, $a, $b] |
          $row[0] |
          if .entry == $entry and .action == $action and
             (if $action == "check" then rejected($a; $b)
              else selected(($a|fromjson); ($b|fromjson)) end)
          then true else error("unexpected position report for \($entry): \(.entry) \(.diagnostics)") end
        end)'
  requests=()
  : >expected-positions
}
: >expected-positions

# A source warning belongs to every entry. A warning from arithmetic
# analysis belongs only to the entry that reaches the questionable code.
# A rejected entry must not affect later requests, even for the same name.
cat >entry-warnings.ex <<'EX'
defmodule Batch do
  alias Unused.Module

  def quiet, do: IO.puts("hello")

  def risky do
    value = if System.argv() == [], do: nil, else: 1
    IO.inspect(add(value))
  end

  defp add(value), do: value + 10
end
EX
for target in native actor; do
  for strict in no yes; do
    flags=()
    if [[ $strict == yes ]]; then flags+=(--warnings-as-errors); fi
    : >expected-entries
    actions=()
    for pair in 'check quiet' 'explain-reachability risky' 'check absent' 'explain-reachability quiet' 'check risky' 'check quiet'; do
      read -r action name <<<"$pair"
      entry="Batch.$name/0"
      actions+=("$action" "$entry")
      status=0
      exn "$action" entry-warnings.ex "--$target" --entry "$entry" --diagnostics json "${flags[@]}" \
        >entry-report 2>entry-errors || status=$?
      jq -nce --slurpfile report entry-report --slurpfile diagnostics entry-errors \
        --arg action "$action" --arg entry "$entry" --argjson status "$status" \
        --arg name "$name" --arg strict "$strict" '
        (["EXN-FRONTEND"] +
          (if $name == "risky" then ["EXN-ARITHMETIC"] else [] end) +
          (if $name == "absent" then ["EXN-ENTRY"]
           elif $strict == "yes" then ["EXN-WARNINGS"] else [] end)) as $codes |
        select(($diagnostics | map(.code)) == $codes) |
        select($status == (if $strict == "yes" or $name == "absent" then 1 else 0 end)) |
        select(($report | length) == (if $action == "explain-reachability" and $status == 0 then 1 else 0 end)) |
        {$action, $entry, $status, $diagnostics, report: $report[0]}' >>expected-entries
    done
    exn analyze-entries entry-warnings.ex "--$target" "${flags[@]}" "${actions[@]}" >actual-entries 2>driver-errors
    test ! -s driver-errors
    jq -nse --slurpfile expected expected-entries --slurpfile actual actual-entries \
      '($expected | length) == 6 and $actual == $expected' >/dev/null
  done
done
