        org $8000
        BIT 3,(IX-$63)
        LD IXH,A
        LD BC,$B7F2
        LD (HL),C
        DEC D
        RRC H
