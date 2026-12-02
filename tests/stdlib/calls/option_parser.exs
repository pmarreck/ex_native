defmodule StdlibCalls.OptionParser do
  def calls do
    tokens = ["", "item", "--", "-5", "-b", "-a", "-v", "-an3", "-ab3=x",
      "--bool", "--no-bool", "--bool=false", "--source", "--number=x", "--threshold=4.5",
      "--bad_example=yes", "--some-argument=extra"]
    switches = [bool: :boolean, address: :keep, source: :string,
      number: :integer, verbose: :count, threshold: :float]
    aliases = [b: :bool, a: :address, n: :number, v: :verbose]
    options = [[switches: switches, aliases: aliases], [strict: switches, aliases: aliases, return_separator: true]]
    scans = for head <- tokens, tail <- tokens, opts <- options, name <- [:parse, :next, :parse_head],
      do: {name, [[head, tail], opts]}
    failures = for input <- ["--number=x", "--soruce", "--no-bool=false", "--source", "--bool"],
      name <- [:parse!, :parse_head!], do: {name, [[input], List.last(options)]}
    splitting = for token <- ["a", "a b", "a\\ b", "é"], wrapper <- ["", "'", "\""],
      input <- [wrapper <> token <> wrapper, token <> " tail", wrapper <> token],
      do: {:split, [input]}
    format = [{:to_argv, [[bool: true, source: "file", verbose: 2], [switches: switches]]},
      {:to_argv, [[bool: false, source: "file", ignored: nil]]}]
    scans ++ failures ++ splitting ++ format
  end
end
