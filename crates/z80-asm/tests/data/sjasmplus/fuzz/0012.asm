        org $8000
        CALL NZ,$9606
        ADD IY,DE
        LD H,C
        LD C,IXH
        LD A,IYL
        LD (HL),E
