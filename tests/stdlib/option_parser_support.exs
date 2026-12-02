defmodule StdlibOptionParserSupport do
  def load(frontend) do
    for name <- ["argv", "similarity", "errors"] do
      Code.require_file(Path.join([frontend, "native_helpers", "option_parser_#{name}.ex"]))
    end
  end
end
