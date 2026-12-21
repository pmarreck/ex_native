module Playground exposing (Example, Phase(..), ResultData, Tab(..), accept, examples, matching, tabTitle)

import Json.Decode as D exposing (Decoder)


type alias Example =
    { id : String, title : String, source : String, argument : String }


examples : Decoder (List Example)
examples =
    D.list
        (D.map4 Example
            (D.field "id" D.string)
            (D.field "title" D.string)
            (D.field "source" D.string)
            (D.field "argument" D.string)
        )


matching : String -> List Example -> Maybe Example
matching source =
    List.filter (\e -> e.source == source) >> List.head


type Tab
    = Output
    | Rust
    | Analysis


tabTitle : Tab -> String
tabTitle tab =
    case tab of
        Output ->
            "Output"

        Rust ->
            "Rust"

        Analysis ->
            "Analysis"


type alias ResultData =
    { output : String, rust : String, report : String, ran : Bool }


type Phase
    = Idle
    | Running Int Int
    | Done ResultData
    | Failed Int String
    | Canceled


reply : Decoder Phase
reply =
    D.field "code" D.int
        |> D.andThen
            (\code ->
                if code == 0 then
                    D.map4 ResultData
                        (D.field "output" D.string)
                        (D.field "rust" D.string)
                        (D.field "report" D.string)
                        (D.field "ran" D.bool)
                        |> D.map Done

                else
                    D.map (Failed code) (D.field "output" D.string)
            )


accept : D.Value -> Phase -> Phase
accept value phase =
    case phase of
        Running current _ ->
            case D.decodeValue (D.field "id" D.int) value of
                Ok received ->
                    if received == current then
                        D.decodeValue reply value |> Result.withDefault malformed

                    else
                        phase

                Err _ ->
                    malformed

        _ ->
            phase


malformed : Phase
malformed =
    Failed -1 "Invalid response from the compiler worker. Try again."
