        org $8000
        BIT 3,A
        RES 6,A
        LD (IX+$05),C
        RST $30
        XOR IYL
        DEC IXH
