        org $8000
        BIT 5,H
        OUTI
        RRC A
        RLC D
        DEC BC
        SET 6,(IX-$1D)
