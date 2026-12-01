        org $8000
        NEG
        RES 2,H
        LD H,(IX-$0D)
        LDIRX
        ADD A,(IY+$23)
        OR E
