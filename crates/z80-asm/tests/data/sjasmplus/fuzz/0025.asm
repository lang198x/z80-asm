        org $8000
        XOR (HL)
        LD H,(HL)
        BIT 6,L
        OUT (C),H
        RETI
        BIT 5,D
