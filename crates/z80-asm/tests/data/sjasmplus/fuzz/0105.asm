        org $8000
        RET PE
        CALL NZ,$5912
        SET 1,(IY+$54)
        RES 7,(HL)
        ADC HL,DE
        LD IXL,C
