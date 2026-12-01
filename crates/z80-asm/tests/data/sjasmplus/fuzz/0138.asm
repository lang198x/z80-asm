        org $8000
        SBC A,(IX+$63)
        AND IYH
        LD H,(IX-$67)
        SLL E
        BIT 3,D
        ADC A,A
