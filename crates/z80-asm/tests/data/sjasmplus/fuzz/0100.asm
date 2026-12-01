        org $8000
        SBC A,(IX-$6D)
        SET 2,(IX+$66)
        LD H,(IY+$28)
        LD (IX+$55),L
        XOR H
        ADD HL,DE
