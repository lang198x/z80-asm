        org $8000
        LD L,B
        SET 3,L
        SRL A
        ADD HL,SP
        LD E,IXH
        RES 7,D
