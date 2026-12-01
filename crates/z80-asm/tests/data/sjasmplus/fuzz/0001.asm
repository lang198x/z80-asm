        org $8000
        LD H,B
        XOR IYL
        RRC E
        ADD A,D
        SRA L
        RES 7,(IX+$1C)
