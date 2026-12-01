        org $8000
        RES 3,A
        SET 0,E
        CP IYH
        SET 4,(HL)
        SET 1,(IY-$0D)
        LD (IY+$30),L
