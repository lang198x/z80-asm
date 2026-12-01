        org $8000
        LD H,B
        RL L
        RES 3,(HL)
        BIT 2,H
        RRC (IY-$3E)
        INC DE
