        org $8000
        RES 7,B
        OUT (C),C
        SET 4,C
        BIT 0,E
        BIT 3,(IY-$05)
        LD A,E
