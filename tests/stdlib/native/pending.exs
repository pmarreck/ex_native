# The public functions of ExNative's own standard library that no checked
# program builds natively yet, each with the compiler's reason for a program
# that calls it, built for the native target and, when that one needs
# actors, for the actor target (tests/stdlib/native/coverage.exs). Remove
# an entry once a program that stdlibNative or upstream compares with BEAM
# calls the function; the check fails while a covered function stays here.
%{
  "Config.__env__!/0" => "expected a fixed-shape tuple",
  "Config.__target__!/0" => "expected a fixed-shape tuple",
  "List.zip/1" => "tuple-returning grouped zip requires a known number of sources",
  "Process.flag/3" => "actor: erlang.process_flag/3 is not available in the actor backend yet",
  "Process.hibernate/3" => "no native definition or adapter for erlang.hibernate/3",
  "Process.info/1" => "actor: no native definition or adapter for erlang.process_info/1",
  "timer.apply_after/4" => "actor: native module/function spawning requires a literal module, function, and proper argument list",
  "timer.apply_interval/4" => "actor: native module/function spawning requires a literal module, function, and proper argument list",
  "timer.apply_repeatedly/4" => "actor: native module/function spawning requires a literal module, function, and proper argument list",
}
