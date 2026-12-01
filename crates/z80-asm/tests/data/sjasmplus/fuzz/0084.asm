        org $8000
        XOR L
        BIT 3,D
        CP (IY-$4E)
        CPD
        DEC C
        AND IYL
