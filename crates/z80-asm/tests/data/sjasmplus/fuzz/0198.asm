        org $8000
        LD D,E
        RST $08
        RES 7,(IY-$41)
        RES 4,(HL)
        IN A,($D3)
        RET NZ
