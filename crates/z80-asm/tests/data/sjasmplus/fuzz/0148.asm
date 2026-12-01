        org $8000
        LD IYH,B
        SET 7,(IX-$2D)
        ADD A,E
        SLL L
        RLC C
        BIT 3,(IX-$7B)
