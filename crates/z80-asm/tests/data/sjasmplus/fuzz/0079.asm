        org $8000
        INC IY
        DEC HL
        RES 1,E
        LD IXH,D
        RRC L
        IN H,(C)
