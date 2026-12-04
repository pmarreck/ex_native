defmodule ExNative.Std.Regex do
  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :regex_loaded, 1}}

  def import(%Regex{re_pattern: program, opts: options, source: source} = regex) do
    case :exnative_bif.regex_loaded(program) do
      true -> regex
      false -> %Regex{re_pattern: :re.import(program), opts: options -- [:export], source: source}
    end
  end
end
