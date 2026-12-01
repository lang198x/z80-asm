        org $8000
        SET 2,H
        RRC C
        INI
        RES 7,(IY+$5F)
        SBC A,A
        OUT (C),L
