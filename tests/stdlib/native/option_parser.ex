defmodule NativeOptionParserContract do
  def main do
    argv = ["label", "-v", "--number=-12", "--debug=false", "--file", "a", "-vf=b", "--", "-x"]
    settings = [strict: [number: :integer, verbose: :count, debug: :boolean, file: [:string, :keep]],
      aliases: [v: :verbose, f: :file], return_separator: true]
    IO.inspect(OptionParser.parse(argv, settings))
    IO.inspect(OptionParser.parse_head(argv, settings))
    IO.inspect(OptionParser.parse!(["--file=x", "something"], settings))
    IO.inspect(OptionParser.parse_head!(["--number", "-9", "input", "-v"], settings))
    IO.inspect(OptionParser.next(["--no-debug", "rest"], settings))
    IO.inspect(OptionParser.next(["--number=hi", "rest"], settings))
    IO.inspect(OptionParser.next(["--number", "-v"], settings))
    IO.inspect(OptionParser.next(["--number", "13", "rest"], settings))
    IO.inspect(OptionParser.next(["--no-debug=value", "rest"], settings))
    IO.inspect(OptionParser.next(["--file_name", "remaining"], settings))
    IO.inspect(OptionParser.next(["--debug", "rest"], settings))
    IO.inspect(OptionParser.next(["--", "rest"], settings))
    IO.inspect(OptionParser.next(["-vf12=tmp", "rest"], settings))
    IO.inspect(OptionParser.next(["-λ", "input"], strict: [location: :string], aliases: [λ: :location]))
    IO.inspect(OptionParser.next(["--new-native-option=one"], switches: [], allow_nonexistent_atoms: true))

    for text <- ["", " foo  bar ", "foo\\ bar baz", "x \"a b\" c", "a 'b' c", "x \\\" y", "\"a\\\"b\""] do
      IO.inspect(OptionParser.split(text))
    end

    IO.inspect(OptionParser.to_argv([repeat: 3, number: -2], switches: [repeat: :count]))
    IO.inspect(OptionParser.to_argv([debug: true, quiet: false, file_name: "a", unset: nil]))
    IO.inspect(OptionParser.to_argv(%{file_name: "b"}, []))
    arguments = Stream.map([{:file_name, "c"}, {:quiet, false}], fn entry -> entry end)
    IO.inspect(OptionParser.to_argv(arguments))
    IO.inspect(OptionParser.parse(["--verbose", "input"]))
    IO.inspect(OptionParser.parse_head(["input", "--verbose"]))
    IO.inspect(OptionParser.parse!(["--verbose"]))
    IO.inspect(OptionParser.parse_head!(["--verbose", "input"]))
    IO.inspect(OptionParser.next(["--verbose"]))

    IO.inspect(OptionParser.parse(["--scale=-4.25"], strict: [scale: :float]))
    case OptionParser.parse(["--pattern", "a.*b"], strict: [pattern: :regex]) do
      {[pattern: %Regex{} = pattern], [], []} -> IO.inspect(Regex.match?(pattern, "acb"))
      _ -> IO.puts("regex missing")
    end
    IO.inspect(OptionParser.parse(["--pattern", "[unclosed"], strict: [pattern: :regex]))
    format_parsed_options(["--file", "path", "--debug"])
    format_regex_option()
    show_invalid(["--verboes"], settings)
    show_invalid(["--number", "input"], settings)
    :ok
  end

  defp format_parsed_options(argv) do
    {options, []} = OptionParser.parse!(argv, strict: [file: :string, debug: :boolean])
    IO.inspect(OptionParser.to_argv(options, []))
  end

  defp format_regex_option do
    OptionParser.to_argv([pattern: Regex.compile!("a.*b", "u")])
  rescue
    Protocol.UndefinedError -> IO.puts("regex option has no string conversion")
  end

  defp show_invalid(argv, settings) do
    IO.inspect(OptionParser.parse!(argv, settings))
  rescue
    error in OptionParser.ParseError -> IO.puts(Exception.message(error))
  end
end
