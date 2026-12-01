        org $8000
        LD L,A
        AND (HL)
        LD H,$17
        LD A,(IX-$4E)
        SET 5,A
        RES 1,C
