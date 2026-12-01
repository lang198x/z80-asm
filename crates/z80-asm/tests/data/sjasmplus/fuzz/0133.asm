        org $8000
        AND C
        RRC (IX+$42)
        LD E,(IX+$73)
        ADD IX,SP
        ADD HL,HL
        RES 5,D
