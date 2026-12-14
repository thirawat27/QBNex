'===============================================================================
' QBNex Standard Library ('$IMPORT:'qbnex')
'===============================================================================
' Every module in one import. Each one can also be imported on its own, before
' or after 'qbnex', and is loaded once:
'
'   collections  List, Dict, Set          strings   Str_* text helpers
'   json         parse, read, build       url       Url TYPE, encode, resolve
'   path         file paths               csv       CSV rows
'   math         Math_*                   sys       platform, env, arguments
'   result       Result TYPE              core      LastError
'   regex, hash, zip, http, ws, utf8,        (native: not in the web build)
'   datetime
'   oop.class, oop.interface                  (used by CLASS)
'
' The AI modules tensor, nn, ml and vision are imported by name only: vision
' uses graphics statements, which would open a window for every program that
' imports 'qbnex', and the GPU runner is larger than the console one.
'===============================================================================

'$IMPORT:'core'
'$IMPORT:'collections'
'$IMPORT:'strings'
'$IMPORT:'json'
'$IMPORT:'url'
'$IMPORT:'path'
'$IMPORT:'csv'
'$IMPORT:'math'
'$IMPORT:'sys'
'$IMPORT:'result'
'$IMPORT:'regex'
'$IMPORT:'hash'
'$IMPORT:'zip'
'$IMPORT:'http'
'$IMPORT:'ws'
'$IMPORT:'utf8'
'$IMPORT:'datetime'
'$IMPORT:'oop.class'
'$IMPORT:'oop.interface'
