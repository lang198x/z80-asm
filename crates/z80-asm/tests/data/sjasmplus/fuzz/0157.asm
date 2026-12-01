        org $8000
        SET 7,E
        LD HL,$DA5C
        SET 2,A
        LD SP,($1FA1)
        BIT 7,D
        RRC L
