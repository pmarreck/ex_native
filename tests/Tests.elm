module Tests exposing (suite)

import Expect
import Json.Encode as E
import Playground exposing (Phase(..), Timing(..), accept)
import Test exposing (Test, describe, test)


result : E.Value -> E.Value -> Phase
result compile start =
    accept
        (E.object
            [ ( "id", E.int 3 )
            , ( "code", E.int 0 )
            , ( "rust", E.string "rs" )
            , ( "report", E.string "{}" )
            , ( "output", E.string "new" )
            , ( "bytes", E.int 10 )
            , ( "compileMs", compile )
            , ( "startMs", start )
            , ( "runMs", E.float 0.2 )
            ]
        )
        (Running 3 0)


suite : Test
suite =
    describe "Playground"
        [ test "a backend error retains Rust and stays a failure" <|
            \_ ->
                accept (E.object [ ( "id", E.int 2 ), ( "code", E.int -2 ), ( "compileMs", E.float 5.3 ), ( "output", E.string "unsupported" ), ( "rust", E.string "rust" ), ( "report", E.string "{}" ) ]) (Running 2 0)
                    |> Expect.equal (Done { output = "unsupported", code = -2, bytes = 0, timing = Compiled 5.3, rust = "rust", report = "{}" })
        , test "cache hit keeps the new startup and execution times" <|
            \_ ->
                result E.null (E.float 1.5)
                    |> Expect.equal (Done { output = "new", code = 0, bytes = 10, timing = Ran Nothing 1.5 0.2, rust = "rs", report = "{}" })
        , test "zero compile time is a measurement" <|
            \_ ->
                result (E.float 0) (E.float 1.5)
                    |> Expect.equal (Done { output = "new", code = 0, bytes = 10, timing = Ran (Just 0) 1.5 0.2, rust = "rs", report = "{}" })
        , test "startup time is required on success" <|
            \_ ->
                case result E.null E.null of
                    Failed _ _ _ ->
                        Expect.pass

                    _ ->
                        Expect.fail "Accepted missing startup timing"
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
