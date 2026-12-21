port module Main exposing (Model, Msg, main)

import Browser
import Browser.Events
import Html exposing (Html, a, button, code, div, h1, h2, header, img, input, label, main_, nav, p, pre, section, span, text, textarea)
import Html.Attributes as A
import Html.Events exposing (onClick, onInput)
import Http
import Json.Decode as D
import Playground exposing (Example, Phase(..), Tab(..), accept, examples, matching, tabTitle)
import Time


port submit : { id : Int, source : String, argument : String, sample : String } -> Cmd msg


port interrupted : (() -> msg) -> Sub msg


port cancel : () -> Cmd msg


port result : (D.Value -> msg) -> Sub msg


port route : (String -> msg) -> Sub msg


port save : { name : String, content : String } -> Cmd msg


type alias Session =
    { all : List Example
    , chosen : Example
    , source : String
    , argument : String
    , phase : Phase
    , serial : Int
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
            start (Session all item item.source item.argument Idle serial Output)


start : Session -> ( Model, Cmd Msg )
start s =
    if String.isEmpty (String.trim s.source) then
        ( Ready { s | phase = Failed -1 "Enter some Elixir source first.", tab = Output }, Cmd.none )

    else
        launch s


launch : Session -> ( Model, Cmd Msg )
launch s =
    let
        id : Int
        id =
            s.serial + 1

        sample : String
        sample =
            matching s.source s.all |> Maybe.map .id |> Maybe.withDefault ""
    in
    ( Ready { s | phase = Running id 0, serial = id, tab = Output }
    , submit { id = id, source = s.source, argument = s.argument, sample = sample }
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
                    , p [] [ text "Run WebAssembly examples and compile your own Elixir to Rust in this tab." ]
                    ]
                , img [ A.src "path.svg", A.alt "Elixir to Rust to WebAssembly" ] []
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
        sample : Maybe Example
        sample =
            matching s.source s.all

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
                , textarea
                    [ A.value s.source
                    , A.spellcheck False
                    , A.attribute "autocapitalize" "off"
                    , A.attribute "aria-label" "Elixir source"
                    , onInput Edit
                    , A.maxlength 32768
                    ]
                    []
                , div [ A.class "controls" ]
                    [ label [ A.for "arg" ] [ text "Argument" ]
                    , input [ A.id "arg", A.value s.argument, A.disabled (sample == Nothing), A.maxlength 1024, onInput Argument ] []
                    , case s.phase of
                        Running _ _ ->
                            button [ A.class "go", onClick Stop ] [ text "■ Stop" ]

                        _ ->
                            button [ A.class "go", A.title "Ctrl or Command + Enter", onClick Start ]
                                [ text
                                    (if sample == Nothing then
                                        "Emit Rust"

                                     else
                                        "▶  Run"
                                    )
                                ]
                    ]
                ]
            , div [ A.class "right" ]
                [ div [ A.class "bar" ] [ nav [] [ tab Output, tab Rust, tab Analysis ] ]
                , display s
                , div [ A.class "status" ] (status s sample)
                ]
            ]
        , p [ A.class "note" ]
            [ text "Examples run as prebuilt WASI modules with one editable argument. Change the source to generate Rust. Linking a new .wasm requires the "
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

        Failed _ message ->
            pre [ A.class "error" ] [ text message ]

        Idle ->
            p [ A.class "prompt" ]
                [ text
                    (if matching s.source s.all == Nothing then
                        "Select Emit Rust to check your code and see its Rust and analysis."

                     else
                        "Run to see the new result."
                    )
                ]

        Done data ->
            case s.tab of
                Output ->
                    if data.ran then
                        pre [ A.class "out" ] [ text data.output ]

                    else
                        p [ A.class "prompt" ] [ text ("Rust generated. Open Rust or Analysis to inspect the result.\n" ++ data.output) ]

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


status : Session -> Maybe Example -> List (Html Msg)
status s sample =
    case s.phase of
        Done data ->
            [ span [ A.class "ok", A.attribute "role" "status" ]
                [ text
                    (if data.ran then
                        "Exit 0"

                     else
                        "Compiled · exit 0"
                    )
                ]
            , case ( s.tab, sample ) of
                ( Output, Just app ) ->
                    a [ A.href ("assets/" ++ app.id ++ ".wasm"), A.download (app.id ++ ".wasm") ] [ text "Download .wasm ↓" ]

                _ ->
                    button [ onClick Download ] [ text "Download .rs ↓" ]
            ]

        Failed n _ ->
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
