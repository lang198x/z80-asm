        org $8000
        CALL PO,$2602
        BIT 7,B
        XOR D
        BIT 0,(IY+$43)
        JP M,$BE79
        HALT
