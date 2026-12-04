$CONSOLE:ONLY
' Web client: http, json and url. Asks a public weather service for the
' current weather in a few cities and prints a small table. Needs internet;
' without it every request reports why it failed.
'$IMPORT:'http'
'$IMPORT:'json'
'$IMPORT:'url'
'$IMPORT:'strings'

DIM city(1 TO 3) AS STRING, lat(1 TO 3) AS STRING, lon(1 TO 3) AS STRING
city(1) = "Bangkok": lat(1) = "13.75": lon(1) = "100.50"
city(2) = "Chiang Mai": lat(2) = "18.79": lon(2) = "98.98"
city(3) = "London": lat(3) = "51.51": lon(3) = "-0.13"

DIM u AS Url
PRINT "City          Temp C  Wind km/h  Time (UTC)"
PRINT Str_Repeat("-", 46)
FOR i = 1 TO 3
    u.Parse "https://api.open-meteo.com/v1/forecast"
    u.SetQuery "latitude", lat(i)
    u.SetQuery "longitude", lon(i)
    u.SetQuery "current_weather", "true"
    body$ = Http_Get(u.Format, 8000)
    IF Http_Status <> 200 THEN
        PRINT Str_PadRight(city(i), 14); "no answer: status"; Http_Status; LastError
        _CONTINUE
    END IF
    w = Json_Parse(body$)
    IF w = 0 THEN PRINT Str_PadRight(city(i), 14); "bad JSON: "; LastError: _CONTINUE
    PRINT Str_PadRight(city(i), 14); USING "###.#  #####.#     &"; Json_Num(w, "current_weather.temperature"); Json_Num(w, "current_weather.windspeed"); Json_Str(w, "current_weather.time")
    Json_Free w
NEXT
PRINT
PRINT "Last answer was "; Http_Header("content-type"); ", "; LEN(body$); "bytes"

' A POST that echoes the request back (httpbin), with our own header.
reply$ = Http_Request("POST", "https://httpbin.org/post", "{" + CHR$(34) + "hello" + CHR$(34) + ":1}", "Content-Type: application/json" + CHR$(10) + "X-Demo: QBNex")
IF Http_Status = 200 THEN
    e = Json_Parse(reply$)
    PRINT "Echoed JSON: "; Json_Stringify(Json_Get(e, "json")); "  header X-Demo = "; Json_Str(e, "headers.X-Demo")
ELSE
    PRINT "POST failed: status"; Http_Status; LastError
END IF

' A host that does not exist.
x$ = Http_Get("https://no-such-host.invalid/", 3000)
PRINT "Bad host: status"; Http_Status; " ["; LEFT$(LastError, 50); "]"
SYSTEM
