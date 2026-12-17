# The public functions of ExNative's own standard library that no checked
# program builds natively yet, each with the compiler's reason for a program
# that calls it, built for the native target and, when that one needs
# actors, for the actor target (tests/stdlib/native/coverage.exs). Remove
# an entry once a program that stdlibNative or upstream compares with BEAM
# calls the function; the check fails while a covered function stays here.
%{
  "Process.info/1" => "actor: no native definition or adapter for erlang.process_info/1",
}
