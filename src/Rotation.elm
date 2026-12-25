module Rotation exposing (comparison, output)

import Html exposing (Html, a, code, div, h2, p, pre, text)
import Html.Attributes as A
import VirtualDom


comparison : Html msg
comparison =
    div [ A.class "comparison" ]
        [ div []
            [ h2 [] [ text "One bit apart" ]
            , p []
                [ text "Recorded at the default input 131, or 1.31 radians. Elixir’s :math.cos/1 calls the platform math library, so the last bit can vary across systems. ExNative uses "
                , a [ A.href "https://github.com/pmarreck/core_math_rs/tree/65e949d8ae0eb1af2daa58a16686dded8e15ad89" ] [ text "core_math_rs" ]
                , text " to perform transcendental floating point operations and round to the nearest 64-bit float in a way that is deterministic orthogonal to platform, glibc or musl. MPFR independently confirms this result. The gap is too small to see on the cube."
                ]
            ]
        , div [ A.class "recording" ]
            [ text "Elixir 1.20.5 · OTP 28 · Linux x86-64"
            , code [] [ text "0.2578500325326696" ]
            , text "ExNative · Wasm · cos(1.31)"
            , code [] [ text "0.25785003253266964" ]
            ]
        ]


type alias Point =
    { x : Float, y : Float, depth : Float }



-- Only project the eight vertices emitted by the program. Never interpolate
-- the user's raw text into markup or recompute the rotation in the UI.


project : String -> Maybe Point
project line =
    case String.split "," (String.dropLeft 1 (String.dropRight 1 line)) |> List.map (String.trim >> String.toFloat) of
        [ Just x, Just y, Just z ] ->
            if String.startsWith "{" line && String.endsWith "}" line && List.all (\v -> abs v <= 2) [ x, y, z ] then
                Just (Point (100 + 55 * x) (100 - 47 * y + 28 * z) (28 * y + 47 * z))

            else
                Nothing

        _ ->
            Nothing


svg : String -> List (Html.Attribute msg) -> List (Html msg) -> Html msg
svg =
    VirtualDom.nodeNS "http://www.w3.org/2000/svg"


polygon : ( String, List Point ) -> Html msg
polygon ( color, points ) =
    let
        pair : Point -> String
        pair point =
            String.fromFloat point.x ++ "," ++ String.fromFloat point.y
    in
    svg "polygon"
        [ A.attribute "points" (String.join " " (List.map pair points))
        , A.attribute "fill" color
        ]
        []


output : String -> Html msg
output raw =
    let
        stdout : Html msg
        stdout =
            pre [ A.class "out" ] [ text raw ]

        lines : List String
        lines =
            String.lines (String.trim raw) |> List.drop 2
    in
    case List.map project lines of
        [ Just a1, Just b1, Just c1, Just d1, Just a2, Just b2, Just c2, Just d2 ] ->
            div [ A.class "rotation" ]
                [ svg "svg"
                    [ A.attribute "viewBox" "0 0 200 200"
                    , A.attribute "role" "img"
                    , A.attribute "aria-label" "Cube projected from the eight output vertices"
                    ]
                    ([ ( "#7045da", [ a1, b1, c1, d1 ] )
                     , ( "#926cf1", [ a2, b2, c2, d2 ] )
                     , ( "#5322ac", [ a1, b1, b2, a2 ] )
                     , ( "#e4daff", [ d1, c1, c2, d2 ] )
                     , ( "#ffc579", [ a1, d1, d2, a2 ] )
                     , ( "#aa90fa", [ b1, c1, c2, b2 ] )
                     ]
                        |> List.sortBy (Tuple.second >> List.map .depth >> List.sum)
                        |> List.map polygon
                    )
                , stdout
                ]

        _ ->
            stdout
