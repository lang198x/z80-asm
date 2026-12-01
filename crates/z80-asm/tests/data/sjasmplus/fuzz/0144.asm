        org $8000
        SET 5,B
        SET 2,(HL)
        SLA (HL)
        POP DE
        IN B,(C)
        INC E
