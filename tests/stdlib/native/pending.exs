# The public functions of ExNative's own standard library that no checked
# program builds natively yet, each with the compiler's reason for a program
# that calls it, built for the native target and, when that one needs
# actors, for the actor target (tests/stdlib/native/coverage.exs). Remove
# an entry once a program that stdlibNative or upstream compares with BEAM
# calls the function; the check fails while a covered function stays here.
%{
  "Config.__env__!/0" => "native: expected a fixed-shape tuple; actor: Process.get/1 needs a per-process dictionary, which actor builds do not have yet",
  "Config.__import__!/1" => "no native definition or adapter for File.read!/1",
  "Config.__target__!/0" => "native: expected a fixed-shape tuple; actor: Process.get/1 needs a per-process dictionary, which actor builds do not have yet",
  "Config.read_config/1" => "native: expected a typed map; actor: Process.get/1 needs a per-process dictionary, which actor builds do not have yet",
  "List.zip/1" => "no native definition or adapter for Enum.zip/1",
  "Process.flag/3" => "actor: erlang.process_flag/3 is not available in the actor backend yet",
  "Process.get/0" => "no native definition or adapter for erlang.get/0",
  "Process.get_keys/0" => "no native definition or adapter for erlang.get_keys/0",
  "Process.get_keys/1" => "no native definition or adapter for erlang.get_keys/1",
  "Process.get_label/1" => "actor: erlang.get/1 needs a per-process dictionary, which actor builds do not have yet",
  "Process.group_leader/0" => "no native definition or adapter for erlang.group_leader/0",
  "Process.group_leader/2" => "actor: no native definition or adapter for erlang.group_leader/0",
  "Process.hibernate/3" => "no native definition or adapter for erlang.hibernate/3",
  "Process.info/1" => "actor: no native definition or adapter for erlang.process_info/1",
  "Process.info/2" => "actor: no native definition or adapter for erlang.process_info/2",
  "Process.list/0" => "no native definition or adapter for erlang.processes/0",
  "Process.registered/0" => "no native definition or adapter for erlang.registered/0",
  "Process.spawn/2" => "actor: erlang.spawn_opt/2 is not available in the actor backend yet",
  "Process.spawn/4" => "actor: erlang.spawn_opt/4 is not available in the actor backend yet",
  "lists.keymap/3" => "native: the function's argument, a tuple element, has no precise type, so the probe's arithmetic on it is rejected",
  "timer.apply_after/2" => "actor: no native definition or adapter for erlang.alias/0",
  "timer.apply_after/3" => "actor: no native definition or adapter for erlang.alias/0",
  "timer.apply_after/4" => "actor: spawn/3 requires a literal module, function, and proper argument list",
  "timer.apply_interval/2" => "actor: no native definition or adapter for erlang.alias/0",
  "timer.apply_interval/3" => "actor: no native definition or adapter for erlang.alias/0",
  "timer.apply_interval/4" => "actor: no native definition or adapter for erlang.alias/0",
  "timer.apply_repeatedly/2" => "actor: no native definition or adapter for erlang.alias/0",
  "timer.apply_repeatedly/3" => "actor: no native definition or adapter for erlang.alias/0",
  "timer.apply_repeatedly/4" => "actor: no native definition or adapter for erlang.alias/0",
  "timer.cancel/1" => "actor: erlang.send_after/3 is not available in the actor backend yet",
  "timer.exit_after/2" => "actor: spawn/3 requires a literal module, function, and proper argument list",
  "timer.exit_after/3" => "actor: spawn/3 requires a literal module, function, and proper argument list",
  "timer.kill_after/1" => "actor: spawn/3 requires a literal module, function, and proper argument list",
  "timer.kill_after/2" => "actor: spawn/3 requires a literal module, function, and proper argument list",
  "timer.send_after/2" => "actor: erlang.send_after/3 is not available in the actor backend yet",
  "timer.send_after/3" => "actor: erlang.send_after/3 is not available in the actor backend yet",
  "timer.send_interval/2" => "actor: no native definition or adapter for erlang.alias/0",
  "timer.send_interval/3" => "actor: no native definition or adapter for erlang.alias/0",
  "timer.tc/4" => "no native definition or adapter for erlang.apply/3"
}
