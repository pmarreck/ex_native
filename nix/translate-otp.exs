[frontend] = System.argv()

# Translates the modules of OTP's kernel and stdlib applications once, with
# the compiled frontend's own Erlang translator, into frontend/otp. The
# compiler then reads a stored translation instead of translating the
# module on every run: the Logger application's check spent 7.5 s of its
# frontend's time translating 95 of these modules. ExNative.Frontend.Erlang
# uses a stored result only for the module, by name and MD5, it was made
# from, and translates any other module as before.
Code.require_file("project.exs", frontend)
alias ExNative.Frontend.Erlang

directory = Path.join(frontend, "otp")
File.mkdir!(directory)

beams =
  for app <- [:kernel, :stdlib],
      path <- Path.wildcard(Path.join([:code.lib_dir(app), "ebin", "*.beam"])),
      do: path

# A module the translator rejects or fails on is left out: the compiler
# translates it at run time and reports it as before. A stored translation
# must be the one the frontend then finds for its module.
translate = fn path ->
  binary = File.read!(path)
  {:ok, {module, md5}} = :beam_lib.md5(binary)

  try do
    Erlang.translate(binary)
  rescue
    _ -> nil
  else
    {:ok, translated} ->
      stored = :erlang.term_to_binary({md5, translated}, [:deterministic, compressed: 6])
      File.write!(Path.join(directory, Atom.to_string(module) <> ".etf"), stored, [:exclusive])
      {:ok, ^translated} = Erlang.from_beam(binary)
      module

    {:error, _reason} ->
      nil
  end
end

stored =
  beams
  |> Task.async_stream(translate, timeout: :infinity, ordered: false)
  |> Enum.flat_map(fn {:ok, module} -> List.wrap(module) end)
  |> MapSet.new()

# The modules the profile found slowest must be among them, so that a path
# or naming mistake cannot store nothing unnoticed.
missing = Enum.reject([:erl_parse, :unicode_util, :string, :gen_server, :supervisor], &MapSet.member?(stored, &1))
if missing != [], do: raise("not stored: #{inspect(missing)}")

IO.puts("stored #{MapSet.size(stored)} of #{length(beams)} OTP module translations")
