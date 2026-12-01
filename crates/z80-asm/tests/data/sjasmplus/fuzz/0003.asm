        org $8000
        IN D,(C)
        BIT 0,B
        INC IXH
        CP IYL
        LDIR
        LD B,E
