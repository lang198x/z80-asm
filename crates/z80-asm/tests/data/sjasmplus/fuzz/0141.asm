        org $8000
        LD A,I
        LD (DE),A
        LD A,(HL)
        SET 0,(IY-$55)
        JP (IX)
        LD (HL),C
