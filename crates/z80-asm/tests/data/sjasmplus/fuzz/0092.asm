        org $8000
        BIT 0,(IX-$3C)
        ADD A,(HL)
        SET 0,(IX-$0F)
        LD A,(IX+$40)
        INC D
        LD A,C
