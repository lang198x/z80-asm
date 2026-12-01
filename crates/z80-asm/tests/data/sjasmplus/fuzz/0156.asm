        org $8000
        RR (IY+$79)
        OR IYH
        INC IX
        LD (IX+$06),A
        INC IY
        XOR E
