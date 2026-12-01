        org $8000
        SBC A,IXH
        JP NZ,$5649
        SET 1,C
        DEC (IY+$60)
        CPL
        SET 0,A
