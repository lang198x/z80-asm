        org $8000
        SUB (HL)
        OR IYH
        BIT 6,C
        RRC B
        SRA H
        IM 0
