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
  "List.zip/1" => "tuple-returning grouped zip requires a known number of sources",
  "Process.flag/3" => "actor: erlang.process_flag/3 is not available in the actor backend yet",
  "Process.get_label/1" => "actor: erlang.get/1 needs a per-process dictionary, which actor builds do not have yet",
  "Process.hibernate/3" => "no native definition or adapter for erlang.hibernate/3",
  "Process.info/1" => "actor: no native definition or adapter for erlang.process_info/1",
  "timer.apply_after/4" => "actor: spawn/3 requires a literal module, function, and proper argument list",
  "timer.apply_interval/4" => "actor: no native definition or adapter for erlang.alias/0",
  "timer.apply_repeatedly/4" => "actor: no native definition or adapter for erlang.alias/0",
}
