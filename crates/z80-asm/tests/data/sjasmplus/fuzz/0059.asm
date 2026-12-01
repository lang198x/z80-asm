        org $8000
        LD H,B
        OUT (C),A
        SBC A,B
        LD H,L
        INC IXH
        JP (IY)
