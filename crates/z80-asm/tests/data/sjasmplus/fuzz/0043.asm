        org $8000
        LD ($8AFF),SP
        CP A
        SET 7,E
        XOR $82
        DEC A
        RET
