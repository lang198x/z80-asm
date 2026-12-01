        org $8000
        LD C,H
        LD C,(IX-$79)
        LD E,E
        LD B,$DA
        SLL E
        SUB $A1
