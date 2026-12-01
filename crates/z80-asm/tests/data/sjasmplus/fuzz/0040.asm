        org $8000
        INC D
        OTDR
        RST $08
        LD H,B
        LD (BC),A
        ADC A,E
