        org $8000
        SLL B
        CP B
        ADD DE,$1C32
        INC (IY-$3C)
        SET 7,(IX+$22)
        LD A,D
