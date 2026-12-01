        org $8000
        RET Z
        BIT 3,(IX-$34)
        BIT 2,B
        RES 3,H
        SET 1,D
        LD DE,$0BD9
