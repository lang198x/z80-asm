        org $8000
        ADD IY,IY
        BIT 0,(IY-$6E)
        XOR C
        SET 3,E
        RRC H
        SUB (IX+$0B)
