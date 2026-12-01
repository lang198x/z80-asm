        org $8000
        LD E,H
        RR (HL)
        XOR B
        BIT 4,L
        LD (HL),H
        INC IX
