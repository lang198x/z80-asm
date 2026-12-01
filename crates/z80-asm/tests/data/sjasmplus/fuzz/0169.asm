        org $8000
        LD H,(IX+$67)
        SUB IXH
        RES 7,E
        EX AF,AF'
        SET 7,D
        LD BC,$85CF
