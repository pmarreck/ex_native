let
  example = id: title: argument: {
    inherit id title argument;
    source = builtins.readFile (./samples + "/${id}.ex");
  };
in [
  (example "greeting" "Hello, world" "Ada")
  (example "fibonacci" "Fibonacci" "12")
  (example "pi" "Streaming π" "50")
  (example "float" "Float · 3D" "131")
  (example "macro" "Macros" "Elixir")
  (example "unicode" "Unicode & regex" "café")
]
