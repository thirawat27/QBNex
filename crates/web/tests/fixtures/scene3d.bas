'a lit red cube and a half transparent floor over a blue 32-bit screen
SCREEN _NEWIMAGE(64, 64, 32)
CLS , _RGB32(0, 0, 255)
PRINT _GPU3D
c& = _MESHCUBE(2)
_MESHCOLOR c&, _RGB32(255, 0, 0)
_CAMERAORTHO (0, 0, 5) TO (0, 0, 0), 4
_AMBIENT _RGB32(255, 255, 255), .5
l& = _LIGHT(1, 0, 0, -1, _RGB32(255, 255, 255), .5)
_DRAW3D c&
_DISPLAY
