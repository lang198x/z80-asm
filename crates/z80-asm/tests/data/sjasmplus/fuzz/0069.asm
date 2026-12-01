        org $8000
        BIT 0,A
        LD B,A
        RL C
        SET 6,(IX-$27)
        BIT 4,(HL)
        RES 6,(IY+$10)
