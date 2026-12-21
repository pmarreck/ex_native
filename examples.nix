let
  example = id: title: argument: {
    inherit id title argument;
    source = builtins.readFile (./samples + "/${id}.ex");
  };
in [
  (example "greeting" "Hello, world" "Ada")
  (example "fibonacci" "Fibonacci" "12")
  (example "macro" "Macros" "Elixir")
  (example "unicode" "Unicode & regex" "café")
]
