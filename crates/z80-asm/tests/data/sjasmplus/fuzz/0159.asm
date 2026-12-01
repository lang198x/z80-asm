        org $8000
        SET 2,E
        ADC A,L
        SET 7,E
        SLA E
        PIXELAD
        LD (HL),B
