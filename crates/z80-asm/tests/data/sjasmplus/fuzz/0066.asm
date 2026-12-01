        org $8000
        RES 6,A
        LD C,H
        RET PE
        CP C
        RES 0,H
        RES 7,(IX-$13)
