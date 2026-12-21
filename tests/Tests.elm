module Tests exposing (suite)

import Expect
import Json.Encode as E
import Playground exposing (Phase(..), Timing(..), accept)
import Test exposing (Test, describe, test)


suite : Test
suite =
    describe "Playground"
        [ test "a backend error retains Rust and stays a failure" <|
            \_ ->
                accept (E.object [ ( "id", E.int 2 ), ( "code", E.int -2 ), ( "compileMs", E.float 5.3 ), ( "output", E.string "unsupported" ), ( "rust", E.string "rust" ), ( "report", E.string "{}" ) ]) (Running 2 0)
                    |> Expect.equal (Done { output = "unsupported", code = -2, bytes = 0, timing = Compiled 5.3, rust = "rust", report = "{}" })
        , test "stale output cannot replace a newer job" <|
            \_ -> accept (E.object [ ( "id", E.int 1 ) ]) (Running 2 0) |> Expect.equal (Running 2 0)
        , test "a canceled job stays canceled" <|
            \_ -> accept E.null Canceled |> Expect.equal Canceled
        , test "malformed success fails" <|
            \_ ->
                case accept (E.object [ ( "id", E.int 0 ), ( "code", E.int 0 ) ]) (Running 0 0) of
                    Failed _ _ _ ->
                        Expect.pass

                    _ ->
                        Expect.fail "Accepted incomplete output"
        ]
