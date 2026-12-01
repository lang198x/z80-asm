        org $8000
        LD B,$5E
        LD IXH,B
        ADD A,(IY+$6F)
        JP $2E8D
        BIT 7,A
        RST $30
