-- Writes the parser corpus's control-character cases: one file for each
-- character that Elixir's tokenizer names when it follows a `?` as itself
-- rather than as an escape (handle_char/1 in elixir_tokenizer.erl), such
-- as a NUL or a tab. Elixir reads the character and warns, suggesting the
-- escape. Generated, so that no tracked file holds the raw characters.
-- Pinned Elixir parses each file in the parser oracle, which records its
-- tree and warnings. It runs only in tests; nothing it produces ships.
--
--   luajit control-character-cases.lua OUT
local out = assert(arg[1], "usage: control-character-cases.lua OUT")

local characters = {
  ["null"] = 0,
  ["alert"] = 7,
  ["backspace"] = 8,
  ["tab"] = 9,
  ["newline"] = 10,
  ["vertical-tab"] = 11,
  ["form-feed"] = 12,
  ["carriage-return"] = 13,
  ["escape"] = 27,
  ["space"] = 32,
  ["delete"] = 127,
}

for name, code in pairs(characters) do
  local file = assert(io.open(out .. "/question-mark-" .. name .. ".exs", "wb"))
  file:write("x = ?", string.char(code), "\n:after\n")
  file:close()
end
