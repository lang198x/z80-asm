        org $8000
        RES 4,L
        LD A,D
        CPIR
        LD (HL),E
        PUSH $7A35
        LD (IY+$27),C
