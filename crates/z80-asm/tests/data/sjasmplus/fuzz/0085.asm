        org $8000
        RLCA
        BIT 5,(IY-$46)
        RST $00
        SBC A,IXL
        LD D,(HL)
        ADD A,IXH
