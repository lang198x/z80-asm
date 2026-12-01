        org $8000
        SUB IYL
        BIT 5,E
        IN A,(C)
        CP C
        RES 2,A
        SBC A,(IX-$80)
