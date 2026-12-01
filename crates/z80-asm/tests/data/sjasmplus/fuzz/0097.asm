        org $8000
        RES 2,(IX-$11)
        CPI
        SET 4,E
        RST $38
        DEC IXL
        LD L,$F0
