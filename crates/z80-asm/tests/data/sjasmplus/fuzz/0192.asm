        org $8000
        ADD A,$0F
        SBC HL,BC
        LDI
        SUB IXL
        RES 1,(IX+$0F)
        CP IYH
