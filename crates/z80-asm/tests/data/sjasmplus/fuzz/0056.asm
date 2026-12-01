        org $8000
        BIT 4,E
        SET 0,E
        LD IYL,$4D
        RRD
        RRC E
        LD L,H
