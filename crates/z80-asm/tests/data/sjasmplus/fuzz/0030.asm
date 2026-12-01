        org $8000
        LD C,IYL
        LD B,H
        LD IXL,D
        BIT 4,D
        LD D,IXL
        RES 5,(IX-$71)
