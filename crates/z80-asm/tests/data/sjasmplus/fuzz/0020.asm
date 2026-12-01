        org $8000
        SRL C
        ADD IX,BC
        LD IY,$19B4
        RRA
        LD SP,IY
        RES 5,C
