port module Main exposing (Model, Msg, main)

import Browser
import Browser.Events
import Html exposing (Html, a, button, code, div, h1, h2, header, img, input, label, main_, nav, p, pre, section, span, text, textarea)
import Html.Attributes as A
import Html.Events exposing (onCheck, onClick, onInput)
import Html.Keyed
import Http
import Json.Decode as D
import Playground exposing (Example, Phase(..), Tab(..), Timing(..), accept, examples, tabTitle)
import Rotation
import Time


port submit : { id : Int, source : String, argument : String, promote : Bool, gc : String } -> Cmd msg


port interrupted : (() -> msg) -> Sub msg


port cancel : () -> Cmd msg


port result : (D.Value -> msg) -> Sub msg


port route : (String -> msg) -> Sub msg


port save : { name : String, content : String } -> Cmd msg


type Collection
    = Adaptive
    | Compact
    | Arena


policyName : Collection -> String
policyName policy =
    case policy of
        Adaptive ->
            "adaptive"

        Compact ->
            "compact"

        Arena ->
            "arena"


collectionControl : Collection -> Html Msg
collectionControl current =
    let
        choices : List ( Collection, String )
        choices =
            [ ( Adaptive, "Adaptive" ), ( Compact, "Compact" ), ( Arena, "Arena" ) ]

        choose : String -> Msg
        choose value =
            choices
                |> List.filter (\( mode, _ ) -> policyName mode == value)
                |> List.head
                |> Maybe.map Tuple.first
                |> Maybe.withDefault current
                |> Policy

        option : ( Collection, String ) -> Html Msg
        option ( mode, title ) =
            Html.option [ A.value (policyName mode), A.selected (current == mode) ] [ text title ]
    in
    label [ A.class "gc" ]
        [ text "GC"
        , Html.select
            [ A.attribute "aria-label" "Garbage collection"
            , A.attribute "aria-describedby" "gc-help"
            , onInput choose
            ]
            (List.map option choices)
        , span [ A.id "gc-help" ]
            [ text "Adaptive collects as the heap grows. Compact collects sooner and may use more CPU. Arena retains all allocations until exit and may hit the memory limit." ]
        ]


type alias Session =
    { all : List Example
    , chosen : Example
    , source : String
    , argument : String
    , promote : Bool
    , gc : Collection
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
    | Promote Bool
    | Policy Collection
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


select : String -> List Example -> Int -> Bool -> Collection -> ( Model, Cmd Msg )
select id all serial promote gc =
    case List.filter (\item -> item.id == id) all |> List.head of
        Nothing ->
            case all of
                [] ->
                    ( Unavailable "No examples available.", Cmd.none )

                first :: _ ->
                    select first.id all serial promote gc

        Just item ->
            start (Session all item item.source item.argument promote gc Idle serial (String.fromInt serial) Output)


start : Session -> ( Model, Cmd Msg )
start s =
    if String.isEmpty (String.trim s.source) then
        ( Ready { s | phase = Failed -1 "Enter some Elixir source first." Unmeasured, tab = Output }, Cmd.none )

    else
        launch s


launch : Session -> ( Model, Cmd Msg )
launch s =
    let
        id : Int
        id =
            s.serial + 1
    in
    ( Ready { s | phase = Running id 0, serial = id, tab = Output }
    , submit { id = id, source = s.source, argument = s.argument, promote = s.promote, gc = policyName s.gc }
    )


update : Msg -> Model -> ( Model, Cmd Msg )
update msg model =
    case ( model, msg ) of
        ( Loading id, Loaded (Ok all) ) ->
            select id all 0 True Adaptive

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
            select id s.all s.serial s.promote s.gc

        Reset ->
            select s.chosen.id s.all s.serial s.promote s.gc

        Edit source ->
            ( Ready { s | source = source, phase = Idle, tab = Output }, cancel () )

        Policy gc ->
            ( Ready { s | gc = gc, phase = Idle, tab = Output }, cancel () )

        Promote enabled ->
            ( Ready { s | promote = enabled, phase = Idle, tab = Output }, cancel () )

        Argument argument ->
            ( Ready { s | argument = argument, phase = Idle, tab = Output }, cancel () )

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
                    , p [] [ text "Edit Elixir, compile it to WebAssembly and run it in this tab." ]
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
                , div [ A.class "integers" ]
                    [ label []
                        [ input [ A.type_ "checkbox", A.checked s.promote, onCheck Promote, A.attribute "aria-describedby" "integer-cost" ] []
                        , text "Auto-promote integers to bignums"
                        ]
                    , button
                        [ A.type_ "button"
                        , A.attribute "aria-label" "Cost of automatic promotion"
                        , A.attribute "aria-describedby" "integer-cost"
                        ]
                        [ text "ⓘ" ]
                    , span [ A.id "integer-cost", A.attribute "role" "tooltip" ]
                        [ text "Uses 64-bit integers until overflow, then switches to bignums. Fibonacci’s Wasm grew by 48,115 bytes (+10.9%). At F(90), median CPU time was 283 µs off and 310 µs on. The samples overlapped. Larger integers can take more time and memory." ]
                    , collectionControl s.gc
                    ]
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
            , div [ A.class "right" ]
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
            [ text "Write a module with main/0. Run compiles your source locally and passes one argument. The experimental Wasm backend supports a subset of Elixir. Unsupported operations show errors. Auto-promotion applies to Wasm. Rust and Analysis show separate SDK output. For broader support, try the "
            , a [ A.href "https://github.com/pmarreck/ex_native#build-and-run" ] [ text "local SDK" ]
            , text "."
            ]
        , code [ A.class "cmd" ] [ text "exn build main.ex --native --release --platform wasm32-wasip1 --out demo.wasm" ]
        ]


display : Session -> Html Msg
display s =
    case s.phase of
        Running _ seconds ->
            p [ A.class "prompt" ] [ text ("Compiling locally… " ++ String.fromInt seconds ++ "s") ]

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
    in
    div
        [ A.class "timings"
        , A.title "Elapsed time in this tab. Compile includes Wasm generation and compilation. Run includes startup and output. Both exclude loading the compiler."
        ]
        (case timing of
            Ran compileMs runMs ->
                [ show "Compile" (duration compileMs), show "Run" (duration runMs) ]

            Compiled compileMs ->
                [ show "Compile" (duration compileMs), show "Run" "Skipped" ]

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
