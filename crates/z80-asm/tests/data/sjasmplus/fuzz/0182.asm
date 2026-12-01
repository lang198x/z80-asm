        org $8000
        RES 5,(IX-$33)
        SBC HL,BC
        RES 3,(IY-$46)
        SETAE
        XOR IYL
        ADD IY,SP
