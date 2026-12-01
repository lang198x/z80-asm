        org $8000
        DEC IXH
        LD (IX-$63),D
        TEST $A4
        RET PE
        RLC C
        RES 1,B
