        org $8000
        BIT 4,L
        RES 5,H
        BIT 7,(IX-$42)
        LD D,A
        SLL C
        XOR D
