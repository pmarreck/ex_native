[target, bootstrap] = System.argv()
[yecc_header] = Path.wildcard(Path.join(bootstrap, "lib/parsetools-*/include/yeccpre.hrl"))
store_prefix = "/nix/store/"
metadata = [~c"CInf", ~c"Dbgi", ~c"Docs", ~c"Line"]

for path <- Path.wildcard(Path.join(target, "lib/*/ebin/*.beam")) do
  original = File.read!(path)

  if :binary.match(original, store_prefix) != :nomatch do
    {:ok, module, target_chunks} = :beam_lib.all_chunks(original)
    {_, line_table} = List.keyfind(target_chunks, ~c"Line", 0)
    relative = Path.relative_to(path, target)
    replacement = File.read!(Path.join(bootstrap, relative))
    {:ok, ^module, bootstrap_chunks} = :beam_lib.all_chunks(replacement)

    # Cross Yecc records its build-host prologue in the file table. The
    # same-version bootstrap parser supplies relative file metadata.
    known_metadata =
      :binary.match(line_table, yecc_header) != :nomatch and
        :binary.match(:binary.replace(original, yecc_header, "", [:global]), store_prefix) ==
          :nomatch and
        :binary.match(replacement, store_prefix) == :nomatch

    code_chunks = fn chunks ->
      Map.reject(Map.new(chunks), fn {name, _} -> name in metadata end)
    end

    unless known_metadata and code_chunks.(target_chunks) == code_chunks.(bootstrap_chunks) do
      raise "unexpected cross-built OTP parser metadata in #{relative}"
    end

    File.write!(path, replacement)
    IO.puts("Normalized source metadata for #{relative}")
  end
end
