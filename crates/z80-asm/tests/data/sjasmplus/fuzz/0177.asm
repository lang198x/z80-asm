        org $8000
        LD A,(IY+$67)
        LD (HL),C
        SET 5,C
        LDDR
        SET 0,H
        LD A,A
