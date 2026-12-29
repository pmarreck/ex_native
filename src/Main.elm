port module Main exposing (Model, Msg, main)

import Browser
import Browser.Events
import Html exposing (Html, a, button, code, div, h1, h2, header, img, input, label, main_, nav, p, pre, section, span, text, textarea)
import Html.Attributes as A
import Html.Events exposing (onClick, onInput)
import Html.Keyed
import Http
import Json.Decode as D
import Playground exposing (Example, Phase(..), Tab(..), Timing(..), accept, examples, tabTitle)
import Rotation
import Time


port submit : { id : Int, source : String, argument : String } -> Cmd msg


port interrupted : (() -> msg) -> Sub msg


port cancel : () -> Cmd msg


port result : (D.Value -> msg) -> Sub msg


port route : (String -> msg) -> Sub msg


port save : { name : String, content : String } -> Cmd msg


port progress : ({ id : Int, loaded : Int, total : Int, executing : Bool } -> msg) -> Sub msg


type Stage
    = Starting
    | Fetching Int Int
    | Compiling
    | Executing


type alias Session =
    { all : List Example
    , chosen : Example
    , source : String
    , argument : String
    , stage : Stage
    , phase : Phase
    , serial : Int
    , editorKey : String
    , tab : Tab
    }


type Model
    = Loading String
    | Unavailable String
    | Ready Session


type Msg
    = Loaded (Result Http.Error (List Example))
    | Select String
    | Edit String
    | Argument String
    | Progress { id : Int, loaded : Int, total : Int, executing : Bool }
    | Reset
    | Start
    | Stop
    | Tick
    | Received D.Value
    | Show Tab
    | Download
    | SaveSource


main : Program String Model Msg
main =
    Browser.element { init = init, update = update, view = view, subscriptions = subscriptions }


init : String -> ( Model, Cmd Msg )
init id =
    ( Loading id, Http.get { url = "examples.json", expect = Http.expectJson Loaded examples } )


subscriptions : Model -> Sub Msg
subscriptions model =
    Sub.batch
        [ route Select
        , result Received
        , progress Progress
        , interrupted (always Stop)
        , case model of
            Ready s ->
                case s.phase of
                    Running _ _ ->
                        Time.every 1000 (always Tick)

                    _ ->
                        Browser.Events.onKeyDown shortcut

            _ ->
                Sub.none
        ]


shortcut : D.Decoder Msg
shortcut =
    D.map3 (\key ctrl meta -> key == "Enter" && (ctrl || meta))
        (D.field "key" D.string)
        (D.field "ctrlKey" D.bool)
        (D.field "metaKey" D.bool)
        |> D.andThen
            (\run ->
                if run then
                    D.succeed Start

                else
                    D.fail "Not the run shortcut"
            )


select : String -> List Example -> Int -> ( Model, Cmd Msg )
select id all serial =
    case List.filter (\item -> item.id == id) all |> List.head of
        Nothing ->
            case all of
                [] ->
                    ( Unavailable "No examples available.", Cmd.none )

                first :: _ ->
                    select first.id all serial

        Just item ->
            start (Session all item item.source item.argument Starting Idle serial (String.fromInt serial) Output)


start : Session -> ( Model, Cmd Msg )
start s =
    if String.isEmpty (String.trim s.source) then
        ( Ready { s | phase = Failed -1 "Enter some Elixir source first." Unmeasured, tab = Output }, Cmd.none )

    else
        launch Starting s


launch : Stage -> Session -> ( Model, Cmd Msg )
launch stage s =
    let
        id : Int
        id =
            s.serial + 1
    in
    ( Ready { s | phase = Running id 0, stage = stage, serial = id, tab = Output }
    , submit { id = id, source = s.source, argument = s.argument }
    )


update : Msg -> Model -> ( Model, Cmd Msg )
update msg model =
    case ( model, msg ) of
        ( Loading id, Loaded (Ok all) ) ->
            select id all 0

        ( Loading _, Loaded (Err _) ) ->
            ( Unavailable "Could not load examples. Check your connection and reload.", Cmd.none )

        ( Loading _, Select id ) ->
            ( Loading id, Cmd.none )

        ( Ready s, _ ) ->
            edit msg s

        _ ->
            ( model, Cmd.none )


edit : Msg -> Session -> ( Model, Cmd Msg )
edit msg s =
    case msg of
        Select id ->
            select id s.all s.serial

        Reset ->
            select s.chosen.id s.all s.serial

        Edit source ->
            ( Ready { s | source = source, phase = Idle, tab = Output }, cancel () )

        Progress event ->
            case s.phase of
                Running id _ ->
                    if event.id /= id then
                        ( Ready s, Cmd.none )

                    else if event.executing then
                        ( Ready { s | stage = Executing, phase = Running id 0 }, Cmd.none )

                    else if event.total == 0 then
                        ( Ready { s | stage = Compiling, phase = Running id 0 }, Cmd.none )

                    else
                        ( Ready { s | stage = Fetching event.loaded event.total }, Cmd.none )

                _ ->
                    ( Ready s, Cmd.none )

        Argument argument ->
            let
                changed : Session
                changed =
                    { s | argument = argument }
            in
            case s.phase of
                Idle ->
                    ( Ready changed, Cmd.none )

                Failed _ _ _ ->
                    ( Ready changed, Cmd.none )

                Running _ _ ->
                    launch s.stage changed

                Done { timing } ->
                    case timing of
                        Compiled _ ->
                            ( Ready changed, Cmd.none )

                        _ ->
                            launch Executing changed

                Canceled ->
                    start changed

        Start ->
            start s

        Stop ->
            ( Ready { s | phase = Canceled }, cancel () )

        Tick ->
            case s.phase of
                Running id seconds ->
                    ( Ready { s | phase = Running id (seconds + 1) }, Cmd.none )

                _ ->
                    ( Ready s, Cmd.none )

        Received response ->
            ( Ready { s | phase = accept response s.phase }, Cmd.none )

        Show tab ->
            ( Ready { s | tab = tab }, Cmd.none )

        SaveSource ->
            ( Ready s, save { name = "main.ex", content = s.source } )

        Download ->
            case s.phase of
                Done data ->
                    if s.tab == Output && data.code == 0 then
                        ( Ready s, save { name = "program.wasm", content = "" } )

                    else
                        ( Ready s, save { name = "main.rs", content = data.rust } )

                _ ->
                    ( Ready s, Cmd.none )

        Loaded _ ->
            ( Ready s, Cmd.none )


view : Model -> Html Msg
view model =
    div []
        [ header []
            [ a [ A.class "brand", A.href "#greeting" ] [ img [ A.src "mark.svg", A.alt "" ] [], text "ExNative" ]
            , nav [] [ a [ A.href "https://github.com/pmarreck/ex_native" ] [ text "GitHub ↗" ] ]
            ]
        , main_ []
            [ div [ A.class "hero" ]
                [ div []
                    [ h1 [] [ text "Elixir playground" ]
                    , p [] [ text "Press Run after editing Elixir. Change the argument to rerun as you type." ]
                    ]
                , img [ A.src "path.svg", A.alt "ExNative compiler and WebAssembly" ] []
                ]
            , case model of
                Loading _ ->
                    p [ A.attribute "role" "status" ] [ text "Loading examples…" ]

                Unavailable message ->
                    p [ A.attribute "role" "alert" ] [ text message ]

                Ready s ->
                    workspace s
            ]
        ]


workspace : Session -> Html Msg
workspace s =
    let
        tab : Tab -> Html Msg
        tab choice =
            button
                [ onClick (Show choice)
                , A.disabled
                    (case s.phase of
                        Done _ ->
                            False

                        _ ->
                            choice /= Output
                    )
                , A.attribute "aria-pressed"
                    (if s.tab == choice then
                        "true"

                     else
                        "false"
                    )
                ]
                [ text (tabTitle choice) ]
    in
    section [ A.attribute "aria-label" "Compiler" ]
        [ nav [ A.class "samples", A.attribute "aria-label" "Example programs" ]
            (List.map
                (\item ->
                    a
                        [ A.href ("#" ++ item.id)
                        , A.attribute "aria-current"
                            (if item.id == s.chosen.id then
                                "page"

                             else
                                "false"
                            )
                        ]
                        [ text item.title ]
                )
                s.all
            )
        , div [ A.class "panes" ]
            [ div [ A.class "left" ]
                [ div [ A.class "bar" ]
                    [ h2 [] [ text "main.ex" ]
                    , div [ A.class "tools" ] [ button [ onClick SaveSource ] [ text "Save .ex ↓" ], button [ onClick Reset, A.title "Restore this example" ] [ text "↺  Reset" ] ]
                    ]
                , Html.Keyed.node "div"
                    [ A.class "editor" ]
                    [ ( s.editorKey
                      , textarea
                            [ A.value s.source
                            , A.spellcheck False
                            , A.attribute "autocapitalize" "off"
                            , A.attribute "aria-label" "Elixir source"
                            , onInput Edit
                            , A.maxlength 32768
                            ]
                            []
                      )
                    ]
                , div [ A.class "pipeline" ] [ text "Elixir → Rust → rustc → WebAssembly" ]
                , div [ A.class "controls" ]
                    [ label [ A.for "arg" ] [ text "Argument" ]
                    , input [ A.id "arg", A.value s.argument, A.maxlength 1024, onInput Argument ] []
                    , case s.phase of
                        Running _ _ ->
                            button [ A.class "go", onClick Stop ] [ text "■ Stop" ]

                        _ ->
                            button [ A.class "go", A.title "Ctrl or Command + Enter", onClick Start ]
                                [ text "▶  Run" ]
                    ]
                ]
            , div [ A.class "right", A.attribute "data-run-id" (String.fromInt s.serial) ]
                [ div [ A.class "bar" ] [ nav [] [ tab Output, tab Rust, tab Analysis ] ]
                , display s
                , timings s.phase
                , div [ A.class "status" ] (status s)
                ]
            ]
        , if s.chosen.id == "float" then
            Rotation.comparison

          else
            text ""
        , p [ A.class "note" ]
            [ text "ExNative emits Rust. A WebAssembly build of rustc compiles that exact source here. The first run loads about 59 MB of compressed Rust tools plus ExNative. Programs use Rust ownership and reference counting. For explicit tail calls between functions, use the "
            , a [ A.href "https://github.com/pmarreck/ex_native#build-and-run" ] [ text "local SDK" ]
            , text "."
            ]
        , div [ A.class "promotion" ]
            [ button [ A.type_ "button", A.attribute "aria-label" "Cost of automatic promotion", A.attribute "aria-describedby" "integer-cost" ]
                [ text "Auto-promote integers to bignums" ]
            , text " · On"
            , span [ A.id "integer-cost", A.attribute "role" "tooltip" ]
                [ text "Integer arithmetic starts at 64 bits. Overflow promotes to bignums, which can need more time and memory. In the Fibonacci example, F(100) needs a bignum. It uses the same 966,978-byte Wasm as F(90) when you set @max to 100." ]
            ]
        , code [ A.class "cmd" ] [ text "exn build main.ex --native --release --platform wasm32-wasip1 --out demo.wasm" ]
        ]


megabytes : Int -> String
megabytes bytes =
    String.fromFloat (toFloat (round (toFloat bytes / 100000)) / 10)


display : Session -> Html Msg
display s =
    case s.phase of
        Running _ seconds ->
            case s.stage of
                Starting ->
                    p [ A.class "prompt" ] [ text "Preparing the local compiler…" ]

                Fetching loaded total ->
                    div [ A.class "download" ]
                        [ Html.strong []
                            [ text
                                (if loaded == total then
                                    "Starting rustc…"

                                 else
                                    "Loading Rust tools"
                                )
                            ]
                        , Html.progress
                            [ A.value (String.fromInt loaded), A.max (String.fromInt total), A.attribute "aria-label" "Rust toolchain download" ]
                            []
                        , span [] [ text (megabytes loaded ++ " / " ++ megabytes total ++ " MB") ]
                        , p [] [ text "Your browser can cache these tools for future runs. Your code stays in this tab." ]
                        ]

                Compiling ->
                    p [ A.class "prompt" ] [ text ("Compiling locally with ExNative and rustc… " ++ String.fromInt seconds ++ "s") ]

                Executing ->
                    p [ A.class "prompt" ] [ text "Running…" ]

        Canceled ->
            p [ A.class "prompt" ] [ text "Canceled. Your edits are still here." ]

        Failed _ message _ ->
            pre [ A.class "error" ] [ text message ]

        Idle ->
            p [ A.class "prompt" ] [ text "Run to compile your edits and see the result." ]

        Done data ->
            case s.tab of
                Output ->
                    if data.code == 0 then
                        if s.chosen.id == "float" then
                            Rotation.output data.output

                        else
                            pre [ A.class "out" ] [ text data.output ]

                    else
                        pre [ A.class "error" ] [ text data.output ]

                Rust ->
                    pre [ A.class "rust" ] [ text (excerpt data.rust) ]

                Analysis ->
                    pre [] [ text data.report ]


excerpt : String -> String
excerpt source =
    case List.head (String.indexes "fn exn_0(" source) of
        Just offset ->
            "/* Application excerpt · download for full runtime */\n\n" ++ String.dropLeft offset source

        Nothing ->
            source


duration : Float -> String
duration ms =
    if ms < 0.1 then
        "<0.1 ms"

    else
        String.fromFloat (toFloat (round (10 * ms)) / 10) ++ " ms"


timings : Phase -> Html Msg
timings phase =
    let
        timing : Timing
        timing =
            case phase of
                Done data ->
                    data.timing

                Failed _ _ measured ->
                    measured

                _ ->
                    Unmeasured

        show : String -> String -> Html Msg
        show name value =
            span [] [ text name, Html.strong [] [ text value ] ]

        compilation : Maybe Float -> Html Msg
        compilation ms =
            show "Compile" (Maybe.map duration ms |> Maybe.withDefault "Cached")
    in
    div
        [ A.class "timings"
        , A.title "Compile includes ExNative, rustc, linking and Wasm compilation. Start covers worker dispatch, WASI setup and instantiation. Run covers execution and output capture. Tool downloads and rendering are excluded."
        ]
        (case timing of
            Ran compileMs startMs runMs ->
                [ compilation compileMs, show "Start" (duration startMs), show "Run" (duration runMs) ]

            StartFailed compileMs startMs ->
                [ compilation compileMs, show "Start" (duration startMs), show "Run" "Skipped" ]

            Compiled compileMs ->
                [ show "Compile" (duration compileMs), show "Start" "Skipped", show "Run" "Skipped" ]

            Unmeasured ->
                []
        )


status : Session -> List (Html Msg)
status s =
    case s.phase of
        Done data ->
            [ if data.code == 0 then
                span [ A.class "ok", A.attribute "role" "status" ] [ text ("Exit 0 · " ++ String.fromInt data.bytes ++ " B") ]

              else
                span [ A.class "bad", A.attribute "role" "alert" ]
                    [ text
                        (if data.code < 0 then
                            "Wasm error"

                         else
                            "Exit " ++ String.fromInt data.code
                        )
                    ]
            , if s.tab == Output && data.code == 0 then
                button [ onClick Download ] [ text "Download .wasm ↓" ]

              else
                button [ onClick Download ] [ text "Download .rs ↓" ]
            ]

        Failed n _ _ ->
            [ span [ A.class "bad", A.attribute "role" "alert" ]
                [ text
                    (if n < 0 then
                        "Unable to run"

                     else
                        "Exit " ++ String.fromInt n
                    )
                ]
            ]

        _ ->
            [ text "ExNative · wasm32-wasip1" ]
