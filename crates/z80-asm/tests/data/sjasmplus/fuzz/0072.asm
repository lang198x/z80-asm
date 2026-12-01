        org $8000
        CALL P,$0595
        SUB IXH
        SET 4,(IY-$31)
        LD IYH,E
        DEC IYH
        DEC D
