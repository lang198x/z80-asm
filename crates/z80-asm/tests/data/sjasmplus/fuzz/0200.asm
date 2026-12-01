        org $8000
        XOR IXL
        BIT 7,H
        RES 0,H
        LD (IX+$6F),L
        SUB A
        SET 5,(IX-$20)
