        org $8000
        CALL PE,$0944
        SUB (IY-$52)
        RRC H
        EX DE,HL
        BIT 3,(IX+$4F)
        JP M,$48FD
