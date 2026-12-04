$CONSOLE:ONLY
' Link checker: url. Takes the links of a page, resolves them against the
' page address, sorts them into internal and external links and rewrites
' a search link with new query values.
'$IMPORT:'url'
'$IMPORT:'collections'
'$IMPORT:'strings'

page$ = "https://shop.example.com/catalog/food/index.html?lang=th"
DIM links AS List
links.Split "../about.html|/cart?item=A100&qty=2|rice.html#top|https://cdn.example.net/img/logo.png|//shop.example.com/help|mailto:hi@example.com|./../../search?q=fish+sauce&page=3", "|"

DIM pageUrl AS Url
pageUrl.Parse page$
PRINT "Page: "; pageUrl.hostname; pageUrl.pathname; "  ("; pageUrl.protocol; " port"; pageUrl.port; ")"
PRINT

DIM u AS Url
FOR i = 0 TO links.Count - 1
    full$ = Url_Resolve(page$, links.Get(i))
    u.Parse full$
    kind$ = "external"
    IF u.hostname = pageUrl.hostname THEN kind$ = "internal"
    IF u.hostname = "" THEN kind$ = "other"
    PRINT Str_PadRight(links.Get(i), 40); Str_PadRight(kind$, 9); full$
NEXT

' Read and change query values.
PRINT
u.Parse Url_Resolve(page$, links.Get(6))
PRINT "Search for: "; u.Query("q"); "  page"; VAL(u.Query("page"))
u.SetQuery "page", "4"
u.SetQuery "sort", "price & name"
PRINT "Next page:  "; u.Format

' Encoding, and file paths as URLs.
PRINT
PRINT Url_Encode("ข้าว 5 kg/ถุง")
PRINT Url_Decode(Url_Encode("ข้าว 5 kg/ถุง"))
f$ = Url_FromPath("C:\Users\Ann\My Docs\list.txt")
PRINT f$; " -> "; Url_ToPath(f$)

' Bad input sets LastError.
u.Parse "http://example.com:70000/"
PRINT "port"; u.port; " ["; LastError; "]"
SYSTEM
