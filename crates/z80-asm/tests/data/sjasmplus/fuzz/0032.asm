        org $8000
        LD IXH,D
        SET 0,D
        LD B,(IY+$46)
        INC E
        SET 5,H
        SET 4,(HL)
